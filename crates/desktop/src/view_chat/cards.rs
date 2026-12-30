use super::feed::can_pin_in_chat;

use iced::widget::{button, column, container, row, space, stack, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::message::{MessageDto, MessageFileDto, PollDto, VoiceMessageDto};

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};

fn image_preview_size(
    width: Option<u32>,
    height: Option<u32>,
    max_w: f32,
    max_h: f32,
) -> (f32, f32) {
    let (Some(w), Some(h)) = (width, height) else {
        return (268.0_f32.min(max_w), 192.0_f32.min(max_h));
    };
    if w == 0 || h == 0 {
        return (268.0_f32.min(max_w), 192.0_f32.min(max_h));
    }
    let wf = f32::from(u16::try_from(w).unwrap_or(u16::MAX));
    let hf = f32::from(u16::try_from(h).unwrap_or(u16::MAX));
    let scale = (max_w / wf).min(max_h / hf).min(1.0);
    let pw = (wf * scale).clamp(112.0, max_w);
    let ph = (hf * scale).clamp(84.0, max_h);
    (pw, ph)
}

fn render_image_corner_btn(file: &MessageFileDto, is_downloaded: bool) -> Element<'_, Action> {
    let corner_action = if is_downloaded {
        Action::RevealFile(file.download_url.clone())
    } else {
        Action::DownloadAttachment {
            download_url: file.download_url.clone(),
            file_name: file.file_name.clone(),
        }
    };
    let corner_btn = button(icons::icon(
        if is_downloaded {
            IconKind::Folder
        } else {
            IconKind::Download
        },
        14.0,
        Color::WHITE,
    ))
    .width(Length::Fixed(28.0))
    .height(Length::Fixed(28.0))
    .padding(0)
    .style(|_, status| {
        let alpha = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            0.78
        } else {
            0.56
        };
        button::Style {
            background: Some(Color::from_rgba(0.05, 0.06, 0.09, alpha).into()),
            text_color: Color::WHITE,
            border: Border {
                radius: border::Radius::from(14.0),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        }
    })
    .on_press(corner_action);

    container(corner_btn)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(6.0)
        .align_x(Alignment::End)
        .align_y(Alignment::Start)
        .into()
}

pub(super) fn render_reaction_chips<'a>(
    ws: &'a Workspace,
    msg: &'a MessageDto,
    is_own: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let mut chips: Vec<Element<'a, Action>> = Vec::with_capacity(msg.reactions.len());
    for r in &msg.reactions {
        let reacted = r.user_ids.contains(&ws.user.id);
        let bg = if reacted { pal.brand_soft } else { pal.surface };
        let border_col = if reacted { pal.brand } else { pal.border };
        let count_col = if reacted {
            pal.brand_text
        } else {
            pal.text_secondary
        };
        chips.push(
            button(
                row![
                    text(r.emoji.as_str()).size(13),
                    text(r.count.to_string())
                        .size(11)
                        .font(style::font_semibold())
                        .color(count_col),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([2, 7])
            .style(move |_, status| {
                let hover_tint = Color {
                    a: 0.16,
                    ..border_col
                };
                button::Style {
                    background: Some(
                        if matches!(status, button::Status::Hovered) {
                            hover_tint
                        } else {
                            bg
                        }
                        .into(),
                    ),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        width: 1.0,
                        color: border_col,
                    },
                    ..Default::default()
                }
            })
            .on_press(Action::ToggleReaction {
                message_id: msg.id,
                emoji: r.emoji.clone(),
            })
            .into(),
        );
    }
    let mut rows = column![].spacing(4);
    let mut cur = row![].spacing(4).align_y(Alignment::Center);
    let mut in_row = 0usize;
    for chip in chips {
        if in_row >= 6 {
            rows = rows.push(cur);
            cur = row![].spacing(4).align_y(Alignment::Center);
            in_row = 0;
        }
        cur = cur.push(chip);
        in_row += 1;
    }
    if in_row > 0 {
        rows = rows.push(cur);
    }
    rows.align_x(if is_own {
        Alignment::End
    } else {
        Alignment::Start
    })
    .into()
}

