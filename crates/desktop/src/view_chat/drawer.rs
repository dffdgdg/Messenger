use super::avatars::render_user_avatar_plain;
use super::avatars::{render_chat_avatar, render_user_avatar_with_dot};
use super::cards::render_poll_card;
use super::feed::can_add_in_chat;

use iced::widget::{button, column, container, row, space, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::enums::{ChatRole, ChatType};
use messenger_protocol::ids::UserId;
use messenger_protocol::message::MessageFileDto;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, DrawerMode, Workspace};

pub(super) fn render_right_drawer<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
    full_width: bool,
) -> Element<'a, Action> {
    let is_group = chat.chat_type != ChatType::Direct;
    let p_back = *pal;
    let p_close = *pal;

    let heading = match ws.drawer_mode {
        DrawerMode::Info => {
            if is_group {
                "Информация о группе"
            } else {
                "Информация о пользователе"
            }
        }
        DrawerMode::Members => "Участники",
        DrawerMode::Photos => "Фото",
        DrawerMode::Files => "Файлы",
        DrawerMode::Pinned => "Закреплённые",
        DrawerMode::Polls => "Опросы",
        DrawerMode::AddMember => "Добавить участника",
        DrawerMode::Rename => "Управление группой",
        DrawerMode::Thread(_) => "Ветка",
    };

    let mut header = row![].spacing(6).align_y(Alignment::Center);
    if ws.drawer_mode != DrawerMode::Info {
        header = header.push(
            button(icons::icon(IconKind::ChevronLeft, 16.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_back, status))
                .on_press(Action::OpenDrawerMode(DrawerMode::Info)),
        );
    } else if full_width {
        header = header.push(
            button(icons::icon(IconKind::ChevronLeft, 16.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_back, status))
                .on_press(Action::NarrowShowDrawer(false)),
        );
    }
    header = header.push(
        text(heading)
            .size(14)
            .font(style::font_semibold())
            .color(pal.text_primary),
    );
    header = header.push(space::horizontal());
    if ws.drawer_mode == DrawerMode::Members && can_add_in_chat(chat) {
        let p_add_hdr = *pal;
        header = header.push(
            button(icons::icon(IconKind::Plus, 16.0, pal.brand_text))
                .padding(5)
                .style(move |_, status| style::ghost_button_style(&p_add_hdr, status))
                .on_press(Action::OpenDrawerMode(DrawerMode::AddMember)),
        );
    }
    if !full_width {
        header = header.push(
            button(icons::icon(IconKind::Close, 15.0, pal.text_secondary))
                .padding(5)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::ToggleDrawer),
        );
    }

    let body: Element<'a, Action> = match ws.drawer_mode {
        DrawerMode::Info => render_drawer_info(ws, chat, pal),
        DrawerMode::Members => render_drawer_members(ws, chat, pal),
        DrawerMode::Photos => render_drawer_files(ws, pal, true),
        DrawerMode::Files => render_drawer_files(ws, pal, false),
        DrawerMode::Pinned => render_drawer_pinned(ws, pal),
        DrawerMode::Polls => render_drawer_polls(ws, pal),
        DrawerMode::AddMember => render_drawer_add_member(ws, chat, pal),
        DrawerMode::Rename => render_drawer_rename(ws, chat, pal),
        DrawerMode::Thread(_) => render_drawer_thread(ws, pal),
    };

    column![
        container(header)
            .height(Length::Fixed(58.0))
            .padding([0, 14])
            .align_y(Alignment::Center),
        style::divider_h(pal),
        style::styled_scroll(pal, container(body).width(Length::Fill).padding([14, 14]))
            .height(Length::Fill)
            .width(Length::Fill),
    ]
    .width(if full_width {
        Length::Fill
    } else {
        Length::Fixed(318.0)
    })
    .height(Length::Fill)
    .into()
}

fn drawer_quick_tile<'a>(
    pal: &Palette,
    kind: IconKind,
    label: &'static str,
    danger: bool,
    on_press: Option<Action>,
) -> Element<'a, Action> {
    let enabled = on_press.is_some();
    let icon_col = if !enabled {
        pal.text_muted
    } else if danger {
        pal.danger
    } else {
        pal.text_primary
    };
    let bg = pal.surface_alt;
    let hover = pal.surface_hover;
    let bcol = pal.border;
    button(
        column![
            icons::icon(kind, 17.0, icon_col),
            text(label)
                .size(11)
                .font(style::font_medium())
                .wrapping(text::Wrapping::None)
                .color(icon_col),
        ]
        .spacing(5)
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([10, 4])
    .style(move |_, status| button::Style {
        background: Some(
            if enabled && matches!(status, button::Status::Hovered) {
                hover
            } else {
                bg
            }
            .into(),
        ),
        border: Border {
            radius: border::Radius::from(10.0),
            width: 1.0,
            color: bcol,
        },
        ..Default::default()
    })
    .on_press_maybe(on_press)
    .into()
}

