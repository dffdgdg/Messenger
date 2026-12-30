//! Excalidraw-style collaborative whiteboard with top icon toolbar, hotkeys,
//! contextual left properties drawer, hand-drawn jitter, resize handles, layers, and SVG/PNG export.

mod canvas_view;
mod geometry;
mod state;
mod toolbar;

pub(crate) use self::geometry::translate_element;
pub(crate) use self::state::{BoardPropPatch, BoardTool, LayerMove, WhiteboardState};

use std::time::Instant;

use iced::widget::canvas::Canvas;
use iced::widget::{button, container, row, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::call::BoardPoint;

use self::canvas_view::WhiteboardCanvas;
use self::state::CURSOR_TTL;
use self::toolbar::{render_props_panel, render_top_toolbar};
use crate::actions::Action;
use crate::format;
use crate::style::{self, Palette};
use crate::{ActiveCallSession, Workspace};
#[expect(
    clippy::too_many_lines,
    reason = "layered whiteboard view combining canvas, top toolbar, left properties panel, zoom/undo pills, and text prompt"
)]
pub(crate) fn render_whiteboard<'a>(
    ws: &'a Workspace,
    _call: &'a ActiveCallSession,
    pal: &Palette,
) -> Element<'a, Action> {
    let board = &ws.board;
    let now = Instant::now();
    let cursors: Vec<(String, Color, BoardPoint)> = board
        .remote_cursors
        .iter()
        .filter(|(_, (_, ts))| now.duration_since(*ts) <= CURSOR_TTL)
        .map(|(&uid, &(pt, _))| {
            (
                format::resolve_user_name(&ws.users, uid),
                style::user_tint(uid.get()),
                pt,
            )
        })
        .collect();

    let canvas_box = container(
        Canvas::new(WhiteboardCanvas {
            state: board,
            user_id: ws.user.id,
            pal: *pal,
            cursors,
        })
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .clip(true)
    .style({
        let p = *pal;
        move |_| container::Style {
            border: Border {
                radius: border::Radius::from(14.0),
                width: 1.0,
                color: p.border,
            },
            ..Default::default()
        }
    });

    let mut layers = stack![
        canvas_box,
        container(render_top_toolbar(ws, pal))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([12, 12])
            .align_x(Alignment::Center)
            .align_y(Alignment::Start),
    ];

    let props_ease = style::ease_out_cubic(ws.anim.board_props);
    if (board.show_props_panel() || props_ease > 0.01) && props_ease > 0.02 {
        let clip_w = (204.0 * props_ease).round().max(1.0);
        layers = layers.push(
            container(
                container(render_props_panel(ws, pal))
                    .width(Length::Fixed(clip_w))
                    .clip(true),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 66.0,
                right: 12.0,
                bottom: 58.0,
                left: 12.0,
            })
            .align_x(Alignment::Start)
            .align_y(Alignment::Start),
        );
    }

    let can_undo = !board.undo_stack.is_empty();
    let can_redo = !board.redo_stack.is_empty();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "zoom clamped to 0.25..=4.0 mapped to integer percentage"
    )]
    let zoom_pct = (board.zoom * 100.0).round() as u32;
    let p_z = *pal;
    let p_u = *pal;
    let bottom_left = row![
        container(
            row![
                button(text("−").size(13).color(pal.text_primary))
                    .padding([4, 8])
                    .style(move |_, status| style::ghost_button_style(&p_z, status))
                    .on_press(Action::BoardZoomStep(-0.15)),
                button(
                    text(format!("{zoom_pct}%"))
                        .size(11)
                        .color(pal.text_secondary)
                )
                .padding([4, 6])
                .style(move |_, status| style::ghost_button_style(&p_z, status))
                .on_press(Action::BoardResetView),
                button(text("+").size(13).color(pal.text_primary))
                    .padding([4, 8])
                    .style(move |_, status| style::ghost_button_style(&p_z, status))
                    .on_press(Action::BoardZoomStep(0.15)),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        )
        .padding([3, 6])
        .style({
            let p = *pal;
            move |_| style::floating_pill_style(&p)
        }),
        container(
            row![
                button(text("↺").size(13).color(if can_undo {
                    pal.text_primary
                } else {
                    pal.text_muted
                }))
                .padding([4, 9])
                .style(move |_, status| style::ghost_button_style(&p_u, status))
                .on_press_maybe(can_undo.then_some(Action::BoardUndo)),
                button(text("↻").size(13).color(if can_redo {
                    pal.text_primary
                } else {
                    pal.text_muted
                }))
                .padding([4, 9])
                .style(move |_, status| style::ghost_button_style(&p_u, status))
                .on_press_maybe(can_redo.then_some(Action::BoardRedo)),
            ]
            .spacing(2)
            .align_y(Alignment::Center),
        )
        .padding([3, 6])
        .style({
            let p = *pal;
            move |_| style::floating_pill_style(&p)
        }),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    layers = layers.push(
        container(bottom_left)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(12)
            .align_x(Alignment::Start)
            .align_y(Alignment::End),
    );

    if board.pending_text_pos.is_some() {
        let p_in = *pal;
        let p_ok = *pal;
        let p_cancel = *pal;
        let text_bar = container(
            row![
                text_input("Введите текст для доски…", &board.pending_text_input)
                    .on_input(Action::BoardTextInputChanged)
                    .on_submit(Action::BoardCommitText)
                    .padding([7, 10])
                    .size(13)
                    .style(move |_, status| style::login_input_style(&p_in, status)),
                button(
                    text("Добавить")
                        .size(12)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([7, 12])
                .style(move |_, status| style::primary_button(&p_ok, true, status))
                .on_press(Action::BoardCommitText),
                button(text("Отмена").size(12).color(pal.text_secondary))
                    .padding([7, 10])
                    .style(move |_, status| style::outline_button(&p_cancel, status))
                    .on_press(Action::BoardCancelText),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([10, 12])
        .max_width(480.0)
        .style({
            let p = *pal;
            move |_| style::floating_pill_style(&p)
        });
        layers = layers.push(
            container(text_bar)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 66.0,
                    right: 12.0,
                    bottom: 12.0,
                    left: 12.0,
                })
                .align_x(Alignment::Center)
                .align_y(Alignment::Start),
        );
    }

    layers.width(Length::Fill).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::geometry::hit_test_element;
    use super::*;
    use crate::whiteboard_export::{export_whiteboard_png, export_whiteboard_svg};
    use messenger_protocol::call::{
        BoardElementDto, BoardElementKind, BoardOpDto, BoardPoint, BoardStrokeStyle,
    };
    use messenger_protocol::ids::UserId;
    use uuid::Uuid;

    fn sample_rect(id: Uuid, version: u32) -> BoardElementDto {
        BoardElementDto {
            id,
            author_id: UserId(1),
            version,
            color: "#2563EB".to_owned(),
            stroke_width: 3.0,
            fill_color: Some("#BFDBFE".to_owned()),
            stroke_style: BoardStrokeStyle::Dashed,
            roughness: 1,
            rounded: true,
            opacity: 0.9,
            z_index: 0,
            kind: BoardElementKind::Rect {
                x: 10.0,
                y: 20.0,
                width: 100.0,
                height: 60.0,
                filled: true,
            },
        }
    }

    #[test]
    fn hit_test_diamond_svg_and_png_export_work() -> Result<(), String> {
        let rect = sample_rect(Uuid::new_v4(), 1);
        let diamond = BoardElementDto {
            id: Uuid::new_v4(),
            author_id: UserId(1),
            version: 1,
            color: "#E03131".to_owned(),
            stroke_width: 2.0,
            fill_color: None,
            stroke_style: BoardStrokeStyle::Solid,
            roughness: 0,
            rounded: false,
            opacity: 1.0,
            z_index: 1,
            kind: BoardElementKind::Diamond {
                x: 200.0,
                y: 20.0,
                width: 80.0,
                height: 80.0,
            },
        };
        assert!(hit_test_element(
            &diamond,
            BoardPoint { x: 240.0, y: 20.0 },
            1.0
        ));
        assert!(!hit_test_element(
            &diamond,
            BoardPoint { x: 240.0, y: 60.0 },
            1.0
        ));

        let svg = export_whiteboard_svg(&[rect.clone(), diamond.clone()], true);
        assert!(svg.contains("<polygon points="));
        assert!(svg.contains("stroke-dasharray="));

        let png = export_whiteboard_png(&[rect, diamond], true)?;
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        Ok(())
    }

    #[test]
    fn diff_ops_bumps_versions_and_detects_prop_changes() {
        let id = Uuid::new_v4();
        let a = sample_rect(id, 2);
        let mut b = a.clone();
        b.version = 1;
        b.roughness = 2;
        let ops = WhiteboardState::diff_ops(&[a], &[b]);
        assert_eq!(ops.len(), 1);
        match &ops[0] {
            BoardOpDto::Upsert { element } => assert_eq!(element.version, 3),
            other => panic!("expected Upsert, got {other:?}"),
        }
    }
}
