//! Pure-Rust Ogg/Opus voice message recorder, encoder, decoder, and playback engine.
//!
//! Uses `opus-pure` (RFC 6716/7845, zero CMake/C deps) and `rodio` / `cpal` (WASAPI on Windows).

use std::io::Cursor;
use std::num::NonZero;
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use messenger_protocol::ids::MessageId;
use opus_pure::{
    Application, OggOpusReader, OggOpusWriter, OpusDecoder, OpusEncoder, OpusHead, Trim,
};
use rodio::buffer::SamplesBuffer;
use rodio::cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use rodio::cpal::{self, SampleFormat};
use rodio::{DeviceSinkBuilder, Player};

const OPUS_SAMPLE_RATE: i32 = 48_000;
const OPUS_SAMPLE_RATE_U32: u32 = 48_000;
const OPUS_FRAME_SAMPLES: usize = 960; // 20 ms at 48 kHz
const MAX_FRAME_SAMPLES: usize = 5760;
const MAX_WAVEFORM_BARS: usize = 64;

#[derive(Debug, Clone)]
pub struct PlaybackSnapshot {
    pub message_id: Option<MessageId>,
    pub paused: bool,
    pub position_ms: u32,
    pub duration_ms: u32,
    pub speed: f32,
    pub finished: bool,
    pub error: Option<String>,
}

impl Default for PlaybackSnapshot {
    fn default() -> Self {
        Self {
            message_id: None,
            paused: false,
            position_ms: 0,
            duration_ms: 0,
            speed: 1.0,
            finished: false,
            error: None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct RecordingSnapshot {
    pub elapsed_ms: u32,
    pub live_peaks: Vec<u8>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RecordedVoice {
    pub ogg_bytes: Vec<u8>,
    pub duration_ms: u32,
    pub waveform: Vec<u8>,
}

enum AudioCommand {
    Play {
        message_id: MessageId,
        samples: Vec<f32>,
        channels: u16,
        duration_ms: u32,
        start_fraction: f32,
    },
    Seek {
        message_id: MessageId,
        fraction: f32,
    },
    Pause,
    Resume,
    SetSpeed(f32),
    Stop,
}

#[derive(Clone)]
pub struct VoicePlayerHandle {
    tx: mpsc::Sender<AudioCommand>,
    state: Arc<Mutex<PlaybackSnapshot>>,
}

impl std::fmt::Debug for VoicePlayerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoicePlayerHandle").finish_non_exhaustive()
    }
}

impl VoicePlayerHandle {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<AudioCommand>();
        let state = Arc::new(Mutex::new(PlaybackSnapshot::default()));
        let state_bg = Arc::clone(&state);

        drop(
            thread::Builder::new()
                .name("voice-player".to_owned())
                .spawn(move || audio_thread_main(&rx, &state_bg)),
        );

        Self { tx, state }
    }

    pub fn play_ogg(
        &self,
        message_id: MessageId,
        ogg_bytes: &[u8],
        fallback_duration_ms: u32,
    ) -> Result<(), String> {
        self.play_ogg_at(message_id, ogg_bytes, fallback_duration_ms, 0.0)
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "clamped seek fraction mapped to millisecond playback offset"
    )]
    pub fn play_ogg_at(
        &self,
        message_id: MessageId,
        ogg_bytes: &[u8],
        fallback_duration_ms: u32,
        start_fraction: f32,
    ) -> Result<(), String> {
        let (samples, channels, decoded_ms) = decode_ogg_opus(ogg_bytes)?;
        let duration_ms = if decoded_ms > 0 {
            decoded_ms
        } else {
            fallback_duration_ms
        };
        let frac = start_fraction.clamp(0.0, 0.99);
        let start_ms = (duration_ms as f32 * frac).round() as u32;
        update_state(&self.state, |st| {
            st.message_id = Some(message_id);
            st.paused = false;
            st.position_ms = start_ms;
            st.duration_ms = duration_ms;
            st.finished = false;
            st.error = None;
        });
        self.tx
            .send(AudioCommand::Play {
                message_id,
                samples,
                channels,
                duration_ms,
                start_fraction: frac,
            })
            .map_err(|_| "аудиопоток недоступен".to_owned())
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "clamped seek fraction mapped to millisecond playback offset"
    )]
    pub fn seek(&self, message_id: MessageId, fraction: f32) {
        let frac = fraction.clamp(0.0, 0.99);
        update_state(&self.state, |st| {
            if st.message_id == Some(message_id) {
                st.position_ms = (st.duration_ms as f32 * frac).round() as u32;
                st.finished = false;
            }
        });
        let _ = self.tx.send(AudioCommand::Seek {
            message_id,
            fraction: frac,
        });
    }

    pub fn pause(&self) {
        update_state(&self.state, |st| st.paused = true);
        let _ = self.tx.send(AudioCommand::Pause);
    }

    pub fn resume(&self) {
        update_state(&self.state, |st| st.paused = false);
        let _ = self.tx.send(AudioCommand::Resume);
    }

    pub fn set_speed(&self, speed: f32) {
        let clamped = if (speed - 2.0).abs() < 0.05 {
            2.0
        } else if (speed - 1.5).abs() < 0.05 {
            1.5
        } else {
            1.0
        };
        update_state(&self.state, |st| st.speed = clamped);
        let _ = self.tx.send(AudioCommand::SetSpeed(clamped));
    }

    pub fn stop(&self) {
        let speed = self.snapshot().speed;
        update_state(&self.state, |st| {
            *st = PlaybackSnapshot {
                speed,
                ..PlaybackSnapshot::default()
            };
        });
        let _ = self.tx.send(AudioCommand::Stop);
    }

    pub fn snapshot(&self) -> PlaybackSnapshot {
        self.state.lock().map_or_default(|guard| guard.clone())
    }
}

