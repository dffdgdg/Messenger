//! Screen and window capture, JPEG framing, and flicker-free sequential WS decode bridge.
//!
//! Capture pipeline (Windows uses `xcap` with `wgc` — Windows Graphics Capture):
//! - Uses `capture_image()` on a cached `Monitor`/`Window` handle guarded by a mutex so
//!   `xcap`'s shared `ID3D11DeviceContext` is never touched concurrently. We deliberately
//!   avoid `xcap 0.9.11`'s `video_recorder_with_options` on WGC because it returns early
//!   from `FrameArrived` without closing skipped frames, stalling the 2-slot frame pool
//!   after 2 frames (`~0.6 FPS`), whereas WGC `capture_image()` sustains `~40-47 FPS`.
//! - A single fixed-point bilinear pass produces both an opaque (`alpha = 255`) preview RGBA
//!   buffer and a packed RGB buffer for JPEG encoding.
//! - Encoding/WS-sending runs on a decoupled thread fed by a 1-slot latest-frame mailbox so
//!   slow JPEG frames never stall local preview or build latency.
//!
//! Frame format (matches `/ws/v1/calls/{call_id}/screen`):
//! - Client -> Server: `[seq: u32 BE][width: u16 BE][height: u16 BE][jpeg_bytes]`
//! - Server -> Peers:  `[presenter_user_id: u64 BE][seq: u32 BE][width: u16 BE][height: u16 BE][jpeg_bytes]`

use std::io::Cursor;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use iced::widget::image::{Allocation as ImageAllocation, Handle as ImageHandle};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{ColorType, RgbaImage};
use messenger_protocol::ids::UserId;
use tokio::sync::{Notify, mpsc, watch};

/// Serializes `xcap` WGC calls because `xcap 0.9.11` stores `ID3D11DeviceContext` in a global static.
static WGC_CAPTURE_LOCK: Mutex<()> = Mutex::new(());

const THUMB_W: u32 = 224;
const THUMB_H: u32 = 126;
const MAX_JPEG_PAYLOAD_BYTES: usize = 950 * 1024;
const MAX_CONSECUTIVE_CAPTURE_ERRORS: u32 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenSharePreset {
    #[default]
    Smooth720,
    Fast720,
    Sharp1080,
}

