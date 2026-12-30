use super::activities::{render_planning_poker_stage, render_shared_timer_stage};

use iced::widget::{button, column, container, mouse_area, row, scrollable, space, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::call::{CallPresentationDto, CallPresentationKind};
use messenger_protocol::ids::UserId;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace, view_chat};
pub(super) fn presentation_short_label(ws: &Workspace, pres: &CallPresentationDto) -> String {
    match &pres.kind {
        CallPresentationKind::Whiteboard => "Доска".to_owned(),
        CallPresentationKind::Kanban { department_id } => ws
            .departments
            .iter()
            .find(|d| d.id == *department_id)
            .map_or_else(|| "Канбан".to_owned(), |d| format!("Канбан · {}", d.name)),
        CallPresentationKind::Screen => "Экран".to_owned(),
        CallPresentationKind::Timer { .. } => "Таймер".to_owned(),
        CallPresentationKind::Poker { .. } => "Покер планирования".to_owned(),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Discord-style stage wrapper with presenter bar, active content, and speaking participant strip"
)]
pub(super) fn render_presentation_stage<'a>(
    ws: &'a Workspace,
    call: &'a crate::ActiveCallSession,
    pres: &'a CallPresentationDto,
    tile_list: &[UserId],
    can_stop: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let presenter_name = format::resolve_user_name(&ws.users, pres.presenter_id);
    let what = presentation_short_label(ws, pres);
    let p_strip = *pal;
    let p_fold = *pal;
    let p_stop = *pal;

    let mut stage_bar = row![
        container(space::horizontal())
            .width(Length::Fixed(8.0))
            .height(Length::Fixed(8.0))
            .style({
                let dot = pal.ok;
                move |_| container::Style {
                    background: Some(dot.into()),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            }),
        view_chat::render_user_avatar_plain(ws, pres.presenter_id, 22.0),
        text(format!("{presenter_name} показывает: {what}"))
            .size(12)
            .font(style::font_semibold())
            .color(pal.text_primary),
        if matches!(pres.kind, CallPresentationKind::Screen)
            && let Some(frame) = &call.screen_frame
            && frame.presenter_id == pres.presenter_id
        {
            let fps_txt = if call.screen_fps_actual > 0 {
                format!("{} FPS", call.screen_fps_actual)
            } else {
                format!("до {} FPS", ws.screen_preset.target_fps())
            };
            style::pill_badge(
                format!("{}×{} · {fps_txt}", frame.width, frame.height),
                pal.pill_bg,
                pal.text_muted,
            )
        } else {
            space::horizontal().width(Length::Fixed(0.0)).into()
        },
        if matches!(pres.kind, CallPresentationKind::Screen)
            && let Some(exp) = pres.expires_at
        {
            let rem = (exp - chrono::Utc::now())
                .num_seconds()
                .max(0)
                .cast_unsigned();
            style::pill_badge(
                format!("Лимит {}", crate::screen_share::format_countdown(rem)),
                if rem <= 120 {
                    Color::from_rgba(pal.danger.r, pal.danger.g, pal.danger.b, 0.2)
                } else {
                    pal.pill_bg
                },
                if rem <= 120 {
                    pal.danger
                } else {
                    pal.text_muted
                },
            )
        } else {
            space::horizontal().width(Length::Fixed(0.0)).into()
        },
        space::horizontal(),
        button(
            text(if call.strip_hidden {
                "Показать участников"
            } else {
                "Скрыть полоску"
            })
            .size(11)
            .font(style::font_medium())
            .color(pal.text_secondary),
        )
        .padding([4, 10])
        .style(move |_, status| style::outline_button(&p_strip, status))
        .on_press(Action::ToggleStripHidden),
        if matches!(pres.kind, CallPresentationKind::Screen) && pres.presenter_id == ws.user.id {
            let p_aud = *pal;
            let aud_on = ws.screen_share_audio;
            Element::from(
                button(
                    row![
                        icons::icon(
                            if aud_on {
                                IconKind::Speaker
                            } else {
                                IconKind::SpeakerMute
                            },
                            13.0,
                            if aud_on {
                                Color::WHITE
                            } else {
                                pal.text_secondary
                            },
                        ),
                        text(if aud_on {
                            "Звук"
                        } else {
                            "Без звука"
                        })
                        .size(11)
                        .font(style::font_medium())
                        .color(if aud_on {
                            Color::WHITE
                        } else {
                            pal.text_secondary
                        }),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center),
                )
                .padding([4, 9])
                .style(move |_, status| {
                    if aud_on {
                        style::primary_button(&p_aud, true, status)
                    } else {
                        style::outline_button(&p_aud, status)
                    }
                })
                .on_press(Action::ToggleScreenShareAudio),
            )
        } else {
            space::horizontal().width(Length::Fixed(0.0)).into()
        },
        button(
            text("В миниатюру")
                .size(11)
                .font(style::font_medium())
                .color(pal.text_secondary),
        )
        .padding([4, 10])
        .style(move |_, status| style::outline_button(&p_fold, status))
        .on_press(Action::OpenStagePip),
    ]
    .spacing(8)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    if can_stop {
        stage_bar = stage_bar.push(
            button(
                text("Остановить")
                    .size(11)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .padding([4, 11])
            .style(move |_, status| style::danger_button(&p_stop, status))
            .on_press(Action::StopCallPresentation),
        );
    }

    let content: Element<'a, Action> = match &pres.kind {
        CallPresentationKind::Whiteboard => crate::whiteboard::render_whiteboard(ws, call, pal),
        CallPresentationKind::Kanban { department_id } => {
            if let Some(dept) = ws.departments.iter().find(|d| d.id == *department_id)
                && (ws.user.roles.is_admin
                    || dept.head_id == Some(ws.user.id)
                    || ws.user.department_id == Some(dept.id))
            {
                let board = super::super::kanban::render_kanban_board(ws, dept, pal, true);
                style::surface_card(
                    pal,
                    14.0,
                    12,
                    scrollable(board).width(Length::Fill).height(Length::Fill),
                )
            } else {
                container(
                    column![
                        icons::icon(IconKind::Department, 32.0, pal.text_muted),
                        text("Канбан-доска этого отдела недоступна для вашей учётной записи")
                            .size(13)
                            .color(pal.text_secondary),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .into()
            }
        }
        CallPresentationKind::Screen => {
            if let Some(frame) = &call.screen_frame
                && frame.presenter_id == pres.presenter_id
            {
                container(
                    iced::widget::image(frame.handle.clone())
                        .content_fit(iced::ContentFit::Contain)
                        .width(Length::Fill)
                        .height(Length::Fill),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(Color::from_rgb(0.05, 0.06, 0.08).into()),
                    border: Border {
                        radius: border::Radius::from(14.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .into()
            } else {
                container(
                    column![
                        icons::icon(IconKind::Eye, 32.0, pal.text_muted),
                        text(format!("Ожидание трансляции от {presenter_name}…"))
                            .size(13)
                            .color(pal.text_secondary),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style({
                    let p = *pal;
                    move |_| style::call_tile_style(&p)
                })
                .into()
            }
        }
        CallPresentationKind::Timer {
            duration_secs,
            remaining_secs,
            running,
            updated_at_ms,
        } => render_shared_timer_stage(
            *duration_secs,
            *remaining_secs,
            *running,
            *updated_at_ms,
            pal,
        ),
        CallPresentationKind::Poker {
            topic,
            revealed,
            voted_user_ids,
            revealed_votes,
        } => render_planning_poker_stage(
            ws,
            call,
            topic,
            *revealed,
            voted_user_ids,
            revealed_votes,
            pal,
        ),
    };

    let mut stage_col = column![
        container(stage_bar)
            .width(Length::Fill)
            .padding([6, 12])
            .style({
                let p = *pal;
                move |_| style::floating_pill_style(&p)
            }),
        container(content).width(Length::Fill).height(Length::Fill),
    ]
    .spacing(8)
    .width(Length::Fill)
    .height(Length::Fill);

    if !call.strip_hidden {
        let mut strip_row = row![].spacing(8).align_y(Alignment::Center);
        for &uid in tile_list {
            let name = format::resolve_user_name(&ws.users, uid);
            let is_muted = call.muted_user_ids.contains(&uid) || (uid == ws.user.id && call.muted);
            let is_speaking = !is_muted && call.speaking_user_ids.contains(&uid);
            let ok_col = pal.ok;
            let p_tile = *pal;
            let tile = container(
                row![
                    view_chat::render_user_avatar_plain(ws, uid, 28.0),
                    container(
                        text(name)
                            .size(11)
                            .font(if is_speaking {
                                style::font_semibold()
                            } else {
                                style::font_medium()
                            })
                            .wrapping(text::Wrapping::None)
                            .color(pal.text_primary),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    if is_muted {
                        icons::icon_filled(IconKind::MicOff, 13.0, pal.danger)
                    } else if is_speaking {
                        icons::icon_filled(IconKind::Mic, 13.0, pal.ok)
                    } else {
                        space::horizontal().width(Length::Fixed(0.0)).into()
                    },
                ]
                .spacing(7)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fixed(164.0))
            .height(Length::Fixed(46.0))
            .padding([6, 10])
            .align_y(Alignment::Center)
            .style(move |_| {
                let mut st = style::call_tile_style(&p_tile);
                st.border.radius = border::Radius::from(11.0);
                if is_speaking {
                    st.border = Border {
                        radius: border::Radius::from(11.0),
                        width: 2.0,
                        color: ok_col,
                    };
                }
                st
            });
            strip_row = strip_row.push(tile);
        }
        stage_col = stage_col.push(
            container(
                scrollable(strip_row)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::hidden(),
                    ))
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([2, 0]),
        );
    }

    stage_col.into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Discord-style floating share menu listing whiteboard, accessible kanban boards, screen share, and stop"
)]
pub(super) fn render_share_popover<'a>(
    ws: &'a Workspace,
    call: &'a crate::ActiveCallSession,
    can_stop: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_wb = *pal;
    let p_stop = *pal;
    let active_kind = call.presentation.as_ref().map(|p| &p.kind);
    let wb_active = matches!(active_kind, Some(CallPresentationKind::Whiteboard));

    let mut items = column![
        text("ПОКАЗАТЬ В ЗВОНКЕ")
            .size(10)
            .font(style::font_semibold())
            .color(pal.text_muted),
        text("Одновременно доступен только один показ")
            .size(11)
            .color(pal.text_muted),
        button(
            row![
                icons::icon(
                    IconKind::Edit,
                    15.0,
                    if wb_active { Color::WHITE } else { pal.brand }
                ),
                column![
                    text("Доска (Excalidraw)")
                        .size(12)
                        .font(style::font_semibold())
                        .color(if wb_active {
                            Color::WHITE
                        } else {
                            pal.text_primary
                        }),
                    text("Совместное рисование и схемы")
                        .size(10)
                        .color(if wb_active {
                            Color::from_rgba(1.0, 1.0, 1.0, 0.8)
                        } else {
                            pal.text_muted
                        }),
                ]
                .spacing(1),
                space::horizontal(),
                if wb_active {
                    style::pill_badge(
                        "Активна".to_owned(),
                        Color::from_rgba(1.0, 1.0, 1.0, 0.2),
                        Color::WHITE,
                    )
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                },
            ]
            .spacing(9)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(move |_, status| {
            if wb_active {
                style::primary_button(&p_wb, true, status)
            } else {
                style::picker_row_style(&p_wb, false, status)
            }
        })
        .on_press(Action::StartCallPresentation {
            kind: CallPresentationKind::Whiteboard,
            force: false,
        }),
    ]
    .spacing(6)
    .width(Length::Fill);

    let accessible_depts: Vec<_> = ws
        .departments
        .iter()
        .filter(|d| {
            ws.user.roles.is_admin
                || d.head_id == Some(ws.user.id)
                || ws.user.department_id == Some(d.id)
        })
        .collect();
    if !accessible_depts.is_empty() {
        items = items.push(style::divider_h(pal));
        items = items.push(
            text("КАНБАН-ДОСКА ОТДЕЛА")
                .size(10)
                .font(style::font_semibold())
                .color(pal.text_muted),
        );
        let mut dept_list = column![].spacing(4).width(Length::Fill);
        for d in accessible_depts {
            let is_active = matches!(
                active_kind,
                Some(CallPresentationKind::Kanban { department_id }) if *department_id == d.id
            );
            let p_d = *pal;
            dept_list = dept_list.push(
                button(
                    row![
                        icons::icon(
                            IconKind::Department,
                            14.0,
                            if is_active { Color::WHITE } else { pal.brand }
                        ),
                        text(d.name.clone())
                            .size(12)
                            .font(style::font_medium())
                            .wrapping(text::Wrapping::None)
                            .color(if is_active {
                                Color::WHITE
                            } else {
                                pal.text_primary
                            }),
                        space::horizontal(),
                        if is_active {
                            style::pill_badge(
                                "Активна".to_owned(),
                                Color::from_rgba(1.0, 1.0, 1.0, 0.2),
                                Color::WHITE,
                            )
                        } else {
                            space::horizontal().width(Length::Fixed(0.0)).into()
                        },
                    ]
                    .spacing(8)
                    .width(Length::Fill)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_, status| {
                    if is_active {
                        style::primary_button(&p_d, true, status)
                    } else {
                        style::picker_row_style(&p_d, false, status)
                    }
                })
                .on_press(Action::StartCallPresentation {
                    kind: CallPresentationKind::Kanban {
                        department_id: d.id,
                    },
                    force: false,
                }),
            );
        }
        items = items.push(style::styled_scroll(pal, dept_list).height(Length::Shrink));
    }

    let screen_active = matches!(active_kind, Some(CallPresentationKind::Screen));
    let p_scr = *pal;
    items = items.push(style::divider_h(pal)).push(
        button(
            row![
                icons::icon(
                    IconKind::Eye,
                    15.0,
                    if screen_active {
                        Color::WHITE
                    } else {
                        pal.brand
                    },
                ),
                column![
                    text("Экран или окно")
                        .size(12)
                        .font(style::font_semibold())
                        .color(if screen_active {
                            Color::WHITE
                        } else {
                            pal.text_primary
                        }),
                    text(format!(
                        "До {} FPS · лимит {}",
                        ws.screen_preset.target_fps(),
                        ws.screen_time_limit.label()
                    ))
                    .size(10)
                    .color(if screen_active {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.8)
                    } else {
                        pal.text_muted
                    }),
                ]
                .spacing(1),
                space::horizontal(),
                if screen_active {
                    style::pill_badge(
                        "Активен".to_owned(),
                        Color::from_rgba(1.0, 1.0, 1.0, 0.2),
                        Color::WHITE,
                    )
                } else {
                    space::horizontal().width(Length::Fixed(0.0)).into()
                },
            ]
            .spacing(9)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(move |_, status| {
            if screen_active {
                style::primary_button(&p_scr, true, status)
            } else {
                style::picker_row_style(&p_scr, false, status)
            }
        })
        .on_press(Action::OpenScreenSourcePicker),
    );

    let timer_active = matches!(active_kind, Some(CallPresentationKind::Timer { .. }));
    let poker_active = matches!(active_kind, Some(CallPresentationKind::Poker { .. }));
    let p_tm = *pal;
    let p_pk = *pal;
    items = items
        .push(style::divider_h(pal))
        .push(
            text("АКТИВНОСТИ")
                .size(10)
                .font(style::font_semibold())
                .color(pal.text_muted),
        )
        .push(
            button(
                row![
                    icons::icon(
                        IconKind::Pin,
                        14.0,
                        if timer_active {
                            Color::WHITE
                        } else {
                            pal.brand
                        },
                    ),
                    column![
                        text("Общий таймер")
                            .size(12)
                            .font(style::font_semibold())
                            .color(if timer_active {
                                Color::WHITE
                            } else {
                                pal.text_primary
                            }),
                        text("Отсчёт для стендапа и фокус-сессий").size(10).color(
                            if timer_active {
                                Color::from_rgba(1.0, 1.0, 1.0, 0.8)
                            } else {
                                pal.text_muted
                            }
                        ),
                    ]
                    .spacing(1),
                ]
                .spacing(9)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(move |_, status| {
                if timer_active {
                    style::primary_button(&p_tm, true, status)
                } else {
                    style::picker_row_style(&p_tm, false, status)
                }
            })
            .on_press(Action::StartCallPresentation {
                kind: CallPresentationKind::Timer {
                    duration_secs: 15 * 60,
                    remaining_secs: 15 * 60,
                    running: false,
                    updated_at_ms: 0,
                },
                force: false,
            }),
        )
        .push(
            button(
                row![
                    icons::icon(
                        IconKind::Poll,
                        14.0,
                        if poker_active {
                            Color::WHITE
                        } else {
                            pal.brand
                        },
                    ),
                    column![
                        text("Покер планирования")
                            .size(12)
                            .font(style::font_semibold())
                            .color(if poker_active {
                                Color::WHITE
                            } else {
                                pal.text_primary
                            }),
                        text("Скрытая оценка задач (1–21, ?)")
                            .size(10)
                            .color(if poker_active {
                                Color::from_rgba(1.0, 1.0, 1.0, 0.8)
                            } else {
                                pal.text_muted
                            }),
                    ]
                    .spacing(1),
                ]
                .spacing(9)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(move |_, status| {
                if poker_active {
                    style::primary_button(&p_pk, true, status)
                } else {
                    style::picker_row_style(&p_pk, false, status)
                }
            })
            .on_press(Action::StartCallPresentation {
                kind: CallPresentationKind::Poker {
                    topic: "Оценка задачи".to_owned(),
                    revealed: false,
                    voted_user_ids: Vec::new(),
                    revealed_votes: std::collections::BTreeMap::new(),
                },
                force: false,
            }),
        );

    if can_stop {
        items = items.push(style::divider_h(pal)).push(
            button(
                text("Остановить текущий показ")
                    .size(12)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .width(Length::Fill)
            .padding([7, 12])
            .style(move |_, status| style::danger_button(&p_stop, status))
            .on_press(Action::StopCallPresentation),
        );
    }

    mouse_area(style::modal_card(pal, 300.0, 14, items))
        .on_press(Action::Noop)
        .into()
}
