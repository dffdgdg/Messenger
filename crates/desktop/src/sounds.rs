//! Procedural pure-Rust UI/notification sound engine powered by `rodio` (zero external assets).
//!
//! Synthesizes soft harmonic chimes and a looping incoming-call ringtone on a dedicated background
//! audio thread so sound playback never blocks the Iced UI thread and degrades cleanly when no
//! audio output device is available.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, Player};

const SAMPLE_RATE: u32 = 44_100;
const MAX_RINGTONE_DURATION: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SoundEvent {
    Message,
    Mention,
    MessageSent,
    IncomingCall,
    CallJoin,
    CallLeave,
    MicMute,
    MicUnmute,
    ScreenShareStart,
    ScreenShareStop,
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent user toggles for master sound, messages, calls, and send cues"
)]
pub struct SoundConfig {
    pub enabled: bool,
    pub messages: bool,
    pub calls: bool,
    pub sent: bool,
    pub volume: f32,
}

impl Default for SoundConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            messages: true,
            calls: true,
            sent: false,
            volume: 0.7,
        }
    }
}

impl SoundConfig {
    #[must_use]
    pub fn allows(self, event: SoundEvent) -> bool {
        if !self.enabled || self.volume <= 0.01 {
            return false;
        }
        match event {
            SoundEvent::Message | SoundEvent::Mention => self.messages,
            SoundEvent::MessageSent => self.sent,
            SoundEvent::IncomingCall
            | SoundEvent::CallJoin
            | SoundEvent::CallLeave
            | SoundEvent::MicMute
            | SoundEvent::MicUnmute
            | SoundEvent::ScreenShareStart
            | SoundEvent::ScreenShareStop => self.calls,
        }
    }
}

enum SoundCmd {
    Play { event: SoundEvent, volume: f32 },
    StartRingtone { volume: f32 },
    StopRingtone,
}

pub struct SoundEngine {
    tx: mpsc::Sender<SoundCmd>,
    config: Arc<Mutex<SoundConfig>>,
    ringing: Arc<AtomicBool>,
}

impl std::fmt::Debug for SoundEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundEngine")
            .field("ringing", &self.ringing.load(Ordering::Relaxed))
            .finish_non_exhaustive()
    }
}

impl SoundEngine {
    pub fn spawn(initial: SoundConfig) -> Self {
        let (tx, rx) = mpsc::channel::<SoundCmd>();
        let config = Arc::new(Mutex::new(initial));
        let ringing = Arc::new(AtomicBool::new(false));
        let ring_flag = Arc::clone(&ringing);
        drop(
            thread::Builder::new()
                .name("ui-sounds".to_owned())
                .spawn(move || sound_thread_main(&rx, &ring_flag)),
        );
        Self {
            tx,
            config,
            ringing,
        }
    }

    pub fn set_config(&self, cfg: SoundConfig) {
        if let Ok(mut guard) = self.config.lock() {
            *guard = SoundConfig {
                volume: cfg.volume.clamp(0.0, 1.0),
                ..cfg
            };
        }
        if !cfg.enabled || !cfg.calls || cfg.volume <= 0.01 {
            self.stop_ringtone();
        }
    }

    pub fn config(&self) -> SoundConfig {
        self.config
            .lock()
            .map_or_else(|_| SoundConfig::default(), |g| *g)
    }

    /// Plays `event` if enabled by the current config. Returns `true` when queued.
    pub fn play(&self, event: SoundEvent) -> bool {
        let cfg = self.config();
        if !cfg.allows(event) {
            return false;
        }
        self.tx
            .send(SoundCmd::Play {
                event,
                volume: cfg.volume,
            })
            .is_ok()
    }

    /// Plays an immediate one-shot preview ignoring category mute toggles (for Settings UI).
    pub fn play_preview(&self, event: SoundEvent) {
        let vol = self.config().volume.clamp(0.2, 1.0);
        let _ = self.tx.send(SoundCmd::Play { event, volume: vol });
    }

    /// Starts the repeating incoming call ringtone if call sounds are enabled.
    /// Returns `true` when ringtone playback was started.
    pub fn start_ringtone(&self) -> bool {
        let cfg = self.config();
        if !cfg.allows(SoundEvent::IncomingCall) {
            return false;
        }
        self.ringing.store(true, Ordering::Relaxed);
        self.tx
            .send(SoundCmd::StartRingtone { volume: cfg.volume })
            .is_ok()
    }

    pub fn stop_ringtone(&self) {
        if self.ringing.swap(false, Ordering::Relaxed) {
            let _ = self.tx.send(SoundCmd::StopRingtone);
        }
    }
}

impl Drop for SoundEngine {
    fn drop(&mut self) {
        self.stop_ringtone();
    }
}