fn resolve_media_handle<'a>(
    ws: &'a Workspace,
    file: &MessageFileDto,
) -> Option<&'a iced::widget::image::Handle> {
    ws.gif_anims
        .get(&file.download_url)
        .and_then(|a| a.frame_handle_at(ws.gif_elapsed_ms))
        .or_else(|| ws.thumb_handles.get(&file.download_url))
        .or_else(|| ws.image_handles.get(&file.download_url))
}

fn render_album_tile<'a>(
    ws: &'a Workspace,
    file: &'a MessageFileDto,
    pal: &Palette,
    tile_w: f32,
    tile_h: f32,
    show_overlay: bool,
) -> Element<'a, Action> {
    let is_downloaded = ws.downloaded_files.contains_key(&file.download_url);
    let p_img = *pal;
    let p_card = *pal;
    let body: Element<'a, Action> = if let Some(handle) = resolve_media_handle(ws, file) {
        iced::widget::image(handle.clone())
            .width(Length::Fixed(tile_w))
            .height(Length::Fixed(tile_h))
            .content_fit(iced::ContentFit::Cover)
            .border_radius(10.0)
            .into()
    } else {
        container(icons::icon(IconKind::Photo, 20.0, pal.text_muted))
            .width(Length::Fixed(tile_w))
            .height(Length::Fixed(tile_h))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(p_img.surface_alt.into()),
                border: Border {
                    radius: border::Radius::from(10.0),
                    width: 1.0,
                    color: p_img.border,
                },
                ..Default::default()
            })
            .into()
    };
    let btn = button(body)
        .padding(0)
        .style(move |_, status| style::ghost_button_style(&p_card, status))
        .on_press(Action::OpenImageLightbox(file.clone()));
    if show_overlay {
        stack![btn, render_image_corner_btn(file, is_downloaded)].into()
    } else {
        btn.into()
    }
}

pub(super) fn render_image_album<'a>(
    ws: &'a Workspace,
    images: &[&'a MessageFileDto],
    pal: &Palette,
    max_bubble_width: f32,
    show_overlay: bool,
) -> Element<'a, Action> {
    let album_w = (max_bubble_width - 16.0).clamp(184.0, 316.0);
    let half_w = ((album_w - 4.0) * 0.5).floor();
    let mut grid = column![].spacing(4);
    let mut idx = 0usize;
    if !images.len().is_multiple_of(2) {
        grid = grid.push(render_album_tile(
            ws,
            images[0],
            pal,
            album_w,
            174.0,
            show_overlay,
        ));
        idx = 1;
    }
    while idx + 1 < images.len() {
        grid = grid.push(
            row![
                render_album_tile(ws, images[idx], pal, half_w, 128.0, show_overlay),
                render_album_tile(ws, images[idx + 1], pal, half_w, 128.0, show_overlay),
            ]
            .spacing(4),
        );
        idx += 2;
    }
    grid.into()
}