impl ScreenSharePreset {
    pub const ALL: [Self; 3] = [Self::Smooth720, Self::Fast720, Self::Sharp1080];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Smooth720 => "720p · 15 FPS",
            Self::Fast720 => "720p · 24 FPS",
            Self::Sharp1080 => "1080p · 15 FPS",
        }
    }

    #[must_use]
    pub const fn max_dims(self) -> (u32, u32) {
        match self {
            Self::Smooth720 | Self::Fast720 => (1280, 720),
            Self::Sharp1080 => (1920, 1080),
        }
    }

    #[must_use]
    pub const fn target_fps(self) -> u32 {
        match self {
            Self::Smooth720 | Self::Sharp1080 => 15,
            Self::Fast720 => 24,
        }
    }

    #[must_use]
    pub const fn capture_interval(self) -> Duration {
        match self {
            Self::Smooth720 | Self::Sharp1080 => Duration::from_millis(66),
            Self::Fast720 => Duration::from_millis(41),
        }
    }

    #[must_use]
    pub const fn jpeg_quality(self) -> u8 {
        match self {
            Self::Smooth720 => 64,
            Self::Fast720 => 56,
            Self::Sharp1080 => 62,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ScreenTimeLimit {
    Min15,
    #[default]
    Min30,
    Min60,
    Unlimited,
}

impl ScreenTimeLimit {
    pub const ALL: [Self; 4] = [Self::Min15, Self::Min30, Self::Min60, Self::Unlimited];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Min15 => "15 мин",
            Self::Min30 => "30 мин",
            Self::Min60 => "60 мин",
            Self::Unlimited => "Без лимита",
        }
    }

    #[must_use]
    pub const fn as_secs(self) -> Option<u32> {
        match self {
            Self::Min15 => Some(15 * 60),
            Self::Min30 => Some(30 * 60),
            Self::Min60 => Some(60 * 60),
            Self::Unlimited => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenSourceKind {
    Monitor,
    Window,
}

#[derive(Debug, Clone)]
pub struct ScreenSource {
    pub id: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub kind: ScreenSourceKind,
    pub thumb: Option<ImageHandle>,
}

#[derive(Debug, Clone)]
pub struct DecodedScreenFrame {
    pub presenter_id: UserId,
    pub seq: u32,
    pub width: u16,
    pub height: u16,
    pub handle: ImageHandle,
    /// Keeps the pre-uploaded GPU texture resident so `iced_wgpu` never flashes blank on swap.
    pub allocation: Option<ImageAllocation>,
}

pub struct ScreenShareHandle {
    outbound_tx: mpsc::Sender<Vec<u8>>,
    capture_stop: Option<watch::Sender<bool>>,
    ws_stop: watch::Sender<bool>,
    latest_frame: Arc<Mutex<Option<DecodedScreenFrame>>>,
    reset_seq: Arc<AtomicBool>,
}

impl std::fmt::Debug for ScreenShareHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScreenShareHandle")
            .field("capturing", &self.capture_stop.is_some())
            .finish_non_exhaustive()
    }
}

pub struct ScreenShareWiring {
    pub handle: ScreenShareHandle,
    pub outbound_rx: mpsc::Receiver<Vec<u8>>,
    pub ws_shutdown_rx: watch::Receiver<bool>,
}

struct PendingEncode {
    seq: u32,
    width: u16,
    height: u16,
    rgb: Vec<u8>,
}

struct EncodeMailboxState {
    pending: Option<PendingEncode>,
    recycle_rgb: Option<Vec<u8>>,
    closed: bool,
}

struct EncodeMailbox {
    state: Mutex<EncodeMailboxState>,
    ready: Condvar,
}

impl EncodeMailbox {
    fn new() -> Self {
        Self {
            state: Mutex::new(EncodeMailboxState {
                pending: None,
                recycle_rgb: None,
                closed: false,
            }),
            ready: Condvar::new(),
        }
    }

    fn take_recycle(&self, capacity: usize) -> Vec<u8> {
        if let Ok(mut guard) = self.state.lock()
            && let Some(mut buf) = guard.recycle_rgb.take()
        {
            buf.clear();
            return buf;
        }
        Vec::with_capacity(capacity)
    }

    fn submit(&self, item: PendingEncode) {
        if let Ok(mut guard) = self.state.lock() {
            if let Some(prev) = guard.pending.replace(item) {
                guard.recycle_rgb = Some(prev.rgb);
            }
            self.ready.notify_one();
        }
    }

    fn recv(&self) -> Option<PendingEncode> {
        let mut guard = self.state.lock().ok()?;
        loop {
            if let Some(item) = guard.pending.take() {
                return Some(item);
            }
            if guard.closed {
                return None;
            }
            guard = self.ready.wait(guard).ok()?;
        }
    }

    fn recycle(&self, buf: Vec<u8>) {
        if let Ok(mut guard) = self.state.lock()
            && guard.recycle_rgb.is_none()
        {
            guard.recycle_rgb = Some(buf);
        }
    }

    fn close(&self) {
        if let Ok(mut guard) = self.state.lock() {
            guard.closed = true;
            guard.pending = None;
            self.ready.notify_all();
        }
    }
}

impl ScreenShareHandle {
    /// Spawns a single sequential decode worker using a latest-packet mailbox
    /// so stale frames drop cleanly and out-of-order decode races never cause flicker.
    pub fn spawn() -> (ScreenShareWiring, mpsc::Sender<Vec<u8>>) {
        let (outbound_tx, outbound_rx) = mpsc::channel::<Vec<u8>>(2);
        let (inbound_tx, mut inbound_rx) = mpsc::channel::<Vec<u8>>(4);
        let (ws_stop, ws_shutdown_rx) = watch::channel(false);
        let latest_frame: Arc<Mutex<Option<DecodedScreenFrame>>> = Arc::new(Mutex::new(None));
        let reset_seq = Arc::new(AtomicBool::new(false));

        let pending_raw: Arc<Mutex<Option<Vec<u8>>>> = Arc::new(Mutex::new(None));
        let notify = Arc::new(Notify::new());

        let p_in = Arc::clone(&pending_raw);
        let n_in = Arc::clone(&notify);
        let mut recv_stop = ws_shutdown_rx.clone();
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    _ = recv_stop.changed() => {
                        if *recv_stop.borrow() {
                            n_in.notify_one();
                            break;
                        }
                    }
                    maybe_pkt = inbound_rx.recv() => {
                        let Some(pkt) = maybe_pkt else {
                            n_in.notify_one();
                            break;
                        };
                        if let Ok(mut guard) = p_in.lock() {
                            *guard = Some(pkt);
                        }
                        n_in.notify_one();
                    }
                }
            }
        });

        let slot = Arc::clone(&latest_frame);
        let p_dec = Arc::clone(&pending_raw);
        let n_dec = Arc::clone(&notify);
        let dec_reset = Arc::clone(&reset_seq);
        let dec_stop = ws_shutdown_rx.clone();
        tokio::spawn(async move {
            let mut last_presenter: Option<UserId> = None;
            let mut last_seq: u32 = 0;
            loop {
                if *dec_stop.borrow() {
                    break;
                }
                if dec_reset.swap(false, Ordering::AcqRel) {
                    last_presenter = None;
                    last_seq = 0;
                }
                let maybe_pkt = p_dec.lock().ok().and_then(|mut g| g.take());
                let Some(pkt) = maybe_pkt else {
                    n_dec.notified().await;
                    continue;
                };
                if let Some((pid, seq, _, _, _)) = unpack_server_packet(&pkt) {
                    let is_restart = last_presenter == Some(pid) && seq == 1 && last_seq > 1;
                    if !is_restart && last_presenter == Some(pid) && seq <= last_seq {
                        continue;
                    }
                }
                let decoded = tokio::task::spawn_blocking(move || decode_server_packet(&pkt))
                    .await
                    .ok()
                    .flatten();
                if let Some(frame) = decoded {
                    let is_restart = last_presenter == Some(frame.presenter_id)
                        && frame.seq == 1
                        && last_seq > 1;
                    if !is_restart
                        && last_presenter == Some(frame.presenter_id)
                        && frame.seq <= last_seq
                    {
                        continue;
                    }
                    last_presenter = Some(frame.presenter_id);
                    last_seq = frame.seq;
                    if let Ok(mut guard) = slot.lock() {
                        *guard = Some(frame);
                    }
                }
            }
        });

        let handle = Self {
            outbound_tx,
            capture_stop: None,
            ws_stop,
            latest_frame,
            reset_seq,
        };
        (
            ScreenShareWiring {
                handle,
                outbound_rx,
                ws_shutdown_rx,
            },
            inbound_tx,
        )
    }

    pub fn start_capture(
        &mut self,
        source_id: String,
        self_user_id: UserId,
        preset: ScreenSharePreset,
    ) {
        self.stop_capture();
        let (stop_tx, stop_rx) = watch::channel(false);
        let outbound_tx = self.outbound_tx.clone();
        let preview_slot = Arc::clone(&self.latest_frame);
        self.capture_stop = Some(stop_tx);

        let mailbox = Arc::new(EncodeMailbox::new());
        let enc_mailbox = Arc::clone(&mailbox);
        let quality = preset.jpeg_quality();
        std::thread::spawn(move || {
            let mut jpeg_buf = Vec::<u8>::with_capacity(96 * 1024);
            while let Some(item) = enc_mailbox.recv() {
                jpeg_buf.clear();
                let encoded_ok = {
                    let mut cursor = Cursor::new(&mut jpeg_buf);
                    let mut encoder = JpegEncoder::new_with_quality(&mut cursor, quality);
                    encoder
                        .encode(
                            &item.rgb,
                            u32::from(item.width),
                            u32::from(item.height),
                            ColorType::Rgb8.into(),
                        )
                        .is_ok()
                };
                enc_mailbox.recycle(item.rgb);
                if encoded_ok && jpeg_buf.len() <= MAX_JPEG_PAYLOAD_BYTES {
                    let pkt = pack_client_frame(item.seq, item.width, item.height, &jpeg_buf);
                    let _ = outbound_tx.try_send(pkt);
                }
            }
        });

        let interval = preset.capture_interval();
        let (max_w, max_h) = preset.max_dims();

        std::thread::spawn(move || {
            let mut seq: u32 = 0;
            let mut cached = CachedSource::open(&source_id);
            let mut errors: u32 = 0;
            while !*stop_rx.borrow() {
                let tick_start = Instant::now();
                let captured = cached.as_ref().and_then(CachedSource::capture_rgba);
                let Some(img) = captured else {
                    errors = errors.saturating_add(1);
                    if errors >= MAX_CONSECUTIVE_CAPTURE_ERRORS {
                        break;
                    }
                    cached = CachedSource::open(&source_id);
                    std::thread::sleep(Duration::from_millis(60));
                    continue;
                };
                errors = 0;
                let (sw, sh) = (img.width(), img.height());
                if sw > 0 && sh > 0 {
                    let rgb_cap = (max_w * max_h * 3) as usize;
                    let mut rgb_buf = mailbox.take_recycle(rgb_cap);
                    if let Some((out_w, out_h, preview_rgba)) = downscale_rgba_opaque_and_rgb(
                        sw,
                        sh,
                        img.as_raw(),
                        max_w,
                        max_h,
                        &mut rgb_buf,
                    ) {
                        seq = seq.wrapping_add(1);
                        if let Ok(mut guard) = preview_slot.lock() {
                            *guard = Some(DecodedScreenFrame {
                                presenter_id: self_user_id,
                                seq,
                                width: out_w,
                                height: out_h,
                                handle: ImageHandle::from_rgba(
                                    u32::from(out_w),
                                    u32::from(out_h),
                                    preview_rgba,
                                ),
                                allocation: None,
                            });
                        }
                        mailbox.submit(PendingEncode {
                            seq,
                            width: out_w,
                            height: out_h,
                            rgb: rgb_buf,
                        });
                    } else {
                        mailbox.recycle(rgb_buf);
                    }
                }

                let elapsed = tick_start.elapsed();
                if let Some(wait) = interval.checked_sub(elapsed) {
                    std::thread::sleep(wait);
                }
            }
            mailbox.close();
        });
    }

    pub fn stop_capture(&mut self) {
        if let Some(tx) = self.capture_stop.take() {
            let _ = tx.send(true);
        }
    }

    pub fn clear_frame(&self) {
        self.reset_seq.store(true, Ordering::Release);
        if let Ok(mut guard) = self.latest_frame.lock() {
            *guard = None;
        }
    }

    pub fn take_latest_frame(&self) -> Option<DecodedScreenFrame> {
        self.latest_frame.lock().ok().and_then(|mut g| g.take())
    }
}

