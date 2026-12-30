use iced::widget::{container, stack};
use iced::{Alignment, Color, Element, Length};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::enums::ChatType;
use messenger_protocol::ids::UserId;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self};
use crate::{Action, Workspace};

pub fn render_chat_avatar<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    size: f32,
) -> Element<'a, Action> {
    if chat.is_saved_messages {
        let bg = Color::from_rgb8(0x6d, 0x4a, 0xc7);
        return container(icons::icon_filled(
            IconKind::Bookmark,
            size * 0.46,
            Color::WHITE,
        ))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: iced::Border {
                radius: iced::border::Radius::from(999.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .into();
    }
    if chat.chat_type == ChatType::Direct
        && let Some(peer_id) = chat.peer_user_id
    {
        return render_user_avatar_with_dot(ws, peer_id, size);
    }
    style::group_avatar(size, style::user_tint(chat.id.get()))
}

pub fn render_user_avatar_plain(ws: &Workspace, user_id: UserId, size: f32) -> Element<'_, Action> {
    let user = ws.users.get(&user_id);
    let fallback = format!("#{user_id}");
    style::avatar_circle(
        format::user_initials(user, &fallback),
        ws.avatar_handles.get(&user_id),
        size,
        style::user_tint(user_id.get()),
    )
}

pub fn render_user_avatar_with_dot(
    ws: &Workspace,
    user_id: UserId,
    size: f32,
) -> Element<'_, Action> {
    let av = render_user_avatar_plain(ws, user_id, size);
    let Some(user) = ws.users.get(&user_id) else {
        return av;
    };
    if !user.is_online {
        return av;
    }
    let dot_col = pal_status_default(user.status_type);
    stack![
        av,
        container(style::status_dot_ringed(dot_col, Color::WHITE, 12.0))
            .width(Length::Fixed(size))
            .height(Length::Fixed(size))
            .align_x(Alignment::End)
            .align_y(Alignment::End),
    ]
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .into()
}

const fn pal_status_default(status: messenger_protocol::enums::UserStatusType) -> Color {
    match status {
        messenger_protocol::enums::UserStatusType::Online => Color::from_rgb8(0x16, 0xa3, 0x4a),
        messenger_protocol::enums::UserStatusType::Away => Color::from_rgb8(0xd9, 0x77, 0x06),
        messenger_protocol::enums::UserStatusType::Busy => Color::from_rgb8(0xdc, 0x26, 0x26),
        messenger_protocol::enums::UserStatusType::DoNotDisturb => {
            Color::from_rgb8(0x6d, 0x4a, 0xc7)
        }
    }
}
