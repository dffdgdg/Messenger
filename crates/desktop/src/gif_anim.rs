//! Bounded animated GIF decoder for smooth in-feed and lightbox playback.

use std::io::Cursor;

use iced::widget::image::Handle;
use image::AnimationDecoder as _;
use image::codecs::gif::GifDecoder;

/// Safety bounds so large GIFs cannot exhaust memory inside the desktop client.
pub(crate) const MAX_GIF_BYTES: usize = 15 * 1024 * 1024;
const MAX_GIF_FRAMES: usize = 120;
const MAX_GIF_SIDE: u32 = 384;
const MIN_FRAME_DELAY_MS: u32 = 20;

#[derive(Debug, Clone)]
pub(crate) struct GifAnimation {
    pub frames: Vec<(Handle, u32)>,
    pub total_ms: u64,
    #[allow(dead_code)]
    pub width: u32,
    #[allow(dead_code)]
    pub height: u32,
}

impl GifAnimation {
    pub(crate) fn frame_handle_at(&self, elapsed_ms: u64) -> Option<&Handle> {
        if self.frames.is_empty() || self.total_ms == 0 {
            return None;
        }
        let mut t = elapsed_ms % self.total_ms;
        for (handle, delay_ms) in &self.frames {
            let d = u64::from(*delay_ms);
            if t < d {
                return Some(handle);
            }
            t = t.saturating_sub(d);
        }
        self.frames.last().map(|(h, _)| h)
    }
}

/// Checks magic bytes (`GIF87a` / `GIF89a`).
pub(crate) fn looks_like_gif(bytes: &[u8]) -> bool {
    bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a"))
}

/// Decodes an animated GIF into bounded RGBA `iced::widget::image::Handle` frames.
/// Returns `None` for non-GIFs, oversized inputs, or single-frame static GIFs.
pub(crate) fn decode_gif(bytes: &[u8]) -> Option<GifAnimation> {
    if bytes.len() > MAX_GIF_BYTES || !looks_like_gif(bytes) {
        return None;
    }
    let decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
    let mut frames: Vec<(Handle, u32)> = Vec::new();
    let mut total_ms = 0_u64;
    let mut out_w = 0_u32;
    let mut out_h = 0_u32;

    for frame_res in decoder.into_frames().take(MAX_GIF_FRAMES) {
        let frame = frame_res.ok()?;
        let (numer, denom) = frame.delay().numer_denom_ms();
        let raw_delay = numer.checked_div(denom).unwrap_or(100);
        let delay_ms = raw_delay.clamp(MIN_FRAME_DELAY_MS, 5_000);
        let rgba = frame.into_buffer();
        let (w, h) = rgba.dimensions();
        if w == 0 || h == 0 {
            continue;
        }
        let (sw, sh, pixels) = downscale_if_needed(w, h, rgba.into_raw(), MAX_GIF_SIDE);
        out_w = sw;
        out_h = sh;
        frames.push((Handle::from_rgba(sw, sh, pixels), delay_ms));
        total_ms = total_ms.saturating_add(u64::from(delay_ms));
    }

    if frames.len() <= 1 || total_ms == 0 {
        return None;
    }
    Some(GifAnimation {
        frames,
        total_ms,
        width: out_w,
        height: out_h,
    })
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "downscaled dimensions and source coordinates are bounded by max_side and u32 frame size"
)]
fn downscale_if_needed(w: u32, h: u32, src: Vec<u8>, max_side: u32) -> (u32, u32, Vec<u8>) {
    let max_dim = w.max(h);
    if max_dim <= max_side {
        return (w, h, src);
    }
    let dst_w = ((u64::from(w) * u64::from(max_side)) / u64::from(max_dim)).max(1) as u32;
    let dst_h = ((u64::from(h) * u64::from(max_side)) / u64::from(max_dim)).max(1) as u32;
    let mut out = vec![0_u8; (dst_w as usize) * (dst_h as usize) * 4];
    for y in 0..dst_h {
        let sy = ((u64::from(y) * u64::from(h)) / u64::from(dst_h)).min(u64::from(h - 1)) as usize;
        for x in 0..dst_w {
            let sx =
                ((u64::from(x) * u64::from(w)) / u64::from(dst_w)).min(u64::from(w - 1)) as usize;
            let si = (sy * (w as usize) + sx) * 4;
            let di = ((y as usize) * (dst_w as usize) + (x as usize)) * 4;
            if let (Some(dst_px), Some(src_px)) = (out.get_mut(di..di + 4), src.get(si..si + 4)) {
                dst_px.copy_from_slice(src_px);
            }
        }
    }
    (dst_w, dst_h, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_like_gif_checks_magic_headers() {
        assert!(looks_like_gif(b"GIF89a\x01\x00"));
        assert!(looks_like_gif(b"GIF87a\x01\x00"));
        assert!(!looks_like_gif(b"\x89PNG\r\n\x1a\n"));
        assert!(!looks_like_gif(b"GIF"));
    }

    #[test]
    fn frame_handle_at_wraps_total_duration() {
        let anim = GifAnimation {
            frames: vec![
                (Handle::from_rgba(1, 1, vec![255, 0, 0, 255]), 100),
                (Handle::from_rgba(1, 1, vec![0, 255, 0, 255]), 200),
            ],
            total_ms: 300,
            width: 1,
            height: 1,
        };
        assert!(anim.frame_handle_at(0).is_some());
        assert!(anim.frame_handle_at(150).is_some());
        assert!(anim.frame_handle_at(350).is_some());
    }
}
