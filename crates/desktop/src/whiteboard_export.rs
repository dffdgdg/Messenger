//! Shared deterministic hand-drawn geometry plus standalone SVG and `tiny-skia` PNG exporters.

use std::fmt::Write as _;

use ab_glyph::{Font as _, FontRef, PxScale, ScaleFont as _};
use messenger_protocol::call::{BoardElementDto, BoardElementKind, BoardPoint, BoardStrokeStyle};
use tiny_skia::{
    Color as SkColor, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke as SkStroke,
    StrokeDash, Transform,
};

use crate::style;

pub(crate) fn normalize_rect(x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    let rx = if w < 0.0 { x + w } else { x };
    let ry = if h < 0.0 { y + h } else { y };
    (rx, ry, w.abs(), h.abs())
}

pub(crate) fn element_bbox(el: &BoardElementDto) -> Option<(f32, f32, f32, f32)> {
    match &el.kind {
        BoardElementKind::Stroke { points } => {
            let first = points.first()?;
            let mut min_x = first.x;
            let mut max_x = first.x;
            let mut min_y = first.y;
            let mut max_y = first.y;
            for p in points {
                min_x = min_x.min(p.x);
                max_x = max_x.max(p.x);
                min_y = min_y.min(p.y);
                max_y = max_y.max(p.y);
            }
            Some((min_x, min_y, max_x, max_y))
        }
        BoardElementKind::Line { start, end } | BoardElementKind::Arrow { start, end } => Some((
            start.x.min(end.x),
            start.y.min(end.y),
            start.x.max(end.x),
            start.y.max(end.y),
        )),
        BoardElementKind::Rect {
            x,
            y,
            width,
            height,
            ..
        }
        | BoardElementKind::Diamond {
            x,
            y,
            width,
            height,
        }
        | BoardElementKind::Ellipse {
            x,
            y,
            width,
            height,
            ..
        } => {
            let (rx, ry, rw, rh) = normalize_rect(*x, *y, *width, *height);
            Some((rx, ry, rx + rw, ry + rh))
        }
        BoardElementKind::Text {
            x,
            y,
            text: body,
            font_size,
        } => {
            let max_line = body
                .lines()
                .map(|l| l.chars().count())
                .max()
                .unwrap_or(1)
                .max(1);
            let lines = body.lines().count().max(1);
            #[expect(
                clippy::cast_precision_loss,
                reason = "approximate visual text bounding box from character and line counts"
            )]
            let w = (max_line as f32) * font_size * 0.60;
            #[expect(
                clippy::cast_precision_loss,
                reason = "approximate visual text height from line count"
            )]
            let h = (lines as f32) * font_size * 1.32;
            Some((*x, *y, x + w, y + h))
        }
    }
}

/// Returns effective fill hex color, preserving legacy `Rect.filled` / `Ellipse.filled`.
pub(crate) fn effective_fill_hex(el: &BoardElementDto) -> Option<&str> {
    if let Some(hex) = el.fill_color.as_deref() {
        return Some(hex);
    }
    match &el.kind {
        BoardElementKind::Rect { filled: true, .. }
        | BoardElementKind::Ellipse { filled: true, .. } => Some(el.color.as_str()),
        _ => None,
    }
}

/// Deterministic PRNG step from `(seed, index)` so hand-drawn jitter never flickers and matches across peers.
fn hash_noise(seed: u64, idx: u64) -> f32 {
    let mut z = seed.wrapping_add(idx.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    #[expect(
        clippy::cast_precision_loss,
        reason = "uniform 0..1 PRNG conversion from top 24 bits"
    )]
    let unit = ((z >> 40) as f32) / ((1_u32 << 24) as f32);
    unit * 2.0 - 1.0
}

pub(crate) fn element_seed(el: &BoardElementDto) -> u64 {
    let bytes = el.id.as_bytes();
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[..8]);
    u64::from_le_bytes(arr)
}

