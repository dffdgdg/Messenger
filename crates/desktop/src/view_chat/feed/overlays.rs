use super::super::avatars::render_user_avatar_plain;
use super::header::{can_pin_in_chat, dropdown_menu_item};

use iced::widget::{button, column, container, mouse_area, row, space, stack, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::ids::UserId;

use crate::emoji_picker;
use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};

pub(super) fn render_mention_autocomplete<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let empty = || {
        container(space::horizontal())
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(0.0))
            .into()
    };
    if ws.emoji_picker_open {
        return empty();
    }
    let Some(query) = crate::rich_text::active_mention_query(&ws.composer_text) else {
        return empty();
    };
    let q_lc = query.to_lowercase();
    let member_ids: std::collections::BTreeSet<UserId> =
        ws.chat_members.iter().map(|m| m.user_id).collect();
    let mut matches: Vec<&messenger_protocol::user::UserSummaryDto> = ws
        .users
        .values()
        .filter(|u| u.id != ws.user.id)
        .filter(|u| member_ids.is_empty() || member_ids.contains(&u.id))
        .filter(|u| {
            q_lc.is_empty()
                || u.username.to_lowercase().contains(&q_lc)
                || format::format_display_name(u)
                    .to_lowercase()
                    .contains(&q_lc)
        })
        .collect();
    matches.sort_by_key(|u| format::format_display_name(u));
    matches.truncate(6);
    if matches.is_empty() {
        return empty();
    }
    let mut list = column![].spacing(2).width(Length::Fill);
    for u in matches {
        let p_row = *pal;
        list = list.push(
            button(
                row![
                    render_user_avatar_plain(ws, u.id, 28.0),
                    column![
                        text(format::format_display_name(u))
                            .size(12)
                            .font(style::font_semibold())
                            .wrapping(text::Wrapping::None)
                            .color(pal.text_primary),
                        text(format!("@{}", u.username))
                            .size(10)
                            .wrapping(text::Wrapping::None)
                            .color(pal.brand_text),
                    ]
                    .spacing(0),
                ]
                .spacing(8)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 10])
            .style(move |_, status| style::list_item_style(&p_row, false, status))
            .on_press(Action::InsertMention(u.username.clone())),
        );
    }
    let bg = pal.surface;
    let border_col = pal.border_strong;
    let shadow_a = if pal.is_light { 0.14 } else { 0.44 };
    container(
        container(list)
            .width(Length::Fixed(268.0))
            .padding(6)
            .style(move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius::from(12.0),
                    width: 1.0,
                    color: border_col,
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, shadow_a),
                    offset: iced::Vector::new(0.0, 4.0),
                    blur_radius: 14.0,
                },
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(iced::Padding {
        top: 0.0,
        right: 0.0,
        bottom: 8.0,
        left: 20.0,
    })
    .align_x(Alignment::Start)
    .align_y(Alignment::End)
    .into()
}

pub(super) fn render_sticky_date_overlay<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let empty = || {
        container(space::horizontal())
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(0.0))
            .into()
    };
    if ws.messages.is_empty() || ws.feed_offsets.len() != ws.messages.len() + 1 {
        return empty();
    }
    let total_h = *ws.feed_offsets.last().unwrap_or(&0.0);
    if total_h <= ws.feed_viewport_h + 12.0 && ws.feed_abs_y < 10.0 {
        return empty();
    }
    let top_idx = ws
        .feed_offsets
        .partition_point(|&y| y <= ws.feed_abs_y + 6.0)
        .saturating_sub(1)
        .min(ws.messages.len() - 1);
    let top_date = format::message_local_date(ws.messages[top_idx].created_at);
    let divider_above =
        top_idx > 0 && format::message_local_date(ws.messages[top_idx - 1].created_at) == top_date;
    let scrolled_past_own_divider = ws.feed_abs_y > ws.feed_offsets[top_idx] + 24.0;
    if !divider_above && !scrolled_past_own_divider {
        return empty();
    }
    let pill_bg = Color {
        a: if pal.is_light { 0.92 } else { 0.88 },
        ..pal.surface_alt
    };
    let is_light = pal.is_light;
    let bcol = pal.border_strong;
    let fg = pal.text_primary;
    let hover_bg = pal.surface_hover;
    let btn = button(
        text(format::format_date_separator(top_date))
            .size(11)
            .font(style::font_semibold())
            .color(fg),
    )
    .padding([4, 12])
    .style(move |_, status| button::Style {
        background: Some(
            if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                hover_bg
            } else {
                pill_bg
            }
            .into(),
        ),
        border: Border {
            radius: border::Radius::from(999.0),
            width: 1.0,
            color: bcol,
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, if is_light { 0.10 } else { 0.34 }),
            offset: iced::Vector::new(0.0, 2.0),
            blur_radius: 8.0,
        },
        text_color: fg,
        ..Default::default()
    })
    .on_press(Action::OpenDatePickerModal(top_date));

    container(btn)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: 8.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        })
        .align_x(Alignment::Center)
        .align_y(Alignment::Start)
        .into()
}

