use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::widget::{button, column, container, row, slider, space, stack, text, text_input};
use iced::{
    Alignment, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    border, mouse,
};
use messenger_protocol::call::{BoardElementKind, BoardStrokeStyle};

use super::canvas_view::make_stroke;
use super::geometry::parse_hex_color;
use super::state::{BoardPropPatch, BoardTool, LayerMove};
use crate::Workspace;
use crate::actions::Action;
use crate::style::{self, Palette};
use crate::whiteboard_export::effective_fill_hex;

// --- Vector toolbar & property glyph canvases (100% font-independent) ---

struct ToolGlyph {
    tool: BoardTool,
    color: Color,
}

impl<M> canvas::Program<M> for ToolGlyph {
    type State = ();

    #[expect(
        clippy::too_many_lines,
        reason = "crisp geometric canvas icons for all 10 Excalidraw-style tools"
    )]
    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let st = Stroke::default()
            .with_color(self.color)
            .with_width(1.5)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);
        match self.tool {
            BoardTool::Hand => {
                let palm = Path::new(|b| {
                    b.move_to(Point::new(w * 0.30, h * 0.52));
                    b.line_to(Point::new(w * 0.30, h * 0.30));
                    b.move_to(Point::new(w * 0.44, h * 0.48));
                    b.line_to(Point::new(w * 0.44, h * 0.18));
                    b.move_to(Point::new(w * 0.58, h * 0.48));
                    b.line_to(Point::new(w * 0.58, h * 0.22));
                    b.move_to(Point::new(w * 0.72, h * 0.55));
                    b.line_to(Point::new(w * 0.72, h * 0.36));
                });
                f.stroke(&palm, st);
                let base = Path::rounded_rectangle(
                    Point::new(w * 0.25, h * 0.46),
                    Size::new(w * 0.52, h * 0.34),
                    (w * 0.14).into(),
                );
                f.stroke(&base, st);
            }
            BoardTool::Select => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.24, h * 0.18));
                    b.line_to(Point::new(w * 0.28, h * 0.78));
                    b.line_to(Point::new(w * 0.46, h * 0.58));
                    b.line_to(Point::new(w * 0.74, h * 0.62));
                    b.close();
                });
                f.stroke(&p, st);
            }
            BoardTool::Rect => {
                f.stroke(
                    &Path::rounded_rectangle(
                        Point::new(w * 0.18, h * 0.24),
                        Size::new(w * 0.64, h * 0.52),
                        2.5.into(),
                    ),
                    st,
                );
            }
            BoardTool::Diamond => {
                let d = Path::new(|b| {
                    b.move_to(Point::new(w * 0.50, h * 0.15));
                    b.line_to(Point::new(w * 0.85, h * 0.50));
                    b.line_to(Point::new(w * 0.50, h * 0.85));
                    b.line_to(Point::new(w * 0.15, h * 0.50));
                    b.close();
                });
                f.stroke(&d, st);
            }
            BoardTool::Ellipse => {
                f.stroke(&Path::circle(Point::new(w * 0.5, h * 0.5), w * 0.33), st);
            }
            BoardTool::Arrow => {
                f.stroke(
                    &Path::line(
                        Point::new(w * 0.20, h * 0.78),
                        Point::new(w * 0.80, h * 0.22),
                    ),
                    st,
                );
                let head = Path::new(|b| {
                    b.move_to(Point::new(w * 0.48, h * 0.22));
                    b.line_to(Point::new(w * 0.80, h * 0.22));
                    b.line_to(Point::new(w * 0.80, h * 0.54));
                });
                f.stroke(&head, st);
            }
            BoardTool::Line => {
                f.stroke(
                    &Path::line(
                        Point::new(w * 0.20, h * 0.78),
                        Point::new(w * 0.80, h * 0.22),
                    ),
                    st,
                );
            }
            BoardTool::Pencil => {
                let p = Path::new(|b| {
                    b.move_to(Point::new(w * 0.20, h * 0.80));
                    b.line_to(Point::new(w * 0.26, h * 0.62));
                    b.line_to(Point::new(w * 0.70, h * 0.18));
                    b.line_to(Point::new(w * 0.82, h * 0.30));
                    b.line_to(Point::new(w * 0.38, h * 0.74));
                    b.close();
                });
                f.stroke(&p, st);
            }
            BoardTool::Text => {
                let t = Path::new(|b| {
                    b.move_to(Point::new(w * 0.22, h * 0.24));
                    b.line_to(Point::new(w * 0.78, h * 0.24));
                    b.move_to(Point::new(w * 0.50, h * 0.24));
                    b.line_to(Point::new(w * 0.50, h * 0.80));
                    b.move_to(Point::new(w * 0.36, h * 0.80));
                    b.line_to(Point::new(w * 0.64, h * 0.80));
                });
                f.stroke(&t, st);
            }
            BoardTool::Eraser => {
                let e = Path::new(|b| {
                    b.move_to(Point::new(w * 0.22, h * 0.62));
                    b.line_to(Point::new(w * 0.58, h * 0.20));
                    b.line_to(Point::new(w * 0.84, h * 0.44));
                    b.line_to(Point::new(w * 0.48, h * 0.82));
                    b.close();
                });
                f.stroke(&e, st);
                f.stroke(
                    &Path::line(
                        Point::new(w * 0.40, h * 0.82),
                        Point::new(w * 0.82, h * 0.82),
                    ),
                    st,
                );
            }
        }
        vec![f.into_geometry()]
    }
}

