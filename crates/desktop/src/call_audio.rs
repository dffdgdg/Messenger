//! Pure-Rust real-time call voice engine:
//! - Capture (`cpal`) -> `48 kHz` mono -> optional neural `RNNoise` (`messenger-media-engine`)
//!   -> `OpusEncoder` (`opus-pure`, 20 ms `VoIP` frames) -> authenticated WS binary relay.
//! - Inbound relay -> per-peer isolated `OpusDecoder` -> `MultiPeerAudioMixer` (jitter buffer +
//!   PLC + soft-clip) -> lock-free `rtrb` SPSC ring buffer -> `cpal` speaker output callback.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, mpsc as std_mpsc};
use std::thread;
use std::time::{Duration, Instant};

use messenger_media_engine::dsp::{NoiseSuppressor, RNNOISE_FRAME_SAMPLES};
use messenger_media_engine::mixer::MultiPeerAudioMixer;
use messenger_media_engine::ringbuf::{Consumer, Producer, create_audio_ring};
use messenger_media_engine::{FRAME_SAMPLES, SAMPLE_RATE_HZ};
use opus_pure::{Application, OpusDecoder, OpusEncoder};
use rodio::cpal::traits::{DeviceTrait as _, HostTrait as _, StreamTrait as _};
use rodio::cpal::{self, SampleFormat};
use tokio::sync::{mpsc, watch};

use crate::audio::resample_mono_linear;

const OPUS_SAMPLE_RATE_I32: i32 = 48_000;
const MAX_OPUS_PACKET_BYTES: usize = 1500;
const PEER_IDLE_TIMEOUT: Duration = Duration::from_secs(30);
const OUTPUT_RING_CAP_SAMPLES: usize = FRAME_SAMPLES * 10; // ~200 ms safety buffer at 48 kHz
const MAX_OUTPUT_LEAD_SAMPLES: usize = FRAME_SAMPLES * 4; // ~80 ms target ceiling

pub struct CallAudioWiring {
    pub handle: CallAudioHandle,
    pub outbound_rx: mpsc::Receiver<Vec<u8>>,
    pub inbound_tx: mpsc::Sender<Vec<u8>>,
    pub connected: Arc<AtomicBool>,
    pub reconnect_attempt: Arc<AtomicU32>,
    pub reconnect_rx: watch::Receiver<u64>,
    pub shutdown_rx: watch::Receiver<bool>,
}

pub struct CallAudioHandle {
    muted: Arc<AtomicBool>,
    rnnoise_enabled: Arc<AtomicBool>,
    screen_audio_enabled: Arc<AtomicBool>,
    speaking_now: Arc<AtomicBool>,
    input_level_bits: Arc<AtomicU32>,
    connected: Arc<AtomicBool>,
    reconnect_attempt: Arc<AtomicU32>,
    reconnect_tx: watch::Sender<u64>,
    input_device_tx: watch::Sender<Option<String>>,
    output_device_tx: watch::Sender<Option<String>>,
    peer_volumes: Arc<Mutex<HashMap<u64, f32>>>,
    error: Arc<Mutex<Option<String>>>,
    shutdown_tx: watch::Sender<bool>,
    _cap_stop_tx: std_mpsc::Sender<()>,
    _play_stop_tx: std_mpsc::Sender<()>,
}

pub fn list_input_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devs) = host.input_devices() else {
        return Vec::new();
    };
    devs.filter_map(|d| d.description().ok().map(|desc| desc.name().to_owned()))
        .collect()
}

pub fn list_output_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devs) = host.output_devices() else {
        return Vec::new();
    };
    devs.filter_map(|d| d.description().ok().map(|desc| desc.name().to_owned()))
        .collect()
}

impl std::fmt::Debug for CallAudioHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallAudioHandle").finish_non_exhaustive()
    }
}