fn sorted_chat_members(ws: &Workspace) -> Vec<&messenger_protocol::chat::ChatMemberDto> {
    let mut members: Vec<_> = ws.chat_members.iter().collect();
    members.sort_by(|a, b| {
        let rank = |role: ChatRole| match role {
            ChatRole::Owner => 0u8,
            ChatRole::Admin => 1u8,
            ChatRole::Member => 2u8,
        };
        let online_a = ws.users.get(&a.user_id).is_some_and(|u| u.is_online);
        let online_b = ws.users.get(&b.user_id).is_some_and(|u| u.is_online);
        rank(a.role)
            .cmp(&rank(b.role))
            .then_with(|| online_b.cmp(&online_a))
            .then_with(|| {
                format::resolve_user_name(&ws.users, a.user_id)
                    .cmp(&format::resolve_user_name(&ws.users, b.user_id))
            })
    });
    members
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Telegram-style drawer member row with role badges and actions"
)]
fn render_drawer_member_row<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    m: &'a messenger_protocol::chat::ChatMemberDto,
    pal: &Palette,
    show_manage_buttons: bool,
) -> Element<'a, Action> {
    let p_m = *pal;
    let p_k = *pal;
    let can_manage = matches!(chat.my_role, ChatRole::Admin | ChatRole::Owner);
    let name = format::resolve_user_name(&ws.users, m.user_id);
    let user_opt = ws.users.get(&m.user_id);
    let is_online = user_opt.is_some_and(|u| u.is_online);
    let role_tag: Option<(&'static str, Color, Color)> = match m.role {
        ChatRole::Owner => Some(("владелец", pal.brand_soft, pal.brand_text)),
        ChatRole::Admin => Some(("админ", pal.brand_soft, pal.brand_text)),
        ChatRole::Member => {
            if user_opt.is_some_and(|u| u.roles.is_department_head) {
                Some((
                    "рук. отдела",
                    Color::from_rgba(0.086, 0.639, 0.29, 0.14),
                    pal.ok,
                ))
            } else if user_opt.is_some_and(|u| u.roles.is_admin) {
                Some((
                    "сист. админ",
                    Color::from_rgba(0.427, 0.29, 0.78, 0.14),
                    Color::from_rgb8(0x6d, 0x4a, 0xc7),
                ))
            } else {
                None
            }
        }
    };

    let sub_text = user_opt.map_or_else(String::new, format::format_last_seen);
    let sub_col = if is_online {
        pal.brand_text
    } else {
        pal.text_muted
    };

    let top_row = row![
        container(
            text(name)
                .size(13)
                .font(style::font_semibold())
                .wrapping(text::Wrapping::None)
                .color(pal.text_primary),
        )
        .width(Length::Fill)
        .clip(true),
    ]
    .spacing(6)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let mut sub_row = row![
        container(
            text(sub_text)
                .size(11)
                .wrapping(text::Wrapping::None)
                .color(sub_col),
        )
        .clip(true),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if let Some((tag, bg, fg)) = role_tag {
        sub_row = sub_row.push(style::pill_badge(tag.to_owned(), bg, fg));
    }

    let mut mrow = row![
        render_user_avatar_with_dot(ws, m.user_id, 38.0),
        column![top_row, sub_row].spacing(2).width(Length::Fill),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if show_manage_buttons {
        if chat.my_role == ChatRole::Owner && m.user_id != ws.user.id {
            let p_r = *pal;
            let next_role = if m.role == ChatRole::Admin {
                ChatRole::Member
            } else {
                ChatRole::Admin
            };
            let label = if m.role == ChatRole::Admin {
                "Снять"
            } else {
                "Админ"
            };
            mrow = mrow.push(
                button(
                    text(label)
                        .size(10)
                        .font(style::font_medium())
                        .color(pal.brand_text),
                )
                .padding([3, 6])
                .style(move |_, status| style::outline_button(&p_r, status))
                .on_press(Action::SetChatMemberRole {
                    chat_id: chat.id,
                    user_id: m.user_id,
                    role: next_role,
                }),
            );
        }
        if can_manage && m.user_id != ws.user.id && m.role != ChatRole::Owner {
            mrow = mrow.push(
                button(icons::icon(IconKind::Close, 12.0, pal.danger))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_k, status))
                    .on_press(Action::KickChatMember {
                        chat_id: chat.id,
                        user_id: m.user_id,
                    }),
            );
        }
    }

    button(mrow)
        .width(Length::Fill)
        .padding([6, 6])
        .style(move |_, status| style::ghost_button_style(&p_m, status))
        .on_press(Action::OpenUserProfileModal(m.user_id))
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Telegram-style right drawer info panel"
)]
fn render_drawer_info<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
) -> Element<'a, Action> {
    let is_group = chat.chat_type != ChatType::Direct;
    let mut col = column![].spacing(14);

    if is_group {
        let can_edit =
            !chat.is_saved_messages && matches!(chat.my_role, ChatRole::Admin | ChatRole::Owner);
        let subtitle = if chat.is_saved_messages {
            "Личные заметки и файлы".to_owned()
        } else {
            format::ru_plural(
                u64::try_from(ws.chat_members.len()).unwrap_or(0),
                "участник",
                "участника",
                "участников",
            )
        };
        let mut tiles = row![drawer_quick_tile(
            pal,
            IconKind::Bell,
            if chat.notifications_enabled {
                "Звук"
            } else {
                "Без звука"
            },
            false,
            Some(Action::ToggleChatNotifications {
                chat_id: chat.id,
                enabled: !chat.notifications_enabled,
            }),
        )]
        .spacing(8)
        .width(Length::Fill);
        if can_edit {
            tiles = tiles.push(drawer_quick_tile(
                pal,
                IconKind::Settings,
                "Управление",
                false,
                Some(Action::OpenDrawerMode(DrawerMode::Rename)),
            ));
        }
        if chat.chat_type == ChatType::Group && !chat.is_saved_messages {
            let is_owner = chat.my_role == ChatRole::Owner;
            tiles = tiles.push(drawer_quick_tile(
                pal,
                if is_owner {
                    IconKind::Trash
                } else {
                    IconKind::Logout
                },
                if is_owner {
                    "Удалить"
                } else {
                    "Покинуть"
                },
                true,
                Some(if is_owner {
                    Action::OpenDeleteGroupModal
                } else {
                    Action::LeaveGroupChat(chat.id)
                }),
            ));
        }

        col = col.push(
            column![
                render_chat_avatar(ws, chat, 76.0),
                text(format::format_chat_title(chat, &ws.users))
                    .size(16)
                    .font(style::font_bold())
                    .color(pal.text_primary),
                text(subtitle).size(12).color(pal.text_muted),
                tiles,
            ]
            .spacing(8)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        );
    } else if let Some(peer) = chat.peer_user_id.and_then(|uid| ws.users.get(&uid)) {
        let dept_info = peer
            .department_id
            .and_then(|did| ws.departments.iter().find(|d| d.id == did));
        let dept_name = dept_info.map_or_else(|| "Не указан".to_owned(), |d| d.name.clone());
        let tiles = row![
            drawer_quick_tile(
                pal,
                IconKind::Bell,
                if chat.notifications_enabled {
                    "Звук"
                } else {
                    "Без звука"
                },
                false,
                Some(Action::ToggleChatNotifications {
                    chat_id: chat.id,
                    enabled: !chat.notifications_enabled,
                }),
            ),
            drawer_quick_tile(
                pal,
                IconKind::Phone,
                "Звонок",
                false,
                Some(Action::StartOrOpenCall),
            ),
            drawer_quick_tile(
                pal,
                IconKind::Profile,
                "Профиль",
                false,
                Some(Action::OpenUserProfileModal(peer.id)),
            ),
        ]
        .spacing(8)
        .width(Length::Fill);

        col = col.push(
            column![
                button(render_user_avatar_with_dot(ws, peer.id, 78.0))
                    .padding(0)
                    .style({
                        let p_av = *pal;
                        move |_, status| style::ghost_button_style(&p_av, status)
                    })
                    .on_press(Action::OpenUserProfileModal(peer.id)),
                text(format::format_display_name(peer))
                    .size(16)
                    .font(style::font_bold())
                    .color(pal.text_primary),
                text(format::format_last_seen(peer))
                    .size(12)
                    .color(if peer.is_online {
                        pal.brand_text
                    } else {
                        pal.text_muted
                    }),
                tiles,
            ]
            .spacing(8)
            .width(Length::Fill)
            .align_x(Alignment::Center),
        );
        col = col.push(style::divider_h(pal));
        col = col.push(
            column![
                row![
                    column![
                        text(format!("@{}", peer.username))
                            .size(13)
                            .font(style::font_medium())
                            .color(pal.brand_text),
                        text("Имя пользователя").size(11).color(pal.text_muted),
                    ]
                    .spacing(1)
                    .width(Length::Fill),
                    button(icons::icon(IconKind::Copy, 14.0, pal.text_muted))
                        .padding(4)
                        .style({
                            let p_cp = *pal;
                            move |_, status| style::ghost_button_style(&p_cp, status)
                        })
                        .on_press(Action::CopyText(format!("@{}", peer.username))),
                ]
                .align_y(Alignment::Center),
                column![
                    text(dept_name)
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
            ]
            .spacing(10),
        );
    }

    let counts = ws.chat_counts.as_ref();
    let files_n = counts.map_or(0, |c| c.files);
    let photos_n = counts.map_or(0, |c| c.photos);
    let pinned_n = counts.map_or(0, |c| c.pinned);
    let polls_n = counts.map_or(0, |c| c.polls);

    let mut media_items: Vec<Element<'a, Action>> = Vec::new();
    if !is_group && photos_n > 0 {
        media_items.push(drawer_link_row(
            pal,
            IconKind::Photo,
            format::ru_plural(photos_n, "фотография", "фотографии", "фотографий"),
            DrawerMode::Photos,
        ));
    }
    if files_n > 0 {
        media_items.push(drawer_link_row(
            pal,
            IconKind::File,
            format::ru_plural(files_n, "файл", "файла", "файлов"),
            DrawerMode::Files,
        ));
    }
    if is_group && pinned_n > 0 {
        media_items.push(drawer_link_row(
            pal,
            IconKind::Pin,
            format::ru_plural(pinned_n, "закреплённое", "закреплённых", "закреплённых"),
            DrawerMode::Pinned,
        ));
    }
    if is_group && polls_n > 0 {
        media_items.push(drawer_link_row(
            pal,
            IconKind::Poll,
            format::ru_plural(polls_n, "опрос", "опроса", "опросов"),
            DrawerMode::Polls,
        ));
    }
    if !media_items.is_empty() {
        col = col.push(style::divider_h(pal));
        let mut media_sec = column![].spacing(2);
        for item in media_items {
            media_sec = media_sec.push(item);
        }
        col = col.push(media_sec);
    }

    if is_group {
        col = col.push(style::divider_h(pal));
        let p_hdr = *pal;
        let p_add = *pal;
        let total = ws.chat_members.len();
        let header_label = format::ru_plural(
            u64::try_from(total).unwrap_or(0),
            "УЧАСТНИК",
            "УЧАСТНИКА",
            "УЧАСТНИКОВ",
        );
        let mut mem_head = row![
            button(
                row![
                    icons::icon(IconKind::Group, 16.0, pal.text_secondary),
                    text(header_label)
                        .size(12)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                ]
                .spacing(10)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .padding([6, 6])
            .width(Length::Fill)
            .style(move |_, status| style::ghost_button_style(&p_hdr, status))
            .on_press(Action::OpenDrawerMode(DrawerMode::Members)),
        ]
        .spacing(4)
        .width(Length::Fill)
        .align_y(Alignment::Center);
        if matches!(chat.my_role, ChatRole::Admin | ChatRole::Owner) {
            mem_head = mem_head.push(
                button(icons::icon(IconKind::Plus, 16.0, pal.text_secondary))
                    .padding(6)
                    .style(move |_, status| style::ghost_button_style(&p_add, status))
                    .on_press(Action::OpenDrawerMode(DrawerMode::AddMember)),
            );
        }
        col = col.push(mem_head);

        let members_sorted = sorted_chat_members(ws);
        let mut preview_col = column![].spacing(2);
        for m in members_sorted.into_iter().take(5) {
            preview_col = preview_col.push(render_drawer_member_row(ws, chat, m, pal, false));
        }
        col = col.push(preview_col);

        if total > 5 {
            let p_all = *pal;
            col = col.push(
                button(
                    container(
                        text(format!("Показать всех ({total})"))
                            .size(12)
                            .font(style::font_medium())
                            .color(pal.brand_text),
                    )
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([7, 8])
                .style(move |_, status| style::ghost_button_style(&p_all, status))
                .on_press(Action::OpenDrawerMode(DrawerMode::Members)),
            );
        }
    }

    col.into()
}

fn render_drawer_members<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_in = *pal;
    let search_bar = stack![
        text_input("Поиск участника…", &ws.drawer_member_search)
            .on_input(Action::DrawerMemberSearchChanged)
            .padding(iced::Padding {
                top: 6.0,
                right: 10.0,
                bottom: 6.0,
                left: 28.0,
            })
            .size(12)
            .style(move |_, status| style::icon_search_input_style(&p_in, status)),
        container(icons::icon(IconKind::Search, 13.0, pal.text_muted))
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 9.0,
            })
            .align_y(Alignment::Center),
    ]
    .width(Length::Fill);

    let filter = ws.drawer_member_search.trim().to_lowercase();
    let members_sorted = sorted_chat_members(ws);
    let mut col = column![search_bar].spacing(4).width(Length::Fill);
    let mut count = 0usize;
    for m in members_sorted {
        let name = format::resolve_user_name(&ws.users, m.user_id);
        let uname = ws.users.get(&m.user_id).map_or("", |u| u.username.as_str());
        if !filter.is_empty()
            && !name.to_lowercase().contains(&filter)
            && !uname.to_lowercase().contains(&filter)
        {
            continue;
        }
        count += 1;
        col = col.push(render_drawer_member_row(ws, chat, m, pal, true));
    }
    if count == 0 {
        col = col.push(text("Участники не найдены").size(12).color(pal.text_muted));
    }
    col.into()
}

