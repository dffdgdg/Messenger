use super::avatars::render_user_avatar_plain;
use super::avatars::{render_chat_avatar, render_user_avatar_with_dot};

use iced::widget::{button, column, container, row, space, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::enums::ChatType;
use messenger_protocol::message::MessageDto;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, NavSection, Workspace};

const LIST_HEADER_H: f32 = 34.0;
const LIST_SEARCH_H: f32 = 32.0;
const LIST_CHIPS_H: f32 = 24.0;
const LIST_CHIP_BTN_H: f32 = 22.0;
const LIST_TOP_SPACING: f32 = 10.0;
const LIST_TOP_PAD: [u16; 2] = [12, 10];

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for collapsed chats and contacts avatar strip"
)]
pub(super) fn render_collapsed_strip<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let p_menu = *pal;
    let p_search = *pal;
    let search_bg = pal.input_bg;
    let mut col = column![
        button(icons::icon(IconKind::Menu, 20.0, pal.text_secondary))
            .padding(8)
            .style(move |_, status| style::ghost_button_style(&p_menu, status))
            .on_press(Action::ToggleListCollapsed),
        style::divider_h(pal),
        button(
            container(icons::icon(IconKind::Search, 18.0, pal.text_muted))
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(40.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(search_bg.into()),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
        )
        .padding(0)
        .style(move |_, status| style::ghost_button_style(&p_search, status))
        .on_press(Action::ToggleListCollapsed),
    ]
    .spacing(10)
    .align_x(Alignment::Center);

    let mut avatars = column![].spacing(8).align_x(Alignment::Center);
    if ws.section == NavSection::Contacts {
        let mut users: Vec<_> = ws.users.values().filter(|u| u.id != ws.user.id).collect();
        users.sort_by(|a, b| {
            let ta = ws
                .chats
                .iter()
                .find(|c| c.chat_type == ChatType::Direct && c.peer_user_id == Some(a.id))
                .and_then(|c| c.last_message.as_ref())
                .map(|lm| lm.created_at);
            let tb = ws
                .chats
                .iter()
                .find(|c| c.chat_type == ChatType::Direct && c.peer_user_id == Some(b.id))
                .and_then(|c| c.last_message.as_ref())
                .map(|lm| lm.created_at);
            tb.cmp(&ta)
                .then_with(|| format::format_display_name(a).cmp(&format::format_display_name(b)))
        });
        for user in users {
            let p_g = *pal;
            let direct_active = ws.chats.iter().any(|c| {
                c.chat_type == ChatType::Direct
                    && c.peer_user_id == Some(user.id)
                    && ws.selected_chat_id == Some(c.id)
            });
            let ring_col = if direct_active {
                pal.brand
            } else {
                Color::TRANSPARENT
            };
            let av = render_user_avatar_with_dot(ws, user.id, 40.0);
            avatars = avatars.push(
                button(container(av).padding(2).style(move |_| container::Style {
                    border: Border {
                        radius: border::Radius::from(999.0),
                        width: if direct_active { 2.0 } else { 0.0 },
                        color: ring_col,
                    },
                    ..Default::default()
                }))
                .padding(1)
                .style(move |_, status| style::ghost_button_style(&p_g, status))
                .on_press(Action::StartDirectWith(user.id)),
            );
        }
    } else {
        for chat in ws.chats.iter().filter(|c| c.chat_type != ChatType::Direct) {
            let p_g = *pal;
            let active = ws.selected_chat_id == Some(chat.id);
            let av = render_chat_avatar(ws, chat, 40.0);
            let ring_col = if active {
                pal.brand
            } else {
                Color::TRANSPARENT
            };
            avatars = avatars.push(
                button(container(av).padding(2).style(move |_| container::Style {
                    border: Border {
                        radius: border::Radius::from(999.0),
                        width: if active { 2.0 } else { 0.0 },
                        color: ring_col,
                    },
                    ..Default::default()
                }))
                .padding(1)
                .style(move |_, status| style::ghost_button_style(&p_g, status))
                .on_press(Action::SelectChat(chat.id)),
            );
        }
    }

    col = col.push(style::styled_scroll(pal, avatars).height(Length::Fill));

    container(col)
        .width(Length::Fixed(68.0))
        .height(Length::Fill)
        .padding([10, 4])
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for expanded chats and contacts sidebar list"
)]
pub(super) fn render_expanded_list<'a>(
    ws: &'a Workspace,
    pal: &Palette,
    panel_width: Option<f32>,
    text_area_width: f32,
) -> Element<'a, Action> {
    let is_contacts = ws.section == NavSection::Contacts;
    let header_title = if is_contacts {
        "Контакты"
    } else {
        "Чаты"
    };
    let p_plus = *pal;

    let mut header = row![
        container(
            text(header_title)
                .size(19)
                .font(style::font_bold())
                .wrapping(text::Wrapping::None)
                .color(pal.text_primary),
        )
        .width(Length::Fill)
        .clip(true),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if is_contacts {
        let online_cnt = ws
            .users
            .values()
            .filter(|u| u.id != ws.user.id && u.is_online)
            .count();
        header = header.push(style::pill_badge(
            format!("{online_cnt} в сети"),
            pal.brand_soft,
            pal.brand_text,
        ));
    } else {
        let p_saved = *pal;
        header = header.push(
            button(icons::icon_filled(IconKind::Bookmark, 16.0, pal.brand_text))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_saved, status))
                .on_press(Action::OpenSavedMessages),
        );
        header = header.push(
            button(icons::icon(IconKind::Plus, 18.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_plus, status))
                .on_press(Action::OpenCreateGroupModal),
        );
    }

    let header = container(header)
        .width(Length::Fill)
        .height(Length::Fixed(LIST_HEADER_H))
        .align_y(Alignment::Center);

    let p_in = *pal;
    let search_bar: Element<'a, Action> = button(
        row![
            icons::icon(IconKind::Search, 14.0, pal.text_muted),
            container(
                text(if ws.list_filter.is_empty() {
                    "Поиск..."
                } else {
                    ws.list_filter.as_str()
                })
                .size(12)
                .wrapping(text::Wrapping::None)
                .color(if ws.list_filter.is_empty() {
                    pal.text_muted
                } else {
                    pal.text_primary
                }),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(7)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(LIST_SEARCH_H))
    .padding([0, 10])
    .style(move |_, status| style::selector_field_style(&p_in, status))
    .on_press(Action::OpenPanelSearch)
    .into();

    let filter = ws.list_filter.trim().to_lowercase();
    let mut rows = column![].spacing(2).padding([0, 6]);
    // Outer horizontal space: avatar (42) + gap (10) + row pad (20) + list pad (12) + scrollbar margin (4)
    let base_text_px = (text_area_width - 88.0).max(24.0);

    if is_contacts {
        let mut users: Vec<_> = ws.users.values().filter(|u| u.id != ws.user.id).collect();
        users.sort_by(|a, b| {
            let ta = ws
                .chats
                .iter()
                .find(|c| c.chat_type == ChatType::Direct && c.peer_user_id == Some(a.id))
                .and_then(|c| c.last_message.as_ref())
                .map(|lm| lm.created_at);
            let tb = ws
                .chats
                .iter()
                .find(|c| c.chat_type == ChatType::Direct && c.peer_user_id == Some(b.id))
                .and_then(|c| c.last_message.as_ref())
                .map(|lm| lm.created_at);
            tb.cmp(&ta)
                .then_with(|| format::format_display_name(a).cmp(&format::format_display_name(b)))
        });
        for user in users {
            let display = format::format_display_name(user);
            if !filter.is_empty()
                && !display.to_lowercase().contains(&filter)
                && !user.username.to_lowercase().contains(&filter)
            {
                continue;
            }
            let direct_chat = ws
                .chats
                .iter()
                .find(|c| c.chat_type == ChatType::Direct && c.peer_user_id == Some(user.id));
            let active = direct_chat.is_some_and(|c| ws.selected_chat_id == Some(c.id));
            let draft_text = direct_chat
                .and_then(|c| ws.chat_drafts.get(&c.id))
                .filter(|s| !s.trim().is_empty());
            let has_draft = draft_text.is_some() && !active;
            let subtitle = if let Some(d) = draft_text
                && !active
            {
                format!("Черновик: {}", d.trim().replace('\n', " "))
            } else {
                direct_chat.map_or_else(
                    || "Нет сообщений".to_owned(),
                    |c| format::format_last_message_preview(c, ws.user.id, &ws.users),
                )
            };
            let unread_count = direct_chat.map_or(0, |c| c.unread_count);
            let is_manual_unread =
                direct_chat.is_some_and(|c| ws.manual_unread_chat_ids.contains(&c.id));
            let is_muted = direct_chat.is_some_and(|c| !c.notifications_enabled);
            let is_mentioned = direct_chat.is_some_and(|c| ws.mentioned_chat_ids.contains(&c.id));
            let time_str = direct_chat
                .and_then(|c| c.last_message.as_ref())
                .map_or_else(String::new, |lm| {
                    format::format_chat_list_time(lm.created_at)
                });
            let time_reserve = if time_str.is_empty() {
                0.0
            } else {
                format::estimate_line_px(&time_str, 10.0) + 12.0
            } + if is_muted { 15.0 } else { 0.0 };
            let badge_reserve = if unread_count > 0 || is_manual_unread {
                32.0
            } else {
                0.0
            } + if is_mentioned { 24.0 } else { 0.0 };
            let title_disp = format::truncate_for_px(&display, base_text_px - time_reserve, 6.8);
            let sub_disp = format::truncate_for_px(&subtitle, base_text_px - badge_reserve, 6.1);
            let av = render_user_avatar_with_dot(ws, user.id, 42.0);
            let p_btn = *pal;
            let title_col = if active {
                Color::WHITE
            } else {
                pal.text_primary
            };
            let sub_col = if active {
                Color::from_rgba(1.0, 1.0, 1.0, 0.85)
            } else if has_draft {
                pal.danger
            } else {
                pal.text_muted
            };

            let mut bottom_row = row![
                container(
                    text(sub_disp)
                        .size(12)
                        .wrapping(text::Wrapping::None)
                        .color(sub_col),
                )
                .width(Length::Fill)
                .clip(true),
            ]
            .spacing(6)
            .width(Length::Fill)
            .align_y(Alignment::Center);
            if is_mentioned {
                let mention_bg = if active { Color::WHITE } else { pal.brand_soft };
                let mention_text = if active { pal.brand } else { pal.brand_text };
                bottom_row =
                    bottom_row.push(style::pill_badge("@".to_owned(), mention_bg, mention_text));
            }
            if unread_count > 0 {
                let pill_bg = if active { Color::WHITE } else { pal.brand };
                let pill_text = if active { pal.brand } else { Color::WHITE };
                bottom_row = bottom_row.push(style::pill_badge(
                    unread_count.to_string(),
                    pill_bg,
                    pill_text,
                ));
            } else if is_manual_unread {
                let dot_col = if active { Color::WHITE } else { pal.brand };
                bottom_row = bottom_row.push(style::status_dot(dot_col, 9.0));
            }

            let mut meta_top = row![].spacing(4).align_y(Alignment::Center);
            if is_muted {
                meta_top = meta_top.push(icons::icon(
                    IconKind::BellOff,
                    11.0,
                    if active {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.82)
                    } else {
                        pal.text_muted
                    },
                ));
            }
            if !time_str.is_empty() {
                meta_top = meta_top.push(
                    text(time_str)
                        .size(10)
                        .wrapping(text::Wrapping::None)
                        .color(sub_col),
                );
            }

            let item = row![
                av,
                column![
                    row![
                        container(
                            text(title_disp)
                                .size(13)
                                .font(style::font_semibold())
                                .wrapping(text::Wrapping::None)
                                .color(title_col),
                        )
                        .width(Length::Fill)
                        .clip(true),
                        meta_top,
                    ]
                    .spacing(6)
                    .width(Length::Fill)
                    .align_y(Alignment::Center),
                    bottom_row,
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(10)
            .width(Length::Fill)
            .align_y(Alignment::Center);

            rows = rows.push(
                button(item)
                    .width(Length::Fill)
                    .padding([8, 10])
                    .style(move |_, status| style::list_item_style(&p_btn, active, status))
                    .on_press(Action::StartDirectWith(user.id)),
            );
        }
    } else {
        let mut group_chats: Vec<&ChatDto> = ws
            .chats
            .iter()
            .filter(|c| c.chat_type != ChatType::Direct)
            .collect();
        group_chats.sort_by_key(|c| !ws.pinned_chat_ids.contains(&c.id));
        for chat in group_chats {
            let is_archived = ws.archived_chat_ids.contains(&chat.id);
            match ws.chat_list_filter {
                crate::ChatListFilter::Archive => {
                    if !is_archived {
                        continue;
                    }
                }
                crate::ChatListFilter::All => {
                    if is_archived {
                        continue;
                    }
                }
                crate::ChatListFilter::Unread => {
                    if is_archived
                        || (chat.unread_count == 0 && !ws.manual_unread_chat_ids.contains(&chat.id))
                    {
                        continue;
                    }
                }
                crate::ChatListFilter::Mentions => {
                    if is_archived || !ws.mentioned_chat_ids.contains(&chat.id) {
                        continue;
                    }
                }
                crate::ChatListFilter::Groups => {
                    if is_archived || chat.chat_type != ChatType::Group {
                        continue;
                    }
                }
                crate::ChatListFilter::Departments => {
                    if is_archived
                        || !matches!(
                            chat.chat_type,
                            ChatType::Department | ChatType::DepartmentHeads
                        )
                    {
                        continue;
                    }
                }
                crate::ChatListFilter::Folder(fid) => {
                    let in_folder = ws
                        .chat_folders
                        .iter()
                        .find(|f| f.id == fid)
                        .is_some_and(|f| f.chat_ids.contains(&chat.id));
                    if is_archived || !in_folder {
                        continue;
                    }
                }
            }
            let title = format::format_chat_title(chat, &ws.users);
            if !filter.is_empty() && !title.to_lowercase().contains(&filter) {
                continue;
            }
            let active = ws.selected_chat_id == Some(chat.id);
            let draft_text = ws
                .chat_drafts
                .get(&chat.id)
                .filter(|s| !s.trim().is_empty());
            let has_draft = draft_text.is_some() && !active;
            let preview = if let Some(d) = draft_text
                && !active
            {
                format!("Черновик: {}", d.trim().replace('\n', " "))
            } else {
                format::format_last_message_preview(chat, ws.user.id, &ws.users)
            };
            let time_str = chat.last_message.as_ref().map_or_else(String::new, |lm| {
                format::format_chat_list_time(lm.created_at)
            });
            let is_pinned = ws.pinned_chat_ids.contains(&chat.id);
            let is_manual_unread = ws.manual_unread_chat_ids.contains(&chat.id);
            let is_muted = !chat.notifications_enabled;
            let is_mentioned = ws.mentioned_chat_ids.contains(&chat.id);
            let time_reserve = if time_str.is_empty() {
                0.0
            } else {
                format::estimate_line_px(&time_str, 10.0) + 12.0
            } + if is_pinned { 16.0 } else { 0.0 }
                + if is_muted { 15.0 } else { 0.0 };
            let badge_reserve = if chat.unread_count > 0 || is_manual_unread {
                32.0
            } else {
                0.0
            } + if is_mentioned { 24.0 } else { 0.0 };
            let title_disp = format::truncate_for_px(&title, base_text_px - time_reserve, 6.8);
            let sub_disp = format::truncate_for_px(&preview, base_text_px - badge_reserve, 6.1);
            let title_col = if active {
                Color::WHITE
            } else {
                pal.text_primary
            };
            let sub_col = if active {
                Color::from_rgba(1.0, 1.0, 1.0, 0.85)
            } else if has_draft {
                pal.danger
            } else {
                pal.text_muted
            };

            let mut bottom_row = row![
                container(
                    text(sub_disp)
                        .size(12)
                        .wrapping(text::Wrapping::None)
                        .color(sub_col),
                )
                .width(Length::Fill)
                .clip(true),
            ]
            .spacing(6)
            .width(Length::Fill)
            .align_y(Alignment::Center);
            if is_mentioned {
                let mention_bg = if active { Color::WHITE } else { pal.brand_soft };
                let mention_text = if active { pal.brand } else { pal.brand_text };
                bottom_row =
                    bottom_row.push(style::pill_badge("@".to_owned(), mention_bg, mention_text));
            }
            if chat.unread_count > 0 {
                let pill_bg = if active { Color::WHITE } else { pal.brand };
                let pill_text = if active { pal.brand } else { Color::WHITE };
                bottom_row = bottom_row.push(style::pill_badge(
                    chat.unread_count.to_string(),
                    pill_bg,
                    pill_text,
                ));
            } else if is_manual_unread {
                let dot_col = if active { Color::WHITE } else { pal.brand };
                bottom_row = bottom_row.push(style::status_dot(dot_col, 9.0));
            }

            let av = render_chat_avatar(ws, chat, 42.0);
            let p_btn = *pal;
            let mut meta_top = row![].spacing(4).align_y(Alignment::Center);
            if is_muted {
                meta_top = meta_top.push(icons::icon(
                    IconKind::BellOff,
                    11.0,
                    if active {
                        Color::from_rgba(1.0, 1.0, 1.0, 0.82)
                    } else {
                        pal.text_muted
                    },
                ));
            }
            if is_pinned {
                meta_top = meta_top.push(icons::icon_filled(
                    IconKind::Pin,
                    11.0,
                    if active { Color::WHITE } else { pal.brand_text },
                ));
            }
            if !time_str.is_empty() {
                meta_top = meta_top.push(
                    text(time_str)
                        .size(10)
                        .wrapping(text::Wrapping::None)
                        .color(sub_col),
                );
            }
            let item = row![
                av,
                column![
                    row![
                        container(
                            text(title_disp)
                                .size(13)
                                .font(style::font_semibold())
                                .wrapping(text::Wrapping::None)
                                .color(title_col),
                        )
                        .width(Length::Fill)
                        .clip(true),
                        meta_top,
                    ]
                    .spacing(6)
                    .width(Length::Fill)
                    .align_y(Alignment::Center),
                    bottom_row,
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(10)
            .width(Length::Fill)
            .align_y(Alignment::Center);

            rows = rows.push(
                button(item)
                    .width(Length::Fill)
                    .padding([8, 10])
                    .style(move |_, status| style::list_item_style(&p_btn, active, status))
                    .on_press(Action::SelectChat(chat.id)),
            );
        }
    }

    let mut top_controls = column![header, search_bar]
        .spacing(LIST_TOP_SPACING)
        .padding(LIST_TOP_PAD);
    if !is_contacts {
        let unread_chats_cnt = ws
            .chats
            .iter()
            .filter(|c| {
                c.chat_type != ChatType::Direct
                    && !ws.archived_chat_ids.contains(&c.id)
                    && (c.unread_count > 0 || ws.manual_unread_chat_ids.contains(&c.id))
            })
            .count();
        let mentions_cnt = ws
            .chats
            .iter()
            .filter(|c| {
                c.chat_type != ChatType::Direct
                    && !ws.archived_chat_ids.contains(&c.id)
                    && ws.mentioned_chat_ids.contains(&c.id)
            })
            .count();
        let archived_cnt = ws
            .chats
            .iter()
            .filter(|c| c.chat_type != ChatType::Direct && ws.archived_chat_ids.contains(&c.id))
            .count();
        let chip = |label: String, mode: crate::ChatListFilter| -> Element<'a, Action> {
            let active = ws.chat_list_filter == mode;
            let p_c = *pal;
            button(
                container(
                    text(label)
                        .size(11)
                        .font(style::font_medium())
                        .wrapping(text::Wrapping::None)
                        .color(if active {
                            Color::WHITE
                        } else {
                            pal.text_secondary
                        }),
                )
                .height(Length::Fill)
                .align_y(Alignment::Center),
            )
            .height(Length::Fixed(LIST_CHIP_BTN_H))
            .padding([0, 8])
            .style(move |_, status| {
                if active {
                    style::primary_button(&p_c, true, status)
                } else {
                    style::outline_button(&p_c, status)
                }
            })
            .on_press(Action::SetChatListFilter(mode))
            .into()
        };
        let unr_short = if unread_chats_cnt > 0 {
            format!("Непроч. {unread_chats_cnt}")
        } else {
            "Непроч.".to_owned()
        };
        let mentions_label = if mentions_cnt > 0 {
            format!("@ {mentions_cnt}")
        } else {
            "@".to_owned()
        };
        let mut filter_row = row![
            chip("Все".to_owned(), crate::ChatListFilter::All),
            chip(unr_short, crate::ChatListFilter::Unread),
            chip(mentions_label, crate::ChatListFilter::Mentions),
            chip("Группы".to_owned(), crate::ChatListFilter::Groups),
            chip("Отделы".to_owned(), crate::ChatListFilter::Departments),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        for folder in &ws.chat_folders {
            let folder_unread = ws
                .chats
                .iter()
                .filter(|c| {
                    folder.chat_ids.contains(&c.id)
                        && !ws.archived_chat_ids.contains(&c.id)
                        && (c.unread_count > 0 || ws.manual_unread_chat_ids.contains(&c.id))
                })
                .count();
            let flabel = if folder_unread > 0 {
                format!("{} {folder_unread}", folder.name)
            } else {
                folder.name.clone()
            };
            filter_row = filter_row.push(chip(flabel, crate::ChatListFilter::Folder(folder.id)));
        }
        if archived_cnt > 0 || ws.chat_list_filter == crate::ChatListFilter::Archive {
            filter_row = filter_row.push(chip(
                format!("Архив {archived_cnt}"),
                crate::ChatListFilter::Archive,
            ));
        }
        let p_add_f = *pal;
        filter_row = filter_row.push(
            button(
                container(icons::icon(IconKind::Plus, 12.0, pal.text_secondary))
                    .height(Length::Fill)
                    .align_y(Alignment::Center),
            )
            .height(Length::Fixed(LIST_CHIP_BTN_H))
            .padding([0, 6])
            .style(move |_, status| style::outline_button(&p_add_f, status))
            .on_press(Action::OpenManageFoldersModal),
        );
        top_controls = top_controls.push(
            container(
                iced::widget::scrollable(filter_row)
                    .direction(iced::widget::scrollable::Direction::Horizontal(
                        iced::widget::scrollable::Scrollbar::hidden(),
                    ))
                    .width(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fixed(LIST_CHIPS_H))
            .align_y(Alignment::Center),
        );
    }

    let list_len = panel_width.map_or(Length::Fill, Length::Fixed);
    column![
        top_controls,
        style::styled_scroll(pal, rows)
            .height(Length::Fill)
            .width(Length::Fill),
    ]
    .spacing(0)
    .width(list_len)
    .height(Length::Fill)
    .into()
}

fn search_scope_chip<'a>(
    pal: &Palette,
    label: &'static str,
    active: bool,
    on_press: Action,
) -> Element<'a, Action> {
    let p = *pal;
    button(
        container(
            text(label)
                .size(11)
                .font(if active {
                    style::font_semibold()
                } else {
                    style::font_medium()
                })
                .wrapping(text::Wrapping::None)
                .color(if active {
                    Color::WHITE
                } else {
                    pal.text_secondary
                }),
        )
        .height(Length::Fill)
        .align_y(Alignment::Center),
    )
    .height(Length::Fixed(LIST_CHIP_BTN_H))
    .padding([0, 8])
    .style(move |_, status| {
        if active {
            style::primary_button(&p, true, status)
        } else {
            style::outline_button(&p, status)
        }
    })
    .on_press(on_press)
    .into()
}

fn render_search_empty_card<'a>(
    pal: &Palette,
    origin: crate::types::SearchOrigin,
    title: &'static str,
    hint: &'static str,
    show_reset: bool,
) -> Element<'a, Action> {
    let circle_bg = pal.surface_alt;
    let mut col = column![
        container(icons::icon(IconKind::Search, 28.0, pal.text_muted))
            .width(Length::Fixed(64.0))
            .height(Length::Fixed(64.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(circle_bg.into()),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
        text(title)
            .size(15)
            .font(style::font_semibold())
            .align_x(text::Alignment::Center)
            .color(pal.text_primary),
        container(
            text(hint)
                .size(11)
                .align_x(text::Alignment::Center)
                .color(pal.text_muted),
        )
        .max_width(210.0)
        .align_x(Alignment::Center),
    ]
    .spacing(8)
    .width(Length::Fill)
    .align_x(Alignment::Center);

    if show_reset {
        let p_r = *pal;
        col = col.push(
            button(
                text("Сбросить фильтры")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
            )
            .padding([5, 12])
            .style(move |_, status| style::outline_button(&p_r, status))
            .on_press(Action::ResetActiveSearchFilters(origin)),
        );
    }

    container(col)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([24, 16])
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchHitTarget {
    Chat(messenger_protocol::ids::ChatId),
    Contact(messenger_protocol::ids::UserId),
    Message {
        chat_id: messenger_protocol::ids::ChatId,
        message_id: messenger_protocol::ids::MessageId,
    },
}

type SearchHits<'a> = (
    Vec<&'a ChatDto>,
    Vec<&'a messenger_protocol::user::UserSummaryDto>,
    &'a [MessageDto],
    bool,
    usize,
);

fn collect_search_hits<'a>(
    ws: &'a Workspace,
    ps: &'a crate::types::PanelSearchState,
) -> SearchHits<'a> {
    use crate::SearchScope;

    let query_lc = ps.query.trim().to_lowercase();
    let active_filters = ps.filters.active_count_for_scope(ps.scope);
    let has_msg_filter = ps.filters.has_non_chat_message_filter(ps.scope);
    let has_any_criteria = !query_lc.is_empty() || active_filters > 0;

    let mut chat_hits: Vec<&ChatDto> = Vec::new();
    if matches!(ps.scope, SearchScope::All | SearchScope::Chats)
        && has_any_criteria
        && !has_msg_filter
        && (!query_lc.is_empty() || ps.filters.chat_id.is_some())
    {
        for c in &ws.chats {
            if c.chat_type == ChatType::Direct {
                continue;
            }
            if let Some(target_cid) = ps.filters.chat_id
                && c.id != target_cid
            {
                continue;
            }
            let title = format::format_chat_title(c, &ws.users).to_lowercase();
            let preview =
                format::format_last_message_preview(c, ws.user.id, &ws.users).to_lowercase();
            let member_match = crate::known_chat_members(ws, c.id).is_some_and(|members| {
                members.iter().any(|uid| {
                    ws.users.get(uid).is_some_and(|u| {
                        format::format_display_name(u)
                            .to_lowercase()
                            .contains(&query_lc)
                            || u.username.to_lowercase().contains(&query_lc)
                    })
                })
            });
            let matches_query = query_lc.is_empty()
                || title.contains(&query_lc)
                || preview.contains(&query_lc)
                || member_match;
            if matches_query {
                chat_hits.push(c);
            }
        }
        if ps.sort_asc {
            chat_hits.reverse();
        }
    }

    let mut contact_hits: Vec<&messenger_protocol::user::UserSummaryDto> = Vec::new();
    let allow_contacts = ps.scope == SearchScope::Contacts
        || (ps.scope == SearchScope::All && !ps.filters.has_message_filter(ps.scope));
    if allow_contacts && has_any_criteria {
        for u in ws.users.values() {
            if u.id == ws.user.id {
                continue;
            }
            if ps.scope == SearchScope::Contacts {
                if let Some(did) = ps.filters.department_id
                    && u.department_id != Some(did)
                {
                    continue;
                }
                if ps.filters.online_only && !u.is_online {
                    continue;
                }
            }
            let dept_name = u
                .department_id
                .and_then(|did| ws.departments.iter().find(|d| d.id == did))
                .map_or("", |d| d.name.as_str())
                .to_lowercase();
            let name = format::format_display_name(u).to_lowercase();
            if query_lc.is_empty()
                || name.contains(&query_lc)
                || u.username.to_lowercase().contains(&query_lc)
                || dept_name.contains(&query_lc)
            {
                contact_hits.push(u);
            }
        }
        contact_hits.sort_by_key(|u| format::format_display_name(u));
        if ps.sort_asc {
            contact_hits.reverse();
        }
    }

    let msg_hits: &[MessageDto] = if ps.scope == SearchScope::Contacts {
        &[]
    } else {
        &ps.results
    };
    (
        chat_hits,
        contact_hits,
        msg_hits,
        has_any_criteria,
        active_filters,
    )
}

