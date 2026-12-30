use iced::widget::canvas::{self, Frame, Geometry, LineDash, Path, Stroke, Text as CanvasText};
use iced::{Color, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};
use messenger_protocol::call::{
    BoardElementDto, BoardElementKind, BoardOpDto, BoardPoint, BoardStrokeStyle,
};
use messenger_protocol::ids::UserId;
use uuid::Uuid;

use super::geometry::{
    ResizeHandle, apply_resize, handles_for, hit_test_element, hit_test_handle, parse_hex_color,
    screen_to_world, translate_element, world_to_screen,
};
use super::state::{
    BoardTool, HANDLE_RADIUS, MAX_STROKE_POINTS, MAX_ZOOM, MIN_ZOOM, WhiteboardState,
};
use crate::actions::Action;
use crate::format;
use crate::style::{self, Palette};
use crate::whiteboard_export::{
    arrow_head_points, diamond_vertices, effective_fill_hex, element_bbox, element_seed,
    ellipse_ring_points, normalize_rect, rough_segment_points,
};

#[derive(Debug, Default)]
enum DragMode {
    #[default]
    Idle,
    Panning {
        last_screen: Point,
    },
    Drawing {
        element: BoardElementDto,
        start: BoardPoint,
    },
    Moving {
        original: BoardElementDto,
        current: BoardElementDto,
        start: BoardPoint,
    },
    Resizing {
        original: BoardElementDto,
        current: BoardElementDto,
        handle: ResizeHandle,
    },
    Erasing {
        last_erased: Option<Uuid>,
    },
}

#[derive(Debug, Default)]
pub(super) struct CanvasInteraction {
    mode: DragMode,
    hovered_id: Option<Uuid>,
}

pub(super) struct WhiteboardCanvas<'a> {
    pub(super) state: &'a WhiteboardState,
    pub(super) user_id: UserId,
    pub(super) pal: Palette,
    pub(super) cursors: Vec<(String, Color, BoardPoint)>,
}

impl WhiteboardCanvas<'_> {
    fn build_element_from_drag(
        start: BoardPoint,
        cur: BoardPoint,
        base: &BoardElementDto,
    ) -> BoardElementDto {
        let mut next = base.clone();
        match &mut next.kind {
            BoardElementKind::Stroke { points } => {
                if points.len() < MAX_STROKE_POINTS {
                    let far = points
                        .last()
                        .is_none_or(|last| (cur.x - last.x).hypot(cur.y - last.y) >= 2.2);
                    if far {
                        points.push(cur);
                    }
                }
            }
            BoardElementKind::Line { start: s, end }
            | BoardElementKind::Arrow { start: s, end } => {
                *s = start;
                *end = cur;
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
                let (rx, ry, rw, rh) =
                    normalize_rect(start.x, start.y, cur.x - start.x, cur.y - start.y);
                *x = rx;
                *y = ry;
                *width = rw;
                *height = rh;
            }
            BoardElementKind::Text { .. } => {}
        }
        next
    }

    fn new_element(&self, start: BoardPoint) -> Option<BoardElementDto> {
        let kind = match self.state.tool {
            BoardTool::Pencil => BoardElementKind::Stroke {
                points: vec![start],
            },
            BoardTool::Line => BoardElementKind::Line { start, end: start },
            BoardTool::Arrow => BoardElementKind::Arrow { start, end: start },
            BoardTool::Rect => BoardElementKind::Rect {
                x: start.x,
                y: start.y,
                width: 0.0,
                height: 0.0,
                filled: self.state.fill_color.is_some(),
            },
            BoardTool::Diamond => BoardElementKind::Diamond {
                x: start.x,
                y: start.y,
                width: 0.0,
                height: 0.0,
            },
            BoardTool::Ellipse => BoardElementKind::Ellipse {
                x: start.x,
                y: start.y,
                width: 0.0,
                height: 0.0,
                filled: self.state.fill_color.is_some(),
            },
            BoardTool::Hand | BoardTool::Select | BoardTool::Text | BoardTool::Eraser => {
                return None;
            }
        };
        Some(BoardElementDto {
            id: Uuid::new_v4(),
            author_id: self.user_id,
            version: 1,
            color: self.state.color.clone(),
            stroke_width: self.state.stroke_width,
            fill_color: self.state.fill_color.clone(),
            stroke_style: self.state.stroke_style,
            roughness: self.state.roughness,
            rounded: self.state.rounded,
            opacity: self.state.opacity,
            z_index: self.state.next_z_index(),
            kind,
        })
    }
}