fn advance_playback_ms(pos_ms: f64, dt_ms: f64, speed: f32, dur_ms: u32, paused: bool) -> f64 {
    let cap = f64::from(dur_ms);
    if paused || !dt_ms.is_finite() || dt_ms <= 0.0 {
        return pos_ms.clamp(0.0, cap.max(pos_ms));
    }
    let next = pos_ms + dt_ms * f64::from(speed.max(0.25));
    if cap > 0.0 { next.min(cap) } else { next }
}

#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "single-threaded audio playback event loop handling play, seek, pause, resume, stop, and speed-scaled progress updates"
)]
fn audio_thread_main(rx: &mpsc::Receiver<AudioCommand>, state: &Arc<Mutex<PlaybackSnapshot>>) {
    let sink_res = DeviceSinkBuilder::open_default_sink();
    let Ok(sink) = sink_res else {
        if let Ok(mut guard) = state.lock() {
            guard.error = Some("Устройство вывода звука не найдено".to_owned());
        }
        return;
    };

    let mut active_player: Option<Player> = None;
    let mut active_msg: Option<MessageId> = None;
    let mut active_dur_ms: u32 = 0;
    let mut active_pos_ms: f64 = 0.0;
    let mut last_poll = Instant::now();
    let mut active_samples: Vec<f32> = Vec::new();
    let mut active_channels: u16 = 1;
    let mut active_speed: f32 = 1.0;

    loop {
        let timeout = if active_player.is_some() {
            Duration::from_millis(50)
        } else {
            Duration::from_secs(30)
        };
        match rx.recv_timeout(timeout) {
            Ok(AudioCommand::Play {
                message_id,
                samples,
                channels,
                duration_ms,
                start_fraction,
            }) => {
                if let Some(prev) = active_player.take() {
                    prev.stop();
                }
                let (player_opt, offset_ms) = spawn_player_at(
                    &sink,
                    &samples,
                    channels,
                    duration_ms,
                    start_fraction,
                    false,
                    active_speed,
                );
                let Some(player) = player_opt else {
                    continue;
                };
                active_samples = samples;
                active_channels = channels;
                active_player = Some(player);
                active_msg = Some(message_id);
                active_dur_ms = duration_ms;
                active_pos_ms = f64::from(offset_ms);
                last_poll = Instant::now();
                update_state(state, |st| {
                    st.message_id = Some(message_id);
                    st.paused = false;
                    st.position_ms = offset_ms;
                    st.duration_ms = duration_ms;
                    st.speed = active_speed;
                    st.finished = false;
                    st.error = None;
                });
            }
            Ok(AudioCommand::Seek {
                message_id,
                fraction,
            }) => {
                if active_msg == Some(message_id) && !active_samples.is_empty() {
                    let was_paused = active_player.as_ref().is_some_and(Player::is_paused);
                    if let Some(prev) = active_player.take() {
                        prev.stop();
                    }
                    let (player_opt, offset_ms) = spawn_player_at(
                        &sink,
                        &active_samples,
                        active_channels,
                        active_dur_ms,
                        fraction,
                        was_paused,
                        active_speed,
                    );
                    if let Some(player) = player_opt {
                        active_player = Some(player);
                        active_pos_ms = f64::from(offset_ms);
                        last_poll = Instant::now();
                        update_state(state, |st| {
                            st.message_id = Some(message_id);
                            st.paused = was_paused;
                            st.position_ms = offset_ms;
                            st.duration_ms = active_dur_ms;
                            st.speed = active_speed;
                            st.finished = false;
                        });
                    }
                }
            }
            Ok(AudioCommand::Pause) => {
                if let Some(player) = &active_player {
                    let now = Instant::now();
                    let dt_ms = now.duration_since(last_poll).as_secs_f64() * 1000.0;
                    last_poll = now;
                    active_pos_ms = advance_playback_ms(
                        active_pos_ms,
                        dt_ms,
                        active_speed,
                        active_dur_ms,
                        player.is_paused(),
                    );
                    player.pause();
                    let pos_u32 = active_pos_ms.round() as u32;
                    update_state(state, |st| {
                        st.paused = true;
                        st.position_ms = pos_u32;
                    });
                }
            }
            Ok(AudioCommand::Resume) => {
                if let Some(player) = &active_player {
                    player.play();
                    last_poll = Instant::now();
                    update_state(state, |st| st.paused = false);
                }
            }
            Ok(AudioCommand::SetSpeed(speed)) => {
                let now = Instant::now();
                if let Some(player) = &active_player {
                    let dt_ms = now.duration_since(last_poll).as_secs_f64() * 1000.0;
                    active_pos_ms = advance_playback_ms(
                        active_pos_ms,
                        dt_ms,
                        active_speed,
                        active_dur_ms,
                        player.is_paused(),
                    );
                    player.set_speed(speed);
                }
                last_poll = now;
                active_speed = speed;
                update_state(state, |st| st.speed = active_speed);
            }
            Ok(AudioCommand::Stop) => {
                if let Some(player) = active_player.take() {
                    player.stop();
                }
                active_msg = None;
                active_dur_ms = 0;
                active_pos_ms = 0.0;
                active_samples.clear();
                update_state(state, |st| {
                    *st = PlaybackSnapshot {
                        speed: active_speed,
                        ..PlaybackSnapshot::default()
                    };
                });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if let Some(player) = &active_player {
            let now = Instant::now();
            let dt_ms = now.duration_since(last_poll).as_secs_f64() * 1000.0;
            last_poll = now;
            let finished = player.empty();
            let paused = player.is_paused();
            active_pos_ms =
                advance_playback_ms(active_pos_ms, dt_ms, active_speed, active_dur_ms, paused);
            let pos_ms = active_pos_ms.round() as u32;
            update_state(state, |st| {
                st.message_id = active_msg;
                st.paused = paused;
                st.duration_ms = active_dur_ms;
                st.position_ms = if finished { active_dur_ms } else { pos_ms };
                st.finished = finished;
            });
            if finished {
                active_player = None;
                active_msg = None;
                active_dur_ms = 0;
                active_pos_ms = 0.0;
                active_samples.clear();
            }
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "bounded PCM slice start frame calculated from clamped seek fraction"
)]
fn spawn_player_at(
    sink: &rodio::MixerDeviceSink,
    samples: &[f32],
    channels: u16,
    duration_ms: u32,
    start_fraction: f32,
    start_paused: bool,
    speed: f32,
) -> (Option<Player>, u32) {
    let Some(ch) = NonZero::new(channels) else {
        return (None, 0);
    };
    let Some(sr) = NonZero::new(OPUS_SAMPLE_RATE_U32) else {
        return (None, 0);
    };
    let ch_usize = usize::from(channels);
    let total_frames = samples.len() / ch_usize;
    let frac = start_fraction.clamp(0.0, 0.99);
    let start_frame =
        ((total_frames as f32 * frac).floor() as usize).min(total_frames.saturating_sub(1));
    let start_idx = start_frame.saturating_mul(ch_usize);
    let offset_ms = (duration_ms as f32 * frac).round() as u32;
    let sliced = samples.get(start_idx..).unwrap_or(samples).to_vec();
    let player = Player::connect_new(sink.mixer());
    player.set_speed(speed);
    player.append(SamplesBuffer::new(ch, sr, sliced));
    if start_paused {
        player.pause();
    } else {
        player.play();
    }
    (Some(player), offset_ms)
}

fn update_state(state: &Arc<Mutex<PlaybackSnapshot>>, f: impl FnOnce(&mut PlaybackSnapshot)) {
    if let Ok(mut guard) = state.lock() {
        f(&mut guard);
    }
}

enum RecCommand {
    Start,
    Cancel,
    Finish(mpsc::Sender<Result<RecordedVoice, String>>),
}

#[derive(Clone)]
pub struct VoiceRecorderHandle {
    tx: mpsc::Sender<RecCommand>,
    state: Arc<Mutex<RecordingSnapshot>>,
}

impl std::fmt::Debug for VoiceRecorderHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceRecorderHandle")
            .finish_non_exhaustive()
    }
}

impl VoiceRecorderHandle {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<RecCommand>();
        let state = Arc::new(Mutex::new(RecordingSnapshot::default()));
        let state_bg = Arc::clone(&state);

        drop(
            thread::Builder::new()
                .name("voice-recorder".to_owned())
                .spawn(move || recorder_thread_main(&rx, &state_bg)),
        );

        Self { tx, state }
    }

    pub fn start(&self) -> Result<(), String> {
        if let Ok(mut guard) = self.state.lock() {
            *guard = RecordingSnapshot::default();
        }
        self.tx
            .send(RecCommand::Start)
            .map_err(|_| "микрофонный поток недоступен".to_owned())
    }

    pub fn cancel(&self) {
        if let Ok(mut guard) = self.state.lock() {
            *guard = RecordingSnapshot::default();
        }
        let _ = self.tx.send(RecCommand::Cancel);
    }

    pub fn finish(&self) -> Result<RecordedVoice, String> {
        let (reply_tx, reply_rx) = mpsc::channel();
        self.tx
            .send(RecCommand::Finish(reply_tx))
            .map_err(|_| "микрофонный поток недоступен".to_owned())?;
        reply_rx
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| "превышено время кодирования голосового".to_owned())?
    }

    pub fn snapshot(&self) -> RecordingSnapshot {
        self.state.lock().map_or_default(|g| g.clone())
    }
}