pub fn collect_search_targets(
    ws: &Workspace,
    ps: &crate::types::PanelSearchState,
) -> Vec<SearchHitTarget> {
    let (chats, contacts, msgs, _, _) = collect_search_hits(ws, ps);
    let mut out = Vec::with_capacity(chats.len() + contacts.len() + msgs.len());
    out.extend(chats.into_iter().map(|c| SearchHitTarget::Chat(c.id)));
    out.extend(contacts.into_iter().map(|u| SearchHitTarget::Contact(u.id)));
    out.extend(msgs.iter().map(|m| SearchHitTarget::Message {
        chat_id: m.chat_id,
        message_id: m.id,
    }));
    out
}

fn search_hit_style(pal: &Palette, selected: bool, status: button::Status) -> button::Style {
    if selected {
        button::Style {
            background: Some(pal.brand_soft.into()),
            border: Border {
                radius: border::Radius::from(10.0),
                width: 1.0,
                color: pal.brand,
            },
            ..Default::default()
        }
    } else {
        style::list_item_style(pal, false, status)
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "shared search controls, scope chips, and grouped results reused by left panel and Teams top dropdown"
)]
fn render_shared_search_content<'a>(
    ws: &'a Workspace,
    pal: &Palette,
    ps: &'a crate::types::PanelSearchState,
    origin: crate::types::SearchOrigin,
    text_area_width: f32,
) -> (
    Element<'a, Action>,
    Element<'a, Action>,
    Element<'a, Action>,
) {
    use crate::SearchScope;

    let p_flt = *pal;
    let p_sort = *pal;

    let mut scope_row = row![
        search_scope_chip(
            pal,
            "Все",
            ps.scope == SearchScope::All,
            Action::SetPanelSearchScope(origin, SearchScope::All),
        ),
        search_scope_chip(
            pal,
            "Чаты",
            ps.scope == SearchScope::Chats,
            Action::SetPanelSearchScope(origin, SearchScope::Chats),
        ),
        search_scope_chip(
            pal,
            "Контакты",
            ps.scope == SearchScope::Contacts,
            Action::SetPanelSearchScope(origin, SearchScope::Contacts),
        ),
    ]
    .spacing(5)
    .align_y(Alignment::Center);
    if ws.selected_chat_id.is_some() {
        scope_row = scope_row.push(search_scope_chip(
            pal,
            "Этот чат",
            ps.scope == SearchScope::ThisChat,
            Action::SetPanelSearchScope(origin, SearchScope::ThisChat),
        ));
    }

    let base_text_px = (text_area_width - 78.0).max(24.0);
    let (chat_hits, contact_hits, msg_hits, has_any_criteria, active_filters) =
        collect_search_hits(ws, ps);
    let total_hits = chat_hits.len() + contact_hits.len() + msg_hits.len();

    let status_label = if ps.busy {
        "Поиск…".to_owned()
    } else if !has_any_criteria {
        "Нет результатов".to_owned()
    } else if total_hits == 0 {
        "Ничего не найдено".to_owned()
    } else {
        format!("Найдено: {total_hits}")
    };

    let flt_icon_col = if active_filters > 0 {
        pal.brand_text
    } else {
        pal.text_secondary
    };
    let flt_bg = if active_filters > 0 {
        pal.brand_soft
    } else {
        Color::TRANSPARENT
    };
    let flt_btn = button(
        row![
            icons::icon(IconKind::Filter, 14.0, flt_icon_col),
            if active_filters > 0 {
                text(active_filters.to_string())
                    .size(10)
                    .font(style::font_bold())
                    .color(pal.brand_text)
            } else {
                text("").size(1)
            },
        ]
        .spacing(3)
        .align_y(Alignment::Center),
    )
    .padding([4, 6])
    .style(move |_, status| button::Style {
        background: if matches!(status, button::Status::Hovered) {
            Some(p_flt.surface_hover.into())
        } else if active_filters > 0 {
            Some(flt_bg.into())
        } else {
            None
        },
        border: Border {
            radius: border::Radius::from(7.0),
            ..Default::default()
        },
        ..Default::default()
    })
    .on_press(Action::OpenSearchFiltersModal(origin));

    let sort_label = if ps.sort_asc { "↑" } else { "↓" };
    let sort_btn = button(
        text(sort_label)
            .size(12)
            .font(style::font_bold())
            .color(pal.text_secondary),
    )
    .padding([4, 7])
    .style(move |_, status| style::ghost_button_style(&p_sort, status))
    .on_press(Action::TogglePanelSearchSort(origin));

    let meta_row = row![
        text(status_label).size(11).color(pal.text_muted),
        space::horizontal(),
        flt_btn,
        sort_btn,
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let results_view: Element<'a, Action> = if !has_any_criteria && !ps.busy {
        let hint = match ps.scope {
            SearchScope::All => "Поиск по чатам, контактам, участникам и сообщениям",
            SearchScope::Chats => "Поиск по названиям групповых чатов и сообщениям",
            SearchScope::Contacts => "Поиск по имени, @username и отделу",
            SearchScope::ThisChat => "Поиск по тексту, автору и файлам в этом чате",
        };
        render_search_empty_card(pal, origin, "Начните поиск", hint, false)
    } else if total_hits == 0 && !ps.busy {
        render_search_empty_card(
            pal,
            origin,
            "Ничего не найдено",
            "Попробуйте изменить запрос или сбросить активные фильтры",
            active_filters > 0,
        )
    } else {
        let mut res_col = column![].spacing(4).padding([2, 6]).width(Length::Fill);
        let mut flat_idx = 0usize;

        if !chat_hits.is_empty() {
            res_col = res_col.push(
                container(
                    text(format!("ЧАТЫ ({})", chat_hits.len()))
                        .size(10)
                        .font(style::font_semibold())
                        .color(pal.text_muted),
                )
                .padding([6, 8]),
            );
            for chat in chat_hits {
                let p_b = *pal;
                let selected = ps.selected_idx == Some(flat_idx);
                flat_idx += 1;
                let title = format::format_chat_title(chat, &ws.users);
                let sub = format::format_last_message_preview(chat, ws.user.id, &ws.users);
                res_col = res_col.push(
                    button(
                        row![
                            render_chat_avatar(ws, chat, 36.0),
                            column![
                                text(format::truncate_for_px(&title, base_text_px, 6.6))
                                    .size(13)
                                    .font(style::font_semibold())
                                    .wrapping(text::Wrapping::None)
                                    .color(pal.text_primary),
                                text(format::truncate_for_px(&sub, base_text_px, 6.0))
                                    .size(11)
                                    .wrapping(text::Wrapping::None)
                                    .color(pal.text_muted),
                            ]
                            .spacing(1)
                            .width(Length::Fill),
                        ]
                        .spacing(9)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([7, 8])
                    .style(move |_, status| search_hit_style(&p_b, selected, status))
                    .on_press(Action::SelectChat(chat.id)),
                );
            }
        }

        if !contact_hits.is_empty() {
            res_col = res_col.push(
                container(
                    text(format!("КОНТАКТЫ ({})", contact_hits.len()))
                        .size(10)
                        .font(style::font_semibold())
                        .color(pal.text_muted),
                )
                .padding([6, 8]),
            );
            for u in contact_hits {
                let p_b = *pal;
                let selected = ps.selected_idx == Some(flat_idx);
                flat_idx += 1;
                let title = format::format_display_name(u);
                let dept_part = u
                    .department_id
                    .and_then(|did| ws.departments.iter().find(|d| d.id == did))
                    .map_or_else(
                        || format!("@{}", u.username),
                        |d| format!("@{} · {}", u.username, d.name),
                    );
                res_col = res_col.push(
                    button(
                        row![
                            render_user_avatar_with_dot(ws, u.id, 36.0),
                            column![
                                text(format::truncate_for_px(&title, base_text_px, 6.6))
                                    .size(13)
                                    .font(style::font_semibold())
                                    .wrapping(text::Wrapping::None)
                                    .color(pal.text_primary),
                                text(format::truncate_for_px(&dept_part, base_text_px, 6.0))
                                    .size(11)
                                    .wrapping(text::Wrapping::None)
                                    .color(pal.text_muted),
                            ]
                            .spacing(1)
                            .width(Length::Fill),
                        ]
                        .spacing(9)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([7, 8])
                    .style(move |_, status| search_hit_style(&p_b, selected, status))
                    .on_press(Action::StartDirectWith(u.id)),
                );
            }
        }

        if !msg_hits.is_empty() {
            res_col = res_col.push(
                container(
                    text(format!("СООБЩЕНИЯ ({})", msg_hits.len()))
                        .size(10)
                        .font(style::font_semibold())
                        .color(pal.text_muted),
                )
                .padding([6, 8]),
            );
            for msg in msg_hits {
                let p_b = *pal;
                let selected = ps.selected_idx == Some(flat_idx);
                flat_idx += 1;
                let who = msg
                    .sender_id
                    .map_or_else(String::new, |uid| format::resolve_user_name(&ws.users, uid));
                let chat_label = if ps.scope == SearchScope::ThisChat {
                    who.clone()
                } else {
                    ws.chats
                        .iter()
                        .find(|c| c.id == msg.chat_id)
                        .map_or_else(|| who.clone(), |c| format::format_chat_title(c, &ws.users))
                };
                let snippet = if let Some(txt) = &msg.content
                    && !txt.trim().is_empty()
                {
                    if ps.scope == SearchScope::ThisChat {
                        txt.clone()
                    } else {
                        format!("{who}: {txt}")
                    }
                } else if let Some(voice) = &msg.voice {
                    format!(
                        "{who}: Голосовое ({})",
                        format::format_voice_duration_ms(voice.duration_ms)
                    )
                } else if !msg.files.is_empty() {
                    format!("{who}: {}", msg.files[0].file_name)
                } else if msg.poll.is_some() {
                    format!("{who}: Опрос")
                } else {
                    who
                };
                let time_str = format::format_chat_list_time(msg.created_at);
                let av = msg.sender_id.map_or_else(
                    || style::avatar_circle("?".to_owned(), None, 32.0, pal.text_muted),
                    |sid| render_user_avatar_plain(ws, sid, 32.0),
                );
                res_col = res_col.push(
                    button(
                        row![
                            av,
                            column![
                                row![
                                    container(
                                        text(format::truncate_for_px(
                                            &chat_label,
                                            base_text_px - 44.0,
                                            6.6
                                        ))
                                        .size(12)
                                        .font(style::font_semibold())
                                        .wrapping(text::Wrapping::None)
                                        .color(pal.text_primary),
                                    )
                                    .width(Length::Fill)
                                    .clip(true),
                                    text(time_str)
                                        .size(10)
                                        .wrapping(text::Wrapping::None)
                                        .color(pal.text_muted),
                                ]
                                .spacing(6)
                                .align_y(Alignment::Center),
                                text(format::truncate_for_px(&snippet, base_text_px, 6.0))
                                    .size(11)
                                    .wrapping(text::Wrapping::None)
                                    .color(pal.text_secondary),
                            ]
                            .spacing(1)
                            .width(Length::Fill),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([7, 8])
                    .style(move |_, status| search_hit_style(&p_b, selected, status))
                    .on_press(Action::JumpToChatMessage {
                        chat_id: msg.chat_id,
                        message_id: msg.id,
                    }),
                );
            }
        }

        style::styled_scroll(pal, res_col)
            .height(Length::Fill)
            .width(Length::Fill)
            .into()
    };

    let scope_row = container(
        iced::widget::scrollable(scope_row)
            .direction(iced::widget::scrollable::Direction::Horizontal(
                iced::widget::scrollable::Scrollbar::hidden(),
            ))
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(LIST_CHIPS_H))
    .align_y(Alignment::Center);

    (scope_row.into(), meta_row.into(), results_view)
}

pub(super) fn render_search_panel<'a>(
    ws: &'a Workspace,
    pal: &Palette,
    panel_width: Option<f32>,
    text_area_width: f32,
) -> Element<'a, Action> {
    let ps = &ws.panel_search;
    let p_close = *pal;
    let p_in = *pal;
    let header = container(
        row![
            container(
                text("Поиск по чатам")
                    .size(17)
                    .font(style::font_bold())
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_primary),
            )
            .width(Length::Fill)
            .clip(true),
            button(icons::icon(IconKind::Close, 16.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::ClosePanelSearch),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(LIST_HEADER_H))
    .align_y(Alignment::Center);

    let search_bar = container(
        stack![
            text_input("Поиск по чатам, людям и сообщениям…", &ps.query)
                .id(iced::widget::Id::new(crate::PANEL_SEARCH_ID))
                .on_input(Action::PanelSearchQueryChanged)
                .on_submit(Action::SearchNavActivate(
                    crate::types::SearchOrigin::LeftPanel,
                ))
                .padding(iced::Padding {
                    top: 8.0,
                    right: 10.0,
                    bottom: 8.0,
                    left: 31.0,
                })
                .size(12)
                .line_height(text::LineHeight::Absolute(iced::Pixels(16.0)))
                .style(move |_, status| style::icon_search_input_style(&p_in, status)),
            container(icons::icon(IconKind::Search, 14.0, pal.text_muted))
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 0.0,
                    bottom: 0.0,
                    left: 10.0,
                })
                .align_y(Alignment::Center),
        ]
        .width(Length::Fill)
        .height(Length::Fixed(LIST_SEARCH_H)),
    )
    .width(Length::Fill)
    .height(Length::Fixed(LIST_SEARCH_H))
    .align_y(Alignment::Center);

    let (scope_row, meta_row, results_view) = render_shared_search_content(
        ws,
        pal,
        &ws.panel_search,
        crate::types::SearchOrigin::LeftPanel,
        text_area_width,
    );
    let list_len = panel_width.map_or(Length::Fill, Length::Fixed);
    column![
        column![header, search_bar, scope_row]
            .spacing(LIST_TOP_SPACING)
            .padding(LIST_TOP_PAD),
        style::divider_h(pal),
        container(meta_row).width(Length::Fill).padding([6, 10]),
        results_view,
    ]
    .width(list_len)
    .height(Length::Fill)
    .into()
}

/// Teams-style floating search dropdown anchored under the top bar, reusing the exact
/// same scope chips, filters, sorting, and hit list as the left search panel.
pub fn render_global_search_dropdown<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let p_close = *pal;
    let (scope_row, meta_row, results_view) = render_shared_search_content(
        ws,
        pal,
        &ws.top_search,
        crate::types::SearchOrigin::TopDropdown,
        500.0,
    );
    let bg = pal.surface;
    let border_col = pal.border_strong;
    let shadow_a = if pal.is_light { 0.18 } else { 0.52 };
    let header = row![
        icons::icon(IconKind::Search, 15.0, pal.brand_text),
        text("Быстрый поиск")
            .size(13)
            .font(style::font_semibold())
            .color(pal.text_primary),
        space::horizontal(),
        button(icons::icon(IconKind::Close, 14.0, pal.text_muted))
            .padding(4)
            .style(move |_, status| style::ghost_button_style(&p_close, status))
            .on_press(Action::CloseGlobalSearch),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    container(
        column![
            column![header, scope_row, meta_row]
                .spacing(8)
                .padding([12, 14]),
            style::divider_h(pal),
            container(results_view)
                .width(Length::Fill)
                .height(Length::Fixed(340.0)),
        ]
        .width(Length::Fill),
    )
    .width(Length::Fixed(540.0))
    .style(move |_| container::Style {
        background: Some(bg.into()),
        border: Border {
            radius: border::Radius::from(14.0),
            width: 1.0,
            color: border_col,
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, shadow_a),
            offset: iced::Vector::new(0.0, 10.0),
            blur_radius: 28.0,
        },
        ..Default::default()
    })
    .into()
}