fn sound_thread_main(rx: &mpsc::Receiver<SoundCmd>, ringing: &AtomicBool) {
    let Ok(sink) = DeviceSinkBuilder::open_default_sink() else {
        return;
    };
    let mut cache: HashMap<SoundEvent, Arc<[f32]>> = HashMap::new();
    let mut ring_player: Option<Player> = None;
    let mut ring_started: Option<Instant> = None;
    let mut ring_next_burst: Option<Instant> = None;
    let mut ring_vol: f32 = 0.7;

    let mut get_samples = |ev: SoundEvent| -> Arc<[f32]> {
        Arc::clone(
            cache
                .entry(ev)
                .or_insert_with(|| Arc::from(synthesize_event(ev))),
        )
    };

    loop {
        let wait = if ringing.load(Ordering::Relaxed) {
            Duration::from_millis(120)
        } else {
            Duration::from_secs(30)
        };
        match rx.recv_timeout(wait) {
            Ok(SoundCmd::Play { event, volume }) => {
                let buf = get_samples(event);
                let player = Player::connect_new(sink.mixer());
                player.set_volume(volume.clamp(0.0, 1.0));
                player.append(SamplesBuffer::new(
                    std::num::NonZero::new(1).unwrap_or(std::num::NonZero::<u16>::MIN),
                    std::num::NonZero::new(SAMPLE_RATE).unwrap_or(std::num::NonZero::<u32>::MIN),
                    buf.to_vec(),
                ));
                player.detach();
            }
            Ok(SoundCmd::StartRingtone { volume }) => {
                ring_vol = volume.clamp(0.0, 1.0);
                ring_started = Some(Instant::now());
                ring_next_burst = Some(Instant::now());
            }
            Ok(SoundCmd::StopRingtone) => {
                if let Some(p) = ring_player.take() {
                    p.stop();
                }
                ring_started = None;
                ring_next_burst = None;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        if let (Some(started), Some(next_at)) = (ring_started, ring_next_burst) {
            if !ringing.load(Ordering::Relaxed) || started.elapsed() >= MAX_RINGTONE_DURATION {
                ringing.store(false, Ordering::Relaxed);
                if let Some(p) = ring_player.take() {
                    p.stop();
                }
                ring_started = None;
                ring_next_burst = None;
            } else if Instant::now() >= next_at {
                if let Some(p) = ring_player.take() {
                    p.stop();
                }
                let buf = get_samples(SoundEvent::IncomingCall);
                let player = Player::connect_new(sink.mixer());
                player.set_volume(ring_vol);
                player.append(SamplesBuffer::new(
                    std::num::NonZero::new(1).unwrap_or(std::num::NonZero::<u16>::MIN),
                    std::num::NonZero::new(SAMPLE_RATE).unwrap_or(std::num::NonZero::<u32>::MIN),
                    buf.to_vec(),
                ));
                ring_player = Some(player);
                ring_next_burst = Some(Instant::now() + Duration::from_millis(2600));
            }
        }
    }
}

/// Mixes a smooth harmonic tone (fundamental + gentle 2nd/3rd overtone) into `out` starting at `start_s`.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_arguments,
    reason = "procedural PCM synthesis helper taking envelope and harmonic parameters for short cues"
)]
fn add_tone(
    out: &mut [f32],
    start_s: f32,
    dur_s: f32,
    freq_start: f32,
    freq_end: f32,
    amp: f32,
    decay: f32,
    overtone: f32,
) {
    let sr = SAMPLE_RATE as f32;
    let i0 = (start_s * sr).round() as usize;
    let len = (dur_s * sr).round() as usize;
    let attack_len = ((0.008 * sr) as usize).max(1);
    let mut phase = 0.0_f32;
    for k in 0..len {
        let idx = i0 + k;
        if idx >= out.len() {
            break;
        }
        let t = k as f32 / len.max(1) as f32;
        let freq = freq_start + (freq_end - freq_start) * t;
        phase += std::f32::consts::TAU * freq / sr;
        let attack = if k < attack_len {
            k as f32 / attack_len as f32
        } else {
            1.0
        };
        let env = attack * (-decay * t).exp() * (1.0 - t.powi(6));
        let wave =
            phase.sin() + overtone * (phase * 2.0).sin() + (overtone * 0.28) * (phase * 3.0).sin();
        out[idx] += wave * amp * env;
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "procedural PCM buffer sizing for short UI sound cues"
)]
fn make_buf(duration_s: f32) -> Vec<f32> {
    vec![0.0_f32; (duration_s * SAMPLE_RATE as f32).ceil() as usize]
}

fn finalize(mut buf: Vec<f32>) -> Vec<f32> {
    let mut peak = 0.0_f32;
    for &s in &buf {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
    }
    if peak > 0.92 {
        let scale = 0.92 / peak;
        for s in &mut buf {
            *s *= scale;
        }
    }
    // Gentle 3 ms tail fade to guarantee zero DC click at buffer end.
    let fade = 132.min(buf.len());
    let start = buf.len() - fade;
    for i in 0..fade {
        #[expect(clippy::cast_precision_loss, reason = "fixed 132-sample tail fade")]
        let w = 1.0 - (i as f32 / fade as f32);
        buf[start + i] *= w;
    }
    buf
}

