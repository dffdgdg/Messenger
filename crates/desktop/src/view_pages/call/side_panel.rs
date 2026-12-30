use iced::widget::{button, column, container, row, slider, space, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::ids::UserId;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, CallSidePanel, Workspace, view_chat};
#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for ephemeral in-call chat panel"
)]
pub(super) fn render_call_chat_panel<'a>(
    ws: &'a Workspace,
    call: &'a crate::ActiveCallSession,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_sw = *pal;
    let p_cl = *pal;
    let p_in = *pal;
    let p_send = *pal;

    let header = container(
        row![
            column![
                text("Чат звонка")
                    .size(14)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                text("Временный · очистится после звонка")
                    .size(10)
                    .color(pal.text_muted),
            ]
            .spacing(3),
            space::horizontal(),
            button(icons::icon(IconKind::Group, 15.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_sw, status))
                .on_press(Action::SetCallSidePanel(CallSidePanel::Participants)),
            button(icons::icon(IconKind::Close, 15.0, pal.text_muted))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_cl, status))
                .on_press(Action::SetCallSidePanel(CallSidePanel::None)),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([12, 14]);

    let body: Element<'a, Action> = if call.chat_messages.is_empty() {
        container(
            column![
                icons::icon(IconKind::Chat, 28.0, pal.border_strong),
                text("Пока нет сообщений")
                    .size(12)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                text("Сообщения видны только во время звонка")
                    .size(11)
                    .color(pal.text_muted),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .padding(16)
        .into()
    } else {
        let mut msg_col = column![].spacing(8).width(Length::Fill).padding([10, 12]);
        for m in &call.chat_messages {
            let is_own = m.sender_id == ws.user.id;
            let sender = format::resolve_user_name(&ws.users, m.sender_id);
            let bg = if is_own {
                pal.own_bubble
            } else {
                pal.surface_alt
            };
            let fg = if is_own {
                pal.own_text
            } else {
                pal.text_primary
            };
            let meta = if is_own && !pal.is_light {
                Color::from_rgba(1.0, 1.0, 1.0, 0.72)
            } else {
                pal.text_muted
            };
            let mut inner = column![].spacing(2);
            if !is_own {
                inner = inner.push(
                    text(sender)
                        .size(10)
                        .font(style::font_semibold())
                        .color(pal.brand_text),
                );
            }
            inner = inner.push(text(m.content.as_str()).size(12).color(fg));
            inner = inner.push(
                row![
                    space::horizontal(),
                    text(format::format_time_hm(m.created_at))
                        .size(9)
                        .color(meta),
                ]
                .width(Length::Fill),
            );
            let bubble = container(inner)
                .padding([7, 10])
                .max_width(236.0)
                .style(move |_| container::Style {
                    background: Some(bg.into()),
                    border: Border {
                        radius: border::Radius::from(10.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });
            let aligned = if is_own {
                row![space::horizontal(), bubble].width(Length::Fill)
            } else {
                row![
                    view_chat::render_user_avatar_plain(ws, m.sender_id, 26.0),
                    bubble,
                    space::horizontal(),
                ]
                .spacing(6)
                .align_y(Alignment::End)
                .width(Length::Fill)
            };
            msg_col = msg_col.push(aligned);
        }
        style::styled_scroll(pal, msg_col)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    };

    let can_send = !call.chat_input.trim().is_empty();
    let composer = container(
        row![
            text_input("Сообщение в звонок...", &call.chat_input)
                .on_input(Action::CallChatInputChanged)
                .on_submit(Action::SendCallChat)
                .padding([8, 10])
                .size(12)
                .style(move |_, status| style::login_input_style(&p_in, status)),
            button(
                container(icons::icon_filled(IconKind::Send, 15.0, Color::WHITE))
                    .width(Length::Fixed(32.0))
                    .height(Length::Fixed(32.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .style(move |_, status| {
                let mut st = style::primary_button(&p_send, can_send, status);
                st.border.radius = border::Radius::from(999.0);
                st
            })
            .on_press_maybe(can_send.then_some(Action::SendCallChat)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 12]);

    let panel_bg = pal.surface;
    container(
        column![
            header,
            style::divider_h(pal),
            body,
            style::divider_h(pal),
            composer,
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fixed(308.0))
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(panel_bg.into()),
        ..Default::default()
    })
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for call participants drawer with speaking ring and mute badge"
)]
pub(super) fn render_call_participants_panel<'a>(
    ws: &'a Workspace,
    call: &'a crate::ActiveCallSession,
    tile_list: &[UserId],
    pal: &Palette,
) -> Element<'a, Action> {
    let p_sw = *pal;
    let p_cl = *pal;

    let header = container(
        row![
            text("Участники")
                .size(14)
                .font(style::font_semibold())
                .color(pal.text_primary),
            style::pill_badge(tile_list.len().to_string(), pal.brand_soft, pal.brand_text),
            space::horizontal(),
            button(icons::icon(IconKind::Chat, 15.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_sw, status))
                .on_press(Action::SetCallSidePanel(CallSidePanel::Chat)),
            button(icons::icon(IconKind::Close, 15.0, pal.text_muted))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_cl, status))
                .on_press(Action::SetCallSidePanel(CallSidePanel::None)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([12, 14]);

    let mut list_col = column![].spacing(4).width(Length::Fill).padding([10, 10]);
    for &uid in tile_list {
        let name = format::resolve_user_name(&ws.users, uid);
        let is_self = uid == ws.user.id;
        let is_muted = call.muted_user_ids.contains(&uid) || (is_self && call.muted);
        let is_speaking = !is_muted && call.speaking_user_ids.contains(&uid);
        let ok_col = pal.ok;
        let p_row = *pal;

        let status_text = if is_speaking {
            ("Говорит", pal.ok)
        } else if is_muted {
            ("Микрофон выкл.", pal.text_muted)
        } else {
            ("В звонке", pal.text_secondary)
        };

        let av: Element<'a, Action> = if is_speaking {
            container(view_chat::render_user_avatar_plain(ws, uid, 34.0))
                .padding(2)
                .style(move |_| container::Style {
                    border: Border {
                        radius: border::Radius::from(999.0),
                        width: 2.0,
                        color: ok_col,
                    },
                    ..Default::default()
                })
                .into()
        } else {
            view_chat::render_user_avatar_plain(ws, uid, 36.0)
        };

        let mut name_line = row![
            text(name)
                .size(13)
                .font(style::font_semibold())
                .color(pal.text_primary),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if is_self {
            name_line = name_line.push(style::pill_badge(
                "Вы".to_owned(),
                pal.brand_soft,
                pal.brand_text,
            ));
        }

        let mut row_inner = row![
            av,
            column![name_line, text(status_text.0).size(11).color(status_text.1),]
                .spacing(1)
                .width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill);

        if is_muted {
            row_inner = row_inner.push(
                container(icons::icon_filled(IconKind::MicOff, 14.0, Color::WHITE))
                    .width(Length::Fixed(26.0))
                    .height(Length::Fixed(26.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(|_| container::Style {
                        background: Some(Color::from_rgba(0.09, 0.11, 0.22, 0.88).into()),
                        border: Border {
                            radius: border::Radius::from(8.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
            );
        }

        list_col = list_col.push(
            button(row_inner)
                .width(Length::Fill)
                .padding([7, 8])
                .style(move |_, status| style::ghost_button_style(&p_row, status))
                .on_press(Action::OpenUserProfileModal(uid)),
        );
        if !is_self {
            let vol = call
                .participant_volumes
                .get(&uid)
                .copied()
                .unwrap_or(1.0)
                .clamp(0.0, 1.5);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "volume clamped to 0.0..=1.5 mapped to 0..=150%"
            )]
            let pct = (vol * 100.0).round() as u32;
            let p_speaker = *pal;
            let peer_muted = vol <= 0.01;
            list_col = list_col.push(
                container(
                    row![
                        button(icons::icon(
                            if peer_muted {
                                IconKind::SpeakerMute
                            } else {
                                IconKind::Speaker
                            },
                            15.0,
                            if peer_muted {
                                pal.danger
                            } else {
                                pal.text_secondary
                            },
                        ))
                        .padding(3)
                        .style(move |_, status| style::ghost_button_style(&p_speaker, status))
                        .on_press(Action::ToggleMuteParticipant(uid)),
                        slider(0.0..=1.5, vol, move |v| Action::SetParticipantVolume {
                            user_id: uid,
                            volume: v,
                        })
                        .step(0.05_f32)
                        .width(Length::Fill),
                        text(format!("{pct}%"))
                            .size(10)
                            .font(style::font_medium())
                            .color(pal.text_secondary),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .padding(iced::Padding {
                    top: 0.0,
                    right: 10.0,
                    bottom: 6.0,
                    left: 50.0,
                }),
            );
        }
    }

    let panel_bg = pal.surface;
    container(
        column![
            header,
            style::divider_h(pal),
            style::styled_scroll(pal, list_col)
                .width(Length::Fill)
                .height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fixed(308.0))
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(panel_bg.into()),
        ..Default::default()
    })
    .into()
}