pub(super) fn make_stroke(color: Color, width: f32, style: BoardStrokeStyle) -> Stroke<'static> {
    let mut s = Stroke::default()
        .with_color(color)
        .with_width(width)
        .with_line_cap(canvas::LineCap::Round)
        .with_line_join(canvas::LineJoin::Round);
    match style {
        BoardStrokeStyle::Solid => {}
        BoardStrokeStyle::Dashed => {
            s.line_dash = LineDash {
                segments: &[10.0, 7.0],
                offset: 0,
            };
        }
        BoardStrokeStyle::Dotted => {
            s.line_dash = LineDash {
                segments: &[1.5, 6.5],
                offset: 0,
            };
        }
    }
    s
}

fn stroke_world_polyline(
    frame: &mut Frame,
    points: &[BoardPoint],
    pan: Vector,
    zoom: f32,
    stroke: Stroke<'static>,
    close: bool,
) {
    if points.len() < 2 {
        return;
    }
    let path = Path::new(|b| {
        b.move_to(world_to_screen(points[0], pan, zoom));
        for &p in &points[1..] {
            b.line_to(world_to_screen(p, pan, zoom));
        }
        if close {
            b.close();
        }
    });
    frame.stroke(&path, stroke);
}

#[expect(
    clippy::too_many_lines,
    reason = "exhaustive canvas renderer supporting hand-drawn jitter, dash styles, diamonds, fills, opacity, and resize handles"
)]
fn draw_element(
    frame: &mut Frame,
    el: &BoardElementDto,
    pan: Vector,
    zoom: f32,
    selected: bool,
    hovered: bool,
) {
    let op = el.opacity.clamp(0.1, 1.0);
    let color = Color {
        a: op,
        ..parse_hex_color(&el.color)
    };
    let width = (el.stroke_width * zoom).max(1.0);
    let stroke = make_stroke(color, width, el.stroke_style);
    let fill_col = effective_fill_hex(el).map(|hex| Color {
        a: op * 0.35,
        ..parse_hex_color(hex)
    });
    let seed = element_seed(el);

    match &el.kind {
        BoardElementKind::Stroke { points } => {
            if points.len() == 1 {
                frame.fill(
                    &Path::circle(world_to_screen(points[0], pan, zoom), width * 0.5),
                    color,
                );
            } else {
                stroke_world_polyline(frame, points, pan, zoom, stroke, false);
            }
        }
        BoardElementKind::Line { start, end } => {
            let pts = rough_segment_points(*start, *end, el.roughness, seed, 11);
            stroke_world_polyline(frame, &pts, pan, zoom, stroke, false);
        }
        BoardElementKind::Arrow { start, end } => {
            let pts = rough_segment_points(*start, *end, el.roughness, seed, 17);
            stroke_world_polyline(frame, &pts, pan, zoom, stroke, false);
            if let Some((l, r)) = arrow_head_points(*start, *end, el.stroke_width) {
                let head_stroke = make_stroke(color, width, BoardStrokeStyle::Solid);
                stroke_world_polyline(frame, &[l, *end, r], pan, zoom, head_stroke, false);
            }
        }
        BoardElementKind::Rect {
            x,
            y,
            width: rw,
            height: rh,
            ..
        } => {
            let (rx, ry, aw, ah) = normalize_rect(*x, *y, *rw, *rh);
            let tl = world_to_screen(BoardPoint { x: rx, y: ry }, pan, zoom);
            let radius = if el.rounded {
                (8.0 * zoom).clamp(2.0, 14.0)
            } else {
                0.0
            };
            let base = Path::rounded_rectangle(
                tl,
                Size::new((aw * zoom).max(1.0), (ah * zoom).max(1.0)),
                radius.into(),
            );
            if let Some(fc) = fill_col {
                frame.fill(&base, fc);
            }
            if el.roughness == 0 {
                frame.stroke(&base, stroke);
            } else {
                let corners = [
                    BoardPoint { x: rx, y: ry },
                    BoardPoint { x: rx + aw, y: ry },
                    BoardPoint {
                        x: rx + aw,
                        y: ry + ah,
                    },
                    BoardPoint { x: rx, y: ry + ah },
                ];
                for i in 0..4 {
                    let seg = rough_segment_points(
                        corners[i],
                        corners[(i + 1) % 4],
                        el.roughness,
                        seed,
                        31 + i as u64,
                    );
                    stroke_world_polyline(frame, &seg, pan, zoom, stroke, false);
                }
            }
        }
        BoardElementKind::Diamond {
            x,
            y,
            width: rw,
            height: rh,
        } => {
            let v = diamond_vertices(*x, *y, *rw, *rh);
            if let Some(fc) = fill_col {
                let fill_path = Path::new(|b| {
                    b.move_to(world_to_screen(v[0], pan, zoom));
                    for pt in &v[1..] {
                        b.line_to(world_to_screen(*pt, pan, zoom));
                    }
                    b.close();
                });
                frame.fill(&fill_path, fc);
            }
            if el.roughness == 0 {
                stroke_world_polyline(frame, &v, pan, zoom, stroke, true);
            } else {
                for i in 0..4 {
                    let seg = rough_segment_points(
                        v[i],
                        v[(i + 1) % 4],
                        el.roughness,
                        seed,
                        41 + i as u64,
                    );
                    stroke_world_polyline(frame, &seg, pan, zoom, stroke, false);
                }
            }
        }
        BoardElementKind::Ellipse {
            x,
            y,
            width: rw,
            height: rh,
            ..
        } => {
            let pts = ellipse_ring_points(*x, *y, *rw, *rh, el.roughness, seed, 23);
            if let Some(fc) = fill_col {
                let fill_path = Path::new(|b| {
                    b.move_to(world_to_screen(pts[0], pan, zoom));
                    for pt in &pts[1..] {
                        b.line_to(world_to_screen(*pt, pan, zoom));
                    }
                    b.close();
                });
                frame.fill(&fill_path, fc);
            }
            stroke_world_polyline(frame, &pts, pan, zoom, stroke, true);
        }
        BoardElementKind::Text {
            x,
            y,
            text: body,
            font_size,
        } => {
            let sz = (font_size * zoom).clamp(8.0, 96.0);
            for (i, line) in body.lines().enumerate() {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "bounded text line index for vertical offset"
                )]
                let pos = world_to_screen(
                    BoardPoint {
                        x: *x,
                        y: *y + (i as f32) * font_size * 1.32,
                    },
                    pan,
                    zoom,
                );
                frame.fill_text(CanvasText {
                    content: line.to_owned(),
                    position: pos,
                    color,
                    size: sz.into(),
                    font: style::APP_FONT,
                    ..CanvasText::default()
                });
            }
        }
    }

    if (selected || hovered)
        && let Some((x0, y0, x1, y1)) = element_bbox(el)
    {
        let accent = Color::from_rgb8(0x25, 0x63, 0xeb);
        if selected
            && !matches!(
                el.kind,
                BoardElementKind::Line { .. } | BoardElementKind::Arrow { .. }
            )
        {
            let tl = world_to_screen(
                BoardPoint {
                    x: x0 - 6.0,
                    y: y0 - 6.0,
                },
                pan,
                zoom,
            );
            let br = world_to_screen(
                BoardPoint {
                    x: x1 + 6.0,
                    y: y1 + 6.0,
                },
                pan,
                zoom,
            );
            frame.stroke(
                &Path::rounded_rectangle(
                    tl,
                    Size::new((br.x - tl.x).max(4.0), (br.y - tl.y).max(4.0)),
                    3.0.into(),
                ),
                Stroke::default().with_color(accent).with_width(1.5),
            );
        } else if hovered {
            let tl = world_to_screen(
                BoardPoint {
                    x: x0 - 5.0,
                    y: y0 - 5.0,
                },
                pan,
                zoom,
            );
            let br = world_to_screen(
                BoardPoint {
                    x: x1 + 5.0,
                    y: y1 + 5.0,
                },
                pan,
                zoom,
            );
            frame.stroke(
                &Path::rounded_rectangle(
                    tl,
                    Size::new((br.x - tl.x).max(4.0), (br.y - tl.y).max(4.0)),
                    3.0.into(),
                ),
                Stroke::default()
                    .with_color(Color { a: 0.45, ..accent })
                    .with_width(1.2),
            );
        }

        if selected {
            for (_, hpt) in handles_for(el) {
                let sp = world_to_screen(hpt, pan, zoom);
                let dot = Path::circle(sp, HANDLE_RADIUS);
                frame.fill(&dot, Color::WHITE);
                frame.stroke(&dot, Stroke::default().with_color(accent).with_width(1.8));
            }
        }
    }
}

