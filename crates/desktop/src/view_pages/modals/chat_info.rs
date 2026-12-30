//! Modal builders extracted from `view_pages::modals`.

use super::profile_quick_tile;
use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::ids::UserId;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace, view_chat};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for creating, deleting, and assigning chats to custom folders"
)]
pub(super) fn render_manage_folders_modal<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let p_in = *pal;
    let p_add = *pal;
    let modal_w = (ws.window_width - 28.0).clamp(300.0, 440.0);
    let max_body_h = (ws.window_height - 96.0).max(240.0);
    let can_create = !ws.folder_name_draft.trim().is_empty();

    let mut body = column![
        row![
            icons::icon(IconKind::Folder, 17.0, pal.brand_text),
            text("Папки чатов")
                .size(16)
                .font(style::font_bold())
                .color(pal.text_primary),
            space::horizontal(),
            button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::CloseModal),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        row![
            text_input("Название новой папки…", &ws.folder_name_draft)
                .on_input(Action::FolderNameDraftChanged)
                .on_submit(Action::CreateChatFolder)
                .padding([7, 10])
                .size(12)
                .style(move |_, status| style::search_input_style(&p_in, status)),
            button(
                text("Создать")
                    .size(12)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .padding([7, 14])
            .style(move |_, status| style::primary_button(&p_add, can_create, status))
            .on_press_maybe(can_create.then_some(Action::CreateChatFolder)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        style::divider_h(pal),
    ]
    .spacing(10)
    .width(Length::Fill);

    if ws.chat_folders.is_empty() {
        body = body.push(
            container(
                text("Создайте папку, чтобы сгруппировать нужные чаты")
                    .size(12)
                    .color(pal.text_muted),
            )
            .width(Length::Fill)
            .padding([16, 8])
            .align_x(Alignment::Center),
        );
    } else {
        for folder in &ws.chat_folders {
            let expanded = ws.editing_folder_id == Some(folder.id);
            let p_tog = *pal;
            let p_del = *pal;
            let next_edit = if expanded { None } else { Some(folder.id) };
            let header = row![
                icons::icon(IconKind::Folder, 15.0, pal.brand_text),
                column![
                    text(folder.name.as_str())
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text(format!("Чатов: {}", folder.chat_ids.len()))
                        .size(10)
                        .color(pal.text_muted),
                ]
                .spacing(1)
                .width(Length::Fill),
                button(
                    text(if expanded { "Готово" } else { "Чаты" })
                        .size(11)
                        .font(style::font_medium())
                        .color(if expanded {
                            Color::WHITE
                        } else {
                            pal.text_secondary
                        }),
                )
                .padding([5, 10])
                .style(move |_, status| {
                    if expanded {
                        style::primary_button(&p_tog, true, status)
                    } else {
                        style::outline_button(&p_tog, status)
                    }
                })
                .on_press(Action::SelectEditFolder(next_edit)),
                button(icons::icon(IconKind::Trash, 14.0, pal.danger))
                    .padding(6)
                    .style(move |_, status| style::ghost_button_style(&p_del, status))
                    .on_press(Action::DeleteChatFolder(folder.id)),
            ]
            .spacing(8)
            .align_y(Alignment::Center);

            let mut card_col = column![header].spacing(8).width(Length::Fill);
            if expanded {
                let mut chat_col = column![].spacing(4).width(Length::Fill);
                for chat in ws
                    .chats
                    .iter()
                    .filter(|c| c.chat_type != messenger_protocol::enums::ChatType::Direct)
                {
                    let included = folder.chat_ids.contains(&chat.id);
                    let p_ch = *pal;
                    let title = format::format_chat_title(chat, &ws.users);
                    chat_col = chat_col.push(
                        button(
                            row![
                                icons::icon_state(
                                    if included {
                                        IconKind::CheckSquare
                                    } else {
                                        IconKind::Chat
                                    },
                                    14.0,
                                    if included {
                                        pal.brand_text
                                    } else {
                                        pal.text_muted
                                    },
                                    included,
                                ),
                                text(title)
                                    .size(12)
                                    .wrapping(text::Wrapping::None)
                                    .color(pal.text_primary),
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fill)
                        .padding([6, 8])
                        .style(move |_, status| style::list_item_style(&p_ch, false, status))
                        .on_press(Action::ToggleChatInFolder {
                            folder_id: folder.id,
                            chat_id: chat.id,
                        }),
                    );
                }
                card_col = card_col.push(style::divider_h(pal)).push(chat_col);
            }
            body = body.push(style::soft_card(pal, 12.0, 10, card_col));
        }
    }

    style::modal_card(
        pal,
        modal_w,
        18,
        container(style::styled_scroll(pal, body).height(Length::Shrink)).max_height(max_body_h),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Telegram-style user profile modal with quick actions"
)]
pub(super) fn render_user_profile_modal<'a>(
    ws: &'a Workspace,
    uid: UserId,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_ghost = *pal;
    let Some(user) = ws.users.get(&uid) else {
        return style::modal_card(
            pal,
            340.0,
            24,
            column![
                text("Пользователь не найден")
                    .size(14)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                button(text("Закрыть").size(12)).on_press(Action::CloseModal),
            ]
            .spacing(12),
        );
    };
    let is_self = uid == ws.user.id;
    let dept_info = user
        .department_id
        .and_then(|did| ws.departments.iter().find(|d| d.id == did));
    let dept_label = dept_info.map_or_else(|| "Не указан".to_owned(), |d| d.name.clone());
    let direct_muted = ws
        .chats
        .iter()
        .find(|c| {
            c.chat_type == messenger_protocol::enums::ChatType::Direct
                && c.peer_user_id == Some(uid)
        })
        .is_some_and(|c| !c.notifications_enabled);

    let mut role_badges = row![].spacing(6).align_y(Alignment::Center);
    if user.roles.is_admin {
        role_badges = role_badges.push(style::pill_badge(
            "Администратор".to_owned(),
            pal.brand_soft,
            pal.brand_text,
        ));
    }
    if user.roles.is_department_head {
        role_badges = role_badges.push(style::pill_badge(
            "Руководитель отдела".to_owned(),
            Color::from_rgba(0.086, 0.639, 0.29, 0.14),
            pal.ok,
        ));
    }

    let quick_actions = row![
        profile_quick_tile(
            pal,
            IconKind::Chat,
            "Чат",
            (!is_self).then_some(Action::StartDirectWith(uid)),
        ),
        profile_quick_tile(
            pal,
            IconKind::Bell,
            if direct_muted {
                "Вкл. звук"
            } else {
                "Звук"
            },
            (!is_self).then_some(Action::ToggleDirectNotifications(uid)),
        ),
        profile_quick_tile(
            pal,
            IconKind::Phone,
            "Звонок",
            (!is_self).then_some(Action::StartCallWithUser(uid)),
        ),
        profile_quick_tile(
            pal,
            IconKind::Copy,
            "Копир. @",
            Some(Action::CopyText(format!("@{}", user.username))),
        ),
    ]
    .spacing(8)
    .width(Length::Fill);

    let mut card_col = column![
        row![
            space::horizontal(),
            button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_ghost, status))
                .on_press(Action::CloseModal),
        ],
        column![
            view_chat::render_user_avatar_with_dot(ws, uid, 84.0),
            text(format::format_display_name(user))
                .size(18)
                .font(style::font_bold())
                .color(pal.text_primary),
            text(format::format_last_seen(user))
                .size(12)
                .color(pal.text_muted),
            role_badges,
        ]
        .spacing(6)
        .width(Length::Fill)
        .align_x(Alignment::Center),
        quick_actions,
        style::divider_h(pal),
        column![
            row![
                column![
                    text(format!("@{}", user.username))
                        .size(13)
                        .font(style::font_medium())
                        .color(pal.brand_text),
                    text("Имя пользователя").size(11).color(pal.text_muted),
                ]
                .spacing(1)
                .width(Length::Fill),
                button(icons::icon(IconKind::Copy, 14.0, pal.text_muted))
                    .padding(5)
                    .style({
                        let p_cp = *pal;
                        move |_, status| style::ghost_button_style(&p_cp, status)
                    })
                    .on_press(Action::CopyText(format!("@{}", user.username))),
            ]
            .align_y(Alignment::Center),
            column![
                text(dept_label)
                    .size(13)
                    .font(style::font_medium())
                    .color(pal.text_primary),
                text(if dept_info.is_some_and(|d| d.is_admin_department) {
                    "Отдел (права администратора)"
                } else {
                    "Отдел"
                })
                .size(11)
                .color(pal.text_muted),
            ]
            .spacing(1),
            column![
                text(format::format_status_label(user.status_type))
                    .size(13)
                    .font(style::font_medium())
                    .color(pal.text_primary),
                text("Статус").size(11).color(pal.text_muted),
            ]
            .spacing(1),
        ]
        .spacing(10),
    ]
    .spacing(14);

    if ws.user.roles.is_admin && !is_self {
        let p_ban = *pal;
        card_col = card_col.push(style::divider_h(pal));
        card_col = card_col.push(
            button(
                row![
                    icons::icon(
                        IconKind::Trash,
                        15.0,
                        if user.is_banned { pal.ok } else { pal.danger },
                    ),
                    text(if user.is_banned {
                        "Разблокировать"
                    } else {
                        "Заблокировать"
                    })
                    .size(13)
                    .font(style::font_medium())
                    .color(if user.is_banned { pal.ok } else { pal.danger }),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 6])
            .style(move |_, status| style::ghost_button_style(&p_ban, status))
            .on_press(Action::AdminToggleBan {
                user_id: uid,
                banned: !user.is_banned,
            }),
        );
    }

    style::modal_card(pal, 390.0, 22, card_col)
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for grouped message reactions modal"
)]
pub(super) fn render_message_reactions_modal<'a>(
    ws: &'a Workspace,
    message_id: messenger_protocol::ids::MessageId,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let msg = ws.messages.iter().find(|m| m.id == message_id);
    let total: u64 = msg.map_or(0, |m| m.reactions.iter().map(|r| r.count).sum());

    let header = container(
        column![
            row![
                text("Реакции")
                    .size(16)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                space::horizontal(),
                button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_close, status))
                    .on_press(Action::CloseModal),
            ]
            .align_y(Alignment::Center),
            text(if total == 0 {
                "Нет реакций".to_owned()
            } else {
                format::ru_plural(total, "реакция", "реакции", "реакций")
            })
            .size(12)
            .color(pal.text_muted),
        ]
        .spacing(4),
    )
    .padding([16, 18]);

    let mut sections = column![].spacing(0).width(Length::Fill);
    if let Some(m) = msg {
        for r in &m.reactions {
            let strip_bg = pal.surface_alt;
            let border_col = pal.border;
            sections = sections.push(
                container(
                    row![
                        text(r.emoji.as_str()).size(16),
                        text(format::ru_plural(r.count, "голос", "голоса", "голосов"))
                            .size(12)
                            .font(style::font_semibold())
                            .color(pal.text_secondary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 18])
                .style(move |_| container::Style {
                    background: Some(strip_bg.into()),
                    border: Border {
                        width: 1.0,
                        color: border_col,
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            );
            for uid in &r.user_ids {
                let p_u = *pal;
                let name = format::resolve_user_name(&ws.users, *uid);
                sections = sections.push(
                    button(
                        row![
                            view_chat::render_user_avatar_plain(ws, *uid, 32.0),
                            text(name)
                                .size(13)
                                .font(style::font_medium())
                                .color(pal.text_primary),
                        ]
                        .spacing(10)
                        .width(Length::Fill)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .padding([8, 18])
                    .style(move |_, status| style::ghost_button_style(&p_u, status))
                    .on_press(Action::OpenUserProfileModal(*uid)),
                );
            }
        }
    }

    let bg = pal.surface;
    let border_col = pal.border_strong;
    container(
        column![
            header,
            style::divider_h(pal),
            style::styled_scroll(pal, sections)
                .width(Length::Fill)
                .height(Length::Fixed(320.0)),
        ]
        .width(Length::Fill),
    )
    .width(Length::Fixed(380.0))
    .style(move |_| container::Style {
        background: Some(bg.into()),
        border: Border {
            radius: border::Radius::from(14.0),
            width: 1.0,
            color: border_col,
        },
        ..Default::default()
    })
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for group message read receipts modal"
)]
pub(super) fn render_message_readers_modal<'a>(
    ws: &'a Workspace,
    message_id: messenger_protocol::ids::MessageId,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let sender_id = ws
        .messages
        .iter()
        .find(|m| m.id == message_id)
        .and_then(|m| m.sender_id);
    let mut read_list = Vec::new();
    let mut unread_list = Vec::new();
    for m in &ws.chat_members {
        if Some(m.user_id) == sender_id {
            continue;
        }
        if m.last_read_message_id.is_some_and(|rid| rid >= message_id) {
            read_list.push(m);
        } else {
            unread_list.push(m);
        }
    }
    read_list.sort_by_key(|m| std::cmp::Reverse(m.last_read_at));
    let total = read_list.len() + unread_list.len();

    let header = container(
        column![
            row![
                text("Прочтения")
                    .size(16)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                space::horizontal(),
                button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_close, status))
                    .on_press(Action::CloseModal),
            ]
            .align_y(Alignment::Center),
            text(format!("Прочитали: {} из {total}", read_list.len()))
                .size(12)
                .color(pal.text_muted),
        ]
        .spacing(4),
    )
    .padding([16, 18]);

    let strip_bg = pal.surface_alt;
    let border_col = pal.border;
    let mut sections = column![].spacing(0).width(Length::Fill);
    if !read_list.is_empty() {
        sections = sections.push(
            container(
                text(format!("Прочитали ({})", read_list.len()))
                    .size(12)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
            )
            .width(Length::Fill)
            .padding([8, 18])
            .style(move |_| container::Style {
                background: Some(strip_bg.into()),
                border: Border {
                    width: 1.0,
                    color: border_col,
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
        for m in read_list {
            let p_u = *pal;
            let name = format::resolve_user_name(&ws.users, m.user_id);
            let ts = m
                .last_read_at
                .map_or_else(String::new, format::format_date_time_ru);
            sections = sections.push(
                button(
                    row![
                        view_chat::render_user_avatar_plain(ws, m.user_id, 32.0),
                        text(name)
                            .size(13)
                            .font(style::font_medium())
                            .color(pal.text_primary)
                            .width(Length::Fill),
                        text(ts).size(10).color(pal.text_muted),
                    ]
                    .spacing(10)
                    .width(Length::Fill)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 18])
                .style(move |_, status| style::ghost_button_style(&p_u, status))
                .on_press(Action::OpenUserProfileModal(m.user_id)),
            );
        }
    }
    if !unread_list.is_empty() {
        sections = sections.push(
            container(
                text(format!("Ещё не прочитали ({})", unread_list.len()))
                    .size(12)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
            )
            .width(Length::Fill)
            .padding([8, 18])
            .style(move |_| container::Style {
                background: Some(strip_bg.into()),
                border: Border {
                    width: 1.0,
                    color: border_col,
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
        for m in unread_list {
            let p_u = *pal;
            let name = format::resolve_user_name(&ws.users, m.user_id);
            sections = sections.push(
                button(
                    row![
                        view_chat::render_user_avatar_plain(ws, m.user_id, 32.0),
                        text(name)
                            .size(13)
                            .color(pal.text_secondary)
                            .width(Length::Fill),
                    ]
                    .spacing(10)
                    .width(Length::Fill)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 18])
                .style(move |_, status| style::ghost_button_style(&p_u, status))
                .on_press(Action::OpenUserProfileModal(m.user_id)),
            );
        }
    }

    let bg = pal.surface;
    let bcol = pal.border_strong;
    container(
        column![
            header,
            style::divider_h(pal),
            style::styled_scroll(pal, sections)
                .width(Length::Fill)
                .height(Length::Fixed(340.0)),
        ]
        .width(Length::Fill),
    )
    .width(Length::Fixed(390.0))
    .style(move |_| container::Style {
        background: Some(bg.into()),
        border: Border {
            radius: border::Radius::from(14.0),
            width: 1.0,
            color: bcol,
        },
        ..Default::default()
    })
    .into()
}

#[expect(
    clippy::too_many_arguments,
    reason = "renders in-app text preview modal fields directly from ActiveModal::TextPreview"
)]
pub(super) fn render_text_preview_modal<'a>(
    ws: &'a Workspace,
    file_name: &'a str,
    download_url: &'a str,
    content: &'a str,
    loading: bool,
    error: Option<&'a str>,
    truncated: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let p_copy = *pal;
    let p_dl = *pal;
    let is_downloaded = ws.downloaded_files.contains_key(download_url);
    let dl_action = if is_downloaded {
        Action::RevealFile(download_url.to_owned())
    } else {
        Action::DownloadAttachment {
            download_url: download_url.to_owned(),
            file_name: file_name.to_owned(),
        }
    };

    let header = container(
        row![
            icons::icon(IconKind::File, 16.0, pal.brand),
            container(
                text(file_name)
                    .size(15)
                    .font(style::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_primary),
            )
            .width(Length::Fill)
            .clip(true),
            button(icons::icon(IconKind::Copy, 14.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_copy, status))
                .on_press_maybe(
                    (!loading && error.is_none()).then(|| Action::CopyText(content.to_owned()))
                ),
            button(icons::icon(
                if is_downloaded {
                    IconKind::Folder
                } else {
                    IconKind::Download
                },
                14.0,
                pal.text_secondary,
            ))
            .padding(6)
            .style(move |_, status| style::ghost_button_style(&p_dl, status))
            .on_press(dl_action),
            button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::CloseModal),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([14, 18]);

    let body_el: Element<'a, Action> = if loading {
        container(text("Загрузка файла...").size(13).color(pal.text_muted))
            .padding(24)
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .into()
    } else if let Some(err) = error {
        container(text(err).size(13).color(pal.danger))
            .padding(24)
            .width(Length::Fill)
            .align_x(Alignment::Center)
            .into()
    } else {
        let mut col = column![text(content).size(12).color(pal.text_primary)]
            .spacing(8)
            .padding([14, 18])
            .width(Length::Fill);
        if truncated {
            col = col.push(
                text("Показаны первые 128 КБ файла — скачайте его для полного просмотра.")
                    .size(11)
                    .color(pal.warn),
            );
        }
        style::styled_scroll(pal, col)
            .width(Length::Fill)
            .height(Length::Fixed(420.0))
            .into()
    };

    let bg = pal.surface;
    let bcol = pal.border_strong;
    container(column![header, style::divider_h(pal), body_el].width(Length::Fill))
        .width(Length::Fixed(
            680.0_f32.min((ws.window_width - 32.0).max(300.0)),
        ))
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(14.0),
                width: 1.0,
                color: bcol,
            },
            ..Default::default()
        })
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for silent and scheduled message send options modal"
)]
pub(super) fn render_send_options_modal<'a>(
    ws: &'a Workspace,
    date_time_input: &'a str,
    is_silent: bool,
    error: Option<&'a str>,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let p_in = *pal;
    let p_out = *pal;
    let p_btn = *pal;
    let p_sil = *pal;
    let p_p1 = *pal;
    let p_p2 = *pal;
    let p_p3 = *pal;
    let has_text = !ws.composer_text.trim().is_empty();
    let has_sendable = has_text || !ws.pending_uploads.is_empty();

    let mut content = column![
        row![
            text("Параметры отправки")
                .size(16)
                .font(style::font_bold())
                .color(pal.text_primary),
            space::horizontal(),
            button(icons::icon(IconKind::Close, 15.0, pal.text_secondary))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::CloseModal),
        ]
        .align_y(Alignment::Center),
        button(
            row![
                icons::icon(IconKind::BellOff, 15.0, pal.text_primary),
                column![
                    text("Отправить без звука")
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text("Получателям не придёт уведомление")
                        .size(11)
                        .color(pal.text_muted),
                ]
                .spacing(1),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_, status| style::outline_button(&p_sil, status))
        .on_press_maybe(has_sendable.then_some(Action::SendCurrentSilent)),
        style::divider_h(pal),
        text("ОТЛОЖЕННАЯ ОТПРАВКА")
            .size(10)
            .font(style::font_bold())
            .color(pal.text_muted),
        row![
            button(text("+10 мин").size(12).color(pal.text_primary))
                .padding([6, 10])
                .style(move |_, status| style::outline_button(&p_p1, status))
                .on_press_maybe(has_text.then_some(Action::SchedulePresetMinutes(10))),
            button(text("+1 час").size(12).color(pal.text_primary))
                .padding([6, 10])
                .style(move |_, status| style::outline_button(&p_p2, status))
                .on_press_maybe(has_text.then_some(Action::SchedulePresetMinutes(60))),
            button(text("Завтра 09:00").size(12).color(pal.text_primary))
                .padding([6, 10])
                .style(move |_, status| style::outline_button(&p_p3, status))
                .on_press_maybe(has_text.then_some(Action::ScheduleTomorrowMorning)),
        ]
        .spacing(8),
        text_input("ДД.ММ.ГГГГ ЧЧ:ММ", date_time_input)
            .on_input(Action::SendOptionsDateChanged)
            .padding([8, 12])
            .size(13)
            .style(move |_, status| style::login_input_style(&p_in, status)),
        iced::widget::checkbox(is_silent)
            .label("Отправить отложенное сообщение без звука")
            .on_toggle(Action::SendOptionsSilentToggled)
            .size(16)
            .text_size(12),
    ]
    .spacing(12);

    if let Some(err) = error {
        content = content.push(text(err).size(12).color(pal.danger));
    }

    content = content.push(
        row![
            space::horizontal(),
            button(
                text("Отмена")
                    .size(13)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
            )
            .padding([8, 16])
            .style(move |_, status| style::outline_button(&p_out, status))
            .on_press(Action::CloseModal),
            button(
                text("Запланировать")
                    .size(13)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .padding([8, 16])
            .style(move |_, status| style::primary_button(&p_btn, has_text, status))
            .on_press_maybe(has_text.then_some(Action::SubmitScheduledMessage)),
        ]
        .spacing(8),
    );

    style::modal_card(pal, 410.0, 22, content)
}

