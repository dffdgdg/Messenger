//! Quantized RMS waveform extraction for voice messages (compact `Vec<u8>`, no Base64).

/// Computes up to `bars` normalized RMS amplitude peaks in `0..=255` from mono PCM samples.
pub fn compute_waveform(samples: &[f32], bars: usize) -> Vec<u8> {
    if samples.is_empty() || bars == 0 {
        return Vec::new();
    }
    let bar_count = bars.min(128).min(samples.len());
    let mut rms_values = Vec::with_capacity(bar_count);
    let mut max_rms = 0.0_f32;

    for i in 0..bar_count {
        let start = (i * samples.len()) / bar_count;
        let end = (((i + 1) * samples.len()) / bar_count).max(start + 1);
        let slice = &samples[start..end.min(samples.len())];
        let mut sum_sq = 0.0_f64;
        for &s in slice {
            let v = f64::from(s);
            sum_sq += v * v;
        }
        #[expect(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "RMS amplitude visualization does not require full f64 precision"
        )]
        let rms = (sum_sq / (slice.len().max(1) as f64)).sqrt() as f32;
        if rms > max_rms {
            max_rms = rms;
        }
        rms_values.push(rms);
    }

    if max_rms <= f32::EPSILON {
        return vec![0; bar_count];
    }

    rms_values
        .into_iter()
        .map(|r| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "value is explicitly clamped to 0.0..=255.0 before conversion"
            )]
            let q = ((r / max_rms) * 255.0).round().clamp(0.0, 255.0) as u8;
            q
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantizes_silence_and_peaks() {
        assert_eq!(compute_waveform(&[], 16), Vec::<u8>::new());
        assert_eq!(compute_waveform(&[0.0; 100], 8), vec![0; 8]);
        let signal: Vec<f32> = (0..100).map(|i| if i < 50 { 0.25 } else { 1.0 }).collect();
        let bars = compute_waveform(&signal, 2);
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[1], 255);
        assert!(bars[0] > 50 && bars[0] < 80);
    }
}