impl Drop for ScreenShareHandle {
    fn drop(&mut self) {
        self.stop_capture();
        let _ = self.ws_stop.send(true);
    }
}

enum CachedSource {
    Monitor(xcap::Monitor),
    Window(xcap::Window),
}

impl CachedSource {
    fn open(source_id: &str) -> Option<Self> {
        if let Some(raw_id) = source_id.strip_prefix("monitor:") {
            let target: u32 = raw_id.parse().ok()?;
            let monitor = xcap::Monitor::all()
                .ok()?
                .into_iter()
                .find(|m| m.id().ok() == Some(target))?;
            return Some(Self::Monitor(monitor));
        }
        if let Some(raw_id) = source_id.strip_prefix("window:") {
            let target: u32 = raw_id.parse().ok()?;
            let window = xcap::Window::all()
                .ok()?
                .into_iter()
                .find(|w| w.id().ok() == Some(target))?;
            return Some(Self::Window(window));
        }
        None
    }

    fn capture_rgba(&self) -> Option<RgbaImage> {
        let _guard = WGC_CAPTURE_LOCK
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let img = match self {
            Self::Monitor(m) => m.capture_image().ok()?,
            Self::Window(w) => w.capture_image().ok()?,
        };
        RgbaImage::from_raw(img.width(), img.height(), img.into_raw())
    }
}