pub(super) fn render_image_preview_card<'a>(
    ws: &'a Workspace,
    file: &'a MessageFileDto,
    pal: &Palette,
    is_downloaded: bool,
    max_bubble_width: f32,
    show_overlay: bool,
) -> Element<'a, Action> {
    let img_max_w = (max_bubble_width - 16.0).clamp(160.0, 312.0);
    let (pw, ph) = image_preview_size(file.width, file.height, img_max_w, 272.0);
    let has_dims = file.width.is_some_and(|w| w > 0) && file.height.is_some_and(|h| h > 0);
    let p_img = *pal;
    let p_card = *pal;
    let body: Element<'a, Action> = if let Some(handle) = resolve_media_handle(ws, file) {
        iced::widget::image(handle.clone())
            .width(Length::Fixed(pw))
            .height(Length::Fixed(ph))
            .content_fit(if has_dims {
                iced::ContentFit::Cover
            } else {
                iced::ContentFit::Contain
            })
            .border_radius(12.0)
            .into()
    } else {
        let failed = ws.image_failed.contains(&file.download_url);
        let label = if failed {
            "Не удалось загрузить"
        } else {
            "Загрузка фото..."
        };
        container(
            column![
                icons::icon(IconKind::Photo, 26.0, pal.text_muted),
                text(label).size(11).color(pal.text_muted),
                text(format::format_file_size(file.size_bytes))
                    .size(10)
                    .color(pal.text_muted),
            ]
            .spacing(5)
            .align_x(Alignment::Center),
        )
        .width(Length::Fixed(pw))
        .height(Length::Fixed(ph))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(p_img.surface_alt.into()),
            border: Border {
                radius: border::Radius::from(12.0),
                width: 1.0,
                color: p_img.border,
            },
            ..Default::default()
        })
        .into()
    };

    let preview_btn = button(body)
        .padding(0)
        .style(move |_, status| style::ghost_button_style(&p_card, status))
        .on_press(Action::OpenImageLightbox(file.clone()));

    if show_overlay {
        stack![preview_btn, render_image_corner_btn(file, is_downloaded)].into()
    } else {
        preview_btn.into()
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for file/document/image attachment cards"
)]
pub(super) fn render_file_card<'a>(
    ws: &'a Workspace,
    file: &'a MessageFileDto,
    pal: &Palette,
    max_bubble_width: f32,
) -> Element<'a, Action> {
    let is_downloaded = ws.downloaded_files.contains_key(&file.download_url);
    let is_image =
        format::is_image_filename(&file.file_name) || file.content_type.starts_with("image/");
    if is_image {
        return render_image_preview_card(ws, file, pal, is_downloaded, max_bubble_width, true);
    }

    let p_ghost = *pal;
    let p_card = *pal;
    let p_dir = *pal;
    let bg = pal.surface;
    let bcol = if is_downloaded {
        Color { a: 0.45, ..pal.ok }
    } else {
        pal.border
    };
    let is_text_preview =
        format::is_text_preview_filename(&file.file_name) && file.size_bytes <= 512 * 1024;
    let sub = if is_downloaded {
        format!("{} · Открыть", format::format_file_size(file.size_bytes))
    } else if is_text_preview {
        format!("{} · Просмотр", format::format_file_size(file.size_bytes))
    } else {
        format::format_file_size(file.size_bytes)
    };
    let mut inner_row = row![
        icons::icon(
            if is_downloaded {
                IconKind::Check
            } else {
                IconKind::File
            },
            18.0,
            if is_downloaded { pal.ok } else { pal.brand },
        ),
        column![
            container(
                text(file.file_name.as_str())
                    .size(12)
                    .font(style::font_medium())
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_primary),
            )
            .width(Length::Fill)
            .clip(true),
            text(sub).size(10).color(if is_downloaded {
                pal.ok
            } else {
                pal.text_muted
            }),
        ]
        .spacing(1)
        .width(Length::Fill),
    ]
    .spacing(8)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    if is_downloaded {
        inner_row = inner_row.push(
            button(icons::icon(IconKind::Folder, 14.0, pal.text_muted))
                .padding(5)
                .style(move |_, status| style::ghost_button_style(&p_dir, status))
                .on_press(Action::RevealFile(file.download_url.clone())),
        );
    } else {
        inner_row = inner_row.push(
            button(icons::icon(IconKind::Download, 16.0, pal.brand))
                .padding(5)
                .style(move |_, status| style::ghost_button_style(&p_ghost, status))
                .on_press(Action::DownloadAttachment {
                    download_url: file.download_url.clone(),
                    file_name: file.file_name.clone(),
                }),
        );
    }

    button(
        container(inner_row)
            .width(Length::Fixed(
                280.0_f32.min((max_bubble_width - 20.0).max(170.0)),
            ))
            .padding([8, 10])
            .style(move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius::from(10.0),
                    width: 1.0,
                    color: bcol,
                },
                ..Default::default()
            }),
    )
    .padding(0)
    .style(move |_, status| style::ghost_button_style(&p_card, status))
    .on_press(if is_text_preview {
        Action::OpenTextPreview(file.clone())
    } else {
        Action::DownloadAttachment {
            download_url: file.download_url.clone(),
            file_name: file.file_name.clone(),
        }
    })
    .into()
}

