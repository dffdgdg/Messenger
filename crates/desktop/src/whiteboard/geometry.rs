use iced::{Color, Point, Rectangle, Vector};
use messenger_protocol::call::{BoardElementDto, BoardElementKind, BoardPoint};

use super::state::MIN_ZOOM;
use crate::style;
use crate::whiteboard_export::{
    diamond_vertices, effective_fill_hex, element_bbox, normalize_rect,
};

pub(super) fn parse_hex_color(raw: &str) -> Color {
    style::parse_hex(raw).map_or(Color::from_rgb8(0x25, 0x63, 0xeb), |(r, g, b)| {
        Color::from_rgb8(r, g, b)
    })
}

pub(super) fn world_to_screen(p: BoardPoint, pan: Vector, zoom: f32) -> Point {
    Point::new(p.x * zoom + pan.x, p.y * zoom + pan.y)
}

pub(super) fn screen_to_world(p: Point, bounds: Rectangle, pan: Vector, zoom: f32) -> BoardPoint {
    let z = zoom.max(MIN_ZOOM);
    BoardPoint {
        x: (p.x - bounds.x - pan.x) / z,
        y: (p.y - bounds.y - pan.y) / z,
    }
}

fn dist_to_segment(p: BoardPoint, a: BoardPoint, b: BoardPoint) -> f32 {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len_sq = dx * dx + dy * dy;
    if len_sq <= f32::EPSILON {
        return (p.x - a.x).hypot(p.y - a.y);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / len_sq).clamp(0.0, 1.0);
    (p.x - (a.x + t * dx)).hypot(p.y - (a.y + t * dy))
}