pub fn pack_client_frame(seq: u32, width: u16, height: u16, jpeg: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + jpeg.len());
    out.extend_from_slice(&seq.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(jpeg);
    out
}

pub fn unpack_server_packet(pkt: &[u8]) -> Option<(UserId, u32, u16, u16, &[u8])> {
    if pkt.len() <= 16 {
        return None;
    }
    let presenter = i64::from_be_bytes(pkt[0..8].try_into().ok()?);
    let seq = u32::from_be_bytes(pkt[8..12].try_into().ok()?);
    let width = u16::from_be_bytes(pkt[12..14].try_into().ok()?);
    let height = u16::from_be_bytes(pkt[14..16].try_into().ok()?);
    if presenter <= 0 || width == 0 || height == 0 {
        return None;
    }
    Some((UserId(presenter), seq, width, height, &pkt[16..]))
}

fn decode_server_packet(pkt: &[u8]) -> Option<DecodedScreenFrame> {
    let (presenter_id, seq, _w, _h, jpeg) = unpack_server_packet(pkt)?;
    let decoded = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
        .ok()?
        .to_rgba8();
    let width = u16::try_from(decoded.width()).ok()?;
    let height = u16::try_from(decoded.height()).ok()?;
    Some(DecodedScreenFrame {
        presenter_id,
        seq,
        width,
        height,
        handle: ImageHandle::from_rgba(decoded.width(), decoded.height(), decoded.into_raw()),
        allocation: None,
    })
}