struct ActiveCapture {
    _stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    sample_rate: u32,
    started_at: Instant,
}

fn recorder_thread_main(rx: &mpsc::Receiver<RecCommand>, state: &Arc<Mutex<RecordingSnapshot>>) {
    let mut active: Option<ActiveCapture> = None;

    loop {
        let timeout = if active.is_some() {
            Duration::from_millis(80)
        } else {
            Duration::from_secs(30)
        };
        match rx.recv_timeout(timeout) {
            Ok(RecCommand::Start) => {
                drop(active.take());
                match open_mic_stream() {
                    Ok(cap) => {
                        if let Ok(mut guard) = state.lock() {
                            *guard = RecordingSnapshot::default();
                        }
                        active = Some(cap);
                    }
                    Err(err) => {
                        if let Ok(mut guard) = state.lock() {
                            *guard = RecordingSnapshot {
                                elapsed_ms: 0,
                                live_peaks: Vec::new(),
                                error: Some(err),
                            };
                        }
                        active = None;
                    }
                }
            }
            Ok(RecCommand::Cancel) => {
                active = None;
                if let Ok(mut guard) = state.lock() {
                    *guard = RecordingSnapshot::default();
                }
            }
            Ok(RecCommand::Finish(reply)) => {
                let result = if let Some(cap) = active.take() {
                    let raw = cap.samples.lock().map_or_default(|g| g.clone());
                    let rate = cap.sample_rate;
                    if let Ok(mut guard) = state.lock() {
                        *guard = RecordingSnapshot::default();
                    }
                    let resampled = resample_mono_linear(&raw, rate, OPUS_SAMPLE_RATE_U32);
                    encode_ogg_opus_mono(&resampled).map(|(ogg_bytes, duration_ms, waveform)| {
                        RecordedVoice {
                            ogg_bytes,
                            duration_ms,
                            waveform,
                        }
                    })
                } else {
                    Err("Микрофон не найден или запись не запущена".to_owned())
                };
                let _ = reply.send(result);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if let Some(cap) = &active {
            let elapsed_ms =
                u32::try_from(cap.started_at.elapsed().as_millis()).unwrap_or(u32::MAX);
            let tail_cap = usize::try_from(cap.sample_rate)
                .unwrap_or(48_000)
                .saturating_mul(3);
            let live_peaks = cap.samples.lock().map_or_default(|buf| {
                let start = buf.len().saturating_sub(tail_cap);
                compute_waveform(&buf[start..], 48)
            });
            if let Ok(mut guard) = state.lock() {
                guard.elapsed_ms = elapsed_ms;
                guard.live_peaks = live_peaks;
            }
        }
    }
}

fn open_mic_stream() -> Result<ActiveCapture, String> {
    let host = cpal::default_host();
    let device = host
        .default_input_device()
        .ok_or_else(|| "Микрофон не найден".to_owned())?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("Не удалось получить конфигурацию микрофона: {e}"))?;
    let sample_rate = supported.sample_rate();
    let channels = usize::from(supported.channels().max(1));
    let fmt = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let samples = Arc::new(Mutex::new(Vec::<f32>::new()));
    let buf = Arc::clone(&samples);
    let err_fn = |err| {
        let _ = err;
    };

    let stream = match fmt {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |data: &[f32], _| {
                if let Ok(mut out) = buf.lock() {
                    for frame in data.chunks(channels) {
                        let sum: f32 = frame.iter().copied().sum();
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "channel count is bounded audio channel count"
                        )]
                        out.push((sum / frame.len().max(1) as f32).clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            config,
            move |data: &[i16], _| {
                if let Ok(mut out) = buf.lock() {
                    for frame in data.chunks(channels) {
                        let sum: f32 = frame.iter().map(|&s| f32::from(s) / 32_768.0).sum();
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "channel count is bounded audio channel count"
                        )]
                        out.push((sum / frame.len().max(1) as f32).clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            config,
            move |data: &[u16], _| {
                if let Ok(mut out) = buf.lock() {
                    for frame in data.chunks(channels) {
                        let sum: f32 = frame
                            .iter()
                            .map(|&s| (f32::from(s) - 32_768.0) / 32_768.0)
                            .sum();
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "channel count is bounded audio channel count"
                        )]
                        out.push((sum / frame.len().max(1) as f32).clamp(-1.0, 1.0));
                    }
                }
            },
            err_fn,
            None,
        ),
        _ => return Err("Неподдерживаемый формат аудио микрофона".to_owned()),
    }
    .map_err(|e| format!("Не удалось открыть микрофон: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Не удалось начать запись с микрофона: {e}"))?;

    Ok(ActiveCapture {
        _stream: stream,
        samples,
        sample_rate,
        started_at: Instant::now(),
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "linear PCM sample-rate resampling between positive audio rates"
)]
pub(crate) fn resample_mono_linear(input: &[f32], src_rate: u32, dst_rate: u32) -> Vec<f32> {
    if input.is_empty() || src_rate == 0 || src_rate == dst_rate {
        return input.to_vec();
    }
    let ratio = f64::from(src_rate) / f64::from(dst_rate);
    let out_len = ((input.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = (i as f64) * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = input.get(idx).copied().unwrap_or(0.0);
        let b = input.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "peak amplitude clamped into 0..=255 waveform byte"
)]
fn compute_waveform(samples: &[f32], bars: usize) -> Vec<u8> {
    if samples.is_empty() || bars == 0 {
        return vec![12; bars.min(MAX_WAVEFORM_BARS)];
    }
    let count = bars.min(MAX_WAVEFORM_BARS);
    let chunk = (samples.len() / count).max(1);
    let mut raw = Vec::with_capacity(count);
    let mut global_max = 0.0_f32;
    for i in 0..count {
        let start = i * chunk;
        let end = (start + chunk).min(samples.len());
        let max_amp = samples[start..end]
            .iter()
            .fold(0.0_f32, |acc, &s| acc.max(s.abs()));
        global_max = global_max.max(max_amp);
        raw.push(max_amp);
    }
    let scale = if global_max > 0.02 {
        1.0 / global_max
    } else {
        1.0
    };
    raw.into_iter()
        .map(|v| ((v * scale).clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}

/// Encodes mono `48 kHz` `f32` PCM into RFC 7845 Ogg/Opus bytes plus waveform peaks.
pub fn encode_ogg_opus_mono(samples_48k: &[f32]) -> Result<(Vec<u8>, u32, Vec<u8>), String> {
    if samples_48k.len() < OPUS_FRAME_SAMPLES {
        return Err("Запись слишком короткая".to_owned());
    }
    let mut encoder = OpusEncoder::new(OPUS_SAMPLE_RATE, 1, Application::Voip)
        .map_err(|e| format!("Ошибка инициализации Opus-кодера: {e}"))?;
    let mut head = OpusHead::new(1, OPUS_SAMPLE_RATE_U32)
        .map_err(|e| format!("Ошибка заголовка OpusHead: {e}"))?;
    head.pre_skip = u16::try_from(encoder.lookahead()).unwrap_or(312);

    let mut out = Vec::new();
    let mut writer =
        OggOpusWriter::new(&mut out, head).map_err(|e| format!("Ошибка Ogg-контейнера: {e}"))?;
    let mut frame_buf = vec![0.0_f32; OPUS_FRAME_SAMPLES];
    let mut pkt_buf = vec![0_u8; 4000];

    for chunk in samples_48k.chunks(OPUS_FRAME_SAMPLES) {
        frame_buf.fill(0.0);
        frame_buf[..chunk.len()].copy_from_slice(chunk);
        let len = encoder
            .encode(&frame_buf, OPUS_FRAME_SAMPLES, &mut pkt_buf)
            .map_err(|e| format!("Ошибка кодирования Opus: {e}"))?;
        writer
            .write_packet_with_duration(
                &pkt_buf[..len],
                u32::try_from(OPUS_FRAME_SAMPLES).unwrap_or(960),
            )
            .map_err(|e| format!("Ошибка записи Ogg-пакета: {e}"))?;
    }

    writer
        .finish()
        .map_err(|e| format!("Ошибка финализации Ogg-файла: {e}"))?;

    let duration_ms = u32::try_from((samples_48k.len() as u64).saturating_mul(1000) / 48_000)
        .unwrap_or(u32::MAX)
        .max(200);
    let waveform = compute_waveform(samples_48k, 64);
    Ok((out, duration_ms, waveform))
}

/// Decodes RFC 7845 Ogg/Opus bytes into interleaved `f32` PCM at `48 kHz`.
pub fn decode_ogg_opus(bytes: &[u8]) -> Result<(Vec<f32>, u16, u32), String> {
    let mut reader = OggOpusReader::new(Cursor::new(bytes))
        .map_err(|e| format!("Некорректный Ogg/Opus файл: {e}"))?;
    let head = reader.head().clone();
    let channels = usize::from(head.channel_count.clamp(1, 2));
    let mut decoder = OpusDecoder::new(OPUS_SAMPLE_RATE, channels)
        .map_err(|e| format!("Ошибка инициализации Opus-декодера: {e}"))?;
    let mut trim = Trim::new(&head, OPUS_SAMPLE_RATE, channels).ok();
    let mut scratch = vec![0.0_f32; MAX_FRAME_SAMPLES * channels];
    let mut pcm: Vec<f32> = Vec::new();

    while let Some(pkt) = reader
        .read_packet()
        .map_err(|e| format!("Ошибка чтения Ogg-пакета: {e}"))?
    {
        if pkt.data.is_empty() {
            continue;
        }
        let decoded_frames = decoder
            .decode(&pkt.data, MAX_FRAME_SAMPLES, &mut scratch)
            .map_err(|e| format!("Ошибка декодирования Opus: {e}"))?;
        let slice = &scratch[..decoded_frames * channels];
        if let Some(t) = trim.as_mut() {
            let trimmed = t.keep(&pkt, slice);
            pcm.extend_from_slice(trimmed);
        } else {
            pcm.extend_from_slice(slice);
        }
    }

    if pcm.is_empty() {
        return Err("В файле нет аудиоданных (демо-заглушка Ogg/Opus)".to_owned());
    }

    let total_frames = pcm.len() / channels;
    let duration_ms =
        u32::try_from((total_frames as u64).saturating_mul(1000) / 48_000).unwrap_or(u32::MAX);
    let ch_u16 = u16::try_from(channels).unwrap_or(1);
    Ok((pcm, ch_u16, duration_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_encode_decode_ogg_opus() -> Result<(), String> {
        let len = 48_000; // 1 second
        let samples: Vec<f32> = (0..len)
            .map(|i| {
                #[expect(clippy::cast_precision_loss, reason = "bounded 1s audio index")]
                let t = i as f32 / 48_000.0;
                (t * 440.0 * std::f32::consts::TAU).sin() * 0.25
            })
            .collect();
        let (ogg, dur_ms, wf) = encode_ogg_opus_mono(&samples)?;
        assert!(ogg.starts_with(b"OggS"));
        assert!(dur_ms >= 900);
        assert_eq!(wf.len(), 64);
        let (decoded, ch, dec_ms) = decode_ogg_opus(&ogg)?;
        assert_eq!(ch, 1);
        assert_ne!(decoded, [] as [f32; 0]);
        assert!(dec_ms >= 800);
        Ok(())
    }

    #[test]
    fn advance_playback_ms_scales_with_speed_and_respects_pause() {
        let p1 = advance_playback_ms(0.0, 1000.0, 1.0, 10_000, false);
        assert!((p1 - 1000.0).abs() < f64::EPSILON);

        let p2 = advance_playback_ms(p1, 1000.0, 1.5, 10_000, false);
        assert!((p2 - 2500.0).abs() < f64::EPSILON);

        let p3 = advance_playback_ms(p2, 1000.0, 2.0, 10_000, false);
        assert!((p3 - 4500.0).abs() < f64::EPSILON);

        let paused = advance_playback_ms(p3, 5000.0, 2.0, 10_000, true);
        assert!((paused - 4500.0).abs() < f64::EPSILON);

        let capped = advance_playback_ms(9500.0, 1000.0, 2.0, 10_000, false);
        assert!((capped - 10_000.0).abs() < f64::EPSILON);
    }
}