impl Drop for CallAudioHandle {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

impl CallAudioHandle {
    pub fn spawn(
        initial_muted: bool,
        initial_rnnoise: bool,
        input_device: Option<String>,
        output_device: Option<String>,
        initial_peer_volumes: HashMap<u64, f32>,
    ) -> CallAudioWiring {
        let muted = Arc::new(AtomicBool::new(initial_muted));
        let rnnoise_enabled = Arc::new(AtomicBool::new(initial_rnnoise));
        let screen_audio_enabled = Arc::new(AtomicBool::new(false));
        let speaking_now = Arc::new(AtomicBool::new(false));
        let input_level_bits = Arc::new(AtomicU32::new(0.0_f32.to_bits()));
        let connected = Arc::new(AtomicBool::new(false));
        let reconnect_attempt = Arc::new(AtomicU32::new(0));
        let (reconnect_tx, reconnect_rx) = watch::channel(0_u64);
        let (input_device_tx, mut input_device_rx) = watch::channel(input_device);
        let (output_device_tx, mut output_device_rx) = watch::channel(output_device);
        let mut loopback_device_rx = output_device_tx.subscribe();
        let peer_volumes = Arc::new(Mutex::new(initial_peer_volumes));
        let error = Arc::new(Mutex::new(None));
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let (outbound_tx, outbound_rx) = mpsc::channel::<Vec<u8>>(16);
        let (inbound_tx, inbound_rx) = mpsc::channel::<Vec<u8>>(64);
        let (cap_stop_tx, cap_stop_rx) = std_mpsc::channel::<()>();
        let (play_stop_tx, play_stop_rx) = std_mpsc::channel::<()>();

        let cap_muted = Arc::clone(&muted);
        let cap_rn = Arc::clone(&rnnoise_enabled);
        let cap_scr = Arc::clone(&screen_audio_enabled);
        let cap_speak = Arc::clone(&speaking_now);
        let cap_lvl = Arc::clone(&input_level_bits);
        let cap_err = Arc::clone(&error);
        drop(
            thread::Builder::new()
                .name("call-audio-capture".to_owned())
                .spawn(move || {
                    capture_loop(
                        &cap_muted,
                        &cap_rn,
                        &cap_scr,
                        &cap_speak,
                        &cap_lvl,
                        &mut input_device_rx,
                        &mut loopback_device_rx,
                        &outbound_tx,
                        &cap_stop_rx,
                        &cap_err,
                    );
                }),
        );

        let play_err = Arc::clone(&error);
        let play_vols = Arc::clone(&peer_volumes);
        drop(
            thread::Builder::new()
                .name("call-audio-playback".to_owned())
                .spawn(move || {
                    playback_loop(
                        inbound_rx,
                        &mut output_device_rx,
                        &play_vols,
                        &play_stop_rx,
                        &play_err,
                    );
                }),
        );

        CallAudioWiring {
            handle: Self {
                muted,
                rnnoise_enabled,
                screen_audio_enabled,
                speaking_now,
                input_level_bits,
                connected: Arc::clone(&connected),
                reconnect_attempt: Arc::clone(&reconnect_attempt),
                reconnect_tx,
                input_device_tx,
                output_device_tx,
                peer_volumes,
                error,
                shutdown_tx,
                _cap_stop_tx: cap_stop_tx,
                _play_stop_tx: play_stop_tx,
            },
            outbound_rx,
            inbound_tx,
            connected,
            reconnect_attempt,
            reconnect_rx,
            shutdown_rx,
        }
    }

    pub fn set_input_device(&self, device: Option<String>) {
        let _ = self.input_device_tx.send(device);
    }

    pub fn set_output_device(&self, device: Option<String>) {
        let _ = self.output_device_tx.send(device);
    }

    pub fn request_reconnect(&self) {
        self.reconnect_tx.send_modify(|n| *n = n.wrapping_add(1));
    }

    pub fn reconnect_attempt(&self) -> u32 {
        self.reconnect_attempt.load(Ordering::Relaxed)
    }

    pub fn set_peer_volume(&self, user_id: u64, gain: f32) {
        if let Ok(mut vols) = self.peer_volumes.lock() {
            vols.insert(user_id, gain.clamp(0.0, 1.5));
        }
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
        if muted {
            self.speaking_now.store(false, Ordering::Relaxed);
        }
    }