fn drawer_link_row<'a>(
    pal: &Palette,
    kind: IconKind,
    label: String,
    mode: DrawerMode,
) -> Element<'a, Action> {
    let p_ghost = *pal;
    button(
        row![
            icons::icon(kind, 17.0, pal.text_secondary),
            text(label)
                .size(13)
                .font(style::font_medium())
                .color(pal.text_primary),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([8, 6])
    .style(move |_, status| style::ghost_button_style(&p_ghost, status))
    .on_press(Action::OpenDrawerMode(mode))
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for month-grouped Telegram-style shared files drawer"
)]
fn render_drawer_files<'a>(
    ws: &'a Workspace,
    pal: &Palette,
    photos_only: bool,
) -> Element<'a, Action> {
    let p_in = *pal;
    let search_bar = stack![
        text_input("Поиск файла…", &ws.drawer_file_search)
            .on_input(Action::DrawerFileSearchChanged)
            .padding(iced::Padding {
                top: 6.0,
                right: 10.0,
                bottom: 6.0,
                left: 28.0,
            })
            .size(12)
            .style(move |_, status| style::icon_search_input_style(&p_in, status)),
        container(icons::icon(IconKind::Search, 13.0, pal.text_muted))
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 9.0,
            })
            .align_y(Alignment::Center),
    ]
    .width(Length::Fill);

    let filter = ws.drawer_file_search.trim().to_lowercase();
    let items: Vec<&MessageFileDto> = ws
        .drawer_files
        .iter()
        .filter(|f| {
            !photos_only
                || format::is_image_filename(&f.file_name)
                || f.content_type.starts_with("image/")
        })
        .filter(|f| filter.is_empty() || f.file_name.to_lowercase().contains(&filter))
        .collect();
    if items.is_empty() {
        return column![
            search_bar,
            text(if photos_only {
                "Нет фотографий"
            } else {
                "Нет файлов"
            })
            .size(12)
            .color(pal.text_muted),
        ]
        .spacing(12)
        .into();
    }

    let mut col = column![search_bar].spacing(8).width(Length::Fill);
    let mut last_month = String::new();
    for f in items {
        if let Some(ts) = f.created_at {
            let month_hdr = format::format_month_year(ts);
            if month_hdr != last_month {
                col = col.push(
                    container(
                        text(month_hdr.clone())
                            .size(12)
                            .font(style::font_semibold())
                            .color(pal.text_primary),
                    )
                    .padding(iced::Padding {
                        top: 8.0,
                        right: 0.0,
                        bottom: 2.0,
                        left: 2.0,
                    }),
                );
                last_month = month_hdr;
            }
        }

        let is_downloaded = ws.downloaded_files.contains_key(&f.download_url);
        let is_img =
            format::is_image_filename(&f.file_name) || f.content_type.starts_with("image/");
        let (r, g, b) = format::file_tile_rgb(&f.file_name, &f.content_type);
        let tile_col = if is_downloaded {
            pal.ok
        } else {
            Color::from_rgb8(r, g, b)
        };
        let p_thumb = *pal;
        let is_gif = format::is_gif_file(&f.file_name, &f.content_type);
        let img_handle = ws
            .gif_anims
            .get(&f.download_url)
            .and_then(|a| a.frame_handle_at(ws.gif_elapsed_ms))
            .or_else(|| ws.thumb_handles.get(&f.download_url))
            .or_else(|| ws.image_handles.get(&f.download_url));
        let thumb_inner: Element<'a, Action> = if is_img && let Some(handle) = img_handle {
            let img_box = container(
                iced::widget::image(handle.clone())
                    .width(Length::Fixed(42.0))
                    .height(Length::Fixed(42.0))
                    .content_fit(iced::ContentFit::Cover)
                    .border_radius(9.0),
            )
            .width(Length::Fixed(42.0))
            .height(Length::Fixed(42.0))
            .style(move |_| container::Style {
                border: Border {
                    radius: border::Radius::from(9.0),
                    width: 1.0,
                    color: p_thumb.border,
                },
                ..Default::default()
            });
            if is_gif {
                stack![
                    img_box,
                    container(
                        container(
                            text("GIF")
                                .size(7)
                                .font(style::font_bold())
                                .color(Color::WHITE),
                        )
                        .padding([1, 3])
                        .style(|_| container::Style {
                            background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.65).into()),
                            border: Border {
                                radius: border::Radius::from(4.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    )
                    .width(Length::Fixed(42.0))
                    .height(Length::Fixed(42.0))
                    .padding(2)
                    .align_x(Alignment::Start)
                    .align_y(Alignment::Start),
                ]
                .into()
            } else {
                img_box.into()
            }
        } else {
            container(icons::icon(
                if is_img {
                    IconKind::Photo
                } else if is_downloaded {
                    IconKind::Check
                } else {
                    IconKind::ArrowDown
                },
                18.0,
                Color::WHITE,
            ))
            .width(Length::Fixed(42.0))
            .height(Length::Fixed(42.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(tile_col.into()),
                border: Border {
                    radius: border::Radius::from(9.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into()
        };
        let dl_btn = button(thumb_inner)
            .padding(0)
            .style({
                let p_dl = *pal;
                move |_, status| style::ghost_button_style(&p_dl, status)
            })
            .on_press(if is_img {
                Action::OpenImageLightbox(f.clone())
            } else {
                Action::DownloadAttachment {
                    download_url: f.download_url.clone(),
                    file_name: f.file_name.clone(),
                }
            });

        let date_str = f
            .created_at
            .map_or_else(String::new, format::format_date_time_ru);
        let size_line = if is_downloaded {
            format!("{} · Открыть", format::format_file_size(f.size_bytes))
        } else {
            format::format_file_size(f.size_bytes)
        };
        let info_col = column![
            container(
                text(f.file_name.as_str())
                    .size(12)
                    .font(style::font_semibold())
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_primary),
            )
            .width(Length::Fill)
            .clip(true),
            text(size_line).size(11).color(if is_downloaded {
                pal.ok
            } else {
                pal.text_secondary
            }),
            text(date_str).size(10).color(pal.text_muted),
        ]
        .spacing(1)
        .width(Length::Fill);

        let info_el: Element<'a, Action> = if let Some(mid) = f.message_id {
            button(info_col)
                .padding([2, 4])
                .width(Length::Fill)
                .style({
                    let p_row = *pal;
                    move |_, status| style::ghost_button_style(&p_row, status)
                })
                .on_press(Action::JumpToMessage(mid))
                .into()
        } else {
            info_col.into()
        };

        let mut file_row = row![dl_btn, info_el]
            .spacing(10)
            .width(Length::Fill)
            .align_y(Alignment::Center);
        if is_downloaded {
            let p_fld = *pal;
            file_row = file_row.push(
                button(icons::icon(IconKind::Folder, 14.0, pal.text_muted))
                    .padding(5)
                    .style(move |_, status| style::ghost_button_style(&p_fld, status))
                    .on_press(Action::RevealFile(f.download_url.clone())),
            );
        }
        col = col.push(file_row);
    }
    col.into()
}

#[expect(
    clippy::too_many_lines,
    reason = "renders pinned messages with full media previews (GIF, photos, files, voice, polls)"
)]
fn render_drawer_pinned<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    if ws.pinned_messages.is_empty() {
        return text("Нет закреплённых сообщений")
            .size(12)
            .color(pal.text_muted)
            .into();
    }
    let mut col = column![].spacing(8).width(Length::Fill);
    let mut prev_date = None;
    for m in &ws.pinned_messages {
        let d = m.created_at.with_timezone(&chrono::Local).date_naive();
        if prev_date != Some(d) {
            col = col.push(drawer_date_pill(pal, format::format_date_separator(d)));
            prev_date = Some(d);
        }
        let p_pin = *pal;
        let who = m
            .sender_id
            .map_or_else(String::new, |uid| format::resolve_user_name(&ws.users, uid));
        let mut inner = column![
            text(who)
                .size(11)
                .font(style::font_semibold())
                .color(pal.brand_text),
        ]
        .spacing(5)
        .width(Length::Fill);

        let body_text = format::format_message_body(m);
        for f in &m.files {
            let is_img =
                format::is_image_filename(&f.file_name) || f.content_type.starts_with("image/");
            let is_gif = format::is_gif_file(&f.file_name, &f.content_type);
            if is_img {
                let handle = ws
                    .gif_anims
                    .get(&f.download_url)
                    .and_then(|a| a.frame_handle_at(ws.gif_elapsed_ms))
                    .or_else(|| ws.image_handles.get(&f.download_url))
                    .or_else(|| ws.thumb_handles.get(&f.download_url));
                let media_el: Element<'a, Action> = if let Some(h) = handle {
                    let img = iced::widget::image(h.clone())
                        .width(Length::Fill)
                        .height(Length::Fixed(148.0))
                        .content_fit(iced::ContentFit::Cover)
                        .border_radius(8.0);
                    if is_gif {
                        stack![
                            img,
                            container(
                                container(
                                    text("GIF")
                                        .size(10)
                                        .font(style::font_bold())
                                        .color(Color::WHITE),
                                )
                                .padding([2, 6])
                                .style(|_| container::Style {
                                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.62).into()),
                                    border: Border {
                                        radius: border::Radius::from(6.0),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                            )
                            .width(Length::Fill)
                            .height(Length::Fixed(148.0))
                            .padding(6)
                            .align_x(Alignment::Start)
                            .align_y(Alignment::Start),
                        ]
                        .into()
                    } else {
                        img.into()
                    }
                } else {
                    let bg = pal.surface_alt;
                    let bd = pal.border;
                    container(
                        row![
                            icons::icon(IconKind::Photo, 16.0, pal.text_muted),
                            text(if is_gif {
                                "Загрузка GIF…"
                            } else {
                                "Загрузка фото…"
                            })
                            .size(11)
                            .color(pal.text_muted),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(64.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(move |_| container::Style {
                        background: Some(bg.into()),
                        border: Border {
                            radius: border::Radius::from(8.0),
                            width: 1.0,
                            color: bd,
                        },
                        ..Default::default()
                    })
                    .into()
                };
                inner = inner.push(media_el);
            } else {
                let (r, g, b) = format::file_tile_rgb(&f.file_name, &f.content_type);
                let tile = Color::from_rgb8(r, g, b);
                inner = inner.push(
                    row![
                        container(icons::icon(IconKind::File, 14.0, Color::WHITE))
                            .width(Length::Fixed(28.0))
                            .height(Length::Fixed(28.0))
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(move |_| container::Style {
                                background: Some(tile.into()),
                                border: Border {
                                    radius: border::Radius::from(7.0),
                                    ..Default::default()
                                },
                                ..Default::default()
                            }),
                        column![
                            text(format::truncate_chars(&f.file_name, 30))
                                .size(12)
                                .font(style::font_medium())
                                .color(pal.text_primary),
                            text(format::format_file_size(f.size_bytes))
                                .size(10)
                                .color(pal.text_muted),
                        ]
                        .spacing(1),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                );
            }
        }
        if let Some(voice) = &m.voice {
            inner = inner.push(
                row![
                    icons::icon_filled(IconKind::Mic, 14.0, pal.brand_text),
                    text(format!(
                        "Голосовое сообщение · {}",
                        format::format_voice_duration_ms(voice.duration_ms)
                    ))
                    .size(12)
                    .color(pal.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        if let Some(poll) = &m.poll {
            inner = inner.push(
                row![
                    icons::icon(IconKind::Poll, 14.0, pal.brand_text),
                    text(format!(
                        "Опрос · {}",
                        format::ru_plural(poll.total_votes, "голос", "голоса", "голосов")
                    ))
                    .size(12)
                    .color(pal.text_secondary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        if !body_text.is_empty() {
            inner = inner.push(text(body_text).size(12).color(pal.text_primary));
        }
        inner = inner.push(
            row![
                space::horizontal(),
                text(format::format_time_hm(m.created_at))
                    .size(10)
                    .color(pal.text_muted),
            ]
            .width(Length::Fill),
        );

        col = col.push(
            button(style::soft_card(pal, 10.0, 10, inner))
                .padding(0)
                .width(Length::Fill)
                .style(move |_, status| style::ghost_button_style(&p_pin, status))
                .on_press(Action::JumpToMessage(m.id)),
        );
    }
    col.into()
}

fn render_drawer_polls<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    if ws.drawer_polls.is_empty() {
        return text("Нет опросов").size(12).color(pal.text_muted).into();
    }
    let mut col = column![].spacing(10).width(Length::Fill);
    let mut prev_date = None;
    for m in &ws.drawer_polls {
        let Some(p) = &m.poll else {
            continue;
        };
        let d = m.created_at.with_timezone(&chrono::Local).date_naive();
        if prev_date != Some(d) {
            col = col.push(drawer_date_pill(pal, format::format_date_separator(d)));
            prev_date = Some(d);
        }
        let sender = m
            .sender_id
            .map_or_else(String::new, |uid| format::resolve_user_name(&ws.users, uid));
        let q_text = format::format_message_body(m);
        let p_hdr = *pal;
        let header_btn = button(
            column![
                text(sender)
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.brand_text),
                text(q_text.clone())
                    .size(13)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
            ]
            .spacing(2)
            .width(Length::Fill),
        )
        .padding([2, 2])
        .width(Length::Fill)
        .style(move |_, status| style::ghost_button_style(&p_hdr, status))
        .on_press(Action::JumpToMessage(m.id));

        col = col.push(style::soft_card(
            pal,
            12.0,
            10,
            column![
                header_btn,
                render_poll_card(ws, p, &q_text, pal, false, m.sender_id == Some(ws.user.id)),
                row![
                    space::horizontal(),
                    text(format::format_time_hm(m.created_at))
                        .size(10)
                        .color(pal.text_muted),
                ]
                .width(Length::Fill),
            ]
            .spacing(6)
            .width(Length::Fill),
        ));
    }
    col.into()
}

fn drawer_date_pill<'a>(pal: &Palette, label: String) -> Element<'a, Action> {
    let bg = pal.pill_bg;
    container(
        container(
            text(label)
                .size(11)
                .font(style::font_medium())
                .color(pal.text_secondary),
        )
        .padding([3, 10])
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(999.0),
                ..Default::default()
            },
            ..Default::default()
        }),
    )
    .width(Length::Fill)
    .align_x(Alignment::Center)
    .padding([4, 0])
    .into()
}

fn render_drawer_add_member<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
) -> Element<'a, Action> {
    let existing: Vec<UserId> = ws.chat_members.iter().map(|m| m.user_id).collect();
    let mut col = column![].spacing(6);
    for u in ws.users.values() {
        if existing.contains(&u.id) || u.is_banned {
            continue;
        }
        let p_btn = *pal;
        col = col.push(
            row![
                render_user_avatar_plain(ws, u.id, 30.0),
                text(format::truncate_chars(&format::format_display_name(u), 18))
                    .size(12)
                    .font(style::font_medium())
                    .color(pal.text_primary),
                space::horizontal(),
                button(
                    text("Добавить")
                        .size(11)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([4, 10])
                .style(move |_, status| style::primary_button(&p_btn, true, status))
                .on_press(Action::AddChatMember {
                    chat_id: chat.id,
                    user_id: u.id,
                }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

fn render_drawer_rename<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
) -> Element<'a, Action> {
    use messenger_protocol::chat::UpdateChatPermissionsRequest;

    let p_in = *pal;
    let p_btn = *pal;
    let perms = chat.permissions;
    let perm_row = |label: &'static str,
                    enabled: bool,
                    patch: UpdateChatPermissionsRequest|
     -> Element<'a, Action> {
        row![
            text(label)
                .size(12)
                .color(pal.text_primary)
                .width(Length::Fill),
            style::toggle_switch(
                pal,
                enabled,
                Action::UpdateChatPermission {
                    chat_id: chat.id,
                    permissions: patch,
                },
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .into()
    };

    column![
        text("Название группы")
            .size(12)
            .font(style::font_medium())
            .color(pal.text_secondary),
        text_input("Название", &ws.rename_chat_input)
            .on_input(Action::RenameChatInputChanged)
            .padding([8, 10])
            .size(13)
            .style(move |_, status| style::search_input_style(&p_in, status)),
        button(
            container(
                text("Сохранить название")
                    .size(12)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .width(Length::Fill)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([8, 12])
        .style(move |_, status| style::primary_button(&p_btn, true, status))
        .on_press(Action::SubmitRenameChat(chat.id)),
        style::divider_h(pal),
        text("Права обычных участников")
            .size(12)
            .font(style::font_semibold())
            .color(pal.text_secondary),
        style::soft_card(
            pal,
            10.0,
            12,
            column![
                perm_row(
                    "Писать сообщения",
                    perms.allow_members_send,
                    UpdateChatPermissionsRequest {
                        allow_members_send: Some(!perms.allow_members_send),
                        ..Default::default()
                    },
                ),
                perm_row(
                    "Создавать опросы",
                    perms.allow_members_poll,
                    UpdateChatPermissionsRequest {
                        allow_members_poll: Some(!perms.allow_members_poll),
                        ..Default::default()
                    },
                ),
                perm_row(
                    "Закреплять сообщения",
                    perms.allow_members_pin,
                    UpdateChatPermissionsRequest {
                        allow_members_pin: Some(!perms.allow_members_pin),
                        ..Default::default()
                    },
                ),
                perm_row(
                    "Добавлять участников",
                    perms.allow_members_add,
                    UpdateChatPermissionsRequest {
                        allow_members_add: Some(!perms.allow_members_add),
                        ..Default::default()
                    },
                ),
            ]
            .spacing(10),
        ),
    ]
    .spacing(10)
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for thread root card, replies list, and inline composer in right drawer"
)]
fn render_drawer_thread<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let mut col = column![].spacing(10).width(Length::Fill);

    if let Some(root) = &ws.thread_root {
        let card_bg = pal.surface_alt;
        let bar_col = pal.brand;
        let author = root.sender_id.map_or_else(
            || "Сообщение".to_owned(),
            |uid| format::resolve_user_name(&ws.users, uid),
        );
        let body = format::format_message_body(root);
        let snippet = if body.is_empty() {
            if root.voice.is_some() {
                "Голосовое сообщение".to_owned()
            } else if !root.files.is_empty() {
                "Вложение".to_owned()
            } else {
                "Сообщение".to_owned()
            }
        } else {
            body
        };
        col = col.push(
            container(
                row![
                    container(space::vertical())
                        .width(Length::Fixed(3.0))
                        .height(Length::Fixed(34.0))
                        .style(move |_| container::Style {
                            background: Some(bar_col.into()),
                            border: Border {
                                radius: border::Radius::from(2.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    column![
                        row![
                            text(author)
                                .size(11)
                                .font(style::font_semibold())
                                .color(pal.brand_text),
                            space::horizontal(),
                            text(format::format_time_hm(root.created_at))
                                .size(10)
                                .color(pal.text_muted),
                        ]
                        .width(Length::Fill),
                        text(format::truncate_chars(&snippet, 220))
                            .size(12)
                            .color(pal.text_primary),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([10, 10])
            .style(move |_| container::Style {
                background: Some(card_bg.into()),
                border: Border {
                    radius: border::Radius::from(10.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
        );
    }

    let replies_hdr = if ws.thread_loading {
        "Загрузка ветки…".to_owned()
    } else if ws.thread_replies.is_empty() {
        "Ответов пока нет".to_owned()
    } else {
        format::ru_plural(
            u64::try_from(ws.thread_replies.len()).unwrap_or(0),
            "ответ",
            "ответа",
            "ответов",
        )
    };
    col = col.push(
        text(replies_hdr)
            .size(11)
            .font(style::font_semibold())
            .color(pal.text_muted),
    );

    for reply in &ws.thread_replies {
        let sender_name = reply.sender_id.map_or_else(
            || "Пользователь".to_owned(),
            |uid| format::resolve_user_name(&ws.users, uid),
        );
        let av = reply.sender_id.map_or_else(
            || style::avatar_circle("?".to_owned(), None, 26.0, pal.text_muted),
            |uid| render_user_avatar_plain(ws, uid, 26.0),
        );
        let body = format::format_message_body(reply);
        let txt = if body.is_empty() {
            "Вложение".to_owned()
        } else {
            body
        };
        let r_bg = pal.surface;
        let r_bdr = pal.border;
        col = col.push(
            container(
                row![
                    av,
                    column![
                        row![
                            text(sender_name)
                                .size(11)
                                .font(style::font_semibold())
                                .color(pal.text_primary),
                            space::horizontal(),
                            text(format::format_time_hm(reply.created_at))
                                .size(10)
                                .color(pal.text_muted),
                        ]
                        .width(Length::Fill),
                        text(txt).size(12).color(pal.text_primary),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(8)
                .align_y(Alignment::Start),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(move |_| container::Style {
                background: Some(r_bg.into()),
                border: Border {
                    radius: border::Radius::from(10.0),
                    width: 1.0,
                    color: r_bdr,
                },
                ..Default::default()
            }),
        );
    }

    let p_in = *pal;
    let p_send = *pal;
    let can_send = !ws.thread_input.trim().is_empty();
    col = col.push(style::divider_h(pal));
    col = col.push(
        row![
            text_input("Ответить в ветку...", &ws.thread_input)
                .on_input(Action::ThreadInputChanged)
                .on_submit(Action::SendThreadReply)
                .padding([8, 10])
                .size(12)
                .width(Length::Fill)
                .style(move |_, status| style::login_input_style(&p_in, status)),
            button(icons::icon_filled(IconKind::Send, 14.0, Color::WHITE))
                .padding(8)
                .style(move |_, status| style::primary_button(&p_send, can_send, status))
                .on_press_maybe(can_send.then_some(Action::SendThreadReply)),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    );

    col.into()
}