pub(super) fn hit_test_element(el: &BoardElementDto, p: BoardPoint, zoom: f32) -> bool {
    let tol = (el.stroke_width * 0.6 + 8.0) / zoom.max(MIN_ZOOM);
    let filled = effective_fill_hex(el).is_some();
    match &el.kind {
        BoardElementKind::Stroke { points } => {
            if points.len() == 1 {
                return (p.x - points[0].x).hypot(p.y - points[0].y) <= tol;
            }
            points
                .windows(2)
                .any(|w| dist_to_segment(p, w[0], w[1]) <= tol)
        }
        BoardElementKind::Line { start, end } | BoardElementKind::Arrow { start, end } => {
            dist_to_segment(p, *start, *end) <= tol
        }
        BoardElementKind::Rect {
            x,
            y,
            width,
            height,
            ..
        } => {
            let (rx, ry, rw, rh) = normalize_rect(*x, *y, *width, *height);
            let inside =
                p.x >= rx - tol && p.x <= rx + rw + tol && p.y >= ry - tol && p.y <= ry + rh + tol;
            if !inside {
                return false;
            }
            if filled || rw < tol * 2.0 || rh < tol * 2.0 {
                return true;
            }
            p.x <= rx + tol || p.x >= rx + rw - tol || p.y <= ry + tol || p.y >= ry + rh - tol
        }
        BoardElementKind::Diamond {
            x,
            y,
            width,
            height,
        } => {
            let v = diamond_vertices(*x, *y, *width, *height);
            if filled && let Some((rx, ry, x1, y1)) = element_bbox(el) {
                let cx = f32::midpoint(rx, x1);
                let cy = f32::midpoint(ry, y1);
                let hw = ((x1 - rx) * 0.5).max(1.0);
                let hh = ((y1 - ry) * 0.5).max(1.0);
                if (p.x - cx).abs() / hw + (p.y - cy).abs() / hh <= 1.08 {
                    return true;
                }
            }
            (0..4).any(|i| dist_to_segment(p, v[i], v[(i + 1) % 4]) <= tol)
        }
        BoardElementKind::Ellipse {
            x,
            y,
            width,
            height,
            ..
        } => {
            let (rx, ry, rw, rh) = normalize_rect(*x, *y, *width, *height);
            let a = (rw * 0.5).max(1.0);
            let b = (rh * 0.5).max(1.0);
            let d = ((p.x - (rx + a)) / a).hypot((p.y - (ry + b)) / b);
            let band = (tol / a.min(b)).clamp(0.12, 0.65);
            if filled {
                d <= 1.0 + band
            } else {
                (d - 1.0).abs() <= band
            }
        }
        BoardElementKind::Text { .. } => element_bbox(el).is_some_and(|(x0, y0, x1, y1)| {
            p.x >= x0 - tol && p.x <= x1 + tol && p.y >= y0 - tol && p.y <= y1 + tol
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResizeHandle {
    Nw,
    Ne,
    Sw,
    Se,
    Start,
    End,
}

pub(super) fn handles_for(el: &BoardElementDto) -> Vec<(ResizeHandle, BoardPoint)> {
    match &el.kind {
        BoardElementKind::Line { start, end } | BoardElementKind::Arrow { start, end } => {
            vec![(ResizeHandle::Start, *start), (ResizeHandle::End, *end)]
        }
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
            vec![
                (ResizeHandle::Nw, BoardPoint { x: rx, y: ry }),
                (ResizeHandle::Ne, BoardPoint { x: rx + rw, y: ry }),
                (ResizeHandle::Sw, BoardPoint { x: rx, y: ry + rh }),
                (
                    ResizeHandle::Se,
                    BoardPoint {
                        x: rx + rw,
                        y: ry + rh,
                    },
                ),
            ]
        }
        BoardElementKind::Stroke { .. } | BoardElementKind::Text { .. } => Vec::new(),
    }
}

pub(super) fn hit_test_handle(
    el: &BoardElementDto,
    world: BoardPoint,
    zoom: f32,
) -> Option<ResizeHandle> {
    let tol = 10.0 / zoom.max(MIN_ZOOM);
    handles_for(el)
        .into_iter()
        .find(|(_, pt)| (world.x - pt.x).hypot(world.y - pt.y) <= tol)
        .map(|(h, _)| h)
}

pub(super) fn apply_resize(
    orig: &BoardElementDto,
    handle: ResizeHandle,
    world: BoardPoint,
) -> BoardElementDto {
    let mut out = orig.clone();
    match (&orig.kind, &mut out.kind) {
        (
            BoardElementKind::Line { .. } | BoardElementKind::Arrow { .. },
            BoardElementKind::Line { start, end } | BoardElementKind::Arrow { start, end },
        ) => match handle {
            ResizeHandle::Start => *start = world,
            ResizeHandle::End => *end = world,
            _ => {}
        },
        (
            BoardElementKind::Rect {
                x: ox,
                y: oy,
                width: ow,
                height: oh,
                ..
            }
            | BoardElementKind::Diamond {
                x: ox,
                y: oy,
                width: ow,
                height: oh,
            }
            | BoardElementKind::Ellipse {
                x: ox,
                y: oy,
                width: ow,
                height: oh,
                ..
            },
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
            },
        ) => {
            let (rx, ry, rw, rh) = normalize_rect(*ox, *oy, *ow, *oh);
            let (x0, y0, x1, y1) = match handle {
                ResizeHandle::Nw => (world.x, world.y, rx + rw, ry + rh),
                ResizeHandle::Ne => (rx, world.y, world.x, ry + rh),
                ResizeHandle::Sw => (world.x, ry, rx + rw, world.y),
                ResizeHandle::Se => (rx, ry, world.x, world.y),
                _ => (rx, ry, rx + rw, ry + rh),
            };
            let (nx, ny, nw, nh) = normalize_rect(x0, y0, x1 - x0, y1 - y0);
            *x = nx;
            *y = ny;
            *width = nw.max(4.0);
            *height = nh.max(4.0);
        }
        _ => {}
    }
    out
}

pub(crate) fn translate_element(el: &mut BoardElementDto, dx: f32, dy: f32) {
    match &mut el.kind {
        BoardElementKind::Stroke { points } => {
            for p in points {
                p.x += dx;
                p.y += dy;
            }
        }
        BoardElementKind::Line { start, end } | BoardElementKind::Arrow { start, end } => {
            start.x += dx;
            start.y += dy;
            end.x += dx;
            end.y += dy;
        }
        BoardElementKind::Rect { x, y, .. }
        | BoardElementKind::Diamond { x, y, .. }
        | BoardElementKind::Ellipse { x, y, .. }
        | BoardElementKind::Text { x, y, .. } => {
            *x += dx;
            *y += dy;
        }
    }
}