fn render_hotkey_chip<'a>(
    pal: &Palette,
    key: &'static str,
    desc: &'static str,
) -> Element<'a, Action> {
    let bg = pal.surface;
    let bcol = pal.border_strong;
    row![
        container(
            text(key)
                .size(10)
                .font(style::font_semibold())
                .color(pal.text_secondary),
        )
        .padding([2, 7])
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(6.0),
                width: 1.0,
                color: bcol,
            },
            ..Default::default()
        }),
        text(desc).size(11).color(pal.text_muted),
    ]
    .spacing(6)
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn render_empty_center<'a>(pal: &Palette) -> Element<'a, Action> {
    let p_new = *pal;
    let p_con = *pal;
    let body = column![
        icons::empty_chat_emblem(pal.brand, pal.brand_soft, 84.0),
        space::vertical().height(Length::Fixed(4.0)),
        text("Выберите чат")
            .size(20)
            .font(style::font_bold())
            .align_x(text::Alignment::Center)
            .color(pal.text_primary),
        container(
            text("Откройте переписку слева или начните новый диалог с коллегами")
                .size(13)
                .align_x(text::Alignment::Center)
                .color(pal.text_muted),
        )
        .max_width(320.0)
        .align_x(Alignment::Center),
        space::vertical().height(Length::Fixed(6.0)),
        row![
            button(
                row![
                    icons::icon(IconKind::Plus, 14.0, Color::WHITE),
                    text("Новая группа")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([9, 18])
            .style(move |_, status| style::primary_button(&p_new, true, status))
            .on_press(Action::OpenCreateGroupModal),
            button(
                row![
                    icons::icon(IconKind::Contacts, 14.0, pal.text_secondary),
                    text("Контакты")
                        .size(13)
                        .font(style::font_medium())
                        .color(pal.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([9, 18])
            .style(move |_, status| style::outline_button(&p_con, status))
            .on_press(Action::Navigate(NavSection::Contacts)),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
        space::vertical().height(Length::Fixed(10.0)),
        row![
            render_hotkey_chip(pal, "Ctrl+K", "поиск чатов"),
            text("·").size(11).color(pal.border_strong),
            render_hotkey_chip(pal, "Ctrl+F", "поиск в чате"),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    ]
    .spacing(8)
    .width(Length::Fill)
    .align_x(Alignment::Center);

    let bg = pal.feed_bg;
    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([0, 32])
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            ..Default::default()
        })
        .into()
}
