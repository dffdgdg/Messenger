//! Persistent call history page with direction filters, duration, and quick redial/join.

use iced::widget::{button, column, container, row, space, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::call::{CallHistoryDirection, CallHistoryFilter, CallHistoryItemDto};
use messenger_protocol::enums::ChatType;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace, view_chat};

const FILTER_CHIPS: &[(CallHistoryFilter, &str)] = &[
    (CallHistoryFilter::All, "Все"),
    (CallHistoryFilter::Missed, "Пропущенные"),
    (CallHistoryFilter::Incoming, "Входящие"),
    (CallHistoryFilter::Outgoing, "Исходящие"),
];

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Call History header, filter chips, error banner, and empty states"
)]
pub fn render_call_history_page<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let compact = ws.window_width < 560.0;
    let p_ref = *pal;

    let count_badge: Element<'a, Action> = if ws.call_history.is_empty() {
        space::horizontal().width(Length::Fixed(0.0)).into()
    } else {
        style::pill_badge(
            ws.call_history.len().to_string(),
            pal.brand_soft,
            pal.brand_text,
        )
    };

    let top_row = row![
        column![
            row![
                text("История звонков")
                    .size(if compact { 20 } else { 24 })
                    .font(style::font_bold())
                    .color(pal.text_primary),
                count_badge,
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            text("Входящие, исходящие и пропущенные звонки по всем вашим чатам")
                .size(12)
                .color(pal.text_muted),
        ]
        .spacing(3)
        .width(Length::Fill),
        button(icons::icon(IconKind::Refresh, 16.0, pal.text_secondary))
            .padding(9)
            .style(move |_, status| style::outline_button(&p_ref, status))
            .on_press(Action::RefreshCallHistory),
    ]
    .spacing(10)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let mut filter_row = row![].spacing(6).align_y(Alignment::Center);
    for &(filter, label) in FILTER_CHIPS {
        let active = ws.call_history_filter == filter;
        let p_chip = *pal;
        let fg = if active {
            Color::WHITE
        } else {
            pal.text_secondary
        };
        filter_row = filter_row.push(
            button(
                text(label)
                    .size(12)
                    .font(if active {
                        style::font_semibold()
                    } else {
                        style::font_medium()
                    })
                    .color(fg),
            )
            .padding([6, 12])
            .style(move |_, status| {
                if active {
                    style::primary_button(&p_chip, true, status)
                } else {
                    style::outline_button(&p_chip, status)
                }
            })
            .on_press(Action::SetCallHistoryFilter(filter)),
        );
    }

    let mut content = column![top_row, filter_row].spacing(14).width(Length::Fill);

    if let Some(err) = &ws.call_history_error {
        let p_retry = *pal;
        content = content.push(
            container(
                row![
                    icons::icon(IconKind::Warn, 15.0, pal.danger),
                    text(err.as_str())
                        .size(12)
                        .color(pal.danger)
                        .width(Length::Fill),
                    button(
                        text("Повторить")
                            .size(12)
                            .font(style::font_medium())
                            .color(pal.text_primary),
                    )
                    .padding([5, 10])
                    .style(move |_, status| style::outline_button(&p_retry, status))
                    .on_press(Action::RefreshCallHistory),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 14])
            .style({
                let p = *pal;
                move |_| container::Style {
                    background: Some(
                        Color {
                            a: if p.is_light { 0.10 } else { 0.18 },
                            ..p.danger
                        }
                        .into(),
                    ),
                    border: Border {
                        radius: border::Radius::from(12.0),
                        width: 1.0,
                        color: p.danger,
                    },
                    ..Default::default()
                }
            }),
        );
    }

    let body: Element<'a, Action> = if ws.call_history_loading && ws.call_history.is_empty() {
        container(
            column![
                icons::icon(IconKind::Phone, 36.0, pal.border_strong),
                text("Загрузка истории звонков…")
                    .size(13)
                    .color(pal.text_muted),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([64, 24])
        .align_x(Alignment::Center)
        .into()
    } else if ws.call_history.is_empty() {
        let empty_title = match ws.call_history_filter {
            CallHistoryFilter::All => "Звонков пока нет",
            CallHistoryFilter::Missed => "Пропущенных звонков нет",
            CallHistoryFilter::Incoming => "Входящих звонков нет",
            CallHistoryFilter::Outgoing => "Исходящих звонков нет",
        };
        container(
            column![
                icons::icon(IconKind::Phone, 40.0, pal.border_strong),
                text(empty_title)
                    .size(15)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
                text("Нажмите иконку трубки в любом чате, чтобы начать звонок")
                    .size(12)
                    .color(pal.text_muted),
            ]
            .spacing(8)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([64, 24])
        .align_x(Alignment::Center)
        .into()
    } else {
        let mut list = column![].spacing(6).width(Length::Fill);
        for item in &ws.call_history {
            list = list.push(render_call_row(ws, item, pal, compact));
        }
        if ws.call_history_has_more {
            let p_more = *pal;
            list = list.push(
                container(
                    button(
                        text(if ws.call_history_loading {
                            "Загрузка…"
                        } else {
                            "Показать ещё"
                        })
                        .size(12)
                        .font(style::font_medium())
                        .color(pal.text_primary),
                    )
                    .padding([8, 18])
                    .style(move |_, status| style::outline_button(&p_more, status))
                    .on_press_maybe(
                        (!ws.call_history_loading).then_some(Action::LoadMoreCallHistory),
                    ),
                )
                .width(Length::Fill)
                .padding([8, 0])
                .align_x(Alignment::Center),
            );
        }
        list.into()
    };

    content = content.push(body);

    let outer = container(content)
        .width(Length::Fill)
        .max_width(860.0)
        .padding(if compact { [16, 14] } else { [24, 28] });

    style::styled_scroll(
        pal,
        container(outer)
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for a single call history row with avatar, status, duration, and quick actions"
)]
fn render_call_row<'a>(
    ws: &'a Workspace,
    item: &'a CallHistoryItemDto,
    pal: &Palette,
    compact: bool,
) -> Element<'a, Action> {
    let chat = ws.chats.iter().find(|c| c.id == item.chat_id);
    let title = chat.map_or_else(
        || format!("Чат #{}", item.chat_id),
        |c| format::format_chat_title(c, &ws.users),
    );
    let is_direct = chat.is_some_and(|c| c.chat_type == ChatType::Direct);
    let peer_uid = chat.and_then(|c| c.peer_user_id).or(item.initiator_id);

    let avatar: Element<'a, Action> = if let Some(c) = chat {
        view_chat::render_chat_avatar(ws, c, 40.0)
    } else if let Some(uid) = peer_uid {
        view_chat::render_user_avatar_plain(ws, uid, 40.0)
    } else {
        container(icons::icon(IconKind::Phone, 18.0, pal.brand_text))
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(40.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style({
                let bg = pal.brand_soft;
                move |_| container::Style {
                    background: Some(bg.into()),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            })
            .into()
    };

    let (dir_label, dir_color) = if item.is_active {
        ("Идёт сейчас", pal.ok)
    } else {
        match item.direction {
            CallHistoryDirection::Missed => ("Пропущенный", pal.danger),
            CallHistoryDirection::Incoming => ("Входящий", pal.ok),
            CallHistoryDirection::Outgoing => {
                if item.answered_at.is_some() {
                    ("Исходящий", pal.brand_text)
                } else {
                    ("Исходящий · без ответа", pal.text_muted)
                }
            }
        }
    };

    let mut meta_row = row![
        if item.is_active {
            style::status_dot(pal.ok, 8.0)
        } else {
            icons::call_direction_icon(item.direction, 13.0, dir_color)
        },
        text(dir_label).size(12).color(dir_color),
    ]
    .spacing(5)
    .align_y(Alignment::Center);

    if item.duration_seconds > 0 {
        meta_row = meta_row
            .push(text("·").size(12).color(pal.text_muted))
            .push(
                text(format::format_elapsed_secs(u64::from(
                    item.duration_seconds,
                )))
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            );
    }

    if !is_direct && item.joined_user_ids.len() > 1 {
        let count_str = format::ru_plural(
            item.joined_user_ids.len() as u64,
            "участник",
            "участника",
            "участников",
        );
        meta_row = meta_row
            .push(text("·").size(12).color(pal.text_muted))
            .push(text(count_str).size(11).color(pal.text_muted));
    }

    let title_color = if !item.is_active && item.direction == CallHistoryDirection::Missed {
        pal.danger
    } else {
        pal.text_primary
    };

    let time_label = format::format_chat_list_time(item.started_at);
    let info_col = column![
        text(title)
            .size(14)
            .font(style::font_semibold())
            .color(title_color),
        meta_row,
    ]
    .spacing(3)
    .width(Length::Fill);

    let p_chat = *pal;
    let p_call = *pal;
    let call_action = if item.is_active {
        Action::JoinCallFromHistory {
            chat_id: item.chat_id,
            call_id: item.call_id,
        }
    } else {
        Action::StartCallForChat(item.chat_id)
    };

    let call_btn: Element<'a, Action> = if item.is_active {
        button(
            row![
                icons::icon_filled(IconKind::Phone, 14.0, Color::WHITE),
                text(if compact {
                    "Войти"
                } else {
                    "Присоединиться"
                })
                .size(12)
                .font(style::font_semibold())
                .color(Color::WHITE),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([7, 12])
        .style({
            let ok = pal.ok;
            move |_, status| {
                let hovered = matches!(status, button::Status::Hovered);
                button::Style {
                    background: Some(
                        Color {
                            a: if hovered { 0.88 } else { 1.0 },
                            ..ok
                        }
                        .into(),
                    ),
                    text_color: Color::WHITE,
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            }
        })
        .on_press(call_action)
        .into()
    } else {
        button(icons::icon(IconKind::Phone, 16.0, pal.brand_text))
            .padding(8)
            .style(move |_, status| style::ghost_button_style(&p_call, status))
            .on_press(call_action)
            .into()
    };

    let chat_btn = button(icons::icon(IconKind::Chat, 16.0, pal.text_secondary))
        .padding(8)
        .style(move |_, status| style::ghost_button_style(&p_chat, status))
        .on_press(Action::OpenChatFromCallHistory(item.chat_id));

    let mut row_content = row![avatar, info_col]
        .spacing(12)
        .align_y(Alignment::Center);
    if !compact {
        row_content = row_content.push(text(time_label).size(12).color(pal.text_muted));
    }
    row_content = row_content.push(chat_btn).push(call_btn);

    style::surface_card(pal, 14.0, 12, row_content)
}