fn tool_glyph<'a>(tool: BoardTool, size: f32, color: Color) -> Element<'a, Action> {
    Canvas::new(ToolGlyph { tool, color })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

struct LineSwatch {
    weight: f32,
    dash: BoardStrokeStyle,
    rough: u8,
    color: Color,
}

impl<M> canvas::Program<M> for LineSwatch {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        let cy = bounds.height * 0.5;
        let st = make_stroke(self.color, self.weight, self.dash);
        if self.rough == 0 {
            f.stroke(
                &Path::line(Point::new(4.0, cy), Point::new(bounds.width - 4.0, cy)),
                st,
            );
        } else {
            let amp = if self.rough == 1 { 2.2 } else { 4.2 };
            let p = Path::new(|b| {
                b.move_to(Point::new(4.0, cy));
                b.line_to(Point::new(bounds.width * 0.32, cy - amp));
                b.line_to(Point::new(bounds.width * 0.68, cy + amp));
                b.line_to(Point::new(bounds.width - 4.0, cy));
            });
            f.stroke(&p, st);
        }
        vec![f.into_geometry()]
    }
}

fn line_swatch<'a>(
    weight: f32,
    dash: BoardStrokeStyle,
    rough: u8,
    color: Color,
) -> Element<'a, Action> {
    Canvas::new(LineSwatch {
        weight,
        dash,
        rough,
        color,
    })
    .width(Length::Fixed(24.0))
    .height(Length::Fixed(16.0))
    .into()
}