/// Subdivides a line segment into a slightly wobbly hand-drawn polyline when `roughness > 0`.
pub(crate) fn rough_segment_points(
    a: BoardPoint,
    b: BoardPoint,
    roughness: u8,
    seed: u64,
    salt: u64,
) -> Vec<BoardPoint> {
    if roughness == 0 {
        return vec![a, b];
    }
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = dx.hypot(dy);
    if len < 4.0 {
        return vec![a, b];
    }
    let amp = if roughness == 1 { 1.6 } else { 3.3 } * (len / 90.0).clamp(0.45, 1.85);
    let nx = -dy / len;
    let ny = dx / len;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "segment count computed from positive length and clamped to 2..=16"
    )]
    let segs = ((len / 34.0).round() as u64).clamp(2, 16);
    let mut out = Vec::with_capacity(usize::try_from(segs + 1).unwrap_or(17));
    for i in 0..=segs {
        #[expect(
            clippy::cast_precision_loss,
            reason = "small clamped segment index <= 16"
        )]
        let t = (i as f32) / (segs as f32);
        let fade = if i == 0 || i == segs { 0.35 } else { 1.0 };
        let jitter = hash_noise(seed ^ salt, i) * amp * fade;
        let along = if i == 0 || i == segs {
            0.0
        } else {
            hash_noise(seed ^ salt.wrapping_add(101), i) * amp * 0.25
        };
        out.push(BoardPoint {
            x: a.x + dx * t + nx * jitter + (dx / len) * along,
            y: a.y + dy * t + ny * jitter + (dy / len) * along,
        });
    }
    out
}

pub(crate) fn diamond_vertices(x: f32, y: f32, w: f32, h: f32) -> [BoardPoint; 4] {
    let (rx, ry, rw, rh) = normalize_rect(x, y, w, h);
    let cx = rx + rw * 0.5;
    let cy = ry + rh * 0.5;
    [
        BoardPoint { x: cx, y: ry },
        BoardPoint { x: rx + rw, y: cy },
        BoardPoint { x: cx, y: ry + rh },
        BoardPoint { x: rx, y: cy },
    ]
}

pub(crate) fn ellipse_ring_points(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    roughness: u8,
    seed: u64,
    salt: u64,
) -> Vec<BoardPoint> {
    let (rx, ry, rw, rh) = normalize_rect(x, y, w, h);
    let cx = rx + rw * 0.5;
    let cy = ry + rh * 0.5;
    let rad_x = (rw * 0.5).max(0.5);
    let rad_y = (rh * 0.5).max(0.5);
    let steps = 48_u64;
    let amp = if roughness == 0 {
        0.0
    } else if roughness == 1 {
        1.5
    } else {
        3.0
    };
    let mut pts = Vec::with_capacity(usize::try_from(steps + 1).unwrap_or(49));
    for i in 0..=steps {
        #[expect(clippy::cast_precision_loss, reason = "bounded step index <= 48")]
        let angle = (i as f32) / (steps as f32) * std::f32::consts::TAU;
        let wobble = if amp > 0.0 {
            hash_noise(seed ^ salt, i % steps) * amp
        } else {
            0.0
        };
        pts.push(BoardPoint {
            x: cx + (rad_x + wobble) * angle.cos(),
            y: cy + (rad_y + wobble * 0.85) * angle.sin(),
        });
    }
    pts
}

pub(crate) fn arrow_head_points(
    start: BoardPoint,
    end: BoardPoint,
    sw: f32,
) -> Option<(BoardPoint, BoardPoint)> {
    let dx = end.x - start.x;
    let dy = end.y - start.y;
    let len = dx.hypot(dy);
    if len <= 4.0 {
        return None;
    }
    let head_len = (12.0 + sw * 1.4).min(len * 0.6);
    let angle = dy.atan2(dx);
    let spread = 0.44_f32;
    Some((
        BoardPoint {
            x: end.x - head_len * (angle - spread).cos(),
            y: end.y - head_len * (angle - spread).sin(),
        },
        BoardPoint {
            x: end.x - head_len * (angle + spread).cos(),
            y: end.y - head_len * (angle + spread).sin(),
        },
    ))
}

fn compute_viewbox(elements: &[BoardElementDto]) -> (f32, f32, f32, f32) {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for el in elements {
        if let Some((x0, y0, x1, y1)) = element_bbox(el) {
            min_x = min_x.min(x0 - el.stroke_width - 8.0);
            min_y = min_y.min(y0 - el.stroke_width - 8.0);
            max_x = max_x.max(x1 + el.stroke_width + 8.0);
            max_y = max_y.max(y1 + el.stroke_width + 8.0);
        }
    }
    if min_x.is_finite() && min_y.is_finite() {
        let pad = 40.0;
        (
            min_x - pad,
            min_y - pad,
            (max_x - min_x + pad * 2.0).max(320.0),
            (max_y - min_y + pad * 2.0).max(200.0),
        )
    } else {
        (0.0, 0.0, 1280.0, 720.0)
    }
}

