use iced::widget::{button, column, container, mouse_area, row, space, text};
use iced::{Alignment, Border, Color, Element, Length, border};

use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};
#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "Iced layout builder for full-screen in-app image lightbox viewer with zoom percentage"
)]
pub(super) fn render_lightbox_overlay<'a>(
    ws: &'a Workspace,
    lb: &'a crate::LightboxState,
    pal: &Palette,
) -> Element<'a, Action> {
    let Some(item) = lb.items.get(lb.index) else {
        return space::horizontal().into();
    };
    let total = lb.items.len();
    let is_downloaded = ws.downloaded_files.contains_key(&item.download_url);
    let handle = ws
        .gif_anims
        .get(&item.download_url)
        .and_then(|a| a.frame_handle_at(ws.gif_elapsed_ms))
        .or_else(|| ws.image_handles.get(&item.download_url))
        .or_else(|| ws.thumb_handles.get(&item.download_url));
    let zoom_pct = format!("{}%", (lb.zoom * 100.0).round() as i32);
    let zoom_btn_style = |_: &iced::Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Color::from_rgba(1.0, 1.0, 1.0, 0.22).into()),
        border: Border {
            radius: border::Radius::from(7.0),
            ..Default::default()
        },
        text_color: Color::WHITE,
        ..Default::default()
    };
    let zoom_controls = container(
        row![
            button(
                text("−")
                    .size(15)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .padding([4, 9])
            .style(zoom_btn_style)
            .on_press(Action::LightboxZoom(-0.25)),
            button(
                text(zoom_pct)
                    .size(12)
                    .font(style::font_medium())
                    .color(Color::WHITE),
            )
            .padding([5, 8])
            .style(zoom_btn_style)
            .on_press(Action::LightboxZoomReset),
            button(
                text("+")
                    .size(15)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .padding([4, 9])
            .style(zoom_btn_style)
            .on_press(Action::LightboxZoom(0.25)),
        ]
        .spacing(2)
        .align_y(Alignment::Center),
    )
    .padding(2)
    .style(|_| container::Style {
        background: Some(Color::from_rgba(1.0, 1.0, 1.0, 0.12).into()),
        border: Border {
            radius: border::Radius::from(9.0),
            ..Default::default()
        },
        ..Default::default()
    });

    let top_bar = container(
        row![
            column![
                text(item.file_name.as_str())
                    .size(14)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
                text(format!(
                    "{} из {} · {}",
                    lb.index + 1,
                    total,
                    crate::format::format_file_size(item.size_bytes),
                ))
                .size(11)
                .color(Color::from_rgba(1.0, 1.0, 1.0, 0.72)),
            ]
            .spacing(2),
            space::horizontal(),
            zoom_controls,
            button(
                row![
                    icons::icon(
                        if is_downloaded {
                            IconKind::Folder
                        } else {
                            IconKind::Download
                        },
                        15.0,
                        Color::WHITE,
                    ),
                    text(if is_downloaded {
                        "В папке"
                    } else {
                        "Сохранить"
                    })
                    .size(12)
                    .font(style::font_medium())
                    .color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(|_, status| button::Style {
                background: Some(
                    Color::from_rgba(
                        1.0,
                        1.0,
                        1.0,
                        if matches!(status, button::Status::Hovered) {
                            0.22
                        } else {
                            0.12
                        },
                    )
                    .into(),
                ),
                border: Border {
                    radius: border::Radius::from(8.0),
                    ..Default::default()
                },
                ..Default::default()
            })
            .on_press(if is_downloaded {
                Action::RevealFile(item.download_url.clone())
            } else {
                Action::DownloadAttachment {
                    download_url: item.download_url.clone(),
                    file_name: item.file_name.clone(),
                }
            }),
            button(icons::icon(IconKind::Close, 18.0, Color::WHITE))
                .padding(8)
                .style(|_, status| button::Style {
                    background: matches!(status, button::Status::Hovered)
                        .then_some(Color::from_rgba(1.0, 1.0, 1.0, 0.16).into()),
                    border: Border {
                        radius: border::Radius::from(8.0),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .on_press(Action::LightboxClose),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([14, 22])
    .style(|_| container::Style {
        background: Some(Color::from_rgba(0.03, 0.04, 0.07, 0.80).into()),
        ..Default::default()
    });

    let center_content: Element<'a, Action> = if let Some(h) = handle {
        if lb.zoom > 1.01 {
            let base_w = item.width.map_or(960.0, |w| {
                f32::from(u16::try_from(w).unwrap_or(u16::MAX)).clamp(320.0, 1400.0)
            });
            let base_h = item.height.map_or(680.0, |h| {
                f32::from(u16::try_from(h).unwrap_or(u16::MAX)).clamp(240.0, 1000.0)
            });
            let zw = (base_w * lb.zoom).round();
            let zh = (base_h * lb.zoom).round();
            iced::widget::scrollable(
                container(
                    iced::widget::image(h.clone())
                        .width(Length::Fixed(zw))
                        .height(Length::Fixed(zh))
                        .content_fit(iced::ContentFit::Contain),
                )
                .padding(24)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .direction(iced::widget::scrollable::Direction::Both {
                vertical: iced::widget::scrollable::Scrollbar::new()
                    .width(6)
                    .scroller_width(4),
                horizontal: iced::widget::scrollable::Scrollbar::new()
                    .width(6)
                    .scroller_width(4),
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            let fit_scale = lb.zoom.clamp(0.5, 1.0);
            let inner: Element<'a, Action> = if fit_scale < 0.99 {
                let base_w = item.width.map_or(900.0, |w| {
                    f32::from(u16::try_from(w).unwrap_or(u16::MAX)).clamp(240.0, 1200.0)
                });
                let base_h = item.height.map_or(640.0, |h| {
                    f32::from(u16::try_from(h).unwrap_or(u16::MAX)).clamp(180.0, 900.0)
                });
                iced::widget::image(h.clone())
                    .width(Length::Fixed((base_w * fit_scale).round()))
                    .height(Length::Fixed((base_h * fit_scale).round()))
                    .content_fit(iced::ContentFit::Contain)
                    .into()
            } else {
                iced::widget::image(h.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(iced::ContentFit::Contain)
                    .into()
            };
            container(inner)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([18, 20])
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .into()
        }
    } else if lb.loading {
        text("Загрузка изображения...")
            .size(14)
            .color(Color::from_rgba(1.0, 1.0, 1.0, 0.80))
            .into()
    } else {
        text(
            lb.error
                .as_deref()
                .unwrap_or("Не удалось открыть изображение"),
        )
        .size(13)
        .color(pal.danger)
        .into()
    };

    let nav_btn = |kind: IconKind, delta: isize| -> Element<'a, Action> {
        if total <= 1 {
            return space::horizontal().width(Length::Fixed(44.0)).into();
        }
        button(
            container(icons::icon_filled(kind, 20.0, Color::WHITE))
                .width(Length::Fixed(44.0))
                .height(Length::Fixed(44.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .padding(0)
        .style(|_, status| button::Style {
            background: Some(
                Color::from_rgba(
                    1.0,
                    1.0,
                    1.0,
                    if matches!(status, button::Status::Hovered) {
                        0.24
                    } else {
                        0.12
                    },
                )
                .into(),
            ),
            border: Border {
                radius: border::Radius::from(999.0),
                ..Default::default()
            },
            ..Default::default()
        })
        .on_press(Action::LightboxStep(delta))
        .into()
    };

    let body = mouse_area(
        column![
            top_bar,
            row![
                nav_btn(IconKind::ChevronLeft, -1),
                container(mouse_area(center_content).on_press(Action::Noop))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
                nav_btn(IconKind::ChevronRight, 1),
            ]
            .padding([0, 18])
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Center),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .on_press(Action::LightboxClose);

    container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Color::from_rgba(0.03, 0.04, 0.07, 0.90).into()),
            ..Default::default()
        })
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "stacked top-right in-app notification cards with avatar, mention badge, and one-click open"
)]
pub(super) fn render_notification_stack<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let mut stack_col = column![].spacing(8).width(Length::Fixed(316.0));
    for n in &ws.notifications {
        let is_urgent = matches!(n.badge.as_deref(), Some("@Упоминание" | "Ответ"));
        let accent = if is_urgent { pal.danger } else { pal.brand };
        let bg = pal.surface;
        let bcol = pal.border_strong;
        let sa = if pal.is_light { 0.14 } else { 0.44 };
        let p_close = *pal;
        let nid = n.id;
        let chat_id = n.chat_id;

        let avatar: Element<'a, Action> = if let Some(sid) = n.sender_id {
            crate::view_chat::render_user_avatar_plain(ws, sid, 34.0)
        } else {
            container(icons::icon(IconKind::Chat, 16.0, pal.brand))
                .width(Length::Fixed(34.0))
                .height(Length::Fixed(34.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style({
                    let soft = pal.brand_soft;
                    move |_| container::Style {
                        background: Some(soft.into()),
                        border: Border {
                            radius: border::Radius::from(999.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                })
                .into()
        };

        let mut header_row = row![
            container(
                text(n.title.as_str())
                    .size(12)
                    .font(style::font_bold())
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_primary),
            )
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if n.count > 1 {
            header_row = header_row.push(style::pill_badge(
                format!("+{}", n.count),
                Color::from_rgba(accent.r, accent.g, accent.b, 0.16),
                accent,
            ));
        }
        if let Some(tag) = &n.badge {
            header_row = header_row.push(style::pill_badge(
                tag.clone(),
                Color::from_rgba(accent.r, accent.g, accent.b, 0.14),
                accent,
            ));
        }
        header_row = header_row.push(
            button(icons::icon(IconKind::Close, 11.0, pal.text_muted))
                .padding(3)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::DismissInAppNotification(nid)),
        );

        let body_text = if n.sender.is_empty() || n.sender == n.title {
            n.preview.clone()
        } else {
            format!("{}: {}", n.sender, n.preview)
        };

        let card_body = row![
            container(space::horizontal())
                .width(Length::Fixed(3.0))
                .height(Length::Fixed(42.0))
                .style(move |_| container::Style {
                    background: Some(accent.into()),
                    border: Border {
                        radius: border::Radius::from(2.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            avatar,
            column![
                header_row,
                container(
                    text(body_text)
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .color(pal.text_secondary),
                )
                .width(Length::Fill)
                .clip(true),
            ]
            .spacing(3)
            .width(Length::Fill),
        ]
        .spacing(9)
        .align_y(Alignment::Center);

        let card = button(
            container(card_body)
                .padding([9, 10])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(bg.into()),
                    border: Border {
                        radius: border::Radius::from(12.0),
                        width: 1.0,
                        color: bcol,
                    },
                    shadow: iced::Shadow {
                        color: Color::from_rgba(0.0, 0.0, 0.0, sa),
                        offset: iced::Vector::new(0.0, 6.0),
                        blur_radius: 18.0,
                    },
                    ..Default::default()
                }),
        )
        .padding(0)
        .width(Length::Fill)
        .style(|_, _| button::Style::default())
        .on_press(Action::OpenChatFromNotification { id: nid, chat_id });

        stack_col = stack_col.push(card);
    }

    container(stack_col)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: 48.0,
            right: 16.0,
            bottom: 0.0,
            left: 16.0,
        })
        .align_x(Alignment::End)
        .align_y(Alignment::Start)
        .into()
}

pub(super) fn render_toast<'a>(note: &'a str, pal: &Palette, anim: f32) -> Element<'a, Action> {
    let ease = style::ease_out_cubic(anim);
    let lower = note.to_lowercase();
    let (dot_kind, dot_col) = if lower.contains("ошибк")
        || lower.contains("не найден")
        || lower.contains("не удалось")
        || lower.contains("недоступен")
        || lower.contains("только изображ")
    {
        (IconKind::Warn, pal.danger)
    } else if lower.contains("обновл")
        || lower.contains("сохран")
        || lower.contains("прикреп")
        || lower.contains("скачано")
        || lower.contains("создан")
        || lower.contains("удалён")
        || lower.contains("очищен")
        || lower.contains("сброшен")
    {
        (IconKind::Check, pal.ok)
    } else {
        (IconKind::Chat, pal.brand)
    };
    let fg = Color {
        a: 0.30 + 0.70 * ease,
        ..pal.text_primary
    };
    let bg = Color {
        a: 0.35 + 0.65 * ease,
        ..pal.surface
    };
    let bcol = Color {
        a: 0.30 + 0.70 * ease,
        ..pal.border_strong
    };
    let sa = if pal.is_light { 0.14 } else { 0.46 } * ease;
    let p_ghost = *pal;
    let pill = container(
        row![
            icons::icon(
                dot_kind,
                14.0,
                Color {
                    a: 0.35 + 0.65 * ease,
                    ..dot_col
                }
            ),
            text(note).size(12).font(style::font_medium()).color(fg),
            button(icons::icon(IconKind::Close, 12.0, pal.text_muted))
                .padding(3)
                .style(move |_, status| style::ghost_button_style(&p_ghost, status))
                .on_press(Action::DismissToast),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([9, 14])
    .style(move |_| container::Style {
        background: Some(bg.into()),
        border: Border {
            radius: border::Radius::from(999.0),
            width: 1.0,
            color: bcol,
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, sa),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 22.0,
        },
        ..Default::default()
    });

    container(pill)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: 18.0,
            bottom: 6.0 + 12.0 * ease,
            left: 18.0,
        })
        .align_x(Alignment::Center)
        .align_y(Alignment::End)
        .into()
}