/// Computes target dimensions capped inside `(max_w, max_h)` preserving aspect ratio.
fn fit_dimensions(sw: u32, sh: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if sw <= max_w && sh <= max_h {
        return (sw, sh);
    }
    let ratio = (f64::from(max_w) / f64::from(sw)).min(f64::from(max_h) / f64::from(sh));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "scaled dimensions bounded to positive integers within preset cap"
    )]
    let nw = (f64::from(sw) * ratio).round().max(1.0) as u32;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "scaled dimensions bounded to positive integers within preset cap"
    )]
    let nh = (f64::from(sh) * ratio).round().max(1.0) as u32;
    (nw, nh)
}

/// Single-pass fixed-point (`16.16`) bilinear downscale that produces both:
/// - opaque (`alpha = 255`) RGBA pixels for local preview (prevents GDI/WGC zero-alpha flicker),
/// - packed RGB pixels inside `rgb_buf` for JPEG encoding.
#[expect(
    clippy::too_many_lines,
    reason = "single-pass fixed-point bilinear downscaler producing opaque RGBA preview and packed RGB"
)]
fn downscale_rgba_opaque_and_rgb(
    sw: u32,
    sh: u32,
    src_rgba: &[u8],
    max_w: u32,
    max_h: u32,
    rgb_buf: &mut Vec<u8>,
) -> Option<(u16, u16, Vec<u8>)> {
    let expected_src = (sw as usize).checked_mul(sh as usize)?.checked_mul(4)?;
    if sw == 0 || sh == 0 || src_rgba.len() < expected_src {
        return None;
    }
    let (out_w, out_h) = fit_dimensions(sw, sh, max_w, max_h);
    let width_u16 = u16::try_from(out_w).ok()?;
    let height_u16 = u16::try_from(out_h).ok()?;

    let pixels = (out_w as usize) * (out_h as usize);
    let mut preview_rgba = vec![0_u8; pixels * 4];
    rgb_buf.clear();
    rgb_buf.resize(pixels * 3, 0);

    if out_w == sw && out_h == sh {
        for ((src, dst_rgba), dst_rgb) in src_rgba[..expected_src]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(preview_rgba.as_chunks_mut::<4>().0.iter_mut())
            .zip(rgb_buf.as_chunks_mut::<3>().0.iter_mut())
        {
            dst_rgba[0] = src[0];
            dst_rgba[1] = src[1];
            dst_rgba[2] = src[2];
            dst_rgba[3] = 255;
            dst_rgb[0] = src[0];
            dst_rgb[1] = src[1];
            dst_rgb[2] = src[2];
        }
        return Some((width_u16, height_u16, preview_rgba));
    }

    let sw_us = sw as usize;
    let ow_us = out_w as usize;
    let src_last_col = u64::from(sw.saturating_sub(1));
    let src_last_row = u64::from(sh.saturating_sub(1));
    let x_step = (src_last_col << 16) / u64::from(out_w.saturating_sub(1).max(1));
    let y_step = (src_last_row << 16) / u64::from(out_h.saturating_sub(1).max(1));
    let last_col_idx = sw.saturating_sub(1) as usize;
    let last_row_idx = sh.saturating_sub(1) as usize;

    let mut x_coords: Vec<(usize, usize, u32)> = Vec::with_capacity(ow_us);
    for ox in 0..out_w {
        let fx = u64::from(ox) * x_step;
        let x0 = ((fx >> 16) as usize).min(last_col_idx);
        let x1 = (x0 + 1).min(last_col_idx);
        let weight_h = ((fx & 0xFFFF) >> 8) as u32;
        x_coords.push((x0 * 4, x1 * 4, weight_h));
    }

    for oy in 0..out_h {
        let fy = u64::from(oy) * y_step;
        let y0 = ((fy >> 16) as usize).min(last_row_idx);
        let y1 = (y0 + 1).min(last_row_idx);
        let weight_v = ((fy & 0xFFFF) >> 8) as u32;
        let inv_v = 256 - weight_v;

        let row0 = &src_rgba[y0 * sw_us * 4..(y0 + 1) * sw_us * 4];
        let row1 = &src_rgba[y1 * sw_us * 4..(y1 + 1) * sw_us * 4];
        let out_row_px = (oy as usize) * ow_us;
        let out_preview_row = &mut preview_rgba[out_row_px * 4..(out_row_px + ow_us) * 4];
        let out_jpeg_row = &mut rgb_buf[out_row_px * 3..(out_row_px + ow_us) * 3];

        for ((&(x0_off, x1_off, weight_h), dst_rgba), dst_rgb) in x_coords
            .iter()
            .zip(out_preview_row.as_chunks_mut::<4>().0.iter_mut())
            .zip(out_jpeg_row.as_chunks_mut::<3>().0.iter_mut())
        {
            let inv_h = 256 - weight_h;
            let w00 = inv_h * inv_v;
            let w10 = weight_h * inv_v;
            let w01 = inv_h * weight_v;
            let w11 = weight_h * weight_v;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "weighted sum divided by 65536 stays within 0..=255"
            )]
            let r = ((u32::from(row0[x0_off]) * w00
                + u32::from(row0[x1_off]) * w10
                + u32::from(row1[x0_off]) * w01
                + u32::from(row1[x1_off]) * w11)
                >> 16) as u8;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "weighted sum divided by 65536 stays within 0..=255"
            )]
            let g = ((u32::from(row0[x0_off + 1]) * w00
                + u32::from(row0[x1_off + 1]) * w10
                + u32::from(row1[x0_off + 1]) * w01
                + u32::from(row1[x1_off + 1]) * w11)
                >> 16) as u8;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "weighted sum divided by 65536 stays within 0..=255"
            )]
            let b = ((u32::from(row0[x0_off + 2]) * w00
                + u32::from(row0[x1_off + 2]) * w10
                + u32::from(row1[x0_off + 2]) * w01
                + u32::from(row1[x1_off + 2]) * w11)
                >> 16) as u8;

            dst_rgba[0] = r;
            dst_rgba[1] = g;
            dst_rgba[2] = b;
            dst_rgba[3] = 255;
            dst_rgb[0] = r;
            dst_rgb[1] = g;
            dst_rgb[2] = b;
        }
    }

    Some((width_u16, height_u16, preview_rgba))
}