fn xml_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn svg_dash_attr(style: BoardStrokeStyle, sw: f32) -> String {
    match style {
        BoardStrokeStyle::Solid => String::new(),
        BoardStrokeStyle::Dashed => {
            format!(" stroke-dasharray=\"{:.1} {:.1}\"", sw * 3.0, sw * 2.2)
        }
        BoardStrokeStyle::Dotted => format!(" stroke-dasharray=\"0.5 {:.1}\"", sw * 2.3),
    }
}

fn polyline_svg_str(points: &[BoardPoint]) -> String {
    let mut pts = String::new();
    for p in points {
        let _ = write!(pts, "{:.1},{:.1} ", p.x, p.y);
    }
    pts.trim_end().to_owned()
}

/// Exports whiteboard elements (sorted by `z_index`) to a standalone SVG document.
#[expect(
    clippy::too_many_lines,
    reason = "standalone SVG serializer supporting all whiteboard primitives, dashes, roughness, and opacity"
)]
#[must_use]
pub(crate) fn export_whiteboard_svg(elements: &[BoardElementDto], is_light: bool) -> String {
    let (vx, vy, vw, vh) = compute_viewbox(elements);
    let bg = if is_light { "#F8FAFC" } else { "#131720" };
    let mut sorted: Vec<&BoardElementDto> = elements.iter().collect();
    sorted.sort_by_key(|el| (el.z_index, el.id));

    let mut svg = String::with_capacity(1536);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{vx:.1} {vy:.1} {vw:.1} {vh:.1}\" width=\"{vw:.0}\" height=\"{vh:.0}\">"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"{vx:.1}\" y=\"{vy:.1}\" width=\"{vw:.1}\" height=\"{vh:.1}\" fill=\"{bg}\"/>"
    );

    for el in sorted {
        let c = xml_escape(&el.color);
        let sw = el.stroke_width;
        let op = el.opacity.clamp(0.1, 1.0);
        let dash = svg_dash_attr(el.stroke_style, sw);
        let fill_attr = effective_fill_hex(el).map_or_else(
            || "fill=\"none\"".to_owned(),
            |f| format!("fill=\"{}\" fill-opacity=\"0.35\"", xml_escape(f)),
        );
        let seed = element_seed(el);
        match &el.kind {
            BoardElementKind::Stroke { points } if !points.is_empty() => {
                let _ = writeln!(
                    svg,
                    "  <polyline points=\"{}\" fill=\"none\" stroke=\"{c}\" stroke-width=\"{sw:.1}\" stroke-opacity=\"{op:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash}/>",
                    polyline_svg_str(points)
                );
            }
            BoardElementKind::Line { start, end } => {
                let pts = rough_segment_points(*start, *end, el.roughness, seed, 11);
                let _ = writeln!(
                    svg,
                    "  <polyline points=\"{}\" fill=\"none\" stroke=\"{c}\" stroke-width=\"{sw:.1}\" stroke-opacity=\"{op:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash}/>",
                    polyline_svg_str(&pts)
                );
            }
            BoardElementKind::Arrow { start, end } => {
                let pts = rough_segment_points(*start, *end, el.roughness, seed, 17);
                let _ = writeln!(
                    svg,
                    "  <polyline points=\"{}\" fill=\"none\" stroke=\"{c}\" stroke-width=\"{sw:.1}\" stroke-opacity=\"{op:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"{dash}/>",
                    polyline_svg_str(&pts)
                );
                if let Some((l, r)) = arrow_head_points(*start, *end, sw) {
                    let _ = writeln!(
                        svg,
                        "  <polyline points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" fill=\"none\" stroke=\"{c}\" stroke-width=\"{sw:.1}\" stroke-opacity=\"{op:.2}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>",
                        l.x, l.y, end.x, end.y, r.x, r.y
                    );
                }
            }
            BoardElementKind::Rect {
                x,
                y,
                width,
                height,
                ..
            } => {
                let (rx, ry, rw, rh) = normalize_rect(*x, *y, *width, *height);
                let radius = if el.rounded { 8.0 } else { 0.0 };
                let _ = writeln!(
                    svg,
                    "  <rect x=\"{rx:.1}\" y=\"{ry:.1}\" width=\"{rw:.1}\" height=\"{rh:.1}\" rx=\"{radius:.1}\" {fill_attr} stroke=\"{c}\" stroke-width=\"{sw:.1}\" stroke-opacity=\"{op:.2}\"{dash}/>"
                );
            }
            BoardElementKind::Diamond {
                x,
                y,
                width,
                height,
            } => {
                let v = diamond_vertices(*x, *y, *width, *height);
                let _ = writeln!(
                    svg,
                    "  <polygon points=\"{:.1},{:.1} {:.1},{:.1} {:.1},{:.1} {:.1},{:.1}\" {fill_attr} stroke=\"{c}\" stroke-width=\"{sw:.1}\" stroke-opacity=\"{op:.2}\" stroke-linejoin=\"round\"{dash}/>",
                    v[0].x, v[0].y, v[1].x, v[1].y, v[2].x, v[2].y, v[3].x, v[3].y
                );
            }
            BoardElementKind::Ellipse {
                x,
                y,
                width,
                height,
                ..
            } => {
                let (rx, ry, rw, rh) = normalize_rect(*x, *y, *width, *height);
                let _ = writeln!(
                    svg,
                    "  <ellipse cx=\"{:.1}\" cy=\"{:.1}\" rx=\"{:.1}\" ry=\"{:.1}\" {fill_attr} stroke=\"{c}\" stroke-width=\"{sw:.1}\" stroke-opacity=\"{op:.2}\"{dash}/>",
                    rx + rw * 0.5,
                    ry + rh * 0.5,
                    rw * 0.5,
                    rh * 0.5
                );
            }
            BoardElementKind::Text {
                x,
                y,
                text: body,
                font_size,
            } => {
                for (i, line) in body.lines().enumerate() {
                    #[expect(
                        clippy::cast_precision_loss,
                        reason = "bounded text line index for SVG baseline offset"
                    )]
                    let ly = y + font_size + (i as f32) * font_size * 1.3;
                    let _ = writeln!(
                        svg,
                        "  <text x=\"{x:.1}\" y=\"{ly:.1}\" fill=\"{c}\" fill-opacity=\"{op:.2}\" font-family=\"Segoe UI, sans-serif\" font-size=\"{font_size:.1}\">{}</text>",
                        xml_escape(line)
                    );
                }
            }
            BoardElementKind::Stroke { .. } => {}
        }
    }
    svg.push_str("</svg>\n");
    svg
}