fn draw_grid(frame: &mut Frame, bounds: Rectangle, pan: Vector, zoom: f32, is_light: bool) {
    let spacing = 28.0 * zoom;
    if spacing < 10.0 {
        return;
    }
    let dot_col = if is_light {
        Color::from_rgba(0.06, 0.09, 0.16, 0.10)
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.08)
    };
    let start_x = pan.x.rem_euclid(spacing);
    let start_y = pan.y.rem_euclid(spacing);
    let r = (1.15 * zoom.clamp(0.7, 1.3)).max(0.8);
    let mut y = start_y;
    while y < bounds.height {
        let mut x = start_x;
        while x < bounds.width {
            frame.fill(&Path::circle(Point::new(x, y), r), dot_col);
            x += spacing;
        }
        y += spacing;
    }
}

impl canvas::Program<Action> for WhiteboardCanvas<'_> {
    type State = CanvasInteraction;

    #[expect(
        clippy::too_many_lines,
        reason = "handles draw, select, resize handles, erase, pan, and wheel zoom cleanly"
    )]
    fn update(
        &self,
        state: &mut CanvasInteraction,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Action>> {
        let pan = Vector::new(self.state.pan_x, self.state.pan_y);
        let zoom = self.state.zoom;

        match event {
            canvas::Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let pos = cursor.position_over(bounds)?;
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / 32.0,
                };
                if dy.abs() < f32::EPSILON {
                    return None;
                }
                let factor = if dy > 0.0 { 1.12 } else { 1.0 / 1.12 };
                let new_zoom = (zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
                let anchor = screen_to_world(pos, bounds, pan, zoom);
                return Some(
                    canvas::Action::publish(Action::BoardViewportChanged {
                        pan_x: (pos.x - bounds.x) - anchor.x * new_zoom,
                        pan_y: (pos.y - bounds.y) - anchor.y * new_zoom,
                        zoom: new_zoom,
                    })
                    .and_capture(),
                );
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle)) => {
                let pos = cursor.position_over(bounds)?;
                state.mode = DragMode::Panning { last_screen: pos };
                return Some(canvas::Action::capture());
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle)) => {
                if matches!(state.mode, DragMode::Panning { .. }) {
                    state.mode = DragMode::Idle;
                    return Some(canvas::Action::capture());
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let pos = cursor.position_over(bounds)?;
                let world = screen_to_world(pos, bounds, pan, zoom);
                match self.state.tool {
                    BoardTool::Hand => {
                        state.mode = DragMode::Panning { last_screen: pos };
                        return Some(canvas::Action::capture());
                    }
                    BoardTool::Text => {
                        return Some(
                            canvas::Action::publish(Action::BoardTextAnchor(world)).and_capture(),
                        );
                    }
                    BoardTool::Eraser => {
                        let hit = self
                            .state
                            .elements
                            .iter()
                            .rev()
                            .find(|el| hit_test_element(el, world, zoom))
                            .map(|el| el.id);
                        state.mode = DragMode::Erasing { last_erased: hit };
                        if let Some(id) = hit {
                            return Some(
                                canvas::Action::publish(Action::BoardCommitOp(
                                    BoardOpDto::Delete { element_id: id },
                                ))
                                .and_capture(),
                            );
                        }
                        return Some(canvas::Action::capture());
                    }
                    BoardTool::Select => {
                        if let Some(sel) = self.state.selected_element()
                            && let Some(handle) = hit_test_handle(sel, world, zoom)
                        {
                            state.mode = DragMode::Resizing {
                                original: sel.clone(),
                                current: sel.clone(),
                                handle,
                            };
                            return Some(canvas::Action::capture());
                        }
                        if let Some(hit) = self
                            .state
                            .elements
                            .iter()
                            .rev()
                            .find(|el| hit_test_element(el, world, zoom))
                        {
                            let hid = hit.id;
                            state.hovered_id = Some(hid);
                            state.mode = DragMode::Moving {
                                original: hit.clone(),
                                current: hit.clone(),
                                start: world,
                            };
                            return Some(
                                canvas::Action::publish(Action::BoardSelectElement(Some(hid)))
                                    .and_capture(),
                            );
                        }
                        state.hovered_id = None;
                        state.mode = DragMode::Panning { last_screen: pos };
                        return Some(
                            canvas::Action::publish(Action::BoardSelectElement(None)).and_capture(),
                        );
                    }
                    _ => {
                        if let Some(element) = self.new_element(world) {
                            state.mode = DragMode::Drawing {
                                element,
                                start: world,
                            };
                            return Some(canvas::Action::capture());
                        }
                    }
                }
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let world = screen_to_world(*position, bounds, pan, zoom);
                match &mut state.mode {
                    DragMode::Panning { last_screen } => {
                        let dx = position.x - last_screen.x;
                        let dy = position.y - last_screen.y;
                        *last_screen = *position;
                        return Some(
                            canvas::Action::publish(Action::BoardViewportChanged {
                                pan_x: pan.x + dx,
                                pan_y: pan.y + dy,
                                zoom,
                            })
                            .and_capture(),
                        );
                    }
                    DragMode::Drawing { element, start } => {
                        *element = Self::build_element_from_drag(*start, world, element);
                        return Some(
                            canvas::Action::publish(Action::BoardCursorMoved(world)).and_capture(),
                        );
                    }
                    DragMode::Moving {
                        original,
                        current,
                        start,
                    } => {
                        let mut moved = original.clone();
                        translate_element(&mut moved, world.x - start.x, world.y - start.y);
                        *current = moved;
                        return Some(
                            canvas::Action::publish(Action::BoardCursorMoved(world)).and_capture(),
                        );
                    }
                    DragMode::Resizing {
                        original,
                        current,
                        handle,
                    } => {
                        *current = apply_resize(original, *handle, world);
                        return Some(
                            canvas::Action::publish(Action::BoardCursorMoved(world)).and_capture(),
                        );
                    }
                    DragMode::Erasing { last_erased } => {
                        let hit = self
                            .state
                            .elements
                            .iter()
                            .rev()
                            .find(|el| hit_test_element(el, world, zoom))
                            .map(|el| el.id);
                        if let Some(id) = hit
                            && *last_erased != Some(id)
                        {
                            *last_erased = Some(id);
                            return Some(
                                canvas::Action::publish(Action::BoardCommitOp(
                                    BoardOpDto::Delete { element_id: id },
                                ))
                                .and_capture(),
                            );
                        }
                        return None;
                    }
                    DragMode::Idle => {
                        if cursor.is_over(bounds) {
                            if self.state.tool == BoardTool::Select {
                                state.hovered_id = self
                                    .state
                                    .elements
                                    .iter()
                                    .rev()
                                    .find(|el| hit_test_element(el, world, zoom))
                                    .map(|el| el.id);
                            }
                            return Some(canvas::Action::publish(Action::BoardCursorMoved(world)));
                        }
                    }
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                let prev = std::mem::take(&mut state.mode);
                match prev {
                    DragMode::Drawing { element, start } => {
                        let final_el = cursor.position().map_or(element.clone(), |pos| {
                            Self::build_element_from_drag(
                                start,
                                screen_to_world(pos, bounds, pan, zoom),
                                &element,
                            )
                        });
                        if element_is_meaningful(&final_el) {
                            return Some(
                                canvas::Action::publish(Action::BoardCommitOp(
                                    BoardOpDto::Upsert { element: final_el },
                                ))
                                .and_capture(),
                            );
                        }
                    }
                    DragMode::Moving {
                        original,
                        mut current,
                        ..
                    }
                    | DragMode::Resizing {
                        original,
                        mut current,
                        ..
                    } => {
                        if current.kind != original.kind {
                            current.version = original.version.saturating_add(1);
                            return Some(
                                canvas::Action::publish(Action::BoardCommitOp(
                                    BoardOpDto::Upsert { element: current },
                                ))
                                .and_capture(),
                            );
                        }
                    }
                    DragMode::Panning { .. } | DragMode::Erasing { .. } | DragMode::Idle => {}
                }
            }
            _ => {}
        }
        None
    }

    fn mouse_interaction(
        &self,
        state: &CanvasInteraction,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if matches!(
            state.mode,
            DragMode::Panning { .. } | DragMode::Moving { .. }
        ) {
            return mouse::Interaction::Grabbing;
        }
        if matches!(state.mode, DragMode::Resizing { .. }) {
            return mouse::Interaction::Crosshair;
        }
        if !cursor.is_over(bounds) {
            return mouse::Interaction::default();
        }
        match self.state.tool {
            BoardTool::Hand => mouse::Interaction::Grab,
            BoardTool::Select => {
                if let Some(pos) = cursor.position()
                    && let Some(sel) = self.state.selected_element()
                    && hit_test_handle(
                        sel,
                        screen_to_world(
                            pos,
                            bounds,
                            Vector::new(self.state.pan_x, self.state.pan_y),
                            self.state.zoom,
                        ),
                        self.state.zoom,
                    )
                    .is_some()
                {
                    mouse::Interaction::ResizingDiagonallyDown
                } else if state.hovered_id.is_some() {
                    mouse::Interaction::Grab
                } else {
                    mouse::Interaction::default()
                }
            }
            BoardTool::Text => mouse::Interaction::Text,
            BoardTool::Eraser => mouse::Interaction::Pointer,
            _ => mouse::Interaction::Crosshair,
        }
    }

    fn draw(
        &self,
        state: &CanvasInteraction,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let bg = if self.pal.is_light {
            Color::from_rgb8(0xf8, 0xfa, 0xfc)
        } else {
            Color::from_rgb8(0x13, 0x17, 0x20)
        };
        frame.fill(&Path::rectangle(Point::ORIGIN, bounds.size()), bg);

        let pan = Vector::new(self.state.pan_x, self.state.pan_y);
        let zoom = self.state.zoom;
        draw_grid(&mut frame, bounds, pan, zoom, self.pal.is_light);

        let active_override = match &state.mode {
            DragMode::Moving { current, .. } | DragMode::Resizing { current, .. } => Some(current),
            _ => None,
        };
        for el in &self.state.elements {
            let draw_el = active_override.filter(|m| m.id == el.id).unwrap_or(el);
            let is_sel = self.state.selected_id == Some(el.id);
            let is_hov =
                !is_sel && state.hovered_id == Some(el.id) && self.state.tool == BoardTool::Select;
            draw_element(&mut frame, draw_el, pan, zoom, is_sel, is_hov);
        }

        if let DragMode::Drawing { element, .. } = &state.mode {
            draw_element(&mut frame, element, pan, zoom, false, false);
        }

        for (name, col, pt) in &self.cursors {
            let sp = world_to_screen(*pt, pan, zoom);
            if sp.x < -40.0
                || sp.y < -40.0
                || sp.x > bounds.width + 40.0
                || sp.y > bounds.height + 40.0
            {
                continue;
            }
            let ptr = Path::new(|b| {
                b.move_to(sp);
                b.line_to(Point::new(sp.x + 11.0, sp.y + 4.0));
                b.line_to(Point::new(sp.x + 4.5, sp.y + 11.5));
                b.close();
            });
            frame.fill(&ptr, *col);
            #[expect(
                clippy::cast_precision_loss,
                reason = "cursor pill width estimate from display name length"
            )]
            let pill_w = (name.chars().count() as f32 * 6.8 + 12.0).clamp(32.0, 150.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(sp.x + 11.0, sp.y + 10.0),
                    Size::new(pill_w, 18.0),
                    9.0.into(),
                ),
                *col,
            );
            frame.fill_text(CanvasText {
                content: format::truncate_chars(name, 20),
                position: Point::new(sp.x + 17.0, sp.y + 12.5),
                color: Color::WHITE,
                size: 11.0.into(),
                font: style::APP_FONT,
                ..CanvasText::default()
            });
        }

        vec![frame.into_geometry()]
    }
}

fn element_is_meaningful(el: &BoardElementDto) -> bool {
    match &el.kind {
        BoardElementKind::Stroke { points } => !points.is_empty(),
        BoardElementKind::Line { start, end } | BoardElementKind::Arrow { start, end } => {
            (end.x - start.x).hypot(end.y - start.y) >= 2.0
        }
        BoardElementKind::Rect { width, height, .. }
        | BoardElementKind::Diamond { width, height, .. }
        | BoardElementKind::Ellipse { width, height, .. } => {
            width.abs() >= 2.0 || height.abs() >= 2.0
        }
        BoardElementKind::Text { text, .. } => !text.trim().is_empty(),
    }
}