#[must_use]
pub fn synthesize_event(event: SoundEvent) -> Vec<f32> {
    let mut buf = match event {
        SoundEvent::Message => {
            // Soft warm glass marimba two-note chime (C6 -> E6).
            let mut b = make_buf(0.32);
            add_tone(&mut b, 0.0, 0.17, 1046.5, 1046.5, 0.34, 4.6, 0.18);
            add_tone(&mut b, 0.075, 0.23, 1318.5, 1318.5, 0.30, 4.2, 0.14);
            b
        }
        SoundEvent::Mention => {
            // Bright three-note rising chime (E6 -> G#6 -> B6).
            let mut b = make_buf(0.46);
            add_tone(&mut b, 0.0, 0.16, 1318.5, 1318.5, 0.28, 4.4, 0.22);
            add_tone(&mut b, 0.085, 0.18, 1661.2, 1661.2, 0.28, 4.2, 0.18);
            add_tone(&mut b, 0.17, 0.28, 1975.5, 1975.5, 0.32, 3.8, 0.14);
            b
        }
        SoundEvent::MessageSent => {
            // Subtle airy pop/tick.
            let mut b = make_buf(0.06);
            add_tone(&mut b, 0.0, 0.05, 520.0, 880.0, 0.20, 7.5, 0.08);
            b
        }
        SoundEvent::IncomingCall => {
            // Clean melodic corporate ringtone burst (C5 - E5 - G5 - B5 arpeggio x2).
            let mut b = make_buf(1.25);
            for (offset, freq) in [
                (0.00, 523.25),
                (0.11, 659.25),
                (0.22, 783.99),
                (0.33, 987.77),
                (0.58, 523.25),
                (0.69, 659.25),
                (0.80, 783.99),
                (0.91, 987.77),
            ] {
                add_tone(&mut b, offset, 0.26, freq, freq, 0.26, 4.2, 0.22);
            }
            b
        }
        SoundEvent::CallJoin => {
            let mut b = make_buf(0.28);
            add_tone(&mut b, 0.0, 0.14, 440.0, 440.0, 0.26, 4.5, 0.16);
            add_tone(&mut b, 0.08, 0.19, 659.25, 659.25, 0.30, 4.2, 0.14);
            b
        }
        SoundEvent::CallLeave => {
            let mut b = make_buf(0.30);
            add_tone(&mut b, 0.0, 0.14, 659.25, 659.25, 0.26, 4.5, 0.16);
            add_tone(&mut b, 0.085, 0.20, 440.0, 420.0, 0.26, 4.2, 0.12);
            b
        }
        SoundEvent::MicMute => {
            let mut b = make_buf(0.11);
            add_tone(&mut b, 0.0, 0.09, 480.0, 320.0, 0.22, 6.2, 0.08);
            b
        }
        SoundEvent::MicUnmute => {
            let mut b = make_buf(0.11);
            add_tone(&mut b, 0.0, 0.09, 340.0, 560.0, 0.22, 6.2, 0.08);
            b
        }
        SoundEvent::ScreenShareStart => {
            let mut b = make_buf(0.28);
            add_tone(&mut b, 0.0, 0.13, 587.33, 587.33, 0.24, 4.8, 0.18);
            add_tone(&mut b, 0.07, 0.20, 880.0, 880.0, 0.28, 4.4, 0.16);
            b
        }
        SoundEvent::ScreenShareStop => {
            let mut b = make_buf(0.26);
            add_tone(&mut b, 0.0, 0.12, 880.0, 880.0, 0.24, 4.8, 0.18);
            add_tone(&mut b, 0.07, 0.18, 587.33, 587.33, 0.24, 4.4, 0.14);
            b
        }
    };
    buf = finalize(buf);
    buf
}

#[cfg(test)]
mod tests {
    use super::{SoundConfig, SoundEvent, synthesize_event};

    #[test]
    fn all_sound_cues_are_audible_bounded_and_click_free() {
        for ev in [
            SoundEvent::Message,
            SoundEvent::Mention,
            SoundEvent::MessageSent,
            SoundEvent::IncomingCall,
            SoundEvent::CallJoin,
            SoundEvent::CallLeave,
            SoundEvent::MicMute,
            SoundEvent::MicUnmute,
            SoundEvent::ScreenShareStart,
            SoundEvent::ScreenShareStop,
        ] {
            let pcm = synthesize_event(ev);
            assert!(pcm.len() > 500, "{ev:?} too short");
            let max_amp = pcm.iter().fold(0.0_f32, |m, &s| m.max(s.abs()));
            assert!(max_amp > 0.05 && max_amp <= 0.93, "{ev:?} peak={max_amp}");
            assert!(pcm[0].abs() < 0.05, "{ev:?} click at start");
            assert!(pcm[pcm.len() - 1].abs() < 0.02, "{ev:?} click at end");
        }
    }

    #[test]
    fn sound_config_filters_categories_and_master_toggle() {
        let mut cfg = SoundConfig::default();
        assert!(cfg.allows(SoundEvent::Message));
        assert!(cfg.allows(SoundEvent::IncomingCall));
        assert!(!cfg.allows(SoundEvent::MessageSent));
        cfg.messages = false;
        assert!(!cfg.allows(SoundEvent::Mention));
        assert!(cfg.allows(SoundEvent::CallJoin));
        cfg.enabled = false;
        assert!(!cfg.allows(SoundEvent::IncomingCall));
    }
}