#[expect(
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    reason = "Iced voice message bubble player with dense waveform, contrasting play button, and inline metadata"
)]
pub(super) fn render_voice_card<'a>(
    ws: &'a Workspace,
    message_id: messenger_protocol::ids::MessageId,
    voice: &'a VoiceMessageDto,
    pal: &Palette,
    is_own: bool,
    inline_footer: Option<Element<'a, Action>>,
) -> Element<'a, Action> {
    const WAVE_WIDTH: f32 = 212.0;

    let is_active = ws.voice_playback.message_id == Some(message_id) && !ws.voice_playback.finished;
    let is_playing = is_active && !ws.voice_playback.paused;
    let is_loading = ws.voice_loading_id == Some(message_id);
    let total_ms = if is_active && ws.voice_playback.duration_ms > 0 {
        ws.voice_playback.duration_ms
    } else {
        voice.duration_ms
    };
    let progress = if is_active && total_ms > 0 {
        (ws.voice_playback.position_ms as f32 / total_ms as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let on_dark_accent = is_own && !pal.is_light;
    let played_col = if on_dark_accent {
        Color::WHITE
    } else {
        pal.brand
    };
    let unplayed_col = if on_dark_accent {
        Color::from_rgba(1.0, 1.0, 1.0, 0.42)
    } else {
        Color {
            a: 0.32,
            ..pal.brand
        }
    };
    let text_col = if on_dark_accent {
        Color::from_rgba(1.0, 1.0, 1.0, 0.80)
    } else {
        pal.text_muted
    };
    let size_label = format::format_file_size(voice.size_bytes);
    let time_label = if is_active {
        format!(
            "{} / {}, {size_label}",
            format::format_voice_duration_ms(ws.voice_playback.position_ms),
            format::format_voice_duration_ms(total_ms),
        )
    } else {
        format!(
            "{}, {size_label}",
            format::format_voice_duration_ms(total_ms)
        )
    };
    let p_dl = *pal;
    let btn_bg = if on_dark_accent {
        Color::WHITE
    } else {
        pal.brand
    };
    let btn_bg_hover = if on_dark_accent {
        Color::from_rgba(1.0, 1.0, 1.0, 0.88)
    } else {
        pal.brand_hover
    };
    let icon_col = if on_dark_accent {
        pal.brand
    } else {
        Color::WHITE
    };
    let is_saved = ws.downloaded_files.contains_key(&voice.download_url);

    let play_icon: Element<'a, Action> = if is_loading {
        text("…")
            .size(14)
            .font(style::font_bold())
            .color(icon_col)
            .into()
    } else if is_playing {
        icons::icon_filled(IconKind::Pause, 15.0, icon_col)
    } else {
        container(icons::icon_filled(IconKind::Play, 15.0, icon_col))
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 2.0,
            })
            .into()
    };

    let mut meta_row = row![
        text(time_label)
            .size(11)
            .font(style::font_medium())
            .color(text_col),
        button(icons::icon(
            if is_saved {
                IconKind::Check
            } else {
                IconKind::Download
            },
            10.0,
            if is_saved {
                if on_dark_accent {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.85)
                } else {
                    pal.ok
                }
            } else {
                text_col
            },
        ))
        .padding([1, 2])
        .style(move |_, status| style::ghost_button_style(&p_dl, status))
        .on_press(Action::DownloadAttachment {
            download_url: voice.download_url.clone(),
            file_name: format!("voice_{message_id}.ogg"),
        }),
        {
            let p_tr = *pal;
            let is_transcribing = ws.voice_transcribing.contains(&message_id);
            let has_tr = ws.voice_transcripts.contains_key(&message_id)
                && !ws.voice_transcript_hidden.contains(&message_id);
            let tr_label = if is_transcribing { "…" } else { "A" };
            let tr_bg = if has_tr {
                if on_dark_accent {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.28)
                } else {
                    pal.brand_soft
                }
            } else {
                Color::TRANSPARENT
            };
            button(
                container(text(tr_label).size(10).font(style::font_bold()).color(
                    if has_tr && !on_dark_accent {
                        pal.brand_text
                    } else {
                        text_col
                    },
                ))
                .padding([1, 4])
                .style(move |_| container::Style {
                    background: Some(tr_bg.into()),
                    border: Border {
                        radius: border::Radius::from(4.0),
                        width: 1.0,
                        color: Color {
                            a: if on_dark_accent { 0.45 } else { 0.35 },
                            ..text_col
                        },
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(move |_, status| style::ghost_button_style(&p_tr, status))
            .on_press_maybe((!is_transcribing).then_some(Action::TranscribeVoice(message_id)))
        },
        {
            let p_sp = *pal;
            let sp = ws.voice_playback.speed;
            let sp_label = if (sp - 2.0).abs() < 0.05 {
                "2×"
            } else if (sp - 1.5).abs() < 0.05 {
                "1.5×"
            } else {
                "1×"
            };
            let is_fast = sp > 1.05;
            let sp_bg = if is_fast {
                if on_dark_accent {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.28)
                } else {
                    pal.brand_soft
                }
            } else {
                Color::TRANSPARENT
            };
            button(
                container(text(sp_label).size(10).font(style::font_bold()).color(
                    if is_fast && !on_dark_accent {
                        pal.brand_text
                    } else {
                        text_col
                    },
                ))
                .padding([1, 4])
                .style(move |_| container::Style {
                    background: Some(sp_bg.into()),
                    border: Border {
                        radius: border::Radius::from(4.0),
                        width: 1.0,
                        color: Color {
                            a: if on_dark_accent { 0.45 } else { 0.35 },
                            ..text_col
                        },
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(move |_, status| style::ghost_button_style(&p_sp, status))
            .on_press(Action::CycleVoiceSpeed)
        },
    ]
    .spacing(4)
    .width(Length::Fixed(WAVE_WIDTH))
    .align_y(Alignment::Center);

    if let Some(foot) = inline_footer {
        meta_row = meta_row.push(space::horizontal()).push(foot);
    }

    let main_row = row![
        button(
            container(play_icon)
                .width(Length::Fixed(40.0))
                .height(Length::Fixed(40.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding(0)
        .style(move |_, status| button::Style {
            background: Some(
                if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                    btn_bg_hover
                } else {
                    btn_bg
                }
                .into(),
            ),
            border: Border {
                radius: border::Radius::from(999.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press_maybe((!is_loading).then_some(Action::ToggleVoicePlay {
            message_id,
            download_url: voice.download_url.clone(),
            duration_ms: voice.duration_ms,
        })),
        column![
            {
                let dl_seek = voice.download_url.clone();
                let dur_seek = voice.duration_ms;
                icons::interactive_waveform(
                    &voice.waveform,
                    played_col,
                    unplayed_col,
                    progress,
                    WAVE_WIDTH,
                    move |fraction| Action::SeekVoice {
                        message_id,
                        download_url: dl_seek.clone(),
                        duration_ms: dur_seek,
                        fraction,
                    },
                )
            },
            meta_row,
        ]
        .spacing(4),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    if let Some(transcript) = ws.voice_transcripts.get(&message_id)
        && !ws.voice_transcript_hidden.contains(&message_id)
    {
        let sep_col = if on_dark_accent {
            Color::from_rgba(1.0, 1.0, 1.0, 0.22)
        } else {
            pal.border
        };
        let tr_fg = if on_dark_accent {
            Color::from_rgba(1.0, 1.0, 1.0, 0.94)
        } else {
            pal.text_primary
        };
        return column![
            main_row,
            container(space::horizontal())
                .width(Length::Fixed(WAVE_WIDTH + 50.0))
                .height(Length::Fixed(1.0))
                .style(move |_| container::Style {
                    background: Some(sep_col.into()),
                    ..Default::default()
                }),
            container(text(transcript.as_str()).size(12).color(tr_fg)).max_width(WAVE_WIDTH + 50.0),
        ]
        .spacing(6)
        .into();
    }

    main_row.into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Telegram-style unvoted/voted poll cards matching references"
)]
pub(super) fn render_poll_card<'a>(
    ws: &'a Workspace,
    poll: &'a PollDto,
    question: &str,
    pal: &Palette,
    is_own: bool,
    can_close: bool,
) -> Element<'a, Action> {
    let closed = poll.closes_at.is_some_and(|ts| ts <= chrono::Utc::now());
    let has_voted = !poll.my_option_ids.is_empty();
    let show_results = has_voted || closed;
    let on_dark_accent = is_own && !pal.is_light;

    let fg = if is_own { pal.own_text } else { pal.peer_text };
    let muted_col = if on_dark_accent {
        Color::from_rgba(1.0, 1.0, 1.0, 0.72)
    } else {
        pal.text_muted
    };
    let accent_col = if on_dark_accent {
        Color::WHITE
    } else {
        pal.brand
    };
    let link_col = if on_dark_accent {
        Color::WHITE
    } else {
        pal.brand_text
    };
    let track_col = if on_dark_accent {
        Color::from_rgba(1.0, 1.0, 1.0, 0.22)
    } else {
        Color {
            a: if pal.is_light { 0.14 } else { 0.24 },
            ..pal.brand
        }
    };
    let hover_bg = if on_dark_accent {
        Color::from_rgba(1.0, 1.0, 1.0, 0.10)
    } else {
        Color {
            a: if pal.is_light { 0.06 } else { 0.12 },
            ..pal.brand
        }
    };
    let ring_col = if on_dark_accent {
        Color::from_rgba(1.0, 1.0, 1.0, 0.58)
    } else {
        pal.border_strong
    };
    let divider_col = if on_dark_accent {
        Color::from_rgba(1.0, 1.0, 1.0, 0.18)
    } else {
        pal.border
    };

    let subtitle = if closed {
        "Опрос закрыт"
    } else if show_results {
        if poll.is_anonymous {
            "Анонимный опрос · Результаты"
        } else {
            "Результаты"
        }
    } else {
        match (poll.is_anonymous, poll.allows_multiple_answers) {
            (true, true) => "Анонимный опрос · несколько ответов",
            (true, false) => "Анонимный опрос",
            (false, true) => "Публичный опрос · несколько ответов",
            (false, false) => "Публичный опрос",
        }
    };

    let pending = ws.poll_pending_selections.get(&poll.id);
    let mut col = column![text(subtitle).size(12).color(muted_col)]
        .spacing(if show_results { 10 } else { 4 })
        .width(Length::Fill);

    for opt in &poll.options {
        let selected = poll.my_option_ids.contains(&opt.id);
        let is_pending = pending.is_some_and(|list| list.contains(&opt.id));
        if show_results {
            let pct = format::format_poll_pct(opt.votes_count, poll.total_votes);
            let frac = if poll.total_votes == 0 {
                0.0
            } else {
                let permille = opt
                    .votes_count
                    .saturating_mul(1000)
                    .checked_div(poll.total_votes)
                    .unwrap_or(0)
                    .min(1000);
                f32::from(u16::try_from(permille).unwrap_or(1000)) / 1000.0
            };
            let fill_col = if selected {
                accent_col
            } else {
                Color {
                    a: if on_dark_accent { 0.68 } else { 0.78 },
                    ..accent_col
                }
            };
            let mut label_row = row![
                container(
                    text(format!("{pct}%"))
                        .size(13)
                        .font(style::font_bold())
                        .color(fg),
                )
                .width(Length::Fixed(42.0)),
                container(
                    text(opt.text.as_str())
                        .size(13)
                        .font(if selected {
                            style::font_medium()
                        } else {
                            style::APP_FONT
                        })
                        .color(fg),
                )
                .width(Length::Fill),
            ]
            .spacing(6)
            .width(Length::Fill)
            .align_y(Alignment::Center);
            if selected {
                let check_fg = if on_dark_accent {
                    pal.brand
                } else {
                    Color::WHITE
                };
                label_row = label_row.push(
                    container(icons::icon(IconKind::Check, 9.0, check_fg))
                        .width(Length::Fixed(14.0))
                        .height(Length::Fixed(14.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(accent_col.into()),
                            border: Border {
                                radius: border::Radius::from(7.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                );
            }
            label_row = label_row.push(text(opt.votes_count.to_string()).size(12).color(muted_col));

            let bar_row = column![
                label_row,
                icons::poll_progress_bar(frac, track_col, fill_col, 5.0)
            ]
            .spacing(5)
            .width(Length::Fill);

            col = col.push(container(bar_row).width(Length::Fill).padding([3, 2]));
        } else {
            let circle: Element<'a, Action> = if is_pending {
                let check_fg = if on_dark_accent {
                    pal.brand
                } else {
                    Color::WHITE
                };
                container(icons::icon(IconKind::Check, 11.0, check_fg))
                    .width(Length::Fixed(20.0))
                    .height(Length::Fixed(20.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(move |_| container::Style {
                        background: Some(accent_col.into()),
                        border: Border {
                            radius: border::Radius::from(10.0),
                            width: 1.5,
                            color: accent_col,
                        },
                        ..Default::default()
                    })
                    .into()
            } else {
                container(space::horizontal())
                    .width(Length::Fixed(20.0))
                    .height(Length::Fixed(20.0))
                    .style(move |_| container::Style {
                        border: Border {
                            radius: border::Radius::from(10.0),
                            width: 1.8,
                            color: ring_col,
                        },
                        ..Default::default()
                    })
                    .into()
            };
            let action = if poll.allows_multiple_answers {
                Action::TogglePollPendingOption {
                    poll_id: poll.id,
                    option_id: opt.id,
                }
            } else {
                Action::VotePoll {
                    poll_id: poll.id,
                    option_id: opt.id,
                }
            };
            col = col.push(
                button(
                    row![
                        circle,
                        container(text(opt.text.as_str()).size(13).color(fg)).width(Length::Fill),
                    ]
                    .spacing(12)
                    .align_y(Alignment::Center)
                    .width(Length::Fill),
                )
                .width(Length::Fill)
                .padding([6, 4])
                .style(move |_, status| button::Style {
                    background: matches!(status, button::Status::Hovered)
                        .then_some(hover_bg.into()),
                    border: Border {
                        radius: border::Radius::from(8.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(action),
            );
        }
    }

    if !show_results && poll.allows_multiple_answers && pending.is_some_and(|list| !list.is_empty())
    {
        let submit_text_col = if on_dark_accent {
            pal.brand
        } else {
            Color::WHITE
        };
        let submit_fill = accent_col;
        col = col.push(
            button(
                container(
                    text("Проголосовать")
                        .size(12)
                        .font(style::font_semibold())
                        .color(submit_text_col),
                )
                .width(Length::Fill)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 12])
            .style(move |_, status| button::Style {
                background: Some(
                    Color {
                        a: if matches!(status, button::Status::Hovered) {
                            0.90
                        } else {
                            1.0
                        },
                        ..submit_fill
                    }
                    .into(),
                ),
                border: Border {
                    radius: border::Radius::from(8.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Action::SubmitPollVotes(poll.id)),
        );
    }

    let total_label = if poll.total_votes == 0 {
        "Нет голосов".to_owned()
    } else {
        format::ru_plural(poll.total_votes, "голос", "голоса", "голосов")
    };
    col = col.push(
        container(text(total_label).size(12).color(muted_col))
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 2.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(Alignment::Center),
    );

    if show_results && !poll.is_anonymous && poll.total_votes > 0 {
        col = col.push(
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fixed(1.0))
                .style(move |_| container::Style {
                    background: Some(divider_col.into()),
                    ..Default::default()
                }),
        );
        col = col.push(
            button(
                container(
                    text("Посмотреть результаты")
                        .size(13)
                        .font(style::font_semibold())
                        .color(link_col),
                )
                .width(Length::Fill)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 6])
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered).then_some(hover_bg.into()),
                border: Border {
                    radius: border::Radius::from(8.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Action::OpenPollResults {
                poll_id: poll.id,
                question: question.to_owned(),
            }),
        );
    }

    if can_close && !closed {
        col = col.push(
            button(
                container(
                    text("Закрыть опрос")
                        .size(11)
                        .font(style::font_medium())
                        .color(muted_col),
                )
                .width(Length::Fill)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([3, 8])
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered).then_some(hover_bg.into()),
                border: Border {
                    radius: border::Radius::from(6.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(Action::ClosePoll(poll.id)),
        );
    }

    col.into()
}

pub(super) fn render_footer_inline<'a>(
    msg: &'a MessageDto,
    is_own: bool,
    is_read: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let on_dark_own = is_own
        && (0.299 * pal.own_bubble.r + 0.587 * pal.own_bubble.g + 0.114 * pal.own_bubble.b) < 0.62;
    let meta_col = if on_dark_own {
        Color::from_rgba(1.0, 1.0, 1.0, 0.86)
    } else {
        pal.text_muted
    };
    let pin_col = if on_dark_own {
        Color::from_rgba(1.0, 1.0, 1.0, 0.92)
    } else {
        pal.brand
    };
    let mut foot = row![].spacing(4).align_y(Alignment::Center);
    if msg.pinned_at.is_some() {
        foot = foot.push(icons::icon_filled(IconKind::Pin, 10.0, pin_col));
    }
    if msg.is_silent {
        foot = foot.push(icons::icon(IconKind::BellOff, 10.0, meta_col));
    }
    if msg.edited_at.is_some() {
        foot = foot.push(text("ред.").size(10).color(meta_col));
    }
    foot = foot.push(
        text(format::format_time_hm(msg.created_at))
            .size(10)
            .color(meta_col),
    );
    if is_own {
        foot = foot.push(icons::read_ticks(is_read, meta_col, 13.0));
    }
    foot.into()
}

pub(super) fn render_inline_actions<'a>(
    chat: &'a ChatDto,
    msg: &'a MessageDto,
    is_own: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_g1 = *pal;
    let p_fwd = *pal;
    let p_copy = *pal;
    let p_g2 = *pal;
    let p_g3 = *pal;
    let p_g4 = *pal;
    let mut bar = row![
        button(icons::icon(IconKind::Reply, 13.0, pal.text_muted))
            .padding(4)
            .style(move |_, status| style::ghost_button_style(&p_g1, status))
            .on_press(Action::BeginReply(msg.id)),
        button(icons::icon(IconKind::Forward, 13.0, pal.text_muted))
            .padding(4)
            .style(move |_, status| style::ghost_button_style(&p_fwd, status))
            .on_press(Action::OpenForwardModal(msg.id)),
    ]
    .spacing(1);

    if let Some(content) = &msg.content {
        bar = bar.push(
            button(icons::icon(IconKind::Copy, 12.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_copy, status))
                .on_press(Action::CopyText(content.clone())),
        );
    }

    if can_pin_in_chat(chat) {
        bar = bar.push(
            button(icons::icon_state(
                IconKind::Pin,
                13.0,
                if msg.pinned_at.is_some() {
                    pal.brand
                } else {
                    pal.text_muted
                },
                msg.pinned_at.is_some(),
            ))
            .padding(4)
            .style(move |_, status| style::ghost_button_style(&p_g2, status))
            .on_press(Action::TogglePin {
                message_id: msg.id,
                pin: msg.pinned_at.is_none(),
            }),
        );
    }

    if is_own && !msg.is_deleted {
        if msg.content.is_some() {
            bar = bar.push(
                button(icons::icon(IconKind::Edit, 12.0, pal.text_muted))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_g3, status))
                    .on_press(Action::BeginEdit(msg.id)),
            );
        }
        bar = bar.push(
            button(icons::icon(IconKind::Trash, 12.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_g4, status))
                .on_press(Action::RemoveMsg(msg.id)),
        );
    }

    bar.into()
}