fn make_thumb(w: u32, h: u32, mut rgba: Vec<u8>) -> Option<ImageHandle> {
    for px in rgba.as_chunks_mut::<4>().0 {
        px[3] = 255;
    }
    let img = RgbaImage::from_raw(w, h, rgba)?;
    let (tw, th) = fit_dimensions(w, h, THUMB_W, THUMB_H);
    let thumb = image::imageops::resize(&img, tw, th, FilterType::Triangle);
    Some(ImageHandle::from_rgba(tw, th, thumb.into_raw()))
}

pub fn list_sources() -> Vec<ScreenSource> {
    let mut out = Vec::new();
    if let Ok(monitors) = xcap::Monitor::all() {
        for (idx, m) in monitors.into_iter().enumerate() {
            let id_num = m.id().unwrap_or(0);
            let name = m
                .name()
                .ok()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Экран {}", idx + 1));
            let w = m.width().unwrap_or(0);
            let h = m.height().unwrap_or(0);
            if w == 0 || h == 0 {
                continue;
            }
            let thumb = {
                let _guard = WGC_CAPTURE_LOCK
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                m.capture_image().ok()
            }
            .and_then(|img| make_thumb(img.width(), img.height(), img.into_raw()));
            out.push(ScreenSource {
                id: format!("monitor:{id_num}"),
                title: name,
                width: w,
                height: h,
                kind: ScreenSourceKind::Monitor,
                thumb,
            });
        }
    }
    if let Ok(windows) = xcap::Window::all() {
        for w in windows {
            if w.is_minimized().unwrap_or(true) {
                continue;
            }
            let Ok(title) = w.title() else {
                continue;
            };
            let title = title.trim().to_owned();
            if title.is_empty() {
                continue;
            }
            let width = w.width().unwrap_or(0);
            let height = w.height().unwrap_or(0);
            if width < 240 || height < 160 {
                continue;
            }
            let Ok(wid) = w.id() else {
                continue;
            };
            let thumb = {
                let _guard = WGC_CAPTURE_LOCK
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                w.capture_image().ok()
            }
            .and_then(|img| make_thumb(img.width(), img.height(), img.into_raw()));
            out.push(ScreenSource {
                id: format!("window:{wid}"),
                title,
                width,
                height,
                kind: ScreenSourceKind::Window,
                thumb,
            });
            if out.len() >= 18 {
                break;
            }
        }
    }
    out
}

