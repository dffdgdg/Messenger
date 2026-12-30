use super::super::avatars::render_chat_avatar;

use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::enums::{ChatRole, ChatType};
use messenger_protocol::message::MessageDto;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, DrawerMode, Workspace};

fn header_toggle_icon<'a>(
    pal: &Palette,
    kind: IconKind,
    active: bool,
    on_press: Action,
) -> Element<'a, Action> {
    let bg = if active {
        pal.brand_soft
    } else {
        Color::TRANSPARENT
    };
    let col = if active {
        pal.brand
    } else {
        pal.text_secondary
    };
    let p = *pal;
    button(
        container(icons::icon_state(kind, 17.0, col, active))
            .padding(4)
            .style(move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius::from(6.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )
    .padding(3)
    .style(move |_, status| style::ghost_button_style(&p, status))
    .on_press(on_press)
    .into()
}

fn render_header_back_button<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let p_back = *pal;
    let other_unread: u64 = ws
        .chats
        .iter()
        .filter(|c| Some(c.id) != ws.selected_chat_id)
        .map(|c| c.unread_count)
        .sum();
    let back_inner: Element<'a, Action> = if other_unread > 0 {
        let badge_txt = if other_unread > 99 {
            "99+".to_owned()
        } else {
            other_unread.to_string()
        };
        row![
            icons::icon(IconKind::ChevronLeft, 18.0, pal.text_secondary),
            container(
                text(badge_txt)
                    .size(10)
                    .font(style::font_bold())
                    .color(Color::WHITE),
            )
            .padding([1, 5])
            .style({
                let bg = pal.brand;
                move |_| container::Style {
                    background: Some(bg.into()),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            }),
        ]
        .spacing(3)
        .align_y(Alignment::Center)
        .into()
    } else {
        icons::icon(IconKind::ChevronLeft, 18.0, pal.text_secondary)
    };
    button(back_inner)
        .padding([6, 6])
        .style(move |_, status| style::ghost_button_style(&p_back, status))
        .on_press(Action::NarrowShowList(true))
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced chat header with responsive back button, ellipsized title, typing dots, and actions pill"
)]
pub(super) fn render_chat_header<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
) -> Element<'a, Action> {
    let layout = ws.responsive_layout();
    let title = format::format_chat_title(chat, &ws.users);
    let is_typing = ws.typing_users.contains_key(&chat.id);
    let subtitle = if let Some(typer) = ws.typing_users.get(&chat.id) {
        Some(format!(
            "{} печатает…",
            format::resolve_user_name(&ws.users, *typer)
        ))
    } else if chat.chat_type == ChatType::Direct {
        chat.peer_user_id
            .and_then(|uid| ws.users.get(&uid))
            .map(format::format_last_seen)
    } else {
        (!ws.chat_members.is_empty()).then(|| format!("{} участников", ws.chat_members.len()))
    };

    let p_title = *pal;
    let p_ic1 = *pal;
    let p_ic2 = *pal;
    let sub_el: Element<'a, Action> = if is_typing {
        row![
            text(subtitle.unwrap_or_default())
                .size(11)
                .font(style::font_medium())
                .color(pal.brand_text),
            icons::typing_dots(pal.brand_text, ws.anim.pulse_phase, 18.0, 12.0),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
    } else {
        container(
            text(subtitle.unwrap_or_default())
                .size(11)
                .wrapping(text::Wrapping::None)
                .color(pal.text_muted),
        )
        .width(Length::Fill)
        .clip(true)
        .into()
    };
    let title_btn = button(
        row![
            render_chat_avatar(ws, chat, 36.0),
            column![
                container(
                    text(title)
                        .size(15)
                        .font(style::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(pal.text_primary),
                )
                .width(Length::Fill)
                .clip(true),
                sub_el,
            ]
            .spacing(1)
            .width(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([4, 6])
    .style(move |_, status| style::ghost_button_style(&p_title, status))
    .on_press(Action::OpenHeaderProfile);

    let mut pill_row = row![].spacing(2).align_y(Alignment::Center);
    if !ws.scheduled_messages.is_empty() {
        let p_sch = *pal;
        pill_row = pill_row.push(
            button(
                row![
                    icons::clock_icon(15.0, pal.brand_text),
                    text(ws.scheduled_messages.len().to_string())
                        .size(11)
                        .font(style::font_semibold())
                        .color(pal.brand_text),
                ]
                .spacing(3)
                .align_y(Alignment::Center),
            )
            .padding([6, 8])
            .style(move |_, status| style::ghost_button_style(&p_sch, status))
            .on_press(Action::OpenScheduledMessages),
        );
    }
    pill_row = pill_row
        .push(
            button(icons::icon(IconKind::Phone, 17.0, pal.text_secondary))
                .padding(7)
                .style(move |_, status| style::ghost_button_style(&p_ic1, status))
                .on_press(Action::StartOrOpenCall),
        )
        .push(
            button(icons::icon(IconKind::Search, 17.0, pal.text_secondary))
                .padding(7)
                .style(move |_, status| style::ghost_button_style(&p_ic2, status))
                .on_press(Action::ToggleSearch),
        );
    if layout.can_show_drawer {
        pill_row = pill_row.push(header_toggle_icon(
            pal,
            IconKind::Drawer,
            ws.drawer_open,
            Action::ToggleDrawer,
        ));
    }
    pill_row = pill_row.push(header_toggle_icon(
        pal,
        IconKind::MoreVert,
        ws.more_menu_open,
        Action::ToggleMoreMenu,
    ));

    let icons_pill = container(pill_row).padding([3, 6]).style({
        let p = *pal;
        move |_| style::soft_pill_box(&p)
    });

    let mut header_row = row![].spacing(4).align_y(Alignment::Center);
    if layout.show_back_button {
        header_row = header_row.push(render_header_back_button(ws, pal));
    }

    let h_pad = if layout.compact_window { 10 } else { 18 };
    header_row
        .push(title_btn)
        .push(icons_pill)
        .width(Length::Fill)
        .height(Length::Fixed(58.0))
        .padding([0, h_pad])
        .into()
}

pub(super) fn dropdown_menu_item<'a>(
    pal: &Palette,
    kind: IconKind,
    label: &'static str,
    danger: bool,
    on_press: Action,
) -> Element<'a, Action> {
    let fg = if danger { pal.danger } else { pal.text_primary };
    let icon_col = if danger {
        pal.danger
    } else {
        pal.text_secondary
    };
    let hover_bg = if danger {
        Color::from_rgba(0.86, 0.15, 0.15, 0.12)
    } else {
        pal.surface_hover
    };
    button(
        row![
            icons::icon(kind, 16.0, icon_col),
            text(label).size(13).font(style::font_medium()).color(fg),
        ]
        .spacing(12)
        .width(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([9, 12])
    .style(move |_, status| button::Style {
        background: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            Some(hover_bg.into())
        } else {
            None
        },
        border: Border {
            radius: border::Radius::from(8.0),
            ..Default::default()
        },
        text_color: fg,
        ..Default::default()
    })
    .on_press(on_press)
    .into()
}

pub(in crate::view_chat) fn can_send_in_chat(chat: &ChatDto) -> bool {
    chat.chat_type == ChatType::Direct
        || chat.permissions.allow_members_send
        || matches!(chat.my_role, ChatRole::Admin | ChatRole::Owner)
}

pub(super) fn can_poll_in_chat(chat: &ChatDto) -> bool {
    chat.chat_type == ChatType::Direct
        || chat.permissions.allow_members_poll
        || matches!(chat.my_role, ChatRole::Admin | ChatRole::Owner)
}

pub(in crate::view_chat) fn can_pin_in_chat(chat: &ChatDto) -> bool {
    chat.permissions.allow_members_pin || matches!(chat.my_role, ChatRole::Admin | ChatRole::Owner)
}

pub(in crate::view_chat) fn can_add_in_chat(chat: &ChatDto) -> bool {
    chat.chat_type != ChatType::Direct
        && (chat.permissions.allow_members_add
            || matches!(chat.my_role, ChatRole::Admin | ChatRole::Owner))
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for chat actions dropdown menu"
)]
pub(super) fn render_more_menu_dropdown<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
    anim: f32,
) -> Element<'a, Action> {
    let info_label = if chat.chat_type == ChatType::Direct {
        "О пользователе"
    } else {
        "Информация о чате"
    };
    let is_chat_pinned = ws.pinned_chat_ids.contains(&chat.id);
    let is_manual_unread = ws.manual_unread_chat_ids.contains(&chat.id);
    let is_archived = ws.archived_chat_ids.contains(&chat.id);
    let mut items = column![].spacing(2).width(Length::Fill);
    if can_poll_in_chat(chat) {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Poll,
            "Создать опрос",
            false,
            Action::TogglePollDraft,
        ));
    }
    if can_send_in_chat(chat) {
        items = items.push(dropdown_menu_item(
            pal,
            IconKind::Clip,
            "Прикрепить файл",
            false,
            Action::PickChatFiles,
        ));
    }
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::Pin,
        if is_chat_pinned {
            "Открепить чат"
        } else {
            "Закрепить чат"
        },
        false,
        Action::TogglePinChat(chat.id),
    ));
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::Chat,
        if is_manual_unread {
            "Пометить прочитанным"
        } else {
            "Пометить непрочитанным"
        },
        false,
        Action::ToggleManualUnread(chat.id),
    ));
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::Folder,
        if is_archived {
            "Вернуть из архива"
        } else {
            "Архивировать чат"
        },
        false,
        Action::ToggleArchiveChat(chat.id),
    ));
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::Folder,
        "Папки чатов…",
        false,
        Action::OpenManageFoldersModal,
    ));
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::Pin,
        "Закреплённые",
        false,
        Action::OpenDrawerMode(DrawerMode::Pinned),
    ));
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::Search,
        "Поиск в чате",
        false,
        Action::ToggleSearch,
    ));
    items = items.push(dropdown_menu_item(
        pal,
        IconKind::Drawer,
        info_label,
        false,
        Action::ToggleDrawer,
    ));

    if chat.chat_type == ChatType::Group && !chat.is_saved_messages {
        items = items.push(container(style::divider_h(pal)).padding([4, 6]));
        if chat.my_role == ChatRole::Owner {
            items = items.push(dropdown_menu_item(
                pal,
                IconKind::Trash,
                "Удалить группу",
                true,
                Action::OpenDeleteGroupModal,
            ));
        } else {
            items = items.push(dropdown_menu_item(
                pal,
                IconKind::Logout,
                "Выйти из группы",
                true,
                Action::LeaveGroupChat(chat.id),
            ));
        }
    }

    let bg = Color {
        a: 0.45 + 0.55 * anim,
        ..pal.surface
    };
    let bcol = Color {
        a: 0.40 + 0.60 * anim,
        ..pal.border_strong
    };
    let shadow_alpha = if pal.is_light { 0.14 } else { 0.44 } * anim;
    container(items)
        .width(Length::Fixed(236.0))
        .padding(6)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(12.0),
                width: 1.0,
                color: bcol,
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, shadow_alpha),
                offset: iced::Vector::new(0.0, 8.0),
                blur_radius: 22.0,
            },
            ..Default::default()
        })
        .into()
}