fn hex_to_sk_color(hex: &str, alpha: f32) -> SkColor {
    let (r, g, b) = style::parse_hex(hex).unwrap_or((0x25, 0x63, 0xeb));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "alpha clamped to 0.0..=1.0 mapped to 0..=255"
    )]
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    SkColor::from_rgba8(r, g, b, a)
}

fn sk_stroke(width: f32, style: BoardStrokeStyle) -> SkStroke {
    let dash = match style {
        BoardStrokeStyle::Solid => None,
        BoardStrokeStyle::Dashed => StrokeDash::new(vec![width * 3.0, width * 2.2], 0.0),
        BoardStrokeStyle::Dotted => StrokeDash::new(vec![0.5, width * 2.3], 0.0),
    };
    SkStroke {
        width: width.max(1.0),
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        dash,
        ..SkStroke::default()
    }
}

fn load_system_font_bytes() -> Option<Vec<u8>> {
    for path in [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            return Some(bytes);
        }
    }
    None
}

fn blend_pixel(pixmap: &mut Pixmap, px: i32, py: i32, rgb: (u8, u8, u8), cov: f32) {
    if px < 0 || py < 0 {
        return;
    }
    let Ok(ux) = u32::try_from(px) else {
        return;
    };
    let Ok(uy) = u32::try_from(py) else {
        return;
    };
    if ux >= pixmap.width() || uy >= pixmap.height() {
        return;
    }
    let a = cov.clamp(0.0, 1.0);
    if a <= 0.004 {
        return;
    }
    let idx = ((uy as usize) * (pixmap.width() as usize) + (ux as usize)) * 4;
    let data = pixmap.data_mut();
    if idx + 3 >= data.len() {
        return;
    }
    let inv = 1.0 - a;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "blended premultiplied RGBA channel clamped to 0..=255"
    )]
    {
        data[idx] = (f32::from(rgb.0) * a + f32::from(data[idx]) * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
        data[idx + 1] = (f32::from(rgb.1) * a + f32::from(data[idx + 1]) * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
        data[idx + 2] = (f32::from(rgb.2) * a + f32::from(data[idx + 2]) * inv)
            .round()
            .clamp(0.0, 255.0) as u8;
        data[idx + 3] = 255;
    }
}

struct TextDrawSpec<'a> {
    content: &'a str,
    x: f32,
    y: f32,
    font_size: f32,
    rgb: (u8, u8, u8),
    opacity: f32,
}