pub(super) fn render_scheduled_messages_modal<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let mut list = column![].spacing(8);

    if ws.scheduled_messages.is_empty() {
        list = list.push(
            text("Отложенных сообщений в этом чате нет")
                .size(13)
                .color(pal.text_muted),
        );
    } else {
        for item in &ws.scheduled_messages {
            let p_now = *pal;
            let p_del = *pal;
            let card_bg = pal.surface_alt;
            let card_border = pal.border;
            let when = item
                .scheduled_for
                .with_timezone(&chrono::Local)
                .format("%d.%m.%Y %H:%M")
                .to_string();
            let mut meta = row![
                icons::clock_icon(12.0, pal.brand_text),
                text(when)
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.brand_text),
            ]
            .spacing(5)
            .align_y(Alignment::Center);
            if item.is_silent {
                meta = meta.push(icons::icon(IconKind::BellOff, 11.0, pal.text_muted));
                meta = meta.push(text("без звука").size(10).color(pal.text_muted));
            }
            list = list.push(
                container(
                    column![
                        meta,
                        text(format::truncate_chars(&item.content, 160))
                            .size(13)
                            .color(pal.text_primary),
                        row![
                            space::horizontal(),
                            button(
                                text("Отправить сейчас")
                                    .size(11)
                                    .font(style::font_semibold())
                                    .color(pal.brand_text),
                            )
                            .padding([4, 10])
                            .style(move |_, status| style::outline_button(&p_now, status))
                            .on_press(Action::SendScheduledNow(item.id)),
                            button(
                                text("Отменить")
                                    .size(11)
                                    .font(style::font_medium())
                                    .color(pal.danger),
                            )
                            .padding([4, 10])
                            .style(move |_, status| style::outline_button(&p_del, status))
                            .on_press(Action::CancelScheduledMessage(item.id)),
                        ]
                        .spacing(8),
                    ]
                    .spacing(6),
                )
                .width(Length::Fill)
                .padding([10, 12])
                .style(move |_| container::Style {
                    background: Some(card_bg.into()),
                    border: Border {
                        radius: border::Radius::from(10.0),
                        width: 1.0,
                        color: card_border,
                    },
                    ..Default::default()
                }),
            );
        }
    }

    let content = column![
        row![
            icons::clock_icon(17.0, pal.brand_text),
            text("Отложенные сообщения")
                .size(16)
                .font(style::font_bold())
                .color(pal.text_primary),
            space::horizontal(),
            button(icons::icon(IconKind::Close, 15.0, pal.text_secondary))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::CloseModal),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        container(style::styled_scroll(pal, list)).max_height(360.0),
    ]
    .spacing(12);

    style::modal_card(pal, 440.0, 22, content)
}
