//! Pure-Rust neural noise suppression (`nnnoiseless` / `RNNoise`) and VAD.
//!
//! Replaces the legacy .NET unwindowed rectangular FFT `NoiseReducer` with proper
//! 48 kHz overlap-add `RNNoise` operating on 480-sample (10 ms) frames.

use nnnoiseless::DenoiseState;

pub const RNNOISE_FRAME_SAMPLES: usize = DenoiseState::FRAME_SIZE; // 480 samples (10 ms @ 48 kHz)

/// Stateful single-channel `RNNoise` denoiser (zero allocations per frame after init).
pub struct NoiseSuppressor {
    state: Box<DenoiseState<'static>>,
}

impl std::fmt::Debug for NoiseSuppressor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NoiseSuppressor").finish_non_exhaustive()
    }
}

impl Default for NoiseSuppressor {
    fn default() -> Self {
        Self::new()
    }
}

impl NoiseSuppressor {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
        }
    }

    /// Denoises a single 480-sample frame (`-1.0..=1.0` scaled to `RNNoise` range internally)
    /// and returns the estimated voice activity probability (`0.0..=1.0`).
    pub fn process_frame_10ms(
        &mut self,
        input: &[f32; RNNOISE_FRAME_SAMPLES],
        output: &mut [f32; RNNOISE_FRAME_SAMPLES],
    ) -> f32 {
        let mut scaled_in = [0.0_f32; RNNOISE_FRAME_SAMPLES];
        for (dst, &src) in scaled_in.iter_mut().zip(input.iter()) {
            *dst = src * 32_768.0;
        }
        let vad = self.state.process_frame(output, &scaled_in);
        for sample in output.iter_mut() {
            *sample /= 32_768.0;
        }
        vad
    }
}

/// Computes frame energy in dBFS (`-96.0` floor for silence).
pub fn frame_rms_dbfs(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -96.0;
    }
    let mut sum_sq = 0.0_f64;
    for &s in samples {
        let v = f64::from(s);
        sum_sq += v * v;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "dBFS meter does not require full f64 precision"
    )]
    let rms = (sum_sq / (samples.len() as f64)).sqrt();
    if rms <= 1e-5 {
        return -96.0;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "dBFS value is strictly bounded in -96.0..=6.0"
    )]
    let db = (20.0 * rms.log10()) as f32;
    db.max(-96.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rnnoise_processes_10ms_frame_and_returns_valid_vad() {
        let mut ns = NoiseSuppressor::new();
        let input = [0.0_f32; RNNOISE_FRAME_SAMPLES];
        let mut output = [1.0_f32; RNNOISE_FRAME_SAMPLES];
        let vad = ns.process_frame_10ms(&input, &mut output);
        assert!((0.0..=1.0).contains(&vad));
        assert!(frame_rms_dbfs(&input) <= -95.0);
    }
}