pub(super) fn render_pinned_banner<'a>(
    ws: &'a Workspace,
    pinned: &'a MessageDto,
    count: usize,
    pal: &Palette,
) -> Element<'a, Action> {
    let sender = pinned.sender_id.map_or_else(String::new, |uid| {
        format!("{}: ", format::resolve_user_name(&ws.users, uid))
    });
    let raw_body = format::format_message_body(pinned);
    let preview_body = if !raw_body.is_empty() {
        raw_body
    } else if !pinned.files.is_empty() {
        if pinned.files.len() == 1 {
            let f = &pinned.files[0];
            if format::is_gif_file(&f.file_name, &f.content_type) {
                "GIF".to_owned()
            } else if format::is_image_filename(&f.file_name)
                || f.content_type.starts_with("image/")
            {
                "Фото".to_owned()
            } else {
                format!("Файл: {}", f.file_name)
            }
        } else {
            let all_imgs = pinned.files.iter().all(|f| {
                format::is_image_filename(&f.file_name) || f.content_type.starts_with("image/")
            });
            if all_imgs {
                format::ru_plural(pinned.files.len() as u64, "фото", "фото", "фото")
            } else {
                format::ru_plural(pinned.files.len() as u64, "файл", "файла", "файлов")
            }
        }
    } else if pinned.voice.is_some() {
        "Голосовое сообщение".to_owned()
    } else if pinned.poll.is_some() {
        "Опрос".to_owned()
    } else {
        "Сообщение".to_owned()
    };
    let body = format::truncate_chars(&format!("{sender}{preview_body}"), 72);
    let bg = pal.surface_alt;
    let p_hover = *pal;
    let brand = pal.brand;

    button(
        row![
            icons::icon_filled(IconKind::Pin, 14.0, brand),
            column![
                text("Закреплённое сообщение")
                    .size(11)
                    .font(style::font_semibold())
                    .color(brand),
                text(body).size(12).color(pal.text_secondary),
            ]
            .spacing(1)
            .width(Length::Fill),
            style::pill_badge(count.to_string(), pal.brand_soft, pal.brand_text),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 18])
    .style(move |_, status| {
        let mut st = style::ghost_button_style(&p_hover, status);
        if matches!(status, button::Status::Active) {
            st.background = Some(bg.into());
        }
        st.border.radius = border::Radius::from(0.0);
        st
    })
    .on_press(Action::OpenDrawerMode(DrawerMode::Pinned))
    .into()
}
