use super::super::avatars::render_user_avatar_plain;
use super::message_row::render_message_row;

use iced::widget::{button, column, container, row, space, text};
use iced::{Alignment, Border, Element, Length, border};
use messenger_client_core::cache::OutboxStatus;
use messenger_protocol::chat::ChatDto;
use messenger_protocol::enums::MessageKind;

use crate::format;
use crate::icons;
use crate::style::{self, Palette};
use crate::{Action, Workspace};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for message feed with grouping, date separators, and outbox"
)]
pub(super) fn render_message_feed<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
) -> Element<'a, Action> {
    let mut feed = column![].spacing(2).padding([16, 0]).width(Length::Fill);

    if ws.has_older {
        let p_out = *pal;
        let label = if ws.loading_older {
            "Загрузка ранних сообщений…"
        } else {
            "Загрузить ранние сообщения"
        };
        let mut btn = button(
            text(label)
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
        )
        .padding([6, 14])
        .style(move |_, status| style::outline_button(&p_out, status));
        if !ws.loading_older {
            btn = btn.on_press(Action::LoadOlder);
        }
        feed = feed.push(
            container(btn)
                .width(Length::Fill)
                .padding([0, 0])
                .align_x(Alignment::Center),
        );
    }

    let unread_n = usize::try_from(ws.unread_divider_count).unwrap_or(0);
    let unread_start = if unread_n > 0 && unread_n <= ws.messages.len() {
        Some(ws.messages.len() - unread_n)
    } else {
        None
    };

    let force_idx = ws
        .highlighted_message_id
        .and_then(|mid| ws.messages.iter().position(|m| m.id == mid));
    let use_virtual = ws.messages.len() > crate::helpers::VIRTUALIZE_THRESHOLD
        && ws.feed_offsets.len() == ws.messages.len() + 1;
    let win = if use_virtual {
        crate::helpers::compute_virtual_window(
            &ws.feed_offsets,
            ws.feed_abs_y,
            ws.feed_viewport_h,
            ws.feed_sticky_bottom && force_idx.is_none(),
            ws.feed_window,
            force_idx,
        )
    } else {
        crate::helpers::VirtualWindow {
            start: 0,
            end: ws.messages.len(),
            top_spacer: 0.0,
            bottom_spacer: 0.0,
        }
    };

    if win.top_spacer > 0.5 {
        feed = feed.push(space::vertical().height(Length::Fixed(win.top_spacer)));
    }

    let mut prev_date = win
        .start
        .checked_sub(1)
        .and_then(|i| ws.messages.get(i))
        .map(|m| format::message_local_date(m.created_at));
    for idx in win.start..win.end {
        let Some(msg) = ws.messages.get(idx) else {
            continue;
        };
        let d = format::message_local_date(msg.created_at);
        if prev_date != Some(d) {
            prev_date = Some(d);
            let p_d = *pal;
            let date_bg = pal.pill_bg;
            let date_text = pal.text_secondary;
            feed = feed.push(
                container(
                    button(
                        text(format::format_date_separator(d))
                            .size(11)
                            .font(style::font_medium())
                            .color(date_text),
                    )
                    .padding([4, 12])
                    .style(move |_, status| button::Style {
                        background:
                            Some(
                                if matches!(
                                    status,
                                    button::Status::Hovered | button::Status::Pressed
                                ) {
                                    p_d.surface_hover
                                } else {
                                    date_bg
                                }
                                .into(),
                            ),
                        border: Border {
                            radius: border::Radius::from(999.0),
                            ..Default::default()
                        },
                        text_color: date_text,
                        ..Default::default()
                    })
                    .on_press(Action::OpenDatePickerModal(d)),
                )
                .width(Length::Fill)
                .padding([8, 0])
                .align_x(Alignment::Center),
            );
        }
        if unread_start == Some(idx) {
            feed = feed.push(
                row![
                    style::divider_h(pal),
                    style::pill_badge("Новые сообщения".to_owned(), pal.brand_soft, pal.brand_text),
                    style::divider_h(pal),
                ]
                .spacing(10)
                .padding([6, 22])
                .align_y(Alignment::Center),
            );
        }
        let next_same_sender = ws.messages.get(idx + 1).is_some_and(|n| {
            n.kind == MessageKind::User
                && msg.kind == MessageKind::User
                && n.sender_id == msg.sender_id
                && format::message_local_date(n.created_at) == d
        });
        let prev_same_sender = idx > 0
            && ws.messages.get(idx - 1).is_some_and(|p| {
                p.kind == MessageKind::User
                    && msg.kind == MessageKind::User
                    && p.sender_id == msg.sender_id
                    && format::message_local_date(p.created_at) == d
            });
        feed = feed.push(render_message_row(
            ws,
            chat,
            msg,
            pal,
            !prev_same_sender,
            !next_same_sender,
        ));
    }

    if win.bottom_spacer > 0.5 {
        feed = feed.push(space::vertical().height(Length::Fixed(win.bottom_spacer)));
    }

    if ws.has_newer {
        let p_newer = *pal;
        let p_latest = *pal;
        let label = if ws.loading_newer {
            "Загрузка новых сообщений…"
        } else {
            "Загрузить более новые сообщения"
        };
        let mut newer_btn = button(
            text(label)
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
        )
        .padding([6, 14])
        .style(move |_, status| style::outline_button(&p_newer, status));
        if !ws.loading_newer {
            newer_btn = newer_btn.on_press(Action::LoadNewer);
        }
        let latest_btn = button(
            text("К последним")
                .size(12)
                .font(style::font_semibold())
                .color(pal.brand_text),
        )
        .padding([6, 12])
        .style(move |_, status| style::outline_button(&p_latest, status))
        .on_press(Action::ScrollFeedToBottom);
        feed = feed.push(
            container(
                row![newer_btn, latest_btn]
                    .spacing(8)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 0])
            .align_x(Alignment::Center),
        );
    }

    for item in ws
        .outbox
        .iter()
        .filter(|i| Some(i.chat_id) == ws.selected_chat_id)
    {
        let failed = matches!(item.status, OutboxStatus::Failed { .. });
        let label = match &item.status {
            OutboxStatus::Pending => "Отправка…".to_owned(),
            OutboxStatus::Failed { error } => format!("Ошибка: {error}"),
        };
        let p_out = *pal;
        let mut inner =
            column![text(item.content.as_str()).size(13).color(pal.own_text)].spacing(4);
        let mut foot =
            row![
                text(label)
                    .size(10)
                    .color(if failed { pal.danger } else { pal.text_muted }),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
        if failed {
            let p_del = *pal;
            foot = foot.push(
                button(
                    text("Повторить")
                        .size(10)
                        .font(style::font_semibold())
                        .color(pal.brand_text),
                )
                .padding([2, 6])
                .style(move |_, status| style::outline_button(&p_out, status))
                .on_press(Action::RetryOutbox),
            );
            foot = foot.push(
                button(
                    text("Удалить")
                        .size(10)
                        .font(style::font_medium())
                        .color(pal.danger),
                )
                .padding([2, 6])
                .style(move |_, status| style::outline_button(&p_del, status))
                .on_press(Action::DiscardOutboxItem(item.client_nonce.clone())),
            );
        }
        inner = inner.push(foot);
        let p_b = *pal;
        feed = feed.push(
            container(
                row![
                    space::horizontal(),
                    container(inner)
                        .padding([9, 13])
                        .max_width(480.0)
                        .style(move |_| {
                            let st = if failed {
                                style::BubbleState::Failed
                            } else {
                                style::BubbleState::Pending
                            };
                            style::bubble_style(&p_b, true, true, st)
                        }),
                ]
                .width(Length::Fill),
            )
            .padding([2, 22]),
        );
    }

    if let Some(typer) = ws.typing_users.get(&chat.id) {
        let av = render_user_avatar_plain(ws, *typer, 28.0);
        let p_t = *pal;
        feed = feed.push(
            row![
                av,
                container(
                    row![
                        icons::typing_dots(pal.text_secondary, ws.anim.pulse_phase, 26.0, 16.0),
                        text(format::resolve_user_name(&ws.users, *typer))
                            .size(11)
                            .color(pal.text_muted),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([8, 12])
                .style(move |_| style::bubble_style(
                    &p_t,
                    false,
                    true,
                    style::BubbleState::Normal
                )),
                space::horizontal(),
            ]
            .spacing(8)
            .padding([4, 22])
            .align_y(Alignment::End),
        );
    }

    container(
        style::styled_scroll(pal, feed)
            .id(iced::widget::Id::new(crate::CHAT_FEED_ID))
            .on_scroll(|vp| {
                let max_scroll = vp.content_bounds().height - vp.bounds().height;
                let is_scrollable = max_scroll > 12.0;
                let rel_y = if is_scrollable {
                    vp.relative_offset().y
                } else {
                    1.0
                };
                Action::FeedScrolled {
                    rel_y,
                    abs_y: vp.absolute_offset().y,
                    viewport_h: vp.bounds().height,
                    is_scrollable,
                }
            })
            .height(Length::Shrink)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Alignment::End)
    .into()
}
