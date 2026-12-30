mod activities;
mod side_panel;
mod stage;

use self::side_panel::{render_call_chat_panel, render_call_participants_panel};
use self::stage::{presentation_short_label, render_presentation_stage, render_share_popover};

use iced::widget::{button, column, container, mouse_area, row, space, stack, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::call::CallPresentationKind;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, CallSidePanel, Workspace, view_chat};
#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for active Call tiles, floating pills, and chat FAB"
)]
pub fn render_call_page<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let Some(call) = &ws.active_call else {
        return container(
            column![
                icons::icon(IconKind::Phone, 40.0, pal.border_strong),
                text("Нет активного звонка")
                    .size(15)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into();
    };

    let chat_title = ws.chats.iter().find(|c| c.id == call.chat_id).map_or_else(
        || "Звонок".to_owned(),
        |c| format::format_chat_title(c, &ws.users),
    );

    let mut tile_list: Vec<_> = call.participants.clone();
    if !tile_list.contains(&ws.user.id) {
        tile_list.insert(0, ws.user.id);
    }
    let participants_count = tile_list.len().max(1);
    let participants_active = call.side_panel == CallSidePanel::Participants;
    let chat_panel_active = call.side_panel == CallSidePanel::Chat;
    let p_part_btn = *pal;

    let mut top_pills = row![
        space::horizontal(),
        container(
            row![
                text(chat_title)
                    .size(13)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                text("|").size(13).color(pal.border_strong),
                text(format::format_elapsed_secs(call.elapsed_secs))
                    .size(13)
                    .font(style::font_medium())
                    .color(pal.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([8, 18])
        .style({
            let p = *pal;
            move |_| style::floating_pill_style(&p)
        }),
    ]
    .spacing(10)
    .width(Length::Fill)
    .padding([16, 22])
    .align_y(Alignment::Center);

    if !call.audio_connected {
        top_pills = top_pills.push(
            button(
                container(
                    row![
                        container(space::horizontal())
                            .width(Length::Fixed(7.0))
                            .height(Length::Fixed(7.0))
                            .style({
                                let dot_col = pal.warn;
                                move |_| container::Style {
                                    background: Some(dot_col.into()),
                                    border: Border {
                                        radius: border::Radius::from(999.0),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }
                            }),
                        text(if call.reconnect_attempt > 1 {
                            format!("Переподключение ({}) · повторить", call.reconnect_attempt)
                        } else {
                            "Подключение аудио...".to_owned()
                        })
                        .size(11)
                        .font(style::font_medium())
                        .color(pal.text_secondary),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .style({
                    let p = *pal;
                    move |_| style::floating_pill_style(&p)
                }),
            )
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(Action::ReconnectCallAudio),
        );
    }

    let presentation = call.presentation.as_ref();
    let stage_active = presentation.is_some() && !call.stage_collapsed;
    let can_stop_pres = presentation.is_some_and(|p| {
        p.presenter_id == ws.user.id
            || ws.user.roles.is_admin
            || ws
                .chat_active_call
                .as_ref()
                .is_some_and(|c| c.call_id == call.call_id && c.initiator_id == ws.user.id)
    });

    if let Some(pres) = presentation
        && call.stage_collapsed
    {
        let p_ret = *pal;
        let ret_label = presentation_short_label(ws, pres);
        top_pills = top_pills.push(
            button(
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
                        text(format!("Смотреть: {ret_label}"))
                            .size(12)
                            .font(style::font_semibold())
                            .color(Color::WHITE),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([8, 14])
                .style(move |_| container::Style {
                    background: Some(p_ret.brand.into()),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        width: 1.0,
                        color: p_ret.brand,
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(Action::ToggleStageCollapsed),
        );
    }

    top_pills = top_pills
        .push(
            button(
                container(
                    row![
                        icons::icon(
                            IconKind::Group,
                            14.0,
                            if participants_active {
                                Color::WHITE
                            } else {
                                pal.text_primary
                            },
                        ),
                        text(participants_count.to_string())
                            .size(13)
                            .font(style::font_semibold())
                            .color(if participants_active {
                                Color::WHITE
                            } else {
                                pal.text_primary
                            }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([8, 14])
                .style(move |_| {
                    if participants_active {
                        container::Style {
                            background: Some(p_part_btn.brand.into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                width: 1.0,
                                color: p_part_btn.brand,
                            },
                            ..Default::default()
                        }
                    } else {
                        style::floating_pill_style(&p_part_btn)
                    }
                }),
            )
            .padding(0)
            .style(|_, _| button::Style::default())
            .on_press(Action::SetCallSidePanel(CallSidePanel::Participants)),
        )
        .push(space::horizontal());

    let shown: Vec<_> = tile_list.iter().copied().take(6).collect();
    let per_row = if shown.len() <= 2 {
        shown.len().max(1)
    } else if shown.len() <= 4 {
        2
    } else {
        3
    };
    let avatar_sz = if shown.len() <= 4 { 74.0 } else { 60.0 };

    let mut grid = column![]
        .spacing(14)
        .width(Length::Fill)
        .height(Length::Fill);
    for chunk in shown.chunks(per_row) {
        let mut g_row = row![].spacing(14).width(Length::Fill).height(Length::Fill);
        for &uid in chunk {
            let name = format::resolve_user_name(&ws.users, uid);
            let is_muted = call.muted_user_ids.contains(&uid) || (uid == ws.user.id && call.muted);
            let is_speaking = !is_muted && call.speaking_user_ids.contains(&uid);
            let ok_col = pal.ok;
            let p_tile = *pal;

            let tile_base = container(view_chat::render_user_avatar_plain(ws, uid, avatar_sz))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| {
                    let mut st = style::call_tile_style(&p_tile);
                    if is_speaking {
                        st.border = Border {
                            radius: border::Radius::from(14.0),
                            width: 2.5,
                            color: ok_col,
                        };
                        st.shadow = iced::Shadow {
                            color: Color {
                                a: if p_tile.is_light { 0.28 } else { 0.42 },
                                ..ok_col
                            },
                            offset: iced::Vector::ZERO,
                            blur_radius: 14.0,
                        };
                    }
                    st
                });

            let name_pill = container(
                container(
                    text(name)
                        .size(12)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([5, 12])
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.11, 0.13, 0.17, 0.88).into()),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(14)
            .align_x(Alignment::Start)
            .align_y(Alignment::End);

            let mute_badge: Element<'a, Action> = if is_muted {
                container(
                    container(icons::icon_filled(IconKind::MicOff, 16.0, Color::WHITE))
                        .width(Length::Fixed(30.0))
                        .height(Length::Fixed(30.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(|_| container::Style {
                            background: Some(Color::from_rgba(0.09, 0.11, 0.22, 0.88).into()),
                            border: Border {
                                radius: border::Radius::from(9.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(14)
                .align_x(Alignment::End)
                .align_y(Alignment::End)
                .into()
            } else {
                container(space::horizontal())
                    .width(Length::Fixed(0.0))
                    .height(Length::Fixed(0.0))
                    .into()
            };

            g_row = g_row.push(stack![tile_base, name_pill, mute_badge]);
        }
        grid = grid.push(g_row);
    }

    let p_g1 = *pal;
    let p_g2 = *pal;
    let p_g3 = *pal;
    let p_fab = *pal;
    let p_danger = *pal;
    let rnnoise_col = if call.rnnoise_enabled {
        pal.brand
    } else {
        pal.text_muted
    };
    let mute_col = if call.muted {
        Color::WHITE
    } else {
        pal.text_primary
    };
    let mute_bg = if call.muted { Some(pal.danger) } else { None };
    let fab_icon_col = if chat_panel_active {
        Color::WHITE
    } else {
        pal.text_primary
    };

    let share_active = presentation.is_some() || call.share_menu_open;
    let p_share = *pal;
    let share_label = match presentation.map(|p| &p.kind) {
        Some(CallPresentationKind::Whiteboard) => "Показ: Доска",
        Some(CallPresentationKind::Kanban { .. }) => "Показ: Канбан",
        Some(CallPresentationKind::Screen) => "Показ: Экран",
        Some(CallPresentationKind::Timer { .. }) => "Показ: Таймер",
        Some(CallPresentationKind::Poker { .. }) => "Показ: Покер",
        None => "Показать",
    };
    let controls = container(
        row![
            button(
                row![
                    icons::icon(
                        IconKind::Edit,
                        15.0,
                        if share_active {
                            Color::WHITE
                        } else {
                            pal.text_primary
                        },
                    ),
                    text(share_label)
                        .size(12)
                        .font(style::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(if share_active {
                            Color::WHITE
                        } else {
                            pal.text_primary
                        }),
                    icons::icon(
                        IconKind::ChevronDown,
                        12.0,
                        if share_active {
                            Color::WHITE
                        } else {
                            pal.text_muted
                        },
                    ),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(move |_, status| {
                if share_active {
                    style::primary_button(&p_share, true, status)
                } else {
                    style::ghost_button_style(&p_share, status)
                }
            })
            .on_press(Action::ToggleShareMenu),
            button(icons::icon_state(
                IconKind::MicSpark,
                20.0,
                rnnoise_col,
                call.rnnoise_enabled,
            ))
            .padding([8, 12])
            .style(move |_, status| style::ghost_button_style(&p_g1, status))
            .on_press(Action::ToggleCallRnnoise),
            button(icons::icon(IconKind::Settings, 19.0, pal.text_secondary))
                .padding([8, 10])
                .style(move |_, status| style::ghost_button_style(&p_g3, status))
                .on_press(Action::OpenCallAudioSettings),
            button(
                container(icons::icon_filled(
                    if call.muted {
                        IconKind::MicOff
                    } else {
                        IconKind::Mic
                    },
                    19.0,
                    mute_col,
                ))
                .width(Length::Fixed(38.0))
                .height(Length::Fixed(34.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: mute_bg.map(Into::into),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(move |_, status| style::ghost_button_style(&p_g2, status))
            .on_press(Action::ToggleCallMute),
            button(
                container(icons::icon_filled(IconKind::Hangup, 20.0, Color::WHITE))
                    .padding([4, 14])
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding([6, 4])
            .style(move |_, status| {
                let mut st = style::danger_button(&p_danger, status);
                st.border.radius = border::Radius::from(999.0);
                st
            })
            .on_press(Action::LeaveCall),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding([8, 16])
    .style({
        let p = *pal;
        move |_| style::floating_pill_style(&p)
    });

    let unread_call_chat = call.unread_chat_count;
    let chat_fab_btn = button(
        container(icons::icon(IconKind::Chat, 20.0, fab_icon_col))
            .width(Length::Fixed(48.0))
            .height(Length::Fixed(48.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style({
                let p = *pal;
                move |_| {
                    if chat_panel_active {
                        container::Style {
                            background: Some(p.brand.into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                width: 1.0,
                                color: p.brand,
                            },
                            shadow: iced::Shadow {
                                color: Color::from_rgba(
                                    0.0,
                                    0.0,
                                    0.0,
                                    if p.is_light { 0.14 } else { 0.44 },
                                ),
                                offset: iced::Vector::new(0.0, 4.0),
                                blur_radius: 16.0,
                            },
                            ..Default::default()
                        }
                    } else {
                        style::floating_pill_style(&p)
                    }
                }
            }),
    )
    .padding(0)
    .style(move |_, status| style::ghost_button_style(&p_fab, status))
    .on_press(Action::SetCallSidePanel(CallSidePanel::Chat));

    let chat_fab: Element<'a, Action> = if unread_call_chat > 0 {
        stack![
            chat_fab_btn,
            container(style::pill_badge(
                unread_call_chat.to_string(),
                pal.danger,
                Color::WHITE
            ))
            .width(Length::Fixed(52.0))
            .height(Length::Fixed(52.0))
            .align_x(Alignment::End)
            .align_y(Alignment::Start),
        ]
        .width(Length::Fixed(52.0))
        .height(Length::Fixed(52.0))
        .into()
    } else {
        chat_fab_btn.into()
    };

    let bottom_bar = row![space::horizontal(), controls, space::horizontal(), chat_fab,]
        .width(Length::Fill)
        .padding([12, 24])
        .align_y(Alignment::Center);

    let stage: Element<'a, Action> = if let Some(pres) = presentation
        && stage_active
    {
        render_presentation_stage(ws, call, pres, &tile_list, can_stop_pres, pal)
    } else {
        grid.into()
    };

    let mut center_col = column![
        top_pills,
        container(stage)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([0, 20]),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    if let Some(pending_kind) = &call.pending_takeover {
        let presenter_name = presentation.map_or_else(
            || "другой участник".to_owned(),
            |p| format::resolve_user_name(&ws.users, p.presenter_id),
        );
        let p_yes = *pal;
        let p_no = *pal;
        let next_kind = pending_kind.clone();
        center_col = center_col.push(
            container(style::surface_card(
                pal,
                12.0,
                10,
                row![
                    text(format!(
                        "Сейчас показ ведёт {presenter_name}. Заменить на ваш показ?"
                    ))
                    .size(12)
                    .font(style::font_medium())
                    .color(pal.text_primary),
                    button(
                        text("Отмена")
                            .size(12)
                            .font(style::font_medium())
                            .color(pal.text_secondary),
                    )
                    .padding([5, 11])
                    .style(move |_, status| style::outline_button(&p_no, status))
                    .on_press(Action::CancelTakeoverPresentation),
                    button(
                        text("Заменить")
                            .size(12)
                            .font(style::font_semibold())
                            .color(Color::WHITE),
                    )
                    .padding([5, 12])
                    .style(move |_, status| style::primary_button(&p_yes, true, status))
                    .on_press(Action::StartCallPresentation {
                        kind: next_kind,
                        force: true,
                    }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            ))
            .width(Length::Fill)
            .padding([4, 24])
            .align_x(Alignment::Center),
        );
    }

    if let Some(note) = &call.media_note {
        center_col = center_col.push(
            container(style::system_pill(pal, note.clone()))
                .width(Length::Fill)
                .padding([4, 0])
                .align_x(Alignment::Center),
        );
    }
    center_col = center_col.push(bottom_bar);

    let center_area: Element<'a, Action> = if call.share_menu_open {
        let menu = render_share_popover(ws, call, can_stop_pres, pal);
        let backdrop = mouse_area(
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Action::CloseShareMenu);
        let floating_menu = container(menu)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 24.0,
                bottom: 78.0,
                left: 24.0,
            })
            .align_x(Alignment::Center)
            .align_y(Alignment::End);
        stack![center_col, backdrop, floating_menu].into()
    } else {
        center_col.into()
    };

    let panel_ease = style::ease_out_cubic(ws.anim.call_panel);
    let shown_panel = if call.side_panel == CallSidePanel::None {
        ws.anim.last_call_panel
    } else {
        call.side_panel
    };
    let panel_width = (308.0 * panel_ease).round();
    if (call.side_panel != CallSidePanel::None || panel_ease > 0.01) && panel_width >= 2.0 {
        let inner_panel = match shown_panel {
            CallSidePanel::Participants => {
                render_call_participants_panel(ws, call, &tile_list, pal)
            }
            CallSidePanel::Chat | CallSidePanel::None => render_call_chat_panel(ws, call, pal),
        };
        row![
            center_area,
            style::divider_v(pal),
            container(inner_panel)
                .width(Length::Fixed(panel_width))
                .height(Length::Fill)
                .clip(true),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        center_area
    }
}