fn draw_text_on_pixmap(pixmap: &mut Pixmap, font: &FontRef<'_>, spec: &TextDrawSpec<'_>) {
    let scale = PxScale::from(spec.font_size.max(8.0));
    let scaled = font.as_scaled(scale);
    let mut line_y = spec.y + scaled.ascent();
    for line in spec.content.lines() {
        let mut cursor_x = spec.x;
        let mut prev_glyph = None;
        for ch in line.chars() {
            let gid = font.glyph_id(ch);
            if let Some(prev) = prev_glyph {
                cursor_x += scaled.kern(prev, gid);
            }
            let glyph = gid.with_scale_and_position(scale, ab_glyph::point(cursor_x, line_y));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, cov| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_possible_wrap,
                        reason = "rasterized glyph offset fits well inside PNG pixmap bounds"
                    )]
                    let px = bounds.min.x.floor() as i32 + gx as i32;
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_possible_wrap,
                        reason = "rasterized glyph offset fits well inside PNG pixmap bounds"
                    )]
                    let py = bounds.min.y.floor() as i32 + gy as i32;
                    blend_pixel(pixmap, px, py, spec.rgb, cov * spec.opacity);
                });
            }
            cursor_x += scaled.h_advance(gid);
            prev_glyph = Some(gid);
        }
        line_y += scaled.height() + scaled.line_gap();
    }
}

fn path_from_points(points: &[BoardPoint], close: bool) -> Option<tiny_skia::Path> {
    let first = points.first()?;
    let mut pb = PathBuilder::new();
    pb.move_to(first.x, first.y);
    for p in &points[1..] {
        pb.line_to(p.x, p.y);
    }
    if close {
        pb.close();
    }
    pb.finish()
}

fn build_rounded_rect_path(
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    radius: f32,
) -> Option<tiny_skia::Path> {
    let rr = radius.min(width * 0.5).min(height * 0.5).max(0.0);
    if rr <= 0.5 {
        return tiny_skia::Rect::from_xywh(x, y, width.max(1.0), height.max(1.0))
            .map(PathBuilder::from_rect);
    }
    let ctrl = 0.552_284_8 * rr;
    let mut pb = PathBuilder::new();
    pb.move_to(x + rr, y);
    pb.line_to(x + width - rr, y);
    pb.cubic_to(
        x + width - rr + ctrl,
        y,
        x + width,
        y + rr - ctrl,
        x + width,
        y + rr,
    );
    pb.line_to(x + width, y + height - rr);
    pb.cubic_to(
        x + width,
        y + height - rr + ctrl,
        x + width - rr + ctrl,
        y + height,
        x + width - rr,
        y + height,
    );
    pb.line_to(x + rr, y + height);
    pb.cubic_to(
        x + rr - ctrl,
        y + height,
        x,
        y + height - rr + ctrl,
        x,
        y + height - rr,
    );
    pb.line_to(x, y + rr);
    pb.cubic_to(x, y + rr - ctrl, x + rr - ctrl, y, x + rr, y);
    pb.close();
    pb.finish()
}

