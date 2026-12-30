use iced::widget::{button, column, container, mouse_area, row, space, stack, text};
use iced::{Alignment, Border, Color, Element, Length, border};

use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, NavSection, Workspace, view_chat};
#[expect(
    clippy::too_many_lines,
    reason = "floating draggable and resizable Picture-in-Picture mini-player for call presentations"
)]
pub(super) fn render_stage_pip_overlay<'a>(
    ws: &'a Workspace,
    call: &'a crate::ActiveCallSession,
    pres: &'a messenger_protocol::call::CallPresentationDto,
    pal: &Palette,
) -> Element<'a, Action> {
    use messenger_protocol::call::CallPresentationKind;

    let mut pip = ws.stage_pip.clone();
    pip.ensure_in_bounds(ws.window_width, ws.window_height);
    let p_exp = *pal;
    let p_cls = *pal;
    let presenter_name = crate::format::resolve_user_name(&ws.users, pres.presenter_id);

    let title = match &pres.kind {
        CallPresentationKind::Screen => {
            if let Some(exp) = pres.expires_at {
                let rem = (exp - chrono::Utc::now())
                    .num_seconds()
                    .max(0)
                    .cast_unsigned();
                format!(
                    "{presenter_name} · Экран ({})",
                    crate::screen_share::format_countdown(rem)
                )
            } else {
                format!("{presenter_name} · Экран")
            }
        }
        CallPresentationKind::Whiteboard => format!("{presenter_name} · Доска"),
        CallPresentationKind::Kanban { department_id } => ws
            .departments
            .iter()
            .find(|d| d.id == *department_id)
            .map_or_else(|| "Канбан".to_owned(), |d| format!("Канбан · {}", d.name)),
        CallPresentationKind::Timer {
            remaining_secs,
            running,
            updated_at_ms,
            ..
        } => {
            let now_ms = chrono::Utc::now().timestamp_millis();
            let elapsed = if *running {
                ((now_ms - *updated_at_ms).max(0) / 1000).cast_unsigned()
            } else {
                0
            };
            format!(
                "Таймер · {}",
                crate::screen_share::format_countdown(
                    u64::from(*remaining_secs).saturating_sub(elapsed)
                )
            )
        }
        CallPresentationKind::Poker {
            topic, revealed, ..
        } => {
            let suffix = if *revealed {
                "вскрыто"
            } else {
                "оценка"
            };
            if topic.is_empty() {
                format!("Покер · {suffix}")
            } else {
                format!("Покер · {topic}")
            }
        }
    };

    let header_bar = mouse_area(
        container(
            row![
                container(space::horizontal())
                    .width(Length::Fixed(7.0))
                    .height(Length::Fixed(7.0))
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
                container(
                    text(title)
                        .size(11)
                        .font(style::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(Color::WHITE),
                )
                .width(Length::Fill)
                .clip(true),
                button(icons::icon(IconKind::ChevronDown, 12.0, Color::WHITE))
                    .padding([3, 6])
                    .style(move |_, status| style::ghost_button_style(&p_exp, status))
                    .on_press(Action::ExpandStagePip),
                button(icons::icon(IconKind::Close, 12.0, Color::WHITE))
                    .padding([3, 6])
                    .style(move |_, status| style::ghost_button_style(&p_cls, status))
                    .on_press(Action::CloseStagePip),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([6, 8])
        .style(|_| container::Style {
            background: Some(Color::from_rgba(0.08, 0.09, 0.12, 0.96).into()),
            border: Border {
                radius: border::Radius {
                    top_left: 12.0,
                    top_right: 12.0,
                    bottom_left: 0.0,
                    bottom_right: 0.0,
                },
                ..Default::default()
            },
            ..Default::default()
        }),
    )
    .on_press(Action::PipDragStart(crate::types::PipDragMode::Move))
    .interaction(iced::mouse::Interaction::Grab);

    let body: Element<'a, Action> = match &pres.kind {
        CallPresentationKind::Screen => {
            if let Some(frame) = &call.screen_frame
                && frame.presenter_id == pres.presenter_id
            {
                iced::widget::image(frame.handle.clone())
                    .content_fit(iced::ContentFit::Contain)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            } else {
                container(
                    text("Ожидание кадра…")
                        .size(11)
                        .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .into()
            }
        }
        CallPresentationKind::Timer {
            remaining_secs,
            running,
            updated_at_ms,
            ..
        } => {
            let now_ms = chrono::Utc::now().timestamp_millis();
            let elapsed = if *running {
                ((now_ms - *updated_at_ms).max(0) / 1000).cast_unsigned()
            } else {
                0
            };
            let rem = u64::from(*remaining_secs).saturating_sub(elapsed);
            container(
                column![
                    text(crate::screen_share::format_countdown(rem))
                        .size(34)
                        .font(style::font_bold())
                        .color(if rem == 0 { pal.danger } else { Color::WHITE }),
                    text(if *running {
                        "Идёт отсчёт"
                    } else {
                        "На паузе"
                    })
                    .size(11)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.7)),
                ]
                .spacing(4)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
        }
        CallPresentationKind::Poker {
            voted_user_ids,
            revealed,
            ..
        } => container(
            column![
                text(format!("Проголосовали: {}", voted_user_ids.len()))
                    .size(13)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
                text(if *revealed {
                    "Карты вскрыты — нажмите ▾"
                } else {
                    "Голосование идёт…"
                })
                .size(11)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
            ]
            .spacing(4)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into(),
        CallPresentationKind::Whiteboard | CallPresentationKind::Kanban { .. } => container(
            column![
                text("Нажмите, чтобы развернуть")
                    .size(12)
                    .font(style::font_medium())
                    .color(Color::WHITE),
                text(format!("Ведущий: {presenter_name}"))
                    .size(11)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.68)),
            ]
            .spacing(4)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into(),
    };

    let resize_grip = container(
        mouse_area(
            container(
                text("◢")
                    .size(12)
                    .color(Color::from_rgba(1.0, 1.0, 1.0, 0.65)),
            )
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .padding(2),
        )
        .on_press(Action::PipDragStart(crate::types::PipDragMode::Resize))
        .interaction(iced::mouse::Interaction::ResizingDiagonallyDown),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::End)
    .align_y(Alignment::End);

    let card = container(column![
        header_bar,
        stack![
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(|_| container::Style {
                    background: Some(Color::from_rgb(0.05, 0.06, 0.08).into()),
                    border: Border {
                        radius: border::Radius {
                            top_left: 0.0,
                            top_right: 0.0,
                            bottom_left: 12.0,
                            bottom_right: 12.0,
                        },
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            resize_grip,
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    ])
    .width(Length::Fixed(pip.width))
    .height(Length::Fixed(pip.height))
    .clip(true)
    .style({
        let bcol = pal.brand;
        move |_| container::Style {
            background: Some(Color::from_rgb(0.05, 0.06, 0.08).into()),
            border: Border {
                radius: border::Radius::from(12.0),
                width: 1.5,
                color: bcol,
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.48),
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 26.0,
            },
            ..Default::default()
        }
    });

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: pip.y,
            left: pip.x,
            right: 0.0,
            bottom: 0.0,
        })
        .align_x(Alignment::Start)
        .align_y(Alignment::Start)
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for redesigned compact rail mini-call card"
)]
pub(super) fn render_mini_call_widget<'a>(
    call: &'a crate::ActiveCallSession,
    pal: &Palette,
    pulse_phase: f32,
) -> Element<'a, Action> {
    let p_open = *pal;
    let p_mic = *pal;
    let p_hang = *pal;
    let ok = pal.ok;
    let danger = pal.danger;
    let surface = pal.surface;
    let border_col = Color {
        a: if pal.is_light { 0.42 } else { 0.50 },
        ..ok
    };
    let shadow_alpha = if pal.is_light { 0.10 } else { 0.36 };
    let icon_bg = if pal.is_light {
        Color { a: 0.12, ..ok }
    } else {
        Color { a: 0.18, ..ok }
    };
    let mic_icon = if call.muted {
        IconKind::MicOff
    } else {
        IconKind::Mic
    };
    let mic_icon_col = if call.muted { danger } else { pal.text_primary };
    let mic_fill = if call.muted {
        Color { a: 0.16, ..danger }
    } else {
        pal.surface_hover
    };

    let tile_icon = stack![
        container(icons::icon_filled(IconKind::Phone, 15.0, ok))
            .width(Length::Fixed(38.0))
            .height(Length::Fixed(30.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(icon_bg.into()),
                border: Border {
                    radius: border::Radius::from(9.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
        container(icons::pulse_dot(ok, 8.0, pulse_phase))
            .width(Length::Fixed(38.0))
            .height(Length::Fixed(30.0))
            .padding([3, 3])
            .align_x(Alignment::End)
            .align_y(Alignment::Start),
    ]
    .width(Length::Fixed(38.0))
    .height(Length::Fixed(30.0));

    let top_btn = button(
        column![
            tile_icon,
            text(crate::format::format_elapsed_secs(call.elapsed_secs))
                .size(10)
                .font(style::font_semibold())
                .color(ok),
        ]
        .width(Length::Fill)
        .spacing(3)
        .align_x(Alignment::Center),
    )
    .padding([2, 2])
    .width(Length::Fill)
    .style(move |_, status| style::ghost_button_style(&p_open, status))
    .on_press(Action::Navigate(NavSection::Call));

    let mic_btn = button(
        container(icons::icon_filled(mic_icon, 12.0, mic_icon_col))
            .width(Length::Fixed(23.0))
            .height(Length::Fixed(23.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(mic_fill.into()),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )
    .padding(0)
    .style(move |_, status| style::ghost_button_style(&p_mic, status))
    .on_press(Action::ToggleCallMute);

    let hang_btn = button(
        container(icons::icon_filled(IconKind::Hangup, 12.0, Color::WHITE))
            .width(Length::Fixed(23.0))
            .height(Length::Fixed(23.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(danger.into()),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )
    .padding(0)
    .style(move |_, status| style::ghost_button_style(&p_hang, status))
    .on_press(Action::LeaveCall);

    container(
        column![
            top_btn,
            container(style::divider_h(pal)).padding([0, 4]),
            row![mic_btn, hang_btn]
                .spacing(5)
                .align_y(Alignment::Center),
        ]
        .spacing(6)
        .align_x(Alignment::Center),
    )
    .width(Length::Fixed(60.0))
    .padding([7, 4])
    .style(move |_| container::Style {
        background: Some(surface.into()),
        border: Border {
            radius: border::Radius::from(14.0),
            width: 1.0,
            color: border_col,
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, shadow_alpha),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    })
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for incoming call overlay card"
)]
pub(super) fn render_incoming_call_overlay<'a>(
    ws: &'a Workspace,
    call: &'a messenger_protocol::call::CallStateDto,
    pal: &Palette,
    pulse_phase: f32,
) -> Element<'a, Action> {
    let chat_title = ws.chats.iter().find(|c| c.id == call.chat_id).map_or_else(
        || "Групповой звонок".to_owned(),
        |c| crate::format::format_chat_title(c, &ws.users),
    );
    let caller = crate::format::resolve_user_name(&ws.users, call.initiator_id);
    let surface = pal.surface;
    let ok = pal.ok;
    let p_dec = *pal;
    let border_col = Color { a: 0.45, ..ok };
    let shadow_alpha = if pal.is_light { 0.16 } else { 0.48 };

    let card = container(
        column![
            row![
                view_chat::render_user_avatar_plain(ws, call.initiator_id, 42.0),
                column![
                    row![
                        icons::pulse_dot(ok, 8.0, pulse_phase),
                        text("Входящий звонок")
                            .size(11)
                            .font(style::font_semibold())
                            .color(ok),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                    text(chat_title)
                        .size(14)
                        .font(style::font_bold())
                        .color(pal.text_primary),
                    text(caller).size(12).color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(12)
            .align_y(Alignment::Center),
            row![
                button(
                    row![
                        icons::icon_filled(IconKind::Phone, 15.0, Color::WHITE),
                        text("Принять")
                            .size(12)
                            .font(style::font_semibold())
                            .color(Color::WHITE),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 12])
                .style(move |_, status| button::Style {
                    background: Some(
                        Color {
                            a: if matches!(status, button::Status::Hovered) {
                                0.88
                            } else {
                                1.0
                            },
                            ..ok
                        }
                        .into(),
                    ),
                    border: Border {
                        radius: border::Radius::from(10.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Action::AcceptIncomingCall {
                    call_id: call.call_id,
                    chat_id: call.chat_id,
                }),
                button(
                    row![
                        icons::icon_filled(IconKind::Hangup, 15.0, Color::WHITE),
                        text("Отклонить")
                            .size(12)
                            .font(style::font_semibold())
                            .color(Color::WHITE),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 12])
                .style(move |_, status| {
                    let mut st = style::danger_button(&p_dec, status);
                    st.border.radius = border::Radius::from(10.0);
                    st
                })
                .on_press(Action::DeclineIncomingCall),
            ]
            .spacing(8)
            .width(Length::Fill),
        ]
        .spacing(12),
    )
    .width(Length::Fixed(316.0))
    .padding(14)
    .style(move |_| container::Style {
        background: Some(surface.into()),
        border: Border {
            radius: border::Radius::from(14.0),
            width: 1.0,
            color: border_col,
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, shadow_alpha),
            offset: iced::Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..Default::default()
    });

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: 52.0,
            right: 22.0,
            bottom: 0.0,
            left: 0.0,
        })
        .align_x(Alignment::End)
        .align_y(Alignment::Start)
        .into()
}
