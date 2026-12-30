//! Cross-platform real-time audio and voice-message engine.
//!
//! Architecture invariants (fixing legacy .NET audio/DSP bugs):
//! - Zero heap allocations on audio capture/playback callbacks (lock-free SPSC ring buffers).
//! - One independent Opus decoder instance per remote participant (never shared).
//! - Proper `RNNoise` / overlap-add denoising (no unwindowed rectangular FFT).
//! - Voice messages encoded as streaming Ogg/Opus (10-20x smaller than raw WAV).
//! - Calls use `LiveKit` RTP/SRTP SFU tracks (no SCTP `DataChannel` or plaintext UDP relay).

pub mod dsp;
pub mod mixer;
pub mod ogg_opus;
pub mod ringbuf;
pub mod waveform;

/// Standard `VoIP` sample rate expected by Opus and `RNNoise`.
pub const SAMPLE_RATE_HZ: u32 = 48_000;

/// Frame duration in milliseconds (20 ms = standard WebRTC/Opus cadence).
pub const FRAME_DURATION_MS: u32 = 20;

/// Number of mono PCM samples per 20 ms frame at 48 kHz.
pub const FRAME_SAMPLES: usize = (SAMPLE_RATE_HZ as usize * FRAME_DURATION_MS as usize) / 1000;

/// Target voice-message bitrate (bps) for Ogg/Opus recording.
pub const VOICE_MESSAGE_BITRATE_BPS: u32 = 24_000;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_samples_match_20ms_at_48khz() {
        assert_eq!(FRAME_SAMPLES, 960);
    }
}