/// Renders the whiteboard to an anti-aliased PNG byte buffer (`tiny-skia` + `ab_glyph`).
#[expect(
    clippy::too_many_lines,
    reason = "complete anti-aliased PNG rasterizer for all whiteboard shapes, dashes, roughness, and text"
)]
pub(crate) fn export_whiteboard_png(
    elements: &[BoardElementDto],
    is_light: bool,
) -> Result<Vec<u8>, String> {
    let (vx, vy, vw, vh) = compute_viewbox(elements);
    let max_dim = 2048.0_f32;
    let scale = (max_dim / vw.max(vh)).clamp(0.5, 2.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "scaled canvas dimensions clamped to valid PNG bounds"
    )]
    let px_w = ((vw * scale).ceil() as u32).clamp(240, 2048);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "scaled canvas dimensions clamped to valid PNG bounds"
    )]
    let px_h = ((vh * scale).ceil() as u32).clamp(160, 2048);

    let mut pixmap =
        Pixmap::new(px_w, px_h).ok_or_else(|| "не удалось создать буфер PNG".to_owned())?;
    let bg = if is_light {
        SkColor::from_rgba8(0xf8, 0xfa, 0xfc, 255)
    } else {
        SkColor::from_rgba8(0x13, 0x17, 0x20, 255)
    };
    pixmap.fill(bg);
    let tf = Transform::from_translate(-vx, -vy).post_scale(scale, scale);

    let mut sorted: Vec<&BoardElementDto> = elements.iter().collect();
    sorted.sort_by_key(|el| (el.z_index, el.id));

    let font_bytes = load_system_font_bytes();
    let font_ref = font_bytes
        .as_deref()
        .and_then(|b| FontRef::try_from_slice(b).ok());

    for el in sorted {
        let op = el.opacity.clamp(0.1, 1.0);
        let mut paint = Paint::default();
        paint.set_color(hex_to_sk_color(&el.color, op));
        paint.anti_alias = true;
        let stroke = sk_stroke(el.stroke_width, el.stroke_style);
        let fill_paint = effective_fill_hex(el).map(|hex| {
            let mut fp = Paint::default();
            fp.set_color(hex_to_sk_color(hex, op * 0.35));
            fp.anti_alias = true;
            fp
        });
        let seed = element_seed(el);

        match &el.kind {
            BoardElementKind::Stroke { points } => {
                if let Some(path) = path_from_points(points, false) {
                    pixmap.stroke_path(&path, &paint, &stroke, tf, None);
                }
            }
            BoardElementKind::Line { start, end } => {
                let pts = rough_segment_points(*start, *end, el.roughness, seed, 11);
                if let Some(path) = path_from_points(&pts, false) {
                    pixmap.stroke_path(&path, &paint, &stroke, tf, None);
                }
            }
            BoardElementKind::Arrow { start, end } => {
                let pts = rough_segment_points(*start, *end, el.roughness, seed, 17);
                if let Some(path) = path_from_points(&pts, false) {
                    pixmap.stroke_path(&path, &paint, &stroke, tf, None);
                }
                if let Some((l, r)) = arrow_head_points(*start, *end, el.stroke_width)
                    && let Some(hpath) = path_from_points(&[l, *end, r], false)
                {
                    pixmap.stroke_path(
                        &hpath,
                        &paint,
                        &sk_stroke(el.stroke_width, BoardStrokeStyle::Solid),
                        tf,
                        None,
                    );
                }
            }
            BoardElementKind::Rect {
                x,
                y,
                width,
                height,
                ..
            } => {
                let (rx, ry, rw, rh) = normalize_rect(*x, *y, *width, *height);
                if let Some(path) =
                    build_rounded_rect_path(rx, ry, rw, rh, if el.rounded { 8.0 } else { 0.0 })
                {
                    if let Some(fp) = &fill_paint {
                        pixmap.fill_path(&path, fp, FillRule::Winding, tf, None);
                    }
                    pixmap.stroke_path(&path, &paint, &stroke, tf, None);
                }
            }
            BoardElementKind::Diamond {
                x,
                y,
                width,
                height,
            } => {
                let v = diamond_vertices(*x, *y, *width, *height);
                if let Some(path) = path_from_points(&v, true) {
                    if let Some(fp) = &fill_paint {
                        pixmap.fill_path(&path, fp, FillRule::Winding, tf, None);
                    }
                    pixmap.stroke_path(&path, &paint, &stroke, tf, None);
                }
            }
            BoardElementKind::Ellipse {
                x,
                y,
                width,
                height,
                ..
            } => {
                let pts = ellipse_ring_points(*x, *y, *width, *height, el.roughness, seed, 23);
                if let Some(path) = path_from_points(&pts, true) {
                    if let Some(fp) = &fill_paint {
                        pixmap.fill_path(&path, fp, FillRule::Winding, tf, None);
                    }
                    pixmap.stroke_path(&path, &paint, &stroke, tf, None);
                }
            }
            BoardElementKind::Text {
                x,
                y,
                text: body,
                font_size,
            } => {
                if let Some(font) = &font_ref {
                    let rgb = style::parse_hex(&el.color).unwrap_or((0x25, 0x63, 0xeb));
                    draw_text_on_pixmap(
                        &mut pixmap,
                        font,
                        &TextDrawSpec {
                            content: body,
                            x: (x - vx) * scale,
                            y: (y - vy) * scale,
                            font_size: font_size * scale,
                            rgb,
                            opacity: op,
                        },
                    );
                }
            }
        }
    }

    pixmap
        .encode_png()
        .map_err(|e| format!("PNG encode failed: {e}"))
}