fn toolbar_divider<'a>(pal: &Palette) -> Element<'a, Action> {
    let col = pal.border_strong;
    container(space::horizontal())
        .width(Length::Fixed(1.0))
        .height(Length::Fixed(20.0))
        .style(move |_| container::Style {
            background: Some(col.into()),
            ..Default::default()
        })
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Excalidraw-style top floating pill toolbar with 10 hotkey icons and export/send actions"
)]
pub(super) fn render_top_toolbar<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let board = &ws.board;
    let mut row_items = row![].spacing(3).align_y(Alignment::Center);
    for &tool in BoardTool::ALL {
        let active = board.tool == tool;
        let p_btn = *pal;
        let fg = if active {
            Color::WHITE
        } else {
            pal.text_primary
        };
        let key_fg = if active {
            Color::from_rgba(1.0, 1.0, 1.0, 0.85)
        } else {
            pal.text_muted
        };
        let btn_inner = stack![
            container(tool_glyph(tool, 18.0, fg))
                .width(Length::Fixed(36.0))
                .height(Length::Fixed(34.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            container(text(tool.hotkey()).size(8).color(key_fg))
                .width(Length::Fixed(36.0))
                .height(Length::Fixed(34.0))
                .padding([1, 3])
                .align_x(Alignment::End)
                .align_y(Alignment::End),
        ]
        .width(Length::Fixed(36.0))
        .height(Length::Fixed(34.0));

        row_items = row_items.push(
            button(btn_inner)
                .padding(0)
                .style(move |_, status| {
                    if active {
                        style::primary_button(&p_btn, true, status)
                    } else {
                        style::ghost_button_style(&p_btn, status)
                    }
                })
                .on_press(Action::BoardSetTool(tool)),
        );
    }

    let p_svg = *pal;
    let p_png = *pal;
    let p_send = *pal;
    let p_clr = *pal;
    let has_els = !board.elements.is_empty();

    row_items = row_items
        .push(toolbar_divider(pal))
        .push(
            button(
                text("SVG")
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
            )
            .padding([6, 8])
            .style(move |_, status| style::ghost_button_style(&p_svg, status))
            .on_press(Action::BoardExportSvg),
        )
        .push(
            button(
                text("PNG")
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
            )
            .padding([6, 8])
            .style(move |_, status| style::ghost_button_style(&p_png, status))
            .on_press(Action::BoardExportPng),
        )
        .push(
            button(
                text("В чат")
                    .size(11)
                    .font(style::font_semibold())
                    .color(if has_els {
                        pal.brand_text
                    } else {
                        pal.text_muted
                    }),
            )
            .padding([6, 8])
            .style(move |_, status| style::ghost_button_style(&p_send, status))
            .on_press_maybe(has_els.then_some(Action::BoardSendSnapshotToChat)),
        )
        .push(
            button(
                text("×")
                    .size(15)
                    .font(style::font_bold())
                    .color(if has_els { pal.danger } else { pal.text_muted }),
            )
            .padding([4, 8])
            .style(move |_, status| style::ghost_button_style(&p_clr, status))
            .on_press_maybe(has_els.then_some(Action::BoardClear)),
        );

    container(row_items)
        .padding([5, 8])
        .style({
            let p = *pal;
            move |_| style::floating_pill_style(&p)
        })
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Excalidraw-inspired contextual left properties drawer covering stroke, fill, style, roughness, corners, opacity, text, and layers"
)]
pub(super) fn render_props_panel<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let board = &ws.board;
    let sel = board.selected_element();
    let cur_color = sel.map_or(board.color.as_str(), |e| e.color.as_str());
    let cur_fill = sel.map_or(board.fill_color.as_deref(), effective_fill_hex);
    let cur_width = sel.map_or(board.stroke_width, |e| e.stroke_width);
    let cur_style = sel.map_or(board.stroke_style, |e| e.stroke_style);
    let cur_rough = sel.map_or(board.roughness, |e| e.roughness);
    let cur_rounded = sel.map_or(board.rounded, |e| e.rounded);
    let cur_opacity = sel.map_or(board.opacity, |e| e.opacity);

    let ink = if pal.is_light { "#0F172A" } else { "#F8FAFC" };
    let stroke_swatches = [
        ink, "#E03131", "#2F9E44", "#2563EB", "#F08C00", "#8B5CF6", "#06B6D4",
    ];
    let mut stroke_row = row![].spacing(4).align_y(Alignment::Center);
    for hex in stroke_swatches {
        let active = cur_color.eq_ignore_ascii_case(hex);
        let fill = parse_hex_color(hex);
        let ring = if active { pal.brand } else { pal.border_strong };
        stroke_row = stroke_row.push(
            button(
                container(space::horizontal())
                    .width(Length::Fixed(18.0))
                    .height(Length::Fixed(18.0))
                    .style(move |_| container::Style {
                        background: Some(fill.into()),
                        border: Border {
                            radius: border::Radius::from(5.0),
                            width: if active { 2.0 } else { 1.0 },
                            color: ring,
                        },
                        ..Default::default()
                    }),
            )
            .padding(1)
            .style(|_, _| button::Style::default())
            .on_press(Action::BoardSetColor(hex.to_owned())),
        );
    }

    let mut body = column![
        text("Обводка")
            .size(11)
            .font(style::font_semibold())
            .color(pal.text_secondary),
        stroke_row,
    ]
    .spacing(6);

    let supports_fill = sel.map_or(
        matches!(
            board.tool,
            BoardTool::Rect | BoardTool::Diamond | BoardTool::Ellipse
        ),
        |e| {
            matches!(
                e.kind,
                BoardElementKind::Rect { .. }
                    | BoardElementKind::Diamond { .. }
                    | BoardElementKind::Ellipse { .. }
            )
        },
    );
    if supports_fill {
        let fill_swatches = ["#FECACA", "#BBF7D0", "#BFDBFE", "#FDE68A", "#DDD6FE"];
        let no_fill = cur_fill.is_none();
        let bd_none = if no_fill {
            pal.brand
        } else {
            pal.border_strong
        };
        let mut fill_row = row![
            button(
                container(text("∅").size(12).color(pal.text_muted))
                    .width(Length::Fixed(18.0))
                    .height(Length::Fixed(18.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(move |_| container::Style {
                        border: Border {
                            radius: border::Radius::from(5.0),
                            width: if no_fill { 2.0 } else { 1.0 },
                            color: bd_none,
                        },
                        ..Default::default()
                    }),
            )
            .padding(1)
            .style(|_, _| button::Style::default())
            .on_press(Action::BoardSetFillColor(None)),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        for hex in fill_swatches {
            let active = cur_fill.is_some_and(|f| f.eq_ignore_ascii_case(hex));
            let col = parse_hex_color(hex);
            let ring = if active { pal.brand } else { pal.border_strong };
            fill_row = fill_row.push(
                button(
                    container(space::horizontal())
                        .width(Length::Fixed(18.0))
                        .height(Length::Fixed(18.0))
                        .style(move |_| container::Style {
                            background: Some(col.into()),
                            border: Border {
                                radius: border::Radius::from(5.0),
                                width: if active { 2.0 } else { 1.0 },
                                color: ring,
                            },
                            ..Default::default()
                        }),
                )
                .padding(1)
                .style(|_, _| button::Style::default())
                .on_press(Action::BoardSetFillColor(Some(hex.to_owned()))),
            );
        }
        body = body
            .push(
                text("Фон")
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
            )
            .push(fill_row);
    }

    let mut widths = row![].spacing(4);
    for (w_val, w_u8) in [(2.0_f32, 2_u8), (4.0, 4), (7.0, 7)] {
        let active = (cur_width - w_val).abs() < 0.9;
        let p_w = *pal;
        let fg = if active {
            Color::WHITE
        } else {
            pal.text_primary
        };
        widths = widths.push(
            button(line_swatch(w_val.min(5.0), BoardStrokeStyle::Solid, 0, fg))
                .padding([5, 6])
                .style(move |_, status| {
                    if active {
                        style::primary_button(&p_w, true, status)
                    } else {
                        style::outline_button(&p_w, status)
                    }
                })
                .on_press(Action::BoardPatchProp(BoardPropPatch::StrokeWidth(w_u8))),
        );
    }
    body = body
        .push(
            text("Толщина штриха")
                .size(11)
                .font(style::font_semibold())
                .color(pal.text_secondary),
        )
        .push(widths);

    let mut styles = row![].spacing(4);
    for st_kind in [
        BoardStrokeStyle::Solid,
        BoardStrokeStyle::Dashed,
        BoardStrokeStyle::Dotted,
    ] {
        let active = cur_style == st_kind;
        let p_s = *pal;
        let fg = if active {
            Color::WHITE
        } else {
            pal.text_primary
        };
        styles = styles.push(
            button(line_swatch(2.0, st_kind, 0, fg))
                .padding([5, 6])
                .style(move |_, status| {
                    if active {
                        style::primary_button(&p_s, true, status)
                    } else {
                        style::outline_button(&p_s, status)
                    }
                })
                .on_press(Action::BoardPatchProp(BoardPropPatch::StrokeStyle(st_kind))),
        );
    }
    body = body
        .push(
            text("Стиль обводки")
                .size(11)
                .font(style::font_semibold())
                .color(pal.text_secondary),
        )
        .push(styles);

    let mut roughs = row![].spacing(4);
    for r_val in [0_u8, 1, 2] {
        let active = cur_rough == r_val;
        let p_r = *pal;
        let fg = if active {
            Color::WHITE
        } else {
            pal.text_primary
        };
        roughs = roughs.push(
            button(line_swatch(2.0, BoardStrokeStyle::Solid, r_val, fg))
                .padding([5, 6])
                .style(move |_, status| {
                    if active {
                        style::primary_button(&p_r, true, status)
                    } else {
                        style::outline_button(&p_r, status)
                    }
                })
                .on_press(Action::BoardPatchProp(BoardPropPatch::Roughness(r_val))),
        );
    }
    body = body
        .push(
            text("От руки")
                .size(11)
                .font(style::font_semibold())
                .color(pal.text_secondary),
        )
        .push(roughs);

    let is_rect = sel.map_or(board.tool == BoardTool::Rect, |e| {
        matches!(e.kind, BoardElementKind::Rect { .. })
    });
    if is_rect {
        let p_sh = *pal;
        let p_rd = *pal;
        body = body
            .push(
                text("Углы")
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
            )
            .push(
                row![
                    button(text("Острые").size(11).color(if cur_rounded {
                        pal.text_primary
                    } else {
                        Color::WHITE
                    }))
                    .padding([4, 9])
                    .style(move |_, status| {
                        if cur_rounded {
                            style::outline_button(&p_sh, status)
                        } else {
                            style::primary_button(&p_sh, true, status)
                        }
                    })
                    .on_press(Action::BoardPatchProp(BoardPropPatch::Rounded(false))),
                    button(text("Скругл.").size(11).color(if cur_rounded {
                        Color::WHITE
                    } else {
                        pal.text_primary
                    }))
                    .padding([4, 9])
                    .style(move |_, status| {
                        if cur_rounded {
                            style::primary_button(&p_rd, true, status)
                        } else {
                            style::outline_button(&p_rd, status)
                        }
                    })
                    .on_press(Action::BoardPatchProp(BoardPropPatch::Rounded(true))),
                ]
                .spacing(4),
            );
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "opacity clamped to 0.1..=1.0 mapped to 10..=100 percent"
    )]
    let op_pct = (cur_opacity * 100.0).round() as u8;
    body = body
        .push(
            row![
                text("Непрозрачность")
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
                space::horizontal(),
                text(format!("{op_pct}%")).size(10).color(pal.text_muted),
            ]
            .width(Length::Fill),
        )
        .push(
            slider(10..=100, op_pct, |v| {
                Action::BoardPatchProp(BoardPropPatch::Opacity(v))
            })
            .width(Length::Fill),
        );

    if let Some(el) = sel {
        if let BoardElementKind::Text {
            text: content,
            font_size,
            ..
        } = &el.kind
        {
            let p_in = *pal;
            let mut sizes = row![].spacing(4);
            for (lbl, sz) in [("S", 14_u8), ("M", 18), ("L", 26)] {
                let active = (*font_size - f32::from(sz)).abs() < 2.0;
                let p_f = *pal;
                sizes = sizes.push(
                    button(
                        text(lbl)
                            .size(11)
                            .font(style::font_semibold())
                            .color(if active {
                                Color::WHITE
                            } else {
                                pal.text_primary
                            }),
                    )
                    .padding([4, 9])
                    .style(move |_, status| {
                        if active {
                            style::primary_button(&p_f, true, status)
                        } else {
                            style::outline_button(&p_f, status)
                        }
                    })
                    .on_press(Action::BoardPatchProp(BoardPropPatch::FontSize(sz))),
                );
            }
            body = body
                .push(
                    text("Текст")
                        .size(11)
                        .font(style::font_semibold())
                        .color(pal.text_secondary),
                )
                .push(
                    text_input("Текст…", content)
                        .on_input(Action::BoardSelectedTextChanged)
                        .padding([5, 8])
                        .size(12)
                        .style(move |_, status| style::login_input_style(&p_in, status)),
                )
                .push(sizes);
        }

        let p_l = *pal;
        let p_dup = *pal;
        let p_del = *pal;
        body = body
            .push(
                text("Слои")
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
            )
            .push(
                row![
                    button(text("⤓").size(12).color(pal.text_primary))
                        .padding([4, 8])
                        .style(move |_, status| style::outline_button(&p_l, status))
                        .on_press(Action::BoardMoveLayer(LayerMove::Back)),
                    button(text("↓").size(12).color(pal.text_primary))
                        .padding([4, 8])
                        .style(move |_, status| style::outline_button(&p_l, status))
                        .on_press(Action::BoardMoveLayer(LayerMove::Backward)),
                    button(text("↑").size(12).color(pal.text_primary))
                        .padding([4, 8])
                        .style(move |_, status| style::outline_button(&p_l, status))
                        .on_press(Action::BoardMoveLayer(LayerMove::Forward)),
                    button(text("⤒").size(12).color(pal.text_primary))
                        .padding([4, 8])
                        .style(move |_, status| style::outline_button(&p_l, status))
                        .on_press(Action::BoardMoveLayer(LayerMove::Front)),
                ]
                .spacing(4),
            )
            .push(
                row![
                    button(text("Дубл.").size(11).color(pal.text_primary))
                        .padding([4, 10])
                        .style(move |_, status| style::outline_button(&p_dup, status))
                        .on_press(Action::BoardDuplicateSelected),
                    button(text("Удалить").size(11).color(pal.danger))
                        .padding([4, 10])
                        .style(move |_, status| style::outline_button(&p_del, status))
                        .on_press(Action::BoardDeleteSelected),
                ]
                .spacing(4),
            );
    }

    container(body)
        .width(Length::Fixed(204.0))
        .padding([12, 12])
        .style({
            let p = *pal;
            move |_| container::Style {
                background: Some(p.surface.into()),
                border: Border {
                    radius: border::Radius::from(14.0),
                    width: 1.0,
                    color: p.border,
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, if p.is_light { 0.12 } else { 0.36 }),
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 14.0,
                },
                ..Default::default()
            }
        })
        .into()
}
