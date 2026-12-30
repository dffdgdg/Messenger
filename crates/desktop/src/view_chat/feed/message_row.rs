use super::super::avatars::render_user_avatar_plain;
use super::super::cards::{
    render_file_card, render_footer_inline, render_image_album, render_image_preview_card,
    render_inline_actions, render_poll_card, render_reaction_chips, render_voice_card,
};

use iced::widget::{button, column, container, mouse_area, row, space, stack, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::enums::{ChatType, MessageKind};
use messenger_protocol::message::{MessageDto, MessageFileDto};

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for user and system chat message rows"
)]
pub(super) fn render_message_row<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    msg: &'a MessageDto,
    pal: &Palette,
    show_sender_name: bool,
    show_avatar: bool,
) -> Element<'a, Action> {
    if msg.kind == MessageKind::System {
        let mut content = row![].spacing(4).align_y(Alignment::Center);
        if let Some(ev) = msg.system_event_type {
            let parts =
                format::format_system_event_parts(ev, msg.sender_id, msg.target_user_id, &ws.users);
            for part in parts {
                match part {
                    format::SystemSegment::Text(s) => {
                        content = content.push(
                            text(s)
                                .size(11)
                                .font(style::font_italic())
                                .color(pal.text_secondary),
                        );
                    }
                    format::SystemSegment::User(uid, name) => {
                        let p_u = *pal;
                        let link_col = pal.brand_text;
                        let hover_bg = pal.brand_soft;
                        content = content.push(
                            button(
                                text(name)
                                    .size(11)
                                    .font(style::font_semibold())
                                    .color(link_col),
                            )
                            .padding([1, 5])
                            .style(move |_, status| button::Style {
                                background: if matches!(
                                    status,
                                    button::Status::Hovered | button::Status::Pressed
                                ) {
                                    Some(hover_bg.into())
                                } else {
                                    None
                                },
                                border: Border {
                                    radius: border::Radius::from(6.0),
                                    ..Default::default()
                                },
                                text_color: p_u.brand_text,
                                ..Default::default()
                            })
                            .on_press(Action::OpenUserProfileModal(uid)),
                        );
                    }
                }
            }
        } else {
            content = content.push(
                text(format::format_message_body(msg))
                    .size(11)
                    .font(style::font_italic())
                    .color(pal.text_secondary),
            );
        }
        content = content.push(space::horizontal().width(Length::Fixed(4.0)));
        content = content.push(
            text(format::format_time_hm(msg.created_at))
                .size(10)
                .color(pal.text_muted),
        );
        let pill = container(content).padding([5, 12]).style({
            let bg = pal.pill_bg;
            move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            }
        });
        return container(pill)
            .width(Length::Fill)
            .padding([4, 0])
            .align_x(Alignment::Center)
            .into();
    }

    let is_own = msg.sender_id == Some(ws.user.id);
    let on_dark_own = is_own
        && (0.299 * pal.own_bubble.r + 0.587 * pal.own_bubble.g + 0.114 * pal.own_bubble.b) < 0.62;
    let is_read_by_other = is_own
        && !chat.is_saved_messages
        && ws.chat_members.iter().any(|m| {
            m.user_id != ws.user.id && m.last_read_message_id.is_some_and(|lid| lid >= msg.id)
        });
    let fg = if is_own { pal.own_text } else { pal.peer_text };
    let mut bubble_col = column![].spacing(4);

    if show_sender_name
        && !is_own
        && chat.chat_type != ChatType::Direct
        && let Some(sid) = msg.sender_id
    {
        bubble_col = bubble_col.push(
            text(format::resolve_user_name(&ws.users, sid))
                .size(11)
                .font(style::font_semibold())
                .color(pal.brand_text),
        );
    }

    if msg.forwarded_from_id.is_some() {
        let fwd_col = if on_dark_own {
            Color::from_rgba(1.0, 1.0, 1.0, 0.90)
        } else {
            pal.brand_text
        };
        bubble_col = bubble_col.push(
            row![
                icons::icon(IconKind::Forward, 11.0, fwd_col),
                text("Пересланное сообщение")
                    .size(10)
                    .font(style::font_italic())
                    .color(fwd_col),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }

    if let Some(reply) = &msg.reply_to {
        let preview = if reply.is_deleted {
            "Сообщение удалено".to_owned()
        } else {
            reply
                .content
                .clone()
                .unwrap_or_else(|| "Вложение".to_owned())
        };
        let quote_bg = if on_dark_own {
            Color::from_rgba(1.0, 1.0, 1.0, 0.16)
        } else {
            Color {
                a: if pal.is_light { 0.10 } else { 0.14 },
                ..pal.brand
            }
        };
        let quote_hover_bg = if on_dark_own {
            Color::from_rgba(1.0, 1.0, 1.0, 0.25)
        } else {
            Color {
                a: if pal.is_light { 0.16 } else { 0.22 },
                ..pal.brand
            }
        };
        let bar_col = if on_dark_own {
            Color::from_rgba(1.0, 1.0, 1.0, 0.92)
        } else {
            pal.brand
        };
        let author_col = if on_dark_own {
            Color::WHITE
        } else {
            pal.brand_text
        };
        let snippet_col = if on_dark_own {
            Color::from_rgba(1.0, 1.0, 1.0, 0.88)
        } else {
            pal.text_secondary
        };
        bubble_col = bubble_col.push(
            button(
                row![
                    container(space::vertical())
                        .width(Length::Fixed(3.0))
                        .height(Length::Fixed(30.0))
                        .style(move |_| container::Style {
                            background: Some(bar_col.into()),
                            border: Border {
                                radius: border::Radius::from(2.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                    column![
                        text(reply.sender_id.map_or_else(String::new, |uid| {
                            format::resolve_user_name(&ws.users, uid)
                        }))
                        .size(10)
                        .font(style::font_semibold())
                        .color(author_col),
                        text(format::truncate_chars(&preview, 44))
                            .size(11)
                            .color(snippet_col),
                    ]
                    .spacing(1),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding([5, 8])
            .style(move |_, status| button::Style {
                background: Some(
                    if matches!(status, button::Status::Hovered) {
                        quote_hover_bg
                    } else {
                        quote_bg
                    }
                    .into(),
                ),
                border: Border {
                    radius: border::Radius::from(7.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Action::JumpToMessage(reply.id)),
        );
    }

    let body = format::format_message_body(msg);
    let body_empty = body.is_empty();
    let voice_only =
        msg.voice.is_some() && body_empty && msg.files.is_empty() && msg.poll.is_none();
    let image_only = !msg.files.is_empty()
        && msg.files.iter().all(|f| {
            format::is_image_filename(&f.file_name) || f.content_type.starts_with("image/")
        })
        && body_empty
        && msg.voice.is_none()
        && msg.poll.is_none();
    let footer_reserve_w = 42.0
        + if is_own { 16.0 } else { 0.0 }
        + if msg.edited_at.is_some() { 30.0 } else { 0.0 }
        + if msg.pinned_at.is_some() { 15.0 } else { 0.0 };
    let inline_text_footer = !voice_only
        && !body_empty
        && !body.contains('\n')
        && !crate::rich_text::has_block_markdown(&body)
        && msg.files.is_empty()
        && msg.voice.is_none()
        && msg.poll.is_none()
        && format::estimate_line_px(&body, 13.0) + footer_reserve_w <= 426.0;

    if !body_empty {
        if msg.poll.is_some() {
            bubble_col = bubble_col.push(
                text(body.clone())
                    .size(14)
                    .font(style::font_semibold())
                    .color(fg),
            );
        } else {
            let has_rich = crate::rich_text::has_rich_formatting(&body, &ws.users);
            let link_col = if on_dark_own {
                Color::from_rgb8(0xf8, 0xfa, 0xfc)
            } else {
                pal.brand_text
            };
            let body_el: Element<'a, Action> = if has_rich {
                crate::rich_text::render_markdown_message(
                    &body,
                    &ws.users,
                    fg,
                    link_col,
                    on_dark_own,
                    pal.is_light,
                    pal.brand,
                    13.0,
                    |link| match link {
                        crate::rich_text::InlineLink::Url(u) => Action::OpenUrl(u),
                        crate::rich_text::InlineLink::User(uid) => {
                            Action::OpenUserProfileModal(uid)
                        }
                    },
                    Action::CopyText,
                )
            } else {
                text(body.clone()).size(13).color(fg).into()
            };
            if inline_text_footer {
                bubble_col = bubble_col.push(
                    row![
                        body_el,
                        space::horizontal().width(Length::Fixed(footer_reserve_w)),
                    ]
                    .align_y(Alignment::End),
                );
            } else {
                bubble_col = bubble_col.push(body_el);
            }
            if (body.contains("http://") || body.contains("https://"))
                && let Some(url) = crate::rich_text::parse_rich_segments(&body)
                    .into_iter()
                    .find_map(|s| match s {
                        crate::rich_text::RichSegment::Url(u) => Some(u),
                        _ => None,
                    })
                && let Some(Some(preview)) = ws.link_previews.get(&url)
                && (preview.title.is_some() || preview.description.is_some())
            {
                let bar_col = if on_dark_own {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.90)
                } else {
                    pal.brand
                };
                let card_bg = if on_dark_own {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.14)
                } else {
                    Color {
                        a: if pal.is_light { 0.08 } else { 0.13 },
                        ..pal.brand
                    }
                };
                let hover_bg = if on_dark_own {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.22)
                } else {
                    Color {
                        a: if pal.is_light { 0.14 } else { 0.20 },
                        ..pal.brand
                    }
                };
                let site_col = if on_dark_own {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.85)
                } else {
                    pal.brand_text
                };
                let title_col = if on_dark_own {
                    Color::WHITE
                } else {
                    pal.text_primary
                };
                let desc_col = if on_dark_own {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.86)
                } else {
                    pal.text_secondary
                };
                let mut lp_col = column![].spacing(2);
                if let Some(site) = &preview.site_name {
                    lp_col = lp_col.push(
                        text(format::truncate_chars(site, 40))
                            .size(10)
                            .font(style::font_semibold())
                            .color(site_col),
                    );
                }
                if let Some(title) = &preview.title {
                    lp_col = lp_col.push(
                        text(format::truncate_chars(title, 80))
                            .size(12)
                            .font(style::font_semibold())
                            .color(title_col),
                    );
                }
                if let Some(desc) = &preview.description {
                    lp_col = lp_col.push(
                        text(format::truncate_chars(desc, 130))
                            .size(11)
                            .color(desc_col),
                    );
                }
                bubble_col = bubble_col.push(
                    container(
                        button(
                            row![
                                container(space::vertical())
                                    .width(Length::Fixed(3.0))
                                    .height(Length::Fixed(36.0))
                                    .style(move |_| container::Style {
                                        background: Some(bar_col.into()),
                                        border: Border {
                                            radius: border::Radius::from(2.0),
                                            ..Default::default()
                                        },
                                        ..Default::default()
                                    }),
                                lp_col,
                            ]
                            .spacing(8)
                            .align_y(Alignment::Center),
                        )
                        .padding([6, 9])
                        .style(move |_, status| button::Style {
                            background: Some(
                                if matches!(status, button::Status::Hovered) {
                                    hover_bg
                                } else {
                                    card_bg
                                }
                                .into(),
                            ),
                            border: Border {
                                radius: border::Radius::from(8.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .on_press(Action::OpenUrl(preview.url.clone())),
                    )
                    .max_width(340.0),
                );
            }
        }
    }

    let is_hovered = ws.hovered_message_id == Some(msg.id);
    let menu_open = !msg.is_deleted && ws.message_menu_id == Some(msg.id);
    let show_media_overlay = is_hovered || menu_open;
    let pure_media_only = image_only && msg.reply_to.is_none() && msg.forwarded_from_id.is_none();

    let layout = ws.responsive_layout();
    let mut image_files: Vec<&MessageFileDto> = Vec::new();
    let mut other_files: Vec<&MessageFileDto> = Vec::new();
    for file in &msg.files {
        if format::is_image_filename(&file.file_name) || file.content_type.starts_with("image/") {
            image_files.push(file);
        } else {
            other_files.push(file);
        }
    }
    let has_gif = image_files
        .iter()
        .any(|f| format::is_gif_file(&f.file_name, &f.content_type));
    if image_files.len() == 1 {
        let f = image_files[0];
        let is_downloaded = ws.downloaded_files.contains_key(&f.download_url);
        bubble_col = bubble_col.push(render_image_preview_card(
            ws,
            f,
            pal,
            is_downloaded,
            layout.max_bubble_width,
            show_media_overlay,
        ));
    } else if image_files.len() >= 2 {
        bubble_col = bubble_col.push(render_image_album(
            ws,
            &image_files,
            pal,
            layout.max_bubble_width,
            show_media_overlay,
        ));
    }
    for file in other_files {
        bubble_col = bubble_col.push(render_file_card(ws, file, pal, layout.max_bubble_width));
    }

    if let Some(voice) = &msg.voice {
        let inline_foot =
            voice_only.then(|| render_footer_inline(msg, is_own, is_read_by_other, pal));
        bubble_col = bubble_col.push(render_voice_card(
            ws,
            msg.id,
            voice,
            pal,
            is_own,
            inline_foot,
        ));
    }

    if let Some(poll) = &msg.poll {
        bubble_col = bubble_col.push(render_poll_card(
            ws,
            poll,
            &body,
            pal,
            is_own,
            msg.sender_id == Some(ws.user.id),
        ));
    }

    let bubble_inner: Element<'a, Action> = if voice_only {
        bubble_col.into()
    } else if pure_media_only {
        let mut s = stack![bubble_col];
        if show_media_overlay {
            if has_gif {
                let gif_badge = container(
                    text("GIF")
                        .size(10)
                        .font(style::font_bold())
                        .color(Color::WHITE),
                )
                .padding([2, 6])
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.03, 0.04, 0.07, 0.62).into()),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                });
                s = s.push(
                    container(gif_badge)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .padding(8)
                        .align_x(Alignment::Start)
                        .align_y(Alignment::Start),
                );
            }
            let mut meta = row![].spacing(4).align_y(Alignment::Center);
            if msg.pinned_at.is_some() {
                meta = meta.push(icons::icon_filled(IconKind::Pin, 10.0, Color::WHITE));
            }
            if msg.edited_at.is_some() {
                meta = meta.push(text("ред.").size(10).color(Color::WHITE));
            }
            meta = meta.push(
                text(format::format_time_hm(msg.created_at))
                    .size(10)
                    .color(Color::WHITE),
            );
            if is_own {
                meta = meta.push(icons::read_ticks(is_read_by_other, Color::WHITE, 13.0));
            }
            let meta_pill = container(meta).padding([2, 7]).style(|_| container::Style {
                background: Some(Color::from_rgba(0.03, 0.04, 0.07, 0.62).into()),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            });
            s = s.push(
                container(meta_pill)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(8)
                    .align_x(Alignment::End)
                    .align_y(Alignment::End),
            );
        }
        s.into()
    } else if msg.poll.is_some() {
        bubble_col = bubble_col
            .width(Length::Fixed(316.0_f32.min(layout.max_bubble_width)))
            .push(space::vertical().height(Length::Fixed(15.0)));
        let footer_overlay = container(render_footer_inline(msg, is_own, is_read_by_other, pal))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::End);
        stack![bubble_col, footer_overlay].into()
    } else {
        if !inline_text_footer {
            bubble_col = bubble_col.push(space::vertical().height(Length::Fixed(15.0)));
        }
        let footer_overlay = container(render_footer_inline(msg, is_own, is_read_by_other, pal))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::End);
        stack![bubble_col, footer_overlay].into()
    };

    let is_highlighted = ws.highlighted_message_id == Some(msg.id);
    let pulse_phase = ws.anim.pulse_phase;
    let p_b = *pal;
    let bubble_pad = if pure_media_only {
        [0, 0]
    } else if voice_only {
        [8, 10]
    } else if image_only {
        [6, 6]
    } else if msg.poll.is_some() {
        [10, 12]
    } else if inline_text_footer {
        [7, 11]
    } else {
        [8, 12]
    };
    let bubble_box = container(bubble_inner)
        .padding(bubble_pad)
        .max_width(layout.max_bubble_width)
        .style(move |_| {
            if pure_media_only {
                container::Style::default()
            } else {
                style::bubble_style(&p_b, is_own, show_avatar, style::BubbleState::Normal)
            }
        });
    let bubble: Element<'a, Action> = if msg.is_deleted {
        bubble_box.into()
    } else {
        let ma = mouse_area(bubble_box).on_right_press(Action::ToggleMessageMenu(Some(msg.id)));
        if menu_open {
            ma.on_press(Action::ToggleMessageMenu(None)).into()
        } else {
            ma.into()
        }
    };

    let row_h_pad = if layout.compact_window { 10.0 } else { 22.0 };
    let gap_top = if show_sender_name { 5.0_f32 } else { 1.0_f32 };
    let row_pad = iced::Padding {
        top: gap_top + if is_highlighted { 4.0 } else { 1.0 },
        right: row_h_pad,
        bottom: if is_highlighted { 4.0 } else { 1.0 },
        left: row_h_pad,
    };
    let highlight_bg = if is_highlighted {
        let glow = f32::midpoint(pulse_phase.sin(), 1.0);
        let base_a = if pal.is_light { 0.14 } else { 0.22 };
        Some(Color {
            a: base_a + glow * 0.08,
            ..pal.brand
        })
    } else {
        None
    };
    let reactions_el =
        (!msg.reactions.is_empty()).then(|| render_reaction_chips(ws, msg, is_own, pal));
    let thread_pill_el = (!msg.is_deleted && msg.reply_count > 0).then(|| {
        let label = format::ru_plural(u64::from(msg.reply_count), "ответ", "ответа", "ответов");
        let p_t = *pal;
        button(
            row![
                icons::icon(IconKind::Chat, 12.0, pal.brand_text),
                text(format!("{label} ›"))
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.brand_text),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([3, 9])
        .style(move |_, status| button::Style {
            background: Some(
                if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    Color {
                        a: 0.22,
                        ..p_t.brand
                    }
                } else {
                    p_t.brand_soft
                }
                .into(),
            ),
            border: Border {
                radius: border::Radius::from(999.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(Action::OpenThread(msg.id))
    });
    let bubble_with_reactions: Element<'a, Action> =
        if reactions_el.is_some() || thread_pill_el.is_some() {
            let mut stacked = column![bubble].spacing(4);
            if let Some(chips) = reactions_el {
                stacked = stacked.push(chips);
            }
            if let Some(tp) = thread_pill_el {
                stacked = stacked.push(tp);
            }
            stacked
                .align_x(if is_own {
                    Alignment::End
                } else {
                    Alignment::Start
                })
                .into()
        } else {
            bubble
        };

    let is_selected = ws.selected_message_ids.contains(&msg.id);
    let selecting = !ws.selected_message_ids.is_empty();
    let row_highlight_bg = if is_selected {
        Some(pal.brand_soft)
    } else {
        highlight_bg
    };
    let select_mark: Option<Element<'a, Action>> = if selecting && !msg.is_deleted {
        Some(
            container(icons::icon_state(
                if is_selected {
                    IconKind::CheckSquare
                } else {
                    IconKind::Check
                },
                16.0,
                if is_selected {
                    pal.brand_text
                } else {
                    Color {
                        a: 0.35,
                        ..pal.text_muted
                    }
                },
                is_selected,
            ))
            .padding(iced::Padding {
                top: 0.0,
                right: 6.0,
                bottom: 0.0,
                left: 0.0,
            })
            .into(),
        )
    } else {
        None
    };

    let base_row: Element<'a, Action> = if is_own {
        let mut r = row![].width(Length::Fill).align_y(Alignment::End);
        if let Some(mark) = select_mark {
            r = r.push(mark);
        }
        r = r.push(space::horizontal()).push(bubble_with_reactions);
        container(r)
            .width(Length::Fill)
            .padding(row_pad)
            .style(move |_| container::Style {
                background: row_highlight_bg.map(Into::into),
                ..Default::default()
            })
            .into()
    } else {
        let av: Element<'a, Action> = if show_avatar {
            msg.sender_id.map_or_else(
                || style::avatar_circle("?".to_owned(), None, 32.0, pal.text_muted),
                |sid| {
                    let p_g = *pal;
                    button(render_user_avatar_plain(ws, sid, 32.0))
                        .padding(0)
                        .style(move |_, status| style::ghost_button_style(&p_g, status))
                        .on_press(Action::OpenUserProfileModal(sid))
                        .into()
                },
            )
        } else {
            space::horizontal().width(Length::Fixed(32.0)).into()
        };
        let mut r = row![]
            .spacing(8)
            .width(Length::Fill)
            .align_y(Alignment::End);
        if let Some(mark) = select_mark {
            r = r.push(mark);
        }
        r = r
            .push(av)
            .push(bubble_with_reactions)
            .push(space::horizontal());
        container(r)
            .width(Length::Fill)
            .padding(row_pad)
            .style(move |_| container::Style {
                background: row_highlight_bg.map(Into::into),
                ..Default::default()
            })
            .into()
    };

    let row_el: Element<'a, Action> = if is_hovered && !menu_open {
        let p_pill = *pal;
        let pill = container(render_inline_actions(chat, msg, is_own, pal))
            .padding([2, 4])
            .style(move |_| style::action_pill_style(&p_pill));
        // Place hover actions on the opposite free edge so short bubbles are never covered
        // and bubble width never shifts on hover.
        let overlay: Element<'a, Action> = if is_own {
            container(pill)
                .width(Length::Fill)
                .align_x(Alignment::Start)
                .align_y(Alignment::Start)
                .padding([0, 22])
                .into()
        } else {
            container(pill)
                .width(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::Start)
                .padding([0, 22])
                .into()
        };
        stack![base_row, overlay].width(Length::Fill).into()
    } else {
        base_row
    };

    let ma = mouse_area(row_el)
        .on_enter(Action::MessageHover(Some(msg.id)))
        .on_exit(Action::MessageHover(None));
    if selecting && !msg.is_deleted {
        ma.on_press(Action::ToggleMessageSelection(msg.id)).into()
    } else {
        ma.into()
    }
}
