//! Pure voice-message validation and RFC 7845 Ogg/Opus header verification (zero external deps).

use crate::error::{DomainError, DomainResult};

pub const VOICE_MIME_TYPE: &str = "audio/ogg; codecs=opus";
pub const MAX_VOICE_DURATION_MS: u32 = 10 * 60 * 1000;
pub const MAX_VOICE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_WAVEFORM_SAMPLES: usize = 128;

/// Rejects invalid durations and oversized waveform peak arrays.
pub fn validate_voice_metadata(duration_ms: u32, waveform: &[u8]) -> DomainResult<()> {
    if duration_ms == 0 || duration_ms > MAX_VOICE_DURATION_MS {
        return Err(DomainError::validation(format!(
            "voice duration_ms must be between 1 and {MAX_VOICE_DURATION_MS}"
        )));
    }
    if waveform.len() > MAX_WAVEFORM_SAMPLES {
        return Err(DomainError::validation(format!(
            "waveform must contain at most {MAX_WAVEFORM_SAMPLES} samples"
        )));
    }
    Ok(())
}

/// Checks that leading bytes form an Ogg capture pattern containing an `OpusHead` ID header.
///
/// Blocks legacy uncompressed WAV (`RIFF....WAVE`), MP3, executables, and arbitrary files.
pub fn is_ogg_opus_header(head: &[u8]) -> bool {
    if head.len() < 36 || !head.starts_with(b"OggS") {
        return false;
    }
    let page_segments = head[26] as usize;
    let payload_offset = 27 + page_segments;
    if head.len() < payload_offset + 8 {
        return false;
    }
    head[payload_offset..].starts_with(b"OpusHead")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_duration_and_waveform_bounds() {
        assert!(validate_voice_metadata(1500, &[10, 120, 255]).is_ok());
        assert!(validate_voice_metadata(0, &[]).is_err());
        assert!(validate_voice_metadata(MAX_VOICE_DURATION_MS + 1, &[]).is_err());
        assert!(validate_voice_metadata(1000, &[0; MAX_WAVEFORM_SAMPLES + 1]).is_err());
    }

    #[test]
    fn accepts_ogg_opus_and_rejects_wav_or_garbage() {
        let mut fake_ogg = vec![0_u8; 27];
        fake_ogg[..4].copy_from_slice(b"OggS");
        fake_ogg[26] = 1;
        fake_ogg.push(19);
        fake_ogg.extend_from_slice(b"OpusHead\x01\x01\x38\x01\x80\xbb\x00\x00\x00\x00\x00");
        assert!(is_ogg_opus_header(&fake_ogg));

        let mut wav = b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec();
        wav.resize(64, 0);
        assert!(!is_ogg_opus_header(&wav));
        assert!(!is_ogg_opus_header(b"OggSshort"));
        assert!(!is_ogg_opus_header(b"ID3\x03\x00\x00\x00\x00\x00\x00"));
    }
}