    pub fn set_rnnoise(&self, enabled: bool) {
        self.rnnoise_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn set_screen_audio(&self, enabled: bool) {
        self.screen_audio_enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn is_speaking(&self) -> bool {
        !self.muted.load(Ordering::Relaxed) && self.speaking_now.load(Ordering::Relaxed)
    }

    pub fn input_level(&self) -> f32 {
        if self.muted.load(Ordering::Relaxed) {
            return 0.0;
        }
        f32::from_bits(self.input_level_bits.load(Ordering::Relaxed)).clamp(0.0, 1.0)
    }

    pub fn take_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|mut slot| slot.take())
    }
}

fn pack_client_frame(seq: u32, opus_bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + opus_bytes.len());
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(opus_bytes);
    out
}

fn unpack_server_frame(packet: &[u8]) -> Option<(u64, u32, &[u8])> {
    if packet.len() <= 12 {
        return None;
    }
    let sender = u64::from_be_bytes(packet[0..8].try_into().ok()?);
    let seq = u32::from_be_bytes(packet[8..12].try_into().ok()?);
    Some((sender, seq, &packet[12..]))
}

fn frame_rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    #[expect(clippy::cast_precision_loss, reason = "fixed 960-sample audio frame")]
    let mean_sq = samples.iter().map(|&s| s * s).sum::<f32>() / samples.len() as f32;
    mean_sq.sqrt()
}

fn set_error_note(slot: &Arc<Mutex<Option<String>>>, msg: String) {
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(msg);
    }
}