/// Computes remaining time formatted as `MM:SS` (or `H:MM:SS`) for limits and shared timers.
#[must_use]
pub fn format_countdown(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ScreenSharePreset, ScreenTimeLimit, UserId, downscale_rgba_opaque_and_rgb,
        format_countdown, pack_client_frame, unpack_server_packet,
    };

    #[test]
    fn screen_frame_pack_and_server_unpack_roundtrip() {
        let client_pkt = pack_client_frame(77, 1280, 720, &[0xFF, 0xD8, 0xFF, 0xD9]);
        let mut server_pkt = Vec::with_capacity(8 + client_pkt.len());
        server_pkt.extend_from_slice(&42_i64.to_be_bytes());
        server_pkt.extend_from_slice(&client_pkt);

        let unpacked = unpack_server_packet(&server_pkt);
        assert_eq!(
            unpacked,
            Some((UserId(42), 77, 1280, 720, &[0xFF, 0xD8, 0xFF, 0xD9][..]))
        );
        assert_eq!(unpack_server_packet(&[0; 12]), None);
    }

    #[test]
    fn presets_limits_and_countdown_format() {
        assert_eq!(ScreenSharePreset::Smooth720.target_fps(), 15);
        assert_eq!(ScreenSharePreset::Fast720.target_fps(), 24);
        assert_eq!(ScreenSharePreset::Sharp1080.max_dims(), (1920, 1080));
        assert_eq!(ScreenTimeLimit::Min30.as_secs(), Some(1800));
        assert_eq!(ScreenTimeLimit::Unlimited.as_secs(), None);
        assert_eq!(format_countdown(95), "01:35");
        assert_eq!(format_countdown(3661), "1:01:01");
    }

    #[test]
    fn downscale_forces_opaque_alpha_and_packs_rgb() {
        // 4x2 solid color with alpha = 0 (simulates Windows GDI/WGC transparent capture quirk).
        let src: Vec<u8> = [10_u8, 120, 220, 0].repeat(4 * 2);
        let mut rgb = Vec::new();
        let (w, h, rgba) =
            downscale_rgba_opaque_and_rgb(4, 2, &src, 2, 2, &mut rgb).unwrap_or((0, 0, Vec::new()));
        assert_eq!((w, h), (2, 1));
        assert_eq!(rgba, vec![10, 120, 220, 255, 10, 120, 220, 255]);
        assert_eq!(rgb, vec![10, 120, 220, 10, 120, 220]);

        // Native pass-through (no resize) also forces opaque alpha.
        let (w2, h2, rgba2) =
            downscale_rgba_opaque_and_rgb(4, 2, &src, 8, 8, &mut rgb).unwrap_or((0, 0, Vec::new()));
        assert_eq!((w2, h2), (4, 2));
        assert!(rgba2.as_chunks::<4>().0.iter().all(|px| px[3] == 255));
        assert_eq!(rgb.len(), 4 * 2 * 3);
    }
}
