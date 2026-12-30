use super::feed::can_send_in_chat;

use iced::widget::{button, column, container, row, space, stack, text};
use iced::{Alignment, Border, Color, Element, Length, border};

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for message composer pill, reply/edit strips, uploads, poll draft, and emoji picker"
)]
pub(super) fn render_composer<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let mut area = column![].spacing(6).padding([10, 20]);
    let p_g1 = *pal;
    let p_g2 = *pal;
    let p_g4 = *pal;
    let p_in = *pal;

    if let Some(reply) = &ws.reply_to {
        area = area.push(style::soft_card(
            pal,
            10.0,
            8,
            row![
                icons::icon(IconKind::Reply, 13.0, pal.brand),
                text(format!(
                    "Ответ {}: {}",
                    reply.sender_name,
                    format::truncate_chars(&reply.preview, 44)
                ))
                .size(11)
                .color(pal.text_secondary),
                space::horizontal(),
                button(icons::icon(IconKind::Close, 13.0, pal.text_muted))
                    .padding(2)
                    .style(move |_, status| style::ghost_button_style(&p_g1, status))
                    .on_press(Action::CancelReply),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ));
    }

    if ws.editing_message_id.is_some() {
        area = area.push(style::soft_card(
            pal,
            10.0,
            8,
            row![
                icons::icon(IconKind::Edit, 13.0, pal.brand),
                text("Редактирование сообщения")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                space::horizontal(),
                button(icons::icon(IconKind::Close, 13.0, pal.text_muted))
                    .padding(2)
                    .style(move |_, status| style::ghost_button_style(&p_g2, status))
                    .on_press(Action::CancelEdit),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ));
    }

    if !ws.pending_uploads.is_empty() {
        let mut cards = row![].spacing(8).align_y(Alignment::Center);
        for up in &ws.pending_uploads {
            let p_rm = *pal;
            let is_img =
                format::is_image_filename(&up.file_name) || up.content_type.starts_with("image/");
            let size_label = format::format_file_size(up.size_bytes);
            let remove_btn = container(
                button(
                    container(icons::icon(IconKind::Close, 10.0, Color::WHITE))
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(|_| container::Style {
                            background: Some(Color::from_rgba(0.06, 0.08, 0.14, 0.78).into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                width: 1.0,
                                color: Color::from_rgba(1.0, 1.0, 1.0, 0.22),
                            },
                            ..Default::default()
                        }),
                )
                .padding(0)
                .style(move |_, status| style::ghost_button_style(&p_rm, status))
                .on_press(Action::RemovePendingUpload(up.upload_token.clone())),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(4.0)
            .align_x(Alignment::End)
            .align_y(Alignment::Start);

            if is_img {
                let border_col = pal.border_strong;
                let fallback_bg = pal.surface_alt;
                let thumb_body: Element<'a, Action> =
                    if let Some(handle) = ws.pending_upload_thumbs.get(&up.upload_token) {
                        iced::widget::image(handle.clone())
                            .width(Length::Fixed(86.0))
                            .height(Length::Fixed(72.0))
                            .content_fit(iced::ContentFit::Cover)
                            .border_radius(10.0)
                            .into()
                    } else {
                        container(icons::icon(IconKind::Photo, 22.0, pal.brand))
                            .width(Length::Fixed(86.0))
                            .height(Length::Fixed(72.0))
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .style(move |_| container::Style {
                                background: Some(fallback_bg.into()),
                                border: Border {
                                    radius: border::Radius::from(10.0),
                                    ..Default::default()
                                },
                                ..Default::default()
                            })
                            .into()
                    };
                let caption = container(
                    container(
                        text(format::truncate_chars(&up.file_name, 11))
                            .size(9)
                            .wrapping(text::Wrapping::None)
                            .color(Color::WHITE),
                    )
                    .width(Length::Fill)
                    .padding([2, 5])
                    .style(|_| container::Style {
                        background: Some(Color::from_rgba(0.05, 0.06, 0.10, 0.68).into()),
                        border: Border {
                            radius: border::Radius {
                                top_left: 0.0,
                                top_right: 0.0,
                                bottom_right: 9.0,
                                bottom_left: 9.0,
                            },
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::End);

                cards = cards.push(
                    container(stack![thumb_body, caption, remove_btn])
                        .width(Length::Fixed(86.0))
                        .height(Length::Fixed(72.0))
                        .clip(true)
                        .style(move |_| container::Style {
                            border: Border {
                                radius: border::Radius::from(10.0),
                                width: 1.0,
                                color: border_col,
                            },
                            ..Default::default()
                        }),
                );
            } else {
                let card_bg = pal.surface_alt;
                let border_col = pal.border_strong;
                let icon_bg = pal.brand_soft;
                let inner = row![
                    container(icons::icon(IconKind::File, 18.0, pal.brand))
                        .width(Length::Fixed(38.0))
                        .height(Length::Fixed(38.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(icon_bg.into()),
                            border: Border {
                                radius: border::Radius::from(9.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    column![
                        container(
                            text(format::truncate_chars(&up.file_name, 18))
                                .size(11)
                                .font(style::font_semibold())
                                .wrapping(text::Wrapping::None)
                                .color(pal.text_primary),
                        )
                        .width(Length::Fill)
                        .clip(true),
                        text(size_label)
                            .size(10)
                            .wrapping(text::Wrapping::None)
                            .color(pal.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                ]
                .spacing(9)
                .padding(iced::Padding {
                    top: 10.0,
                    right: 26.0,
                    bottom: 10.0,
                    left: 10.0,
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::Center);

                cards = cards.push(
                    container(stack![inner, remove_btn])
                        .width(Length::Fixed(196.0))
                        .height(Length::Fixed(64.0))
                        .style(move |_| container::Style {
                            background: Some(card_bg.into()),
                            border: Border {
                                radius: border::Radius::from(10.0),
                                width: 1.0,
                                color: border_col,
                            },
                            ..Default::default()
                        }),
                );
            }
        }
        area = area.push(
            container(
                iced::widget::scrollable(cards)
                    .direction(iced::widget::scrollable::Direction::Horizontal(
                        iced::widget::scrollable::Scrollbar::hidden(),
                    ))
                    .width(Length::Fill),
            )
            .padding(iced::Padding {
                top: 2.0,
                right: 0.0,
                bottom: 2.0,
                left: 0.0,
            }),
        );
    }

    let can_send = !ws.composer_text.trim().is_empty() || !ws.pending_uploads.is_empty();
    let brand = pal.brand;
    let brand_hover = pal.brand_hover;
    let tail_btn: Element<'a, Action> = if can_send {
        iced::widget::mouse_area(
            button(
                container(icons::icon_filled(IconKind::Send, 15.0, Color::WHITE))
                    .width(Length::Fixed(34.0))
                    .height(Length::Fixed(34.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding(0)
            .style(move |_, status| button::Style {
                background: Some(
                    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        brand_hover
                    } else {
                        brand
                    }
                    .into(),
                ),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Action::SendCurrent),
        )
        .on_right_press(Action::OpenSendOptions)
        .into()
    } else {
        button(icons::icon(IconKind::Mic, 18.0, pal.text_secondary))
            .padding(7)
            .style(move |_, status| style::ghost_button_style(&p_g4, status))
            .on_press(Action::StartVoiceRecord)
            .into()
    };

    let p_clip = *pal;
    let p_smile = *pal;
    if !ws.selected_message_ids.is_empty() {
        let count = ws.selected_message_ids.len();
        let chat_role = ws
            .selected_chat_id
            .and_then(|cid| ws.chats.iter().find(|c| c.id == cid))
            .map(|c| c.my_role);
        let is_mod = ws.user.roles.is_admin
            || matches!(
                chat_role,
                Some(
                    messenger_protocol::enums::ChatRole::Admin
                        | messenger_protocol::enums::ChatRole::Owner
                )
            );
        let can_delete_any = ws.messages.iter().any(|m| {
            ws.selected_message_ids.contains(&m.id)
                && !m.is_deleted
                && (is_mod || m.sender_id == Some(ws.user.id))
        });
        let p_clr = *pal;
        let p_cp = *pal;
        let p_fw = *pal;
        let p_dl = *pal;
        let mut bar = row![
            button(icons::icon(IconKind::Close, 16.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_clr, status))
                .on_press(Action::ClearMessageSelection),
            text(format!("Выбрано: {count}"))
                .size(13)
                .font(style::font_semibold())
                .color(pal.text_primary),
            space::horizontal(),
            button(
                row![
                    icons::icon(IconKind::Copy, 14.0, pal.text_primary),
                    text("Копировать").size(12).color(pal.text_primary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(move |_, status| style::outline_button(&p_cp, status))
            .on_press(Action::BulkCopySelected),
            button(
                row![
                    icons::icon(IconKind::Forward, 14.0, Color::WHITE),
                    text("Переслать").size(12).color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(move |_, status| style::primary_button(&p_fw, true, status))
            .on_press(Action::BulkForwardSelected),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if can_delete_any {
            bar = bar.push(
                button(
                    row![
                        icons::icon(IconKind::Trash, 14.0, pal.danger),
                        text("Удалить").size(12).color(pal.danger),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([7, 12])
                .style(move |_, status| style::outline_button(&p_dl, status))
                .on_press(Action::BulkDeleteSelected),
            );
        }
        return container(bar)
            .width(Length::Fill)
            .padding([8, 12])
            .style({
                let p = *pal;
                move |_| style::composer_pill_style(&p)
            })
            .into();
    }

    let selected_chat = ws
        .selected_chat_id
        .and_then(|cid| ws.chats.iter().find(|c| c.id == cid));
    if selected_chat.is_some_and(|c| !can_send_in_chat(c)) {
        return container(
            row![
                icons::icon_filled(IconKind::Lock, 15.0, pal.text_muted),
                text("Отправка сообщений ограничена администраторами чата")
                    .size(12)
                    .color(pal.text_muted),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([12, 16])
        .align_x(Alignment::Center)
        .style({
            let p = *pal;
            move |_| style::composer_pill_style(&p)
        })
        .into();
    }

    let placeholder = if ws.send_with_ctrl_enter {
        "Сообщение... (Ctrl+Enter — отправка)"
    } else {
        "Сообщение..."
    };
    let ctrl_enter = ws.send_with_ctrl_enter;
    let pill = if let Some(rec) = &ws.voice_recording {
        let p_cancel = *pal;
        container(
            row![
                button(icons::icon(IconKind::Trash, 17.0, pal.danger))
                    .padding(7)
                    .style(move |_, status| style::ghost_button_style(&p_cancel, status))
                    .on_press(Action::CancelVoiceRecord),
                icons::pulse_dot(pal.danger, 14.0, ws.anim.pulse_phase),
                text(format!(
                    "Запись · {}",
                    format::format_duration_ms(rec.elapsed_ms)
                ))
                .size(13)
                .font(style::font_semibold())
                .color(pal.text_primary),
                space::horizontal(),
                icons::waveform(&rec.live_peaks, pal.danger, pal.border_strong, 1.0, 196.0),
                space::horizontal(),
                button(
                    container(icons::icon_filled(IconKind::Send, 15.0, Color::WHITE))
                        .width(Length::Fixed(34.0))
                        .height(Length::Fixed(34.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .padding(0)
                .style(move |_, status| button::Style {
                    background: Some(
                        if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                            brand_hover
                        } else {
                            brand
                        }
                        .into(),
                    ),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Action::SendVoiceRecord),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([4, 10])
        .style({
            let p = *pal;
            move |_| style::composer_pill_style(&p)
        })
    } else {
        container(
            row![
                button(icons::icon(IconKind::Clip, 18.0, pal.text_secondary))
                    .padding(7)
                    .style(move |_, status| style::ghost_button_style(&p_clip, status))
                    .on_press(Action::PickChatFiles),
                iced::widget::text_editor(&ws.composer_editor)
                    .id(iced::widget::Id::new(crate::COMPOSER_INPUT_ID))
                    .placeholder(placeholder)
                    .on_action(Action::ComposerEdited)
                    .key_binding(move |kp| {
                        if matches!(
                            kp.key,
                            iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                        ) {
                            let send = if ctrl_enter {
                                kp.modifiers.command()
                            } else {
                                !kp.modifiers.shift()
                                    && !kp.modifiers.command()
                                    && !kp.modifiers.alt()
                            };
                            if send {
                                return Some(iced::widget::text_editor::Binding::Custom(
                                    Action::SendCurrent,
                                ));
                            }
                            return Some(iced::widget::text_editor::Binding::Enter);
                        }
                        iced::widget::text_editor::Binding::from_key_press(kp)
                    })
                    .min_height(16.0)
                    .max_height(132.0)
                    .line_height(1.25)
                    .padding([8, 8])
                    .size(13)
                    .style(move |_, _| style::borderless_editor_style(&p_in)),
                button(icons::icon(IconKind::Smile, 18.0, pal.text_secondary))
                    .padding(7)
                    .style(move |_, status| style::ghost_button_style(&p_smile, status))
                    .on_press(Action::ToggleEmojiPicker),
                tail_btn,
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([4, 10])
        .style({
            let p = *pal;
            move |_| style::composer_pill_style(&p)
        })
    };

    area = area.push(pill);
    area.into()
}