fn build_mono_input_stream(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    fmt: SampleFormat,
    channels: usize,
    mut pcm_tx: Producer<f32>,
) -> Result<cpal::Stream, String> {
    let err_fn = |_| {};
    match fmt {
        SampleFormat::F32 => device.build_input_stream(
            config,
            move |data: &[f32], _| {
                for frame in data.chunks(channels) {
                    let sum: f32 = frame.iter().copied().sum();
                    #[expect(clippy::cast_precision_loss, reason = "small channel count")]
                    let mono = (sum / frame.len().max(1) as f32).clamp(-1.0, 1.0);
                    let _ = pcm_tx.push(mono);
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            config,
            move |data: &[i16], _| {
                for frame in data.chunks(channels) {
                    let sum: f32 = frame.iter().map(|&s| f32::from(s) / 32_768.0).sum();
                    #[expect(clippy::cast_precision_loss, reason = "small channel count")]
                    let mono = (sum / frame.len().max(1) as f32).clamp(-1.0, 1.0);
                    let _ = pcm_tx.push(mono);
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            config,
            move |data: &[u16], _| {
                for frame in data.chunks(channels) {
                    let sum: f32 = frame
                        .iter()
                        .map(|&s| (f32::from(s) - 32_768.0) / 32_768.0)
                        .sum();
                    #[expect(clippy::cast_precision_loss, reason = "small channel count")]
                    let mono = (sum / frame.len().max(1) as f32).clamp(-1.0, 1.0);
                    let _ = pcm_tx.push(mono);
                }
            },
            err_fn,
            None,
        ),
        _ => return Err("неподдерживаемый формат аудиопотока".to_owned()),
    }
    .map_err(|e| e.to_string())
}

fn wait_for_device_change(
    stop_rx: &std_mpsc::Receiver<()>,
    dev_rx: &mut watch::Receiver<Option<String>>,
) -> bool {
    loop {
        match stop_rx.try_recv() {
            Ok(()) | Err(std_mpsc::TryRecvError::Disconnected) => return false,
            Err(std_mpsc::TryRecvError::Empty) => {}
        }
        if dev_rx.has_changed().unwrap_or(false) {
            return true;
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// Opens a Windows WASAPI loopback stream from an output device using `cpal`'s built-in support
/// (`output_device.build_input_stream` transparently sets `AUDCLNT_STREAMFLAGS_LOOPBACK`).
fn open_loopback_stream(
    output_device_name: Option<&str>,
) -> Result<(cpal::Stream, Consumer<f32>, u32), String> {
    let host = cpal::default_host();
    let named = output_device_name.and_then(|target| {
        host.output_devices().ok().and_then(|mut devs| {
            devs.find(|d| d.description().is_ok_and(|desc| desc.name() == target))
        })
    });
    let device = named
        .or_else(|| host.default_output_device())
        .ok_or_else(|| "Аудиовыход для захвата звука экрана не найден".to_owned())?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Конфигурация loopback недоступна: {e}"))?;
    let src_rate = supported.sample_rate();
    let channels = usize::from(supported.channels().max(1));
    let fmt = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let chunk_cap = ((src_rate as usize) / 50).max(256) * 20;
    let (pcm_tx, pcm_rx) = create_audio_ring::<f32>(chunk_cap);
    let stream = build_mono_input_stream(&device, config, fmt, channels, pcm_tx)
        .map_err(|e| format!("Не удалось открыть захват звука экрана: {e}"))?;
    stream
        .play()
        .map_err(|e| format!("Не удалось запустить захват звука экрана: {e}"))?;
    Ok((stream, pcm_rx, src_rate))
}

fn open_input_stream(
    input_device_name: Option<&str>,
    error_slot: &Arc<Mutex<Option<String>>>,
) -> Result<(cpal::Stream, Consumer<f32>, u32), String> {
    let host = cpal::default_host();
    let named = input_device_name.and_then(|target| {
        host.input_devices().ok().and_then(|mut devs| {
            devs.find(|d| d.description().is_ok_and(|desc| desc.name() == target))
        })
    });
    if input_device_name.is_some() && named.is_none() {
        set_error_note(
            error_slot,
            "Выбранный микрофон недоступен — используется системный".to_owned(),
        );
    }
    let device = named
        .or_else(|| host.default_input_device())
        .ok_or_else(|| "Микрофон не найден".to_owned())?;
    let supported = device
        .default_input_config()
        .map_err(|e| format!("Конфигурация микрофона недоступна: {e}"))?;
    let src_rate = supported.sample_rate();
    let channels = usize::from(supported.channels().max(1));
    let fmt = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let chunk_cap = ((src_rate as usize) / 50).max(256) * 20;
    let (pcm_tx, pcm_rx) = create_audio_ring::<f32>(chunk_cap);
    let stream = build_mono_input_stream(&device, config, fmt, channels, pcm_tx)
        .map_err(|e| format!("Не удалось открыть микрофон: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Не удалось запустить захват микрофона: {e}"))?;
    Ok((stream, pcm_rx, src_rate))
}

fn drain_loopback_into(
    loopback: &mut Option<(cpal::Stream, Consumer<f32>, u32)>,
    raw_buf: &mut Vec<f32>,
    resampled_buf: &mut Vec<f32>,
) -> bool {
    let Some((_, rx, src_rate)) = loopback.as_mut() else {
        resampled_buf.clear();
        return false;
    };
    let mut drained = false;
    raw_buf.clear();
    while let Ok(s) = rx.pop() {
        raw_buf.push(s);
        drained = true;
        if raw_buf.len() >= 4096 {
            break;
        }
    }
    if !raw_buf.is_empty() {
        let chunk = resample_mono_linear(raw_buf, *src_rate, SAMPLE_RATE_HZ);
        raw_buf.clear();
        resampled_buf.extend_from_slice(&chunk);
        // Keep latency tight (~160 ms cap).
        let cap = FRAME_SAMPLES * 8;
        if resampled_buf.len() > cap {
            let excess = resampled_buf.len() - cap;
            resampled_buf.drain(..excess);
        }
    }
    drained
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "real-time capture loop sharing lock-free atomic mic/loopback audio state and hot-swap device reload"
)]
fn capture_loop(
    muted: &AtomicBool,
    rnnoise_enabled: &AtomicBool,
    screen_audio_enabled: &AtomicBool,
    speaking_now: &AtomicBool,
    input_level_bits: &AtomicU32,
    input_device_rx: &mut watch::Receiver<Option<String>>,
    loopback_device_rx: &mut watch::Receiver<Option<String>>,
    outbound_tx: &mpsc::Sender<Vec<u8>>,
    stop_rx: &std_mpsc::Receiver<()>,
    error_slot: &Arc<Mutex<Option<String>>>,
) {
    // `Application::Audio` keeps mixed speech + shared system audio (video/music) crisp at 48 kHz.
    let Ok(mut encoder) = OpusEncoder::new(OPUS_SAMPLE_RATE_I32, 1, Application::Audio) else {
        set_error_note(error_slot, "Ошибка инициализации Opus-кодера".to_owned());
        return;
    };
    let mut denoiser = NoiseSuppressor::new();
    let mut raw_buf = Vec::<f32>::with_capacity(FRAME_SAMPLES * 2);
    let mut resampled_buf = Vec::<f32>::with_capacity(FRAME_SAMPLES * 2);
    let mut lb_raw_buf = Vec::<f32>::with_capacity(FRAME_SAMPLES * 2);
    let mut lb_resampled_buf = Vec::<f32>::with_capacity(FRAME_SAMPLES * 4);
    let mut frame_in = [0.0_f32; FRAME_SAMPLES];
    let mut frame_clean = [0.0_f32; FRAME_SAMPLES];
    let mut mixed_out = [0.0_f32; FRAME_SAMPLES];
    let mut opus_buf = vec![0_u8; MAX_OPUS_PACKET_BYTES];
    let mut loopback: Option<(cpal::Stream, Consumer<f32>, u32)> = None;
    let mut loopback_failed_once = false;
    let mut seq: u32 = 0;

    'outer: loop {
        match stop_rx.try_recv() {
            Ok(()) | Err(std_mpsc::TryRecvError::Disconnected) => break,
            Err(std_mpsc::TryRecvError::Empty) => {}
        }
        let target = input_device_rx.borrow_and_update().clone();
        let mic_opened = open_input_stream(target.as_deref(), error_slot);
        let mut mic_stream_opt = match mic_opened {
            Ok(opened) => Some(opened),
            Err(err) => {
                set_error_note(error_slot, err);
                speaking_now.store(false, Ordering::Relaxed);
                None
            }
        };
        if mic_stream_opt.is_none() && !screen_audio_enabled.load(Ordering::Relaxed) {
            if wait_for_device_change(stop_rx, input_device_rx) {
                continue 'outer;
            }
            break 'outer;
        }
        raw_buf.clear();
        resampled_buf.clear();

        loop {
            match stop_rx.try_recv() {
                Ok(()) | Err(std_mpsc::TryRecvError::Disconnected) => {
                    drop(mic_stream_opt);
                    drop(loopback);
                    break 'outer;
                }
                Err(std_mpsc::TryRecvError::Empty) => {}
            }
            if input_device_rx.has_changed().unwrap_or(false) {
                drop(mic_stream_opt);
                continue 'outer;
            }

            let want_lb = screen_audio_enabled.load(Ordering::Relaxed);
            if want_lb && loopback_device_rx.has_changed().unwrap_or(false) {
                loopback = None;
                loopback_failed_once = false;
            }
            if want_lb && loopback.is_none() && !loopback_failed_once {
                let lb_dev = loopback_device_rx.borrow_and_update().clone();
                match open_loopback_stream(lb_dev.as_deref()) {
                    Ok(opened) => loopback = Some(opened),
                    Err(err) => {
                        set_error_note(error_slot, err);
                        loopback_failed_once = true;
                    }
                }
            } else if !want_lb && loopback.is_some() {
                loopback = None;
                lb_resampled_buf.clear();
                loopback_failed_once = false;
            }

            let mut drained =
                drain_loopback_into(&mut loopback, &mut lb_raw_buf, &mut lb_resampled_buf);
            if let Some((_, pcm_rx, src_rate)) = mic_stream_opt.as_mut() {
                while let Ok(s) = pcm_rx.pop() {
                    raw_buf.push(s);
                    drained = true;
                    if raw_buf.len() >= 2048 {
                        break;
                    }
                }
                if !raw_buf.is_empty() {
                    let chunk = resample_mono_linear(&raw_buf, *src_rate, SAMPLE_RATE_HZ);
                    raw_buf.clear();
                    resampled_buf.extend_from_slice(&chunk);
                }
            }

            let mut sent_any_mic_frame = false;
            while resampled_buf.len() >= FRAME_SAMPLES {
                sent_any_mic_frame = true;
                frame_in.copy_from_slice(&resampled_buf[..FRAME_SAMPLES]);
                resampled_buf.drain(..FRAME_SAMPLES);
                let is_muted = muted.load(Ordering::Relaxed);
                let mic_samples: &[f32; FRAME_SAMPLES] = if is_muted {
                    speaking_now.store(false, Ordering::Relaxed);
                    input_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
                    frame_clean.fill(0.0);
                    &frame_clean
                } else if rnnoise_enabled.load(Ordering::Relaxed) {
                    let mut vad_sum = 0.0_f32;
                    for half in 0..2 {
                        let start = half * RNNOISE_FRAME_SAMPLES;
                        let mut in10 = [0.0_f32; RNNOISE_FRAME_SAMPLES];
                        let mut out10 = [0.0_f32; RNNOISE_FRAME_SAMPLES];
                        in10.copy_from_slice(&frame_in[start..start + RNNOISE_FRAME_SAMPLES]);
                        vad_sum += denoiser.process_frame_10ms(&in10, &mut out10);
                        frame_clean[start..start + RNNOISE_FRAME_SAMPLES].copy_from_slice(&out10);
                    }
                    let rms = frame_rms(&frame_clean);
                    let vad = vad_sum * 0.5;
                    speaking_now.store(vad > 0.62 && rms > 0.012, Ordering::Relaxed);
                    input_level_bits
                        .store((rms * 6.5).clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
                    &frame_clean
                } else {
                    let rms = frame_rms(&frame_in);
                    speaking_now.store(rms > 0.028, Ordering::Relaxed);
                    input_level_bits
                        .store((rms * 6.5).clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
                    &frame_in
                };

                let lb_avail = lb_resampled_buf.len().min(FRAME_SAMPLES);
                let mut lb_energy = 0.0_f32;
                if want_lb && lb_avail > 0 {
                    for (dst, (&m, &l)) in mixed_out.iter_mut().zip(
                        mic_samples
                            .iter()
                            .zip(lb_resampled_buf.iter().take(lb_avail)),
                    ) {
                        *dst = (m + l * 0.85).clamp(-1.0, 1.0);
                        lb_energy += l * l;
                    }
                    for (dst, &m) in mixed_out[lb_avail..]
                        .iter_mut()
                        .zip(mic_samples[lb_avail..].iter())
                    {
                        *dst = m;
                    }
                    lb_resampled_buf.drain(..lb_avail);
                } else {
                    mixed_out.copy_from_slice(mic_samples);
                }
                let has_lb_audio = want_lb && lb_avail > 0 && lb_energy > 0.0005;
                if (!is_muted || has_lb_audio)
                    && let Ok(len) = encoder.encode(&mixed_out, FRAME_SAMPLES, &mut opus_buf)
                    && len > 0
                {
                    let pkt = pack_client_frame(seq, &opus_buf[..len]);
                    seq = seq.wrapping_add(1);
                    let _ = outbound_tx.try_send(pkt);
                }
            }

            // If no mic frame arrived (e.g. missing mic) keep streaming shared system audio.
            if !sent_any_mic_frame && want_lb {
                while lb_resampled_buf.len() >= FRAME_SAMPLES {
                    for (dst, &l) in mixed_out
                        .iter_mut()
                        .zip(lb_resampled_buf.iter().take(FRAME_SAMPLES))
                    {
                        *dst = (l * 0.85).clamp(-1.0, 1.0);
                    }
                    lb_resampled_buf.drain(..FRAME_SAMPLES);
                    if frame_rms(&mixed_out) > 0.0005
                        && let Ok(len) = encoder.encode(&mixed_out, FRAME_SAMPLES, &mut opus_buf)
                        && len > 0
                    {
                        let pkt = pack_client_frame(seq, &opus_buf[..len]);
                        seq = seq.wrapping_add(1);
                        let _ = outbound_tx.try_send(pkt);
                    }
                }
            }

            if !drained {
                thread::sleep(Duration::from_millis(8));
            }
        }
    }
    speaking_now.store(false, Ordering::Relaxed);
    input_level_bits.store(0.0_f32.to_bits(), Ordering::Relaxed);
}

struct PeerDecoder {
    decoder: OpusDecoder,
    last_seen: Instant,
}

fn open_output_stream(
    output_device_name: Option<&str>,
    error_slot: &Arc<Mutex<Option<String>>>,
) -> Result<(cpal::Stream, Producer<f32>, u32, usize), String> {
    let host = cpal::default_host();
    let named = output_device_name.and_then(|target| {
        host.output_devices().ok().and_then(|mut devs| {
            devs.find(|d| d.description().is_ok_and(|desc| desc.name() == target))
        })
    });
    if output_device_name.is_some() && named.is_none() {
        set_error_note(
            error_slot,
            "Выбранный аудиовыход недоступен — используется системный".to_owned(),
        );
    }
    let device = named
        .or_else(|| host.default_output_device())
        .ok_or_else(|| "Динамики не найдены".to_owned())?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("Конфигурация вывода звука недоступна: {e}"))?;
    let dst_rate = supported.sample_rate();
    let channels = usize::from(supported.channels().max(1));
    let fmt = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();

    let ring_cap = OUTPUT_RING_CAP_SAMPLES.max((dst_rate as usize) / 4);
    let (out_tx, mut out_rx) = create_audio_ring::<f32>(ring_cap);
    let err_fn = |_| {};

    let stream = match fmt {
        SampleFormat::F32 => device.build_output_stream(
            config,
            move |data: &mut [f32], _| {
                for frame in data.chunks_mut(channels) {
                    let s = out_rx.pop().unwrap_or(0.0);
                    for sample in frame {
                        *sample = s;
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            config,
            move |data: &mut [i16], _| {
                for frame in data.chunks_mut(channels) {
                    let s = out_rx.pop().unwrap_or(0.0).clamp(-1.0, 1.0);
                    #[expect(clippy::cast_possible_truncation, reason = "clamped PCM16 sample")]
                    let v = (s * 32_767.0) as i16;
                    for sample in frame {
                        *sample = v;
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_output_stream(
            config,
            move |data: &mut [u16], _| {
                for frame in data.chunks_mut(channels) {
                    let s = out_rx.pop().unwrap_or(0.0).clamp(-1.0, 1.0);
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped unsigned PCM16 sample"
                    )]
                    let v = ((s + 1.0) * 32_767.5) as u16;
                    for sample in frame {
                        *sample = v;
                    }
                }
            },
            err_fn,
            None,
        ),
        _ => return Err("Неподдерживаемый формат вывода звука".to_owned()),
    }
    .map_err(|e| format!("Не удалось открыть аудиовыход: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("Не удалось запустить вывод звука: {e}"))?;
    Ok((stream, out_tx, dst_rate, ring_cap))
}

#[expect(
    clippy::too_many_lines,
    reason = "real-time playback mixer loop with hot-swappable output device"
)]
fn playback_loop(
    mut inbound_rx: mpsc::Receiver<Vec<u8>>,
    output_device_rx: &mut watch::Receiver<Option<String>>,
    peer_volumes: &Arc<Mutex<HashMap<u64, f32>>>,
    stop_rx: &std_mpsc::Receiver<()>,
    error_slot: &Arc<Mutex<Option<String>>>,
) {
    let mut mixer = MultiPeerAudioMixer::new();
    let mut decoders: HashMap<u64, PeerDecoder> = HashMap::new();
    let mut decode_buf = vec![0.0_f32; FRAME_SAMPLES * 2];
    let mut tick_count: u32 = 0;

    'outer: loop {
        match stop_rx.try_recv() {
            Ok(()) | Err(std_mpsc::TryRecvError::Disconnected) => break,
            Err(std_mpsc::TryRecvError::Empty) => {}
        }
        let target = output_device_rx.borrow_and_update().clone();
        let (stream, mut out_tx, dst_rate, ring_cap) =
            match open_output_stream(target.as_deref(), error_slot) {
                Ok(opened) => opened,
                Err(err) => {
                    set_error_note(error_slot, err);
                    if wait_for_device_change(stop_rx, output_device_rx) {
                        continue 'outer;
                    }
                    break 'outer;
                }
            };
        let mut next_tick = Instant::now() + Duration::from_millis(20);

        loop {
            match stop_rx.try_recv() {
                Ok(()) | Err(std_mpsc::TryRecvError::Disconnected) => {
                    drop(stream);
                    break 'outer;
                }
                Err(std_mpsc::TryRecvError::Empty) => {}
            }
            if output_device_rx.has_changed().unwrap_or(false) {
                drop(stream);
                continue 'outer;
            }

            while let Ok(pkt) = inbound_rx.try_recv() {
                if let Some((sender_id, seq, opus_bytes)) = unpack_server_frame(&pkt) {
                    let entry = match decoders.entry(sender_id) {
                        std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
                        std::collections::hash_map::Entry::Vacant(v) => {
                            let Ok(dec) = OpusDecoder::new(OPUS_SAMPLE_RATE_I32, 1) else {
                                continue;
                            };
                            v.insert(PeerDecoder {
                                decoder: dec,
                                last_seen: Instant::now(),
                            })
                        }
                    };
                    entry.last_seen = Instant::now();
                    if let Ok(decoded_len) =
                        entry
                            .decoder
                            .decode(opus_bytes, FRAME_SAMPLES * 2, &mut decode_buf)
                        && decoded_len > 0
                    {
                        let gain = peer_volumes
                            .lock()
                            .ok()
                            .and_then(|m| m.get(&sender_id).copied())
                            .unwrap_or(1.0);
                        let mut pcm = decode_buf[..decoded_len].to_vec();
                        if (gain - 1.0).abs() > 0.01 {
                            for s in &mut pcm {
                                *s = (*s * gain).clamp(-1.0, 1.0);
                            }
                        }
                        mixer.push_peer_pcm(sender_id, seq, pcm);
                    }
                }
            }

            let pcm_out = mixer.mix_frame_20ms();
            let out_samples = resample_mono_linear(&pcm_out, SAMPLE_RATE_HZ, dst_rate);
            let max_lead = if dst_rate == SAMPLE_RATE_HZ {
                MAX_OUTPUT_LEAD_SAMPLES
            } else {
                ((dst_rate as usize) * 80) / 1000
            };
            if out_tx.slots() >= ring_cap.saturating_sub(max_lead) {
                for s in out_samples {
                    let _ = out_tx.push(s);
                }
            }

            tick_count = tick_count.wrapping_add(1);
            if tick_count.is_multiple_of(500) {
                let now = Instant::now();
                decoders.retain(|&peer_id, dec| {
                    let keep = now.duration_since(dec.last_seen) < PEER_IDLE_TIMEOUT;
                    if !keep {
                        mixer.remove_peer(peer_id);
                    }
                    keep
                });
            }

            let now = Instant::now();
            if next_tick > now {
                thread::sleep(next_tick - now);
            } else {
                next_tick = now;
            }
            next_tick += Duration::from_millis(20);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_audio_pack_unpack_and_mix_roundtrip() -> Result<(), String> {
        let mut enc = OpusEncoder::new(OPUS_SAMPLE_RATE_I32, 1, Application::Voip)
            .map_err(|e| e.to_string())?;
        let pcm: Vec<f32> = (0..FRAME_SAMPLES)
            .map(|i| {
                #[expect(clippy::cast_precision_loss, reason = "bounded 20ms frame")]
                let t = i as f32 / 48_000.0;
                (t * 440.0 * std::f32::consts::TAU).sin() * 0.2
            })
            .collect();
        let mut opus_buf = vec![0_u8; MAX_OPUS_PACKET_BYTES];
        let n = enc
            .encode(&pcm, FRAME_SAMPLES, &mut opus_buf)
            .map_err(|e| e.to_string())?;
        let client_pkt = pack_client_frame(7, &opus_buf[..n]);
        let mut server_pkt = Vec::with_capacity(8 + client_pkt.len());
        server_pkt.extend_from_slice(&42_u64.to_be_bytes());
        server_pkt.extend_from_slice(&client_pkt);

        let (sender, seq, payload) =
            unpack_server_frame(&server_pkt).ok_or_else(|| "unpack failed".to_owned())?;
        assert_eq!(sender, 42);
        assert_eq!(seq, 7);

        let mut dec = OpusDecoder::new(OPUS_SAMPLE_RATE_I32, 1).map_err(|e| e.to_string())?;
        let mut out = vec![0.0_f32; FRAME_SAMPLES];
        let decoded = dec
            .decode(payload, FRAME_SAMPLES, &mut out)
            .map_err(|e| e.to_string())?;
        assert_eq!(decoded, FRAME_SAMPLES);

        let mut mixer = MultiPeerAudioMixer::new();
        mixer.push_peer_pcm(sender, seq, out);
        let pcm_out = mixer.mix_frame_20ms();
        assert!(frame_rms(&pcm_out) > 0.01);
        Ok(())
    }
}