pub(super) fn render_shortcode_autocomplete<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let empty = || {
        container(space::horizontal())
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(0.0))
            .into()
    };
    if ws.emoji_picker_open || crate::rich_text::active_mention_query(&ws.composer_text).is_some() {
        return empty();
    }
    let Some(query) = emoji_picker::active_shortcode_query(&ws.composer_text) else {
        return empty();
    };
    let matches = emoji_picker::search_shortcodes(query, 6);
    if matches.is_empty() {
        return empty();
    }
    let mut list = column![].spacing(2).width(Length::Fill);
    for (glyph, label) in matches {
        let p_row = *pal;
        list = list.push(
            button(
                row![
                    text(glyph).size(18),
                    text(format!(":{label}:"))
                        .size(12)
                        .font(style::font_medium())
                        .wrapping(text::Wrapping::None)
                        .color(pal.text_primary),
                ]
                .spacing(10)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 10])
            .style(move |_, status| style::list_item_style(&p_row, false, status))
            .on_press(Action::InsertShortcodeEmoji(glyph.to_owned())),
        );
    }
    let bg = pal.surface;
    let border_col = pal.border_strong;
    let shadow_a = if pal.is_light { 0.14 } else { 0.44 };
    container(
        container(list)
            .width(Length::Fixed(240.0))
            .padding(6)
            .style(move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius::from(12.0),
                    width: 1.0,
                    color: border_col,
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, shadow_a),
                    offset: iced::Vector::new(0.0, 4.0),
                    blur_radius: 14.0,
                },
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(iced::Padding {
        top: 0.0,
        right: 0.0,
        bottom: 8.0,
        left: 20.0,
    })
    .align_x(Alignment::Start)
    .align_y(Alignment::End)
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "floating feed-level message context menu with quick reactions and full action list"
)]
pub(super) fn render_message_context_menu_overlay<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
) -> Element<'a, Action> {
    let Some(menu_mid) = ws.message_menu_id else {
        return container(space::horizontal())
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(0.0))
            .into();
    };
    let Some((msg_idx, msg)) = ws
        .messages
        .iter()
        .enumerate()
        .find(|(_, m)| m.id == menu_mid && !m.is_deleted)
    else {
        return container(space::horizontal())
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(0.0))
            .into();
    };

    let is_own = msg.sender_id == Some(ws.user.id);
    let is_selected = ws.selected_message_ids.contains(&msg.id);
    let layout = ws.responsive_layout();

    let p_close = *pal;
    let menu_bg = pal.surface;
    let menu_border = pal.border_strong;
    let menu_shadow = if pal.is_light { 0.14 } else { 0.44 };
    let quick_emojis = ["👍", "❤️", "😂", "😮", "😢", "🔥"];
    let mut quick_row = row![].spacing(2).align_y(Alignment::Center);
    for em in quick_emojis {
        let p_em = *pal;
        quick_row = quick_row.push(
            button(text(em).size(15))
                .padding([4, 4])
                .style(move |_, status| style::ghost_button_style(&p_em, status))
                .on_press(Action::ToggleReaction {
                    message_id: msg.id,
                    emoji: em.to_owned(),
                }),
        );
    }
    let p_more = *pal;
    quick_row = quick_row.push(
        button(icons::icon(IconKind::Plus, 13.0, pal.text_secondary))
            .padding([5, 6])
            .style(move |_, status| style::ghost_button_style(&p_more, status))
            .on_press(Action::OpenReactionPicker(msg.id)),
    );

    let mut items = column![
        container(quick_row)
            .padding([2, 2])
            .width(Length::Fill)
            .align_x(Alignment::Center),
        container(style::divider_h(pal)).padding([2, 4]),
        row![
            text("Действия")
                .size(11)
                .font(style::font_semibold())
                .color(pal.text_muted),
            space::horizontal(),
            button(icons::icon(IconKind::Close, 12.0, pal.text_muted))
                .padding(3)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::ToggleMessageMenu(None)),
        ]
        .padding([2, 8])
        .align_y(Alignment::Center),
        dropdown_menu_item(
            pal,
            IconKind::Reply,
            "Ответить",
            false,
            Action::BeginReply(msg.id),
        ),
        dropdown_menu_item(
            pal,
            IconKind::Chat,
            "Обсудить в ветке",
            false,
            Action::OpenThread(msg.id),
        ),
    ]
    .spacing(2)
    .width(Length::Fill);

    let mut item_count = 2usize;
    if let Some(content) = &msg.content {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Copy,
            "Копировать",
            false,
            Action::CopyText(content.clone()),
        ));
        item_count += 1;
    }
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::CheckSquare,
        if is_selected {
            "Снять выбор"
        } else {
            "Выбрать"
        },
        false,
        Action::ToggleMessageSelection(msg.id),
    ));
    item_count += 1;
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::Forward,
        "Переслать",
        false,
        Action::OpenForwardModal(msg.id),
    ));
    item_count += 1;
    if can_pin_in_chat(chat) {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Pin,
            if msg.pinned_at.is_some() {
                "Открепить"
            } else {
                "Закрепить"
            },
            false,
            Action::TogglePin {
                message_id: msg.id,
                pin: msg.pinned_at.is_none(),
            },
        ));
        item_count += 1;
    }
    if ws.departments.iter().any(|d| d.chat_id == Some(chat.id)) {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::CheckSquare,
            "Создать задачу",
            false,
            Action::CreateKanbanFromMessage {
                chat_id: chat.id,
                message_id: msg.id,
            },
        ));
        item_count += 1;
    }
    if !msg.reactions.is_empty() {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Group,
            "Кто отреагировал",
            false,
            Action::OpenMessageReactions(msg.id),
        ));
        item_count += 1;
    }
    if !ws.chat_members.is_empty() {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Eye,
            "Кто прочитал",
            false,
            Action::OpenMessageReaders(msg.id),
        ));
        item_count += 1;
    }
    if is_own && msg.content.is_some() {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Edit,
            "Редактировать",
            false,
            Action::BeginEdit(msg.id),
        ));
        item_count += 1;
    }
    if let Some(poll) = &msg.poll
        && !poll.my_option_ids.is_empty()
        && poll.closes_at.is_none_or(|ts| ts > chrono::Utc::now())
    {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Refresh,
            "Отменить голос",
            true,
            Action::RetractPollVote(poll.id),
        ));
        item_count += 1;
    }
    if is_own {
        items = items.push(container(style::divider_h(pal)).padding([3, 6]));
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Trash,
            "Удалить",
            true,
            Action::RemoveMsg(msg.id),
        ));
        item_count += 1;
    }

    #[expect(clippy::cast_precision_loss, reason = "menu item count is at most ~12")]
    let est_menu_h = 74.0 + (item_count as f32) * 32.0;
    let body: Element<'a, Action> =
        if ws.feed_viewport_h > 0.0 && ws.feed_viewport_h < est_menu_h + 24.0 {
            style::styled_scroll(pal, items)
                .height(Length::Fixed((ws.feed_viewport_h - 24.0).max(150.0)))
                .width(Length::Fill)
                .into()
        } else {
            items.into()
        };

    let ctx_card = mouse_area(
        container(body)
            .width(Length::Fixed(248.0))
            .padding(6)
            .style(move |_| container::Style {
                background: Some(menu_bg.into()),
                border: Border {
                    radius: border::Radius::from(12.0),
                    width: 1.0,
                    color: menu_border,
                },
                shadow: iced::Shadow {
                    color: Color::from_rgba(0.0, 0.0, 0.0, menu_shadow),
                    offset: iced::Vector::new(0.0, 8.0),
                    blur_radius: 22.0,
                },
                ..Default::default()
            }),
    )
    .on_press(Action::Noop);

    let (align_x, pad_left, pad_right) = if is_own {
        (
            Alignment::End,
            0.0,
            if layout.compact_window { 12.0 } else { 28.0 },
        )
    } else {
        (
            Alignment::Start,
            if layout.compact_window { 12.0 } else { 66.0 },
            0.0,
        )
    };

    let (align_y, pad_top) =
        if ws.feed_viewport_h > 0.0 && ws.feed_offsets.len() == ws.messages.len() + 1 {
            let total_h = *ws.feed_offsets.last().unwrap_or(&0.0);
            let msg_y = if total_h + 12.0 < ws.feed_viewport_h {
                (ws.feed_viewport_h - total_h) + ws.feed_offsets[msg_idx]
            } else {
                ws.feed_offsets[msg_idx] - ws.feed_abs_y
            };
            let max_top = (ws.feed_viewport_h - est_menu_h - 10.0).max(10.0);
            (Alignment::Start, msg_y.clamp(10.0, max_top))
        } else {
            (Alignment::Center, 0.0)
        };

    let dismiss = mouse_area(
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Action::ToggleMessageMenu(None));

    let positioned = container(ctx_card)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: pad_top,
            right: pad_right,
            bottom: 10.0,
            left: pad_left,
        })
        .align_x(align_x)
        .align_y(align_y);

    stack![dismiss, positioned]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
