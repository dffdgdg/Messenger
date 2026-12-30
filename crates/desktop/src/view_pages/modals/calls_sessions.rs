//! Modal builders extracted from `view_pages::modals`.

use iced::widget::{button, column, container, row, space, text};
use iced::{Alignment, Border, Color, Element, Length, border};

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for active login sessions management modal"
)]
pub(super) fn render_active_sessions_modal<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let p_danger = *pal;
    let has_others = ws.active_sessions.iter().any(|s| !s.is_current);

    let header = container(
        row![
            column![
                text("Активные сессии")
                    .size(16)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                text(if ws.sessions_loading {
                    "Загрузка...".to_owned()
                } else {
                    format::ru_plural(
                        ws.active_sessions.len() as u64,
                        "сессия",
                        "сессии",
                        "сессий",
                    )
                })
                .size(12)
                .color(pal.text_muted),
            ]
            .spacing(2),
            space::horizontal(),
            button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::CloseModal),
        ]
        .align_y(Alignment::Center),
    )
    .padding([16, 18]);

    let mut list = column![].spacing(8).padding([12, 16]).width(Length::Fill);
    if ws.active_sessions.is_empty() {
        list = list.push(
            text(if ws.sessions_loading {
                "Загружаем список устройств..."
            } else {
                "Нет данных об активных сессиях"
            })
            .size(13)
            .color(pal.text_muted),
        );
    } else {
        for s in &ws.active_sessions {
            let p_rev = *pal;
            let short_id = s.family_id.simple().to_string();
            let id_tag = short_id.get(..8).unwrap_or(&short_id);
            let mut title_row = row![
                text(format!("Устройство #{id_tag}"))
                    .size(13)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
            ]
            .spacing(8)
            .align_y(Alignment::Center);
            if s.is_current {
                title_row = title_row.push(style::pill_badge(
                    "Текущее".to_owned(),
                    pal.brand_soft,
                    pal.brand_text,
                ));
            }
            let mut card_row = row![
                column![
                    title_row,
                    text(format!(
                        "Вход: {} · Активность: {}",
                        format::format_date_time_ru(s.created_at),
                        format::format_date_time_ru(s.last_active_at),
                    ))
                    .size(11)
                    .color(pal.text_muted),
                    text(format!(
                        "Действует до: {}",
                        format::format_date_time_ru(s.expires_at),
                    ))
                    .size(10)
                    .color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
            ]
            .spacing(10)
            .width(Length::Fill)
            .align_y(Alignment::Center);
            if !s.is_current {
                card_row = card_row.push(
                    button(
                        text("Завершить")
                            .size(11)
                            .font(style::font_medium())
                            .color(pal.danger),
                    )
                    .padding([5, 10])
                    .style(move |_, status| style::outline_button(&p_rev, status))
                    .on_press(Action::RevokeSession(s.family_id)),
                );
            }
            list = list.push(style::soft_card(pal, 10.0, 12, card_row));
        }
    }

    let mut content = column![
        header,
        style::divider_h(pal),
        style::styled_scroll(pal, list)
            .width(Length::Fill)
            .height(Length::Fixed(290.0)),
    ]
    .width(Length::Fill);
    if has_others {
        content = content.push(style::divider_h(pal)).push(
            container(
                button(
                    text("Выйти на других устройствах")
                        .size(12)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .width(Length::Fill)
                .padding([9, 14])
                .style(move |_, status| style::danger_button(&p_danger, status))
                .on_press(Action::RevokeOtherSessions),
            )
            .padding([12, 16])
            .width(Length::Fill),
        );
    }

    let bg = pal.surface;
    let bcol = pal.border_strong;
    container(content)
        .width(Length::Fixed(420.0))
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
    reason = "Iced layout builder for audio device picker modal"
)]
pub(super) fn render_audio_device_picker_modal<'a>(
    ws: &'a Workspace,
    is_input: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let title = if is_input {
        "Выбор микрофона"
    } else {
        "Выбор устройства вывода"
    };
    let devices = if is_input {
        &ws.audio_input_devices
    } else {
        &ws.audio_output_devices
    };
    let active = if is_input {
        ws.selected_input_device.as_deref()
    } else {
        ws.selected_output_device.as_deref()
    };

    let mut list_col = column![].spacing(4).width(Length::Fill);
    let def_selected = active.is_none();
    let p_def = *pal;
    list_col = list_col.push(
        button(
            row![
                text("По умолчанию (система)")
                    .size(13)
                    .font(if def_selected {
                        style::font_semibold()
                    } else {
                        style::APP_FONT
                    })
                    .color(pal.text_primary),
                space::horizontal(),
                if def_selected {
                    Element::from(icons::icon(IconKind::Check, 15.0, pal.brand))
                } else {
                    Element::from(space::horizontal())
                },
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .padding([10, 12])
        .style(move |_, status| style::list_item_style(&p_def, false, status))
        .on_press(Action::SelectAudioDevice {
            is_input,
            device: None,
        }),
    );

    for dev in devices {
        let selected = active == Some(dev.as_str());
        let p_row = *pal;
        list_col = list_col.push(
            button(
                row![
                    text(dev.as_str())
                        .size(13)
                        .font(if selected {
                            style::font_semibold()
                        } else {
                            style::APP_FONT
                        })
                        .color(pal.text_primary),
                    space::horizontal(),
                    if selected {
                        Element::from(icons::icon(IconKind::Check, 15.0, pal.brand))
                    } else {
                        Element::from(space::horizontal())
                    },
                ]
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([10, 12])
            .style(move |_, status| style::list_item_style(&p_row, false, status))
            .on_press(Action::SelectAudioDevice {
                is_input,
                device: Some(dev.clone()),
            }),
        );
    }

    if devices.is_empty() {
        list_col = list_col.push(
            container(
                text("Устройства не обнаружены")
                    .size(12)
                    .color(pal.text_muted),
            )
            .padding([8, 12]),
        );
    }

    style::modal_card(
        pal,
        420.0,
        20,
        column![
            row![
                text(title)
                    .size(16)
                    .font(style::font_bold())
                    .color(pal.text_primary),
                space::horizontal(),
                button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_close, status))
                    .on_press(Action::CloseModal),
            ]
            .align_y(Alignment::Center),
            container(style::styled_scroll(pal, list_col).height(Length::Shrink)).max_height(320.0),
        ]
        .spacing(12)
        .width(Length::Fill),
    )
}

pub(super) fn render_device_options_list<'a>(
    devices: &'a [String],
    active: Option<&str>,
    is_input: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let mut list_col = column![].spacing(3).width(Length::Fill);
    let def_selected = active.is_none();
    let p_def = *pal;
    list_col = list_col.push(
        button(
            row![
                text("По умолчанию (система)")
                    .size(12)
                    .font(if def_selected {
                        style::font_semibold()
                    } else {
                        style::APP_FONT
                    })
                    .color(pal.text_primary),
                space::horizontal(),
                if def_selected {
                    Element::from(icons::icon(IconKind::Check, 14.0, pal.brand))
                } else {
                    Element::from(space::horizontal())
                },
            ]
            .align_y(Alignment::Center)
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .padding([8, 10])
        .style(move |_, status| style::list_item_style(&p_def, false, status))
        .on_press(Action::SelectAudioDevice {
            is_input,
            device: None,
        }),
    );

    for dev in devices {
        let selected = active == Some(dev.as_str());
        let p_row = *pal;
        list_col = list_col.push(
            button(
                row![
                    container(
                        text(dev.as_str())
                            .size(12)
                            .wrapping(text::Wrapping::None)
                            .font(if selected {
                                style::font_semibold()
                            } else {
                                style::APP_FONT
                            })
                            .color(pal.text_primary),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    if selected {
                        Element::from(icons::icon(IconKind::Check, 14.0, pal.brand))
                    } else {
                        Element::from(space::horizontal())
                    },
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([8, 10])
            .style(move |_, status| style::list_item_style(&p_row, false, status))
            .on_press(Action::SelectAudioDevice {
                is_input,
                device: Some(dev.clone()),
            }),
        );
    }

    if devices.is_empty() {
        list_col = list_col.push(
            container(
                text("Устройства не обнаружены")
                    .size(12)
                    .color(pal.text_muted),
            )
            .padding([6, 10]),
        );
    }
    container(style::styled_scroll(pal, list_col).height(Length::Shrink))
        .max_height(150.0)
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for in-call audio device modal with live mic level meter"
)]
pub(super) fn render_call_audio_settings_modal<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let p_ref = *pal;
    let modal_w = (ws.window_width - 28.0).clamp(300.0, 460.0);
    let max_body_h = (ws.window_height - 96.0).max(240.0);
    let level = ws
        .active_call
        .as_ref()
        .map_or(0.0, |c| if c.muted { 0.0 } else { c.local_input_level })
        .clamp(0.0, 1.0);
    let track_bg = pal.input_bg;
    let fill_col = if level > 0.8 {
        pal.warn
    } else if level > 0.04 {
        pal.ok
    } else {
        pal.border_strong
    };
    let bar_w = (modal_w - 64.0).max(120.0);
    let meter = container(
        container(space::horizontal())
            .width(Length::Fixed((bar_w * level).max(if level > 0.01 {
                4.0
            } else {
                0.0
            })))
            .height(Length::Fixed(6.0))
            .style(move |_| container::Style {
                background: Some(fill_col.into()),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            }),
    )
    .width(Length::Fill)
    .height(Length::Fixed(6.0))
    .style(move |_| container::Style {
        background: Some(track_bg.into()),
        border: Border {
            radius: border::Radius::from(999.0),
            ..Default::default()
        },
        ..Default::default()
    });
    let level_label = if ws.active_call.as_ref().is_some_and(|c| c.muted) {
        "Микрофон выключен"
    } else if level > 0.08 {
        "Сигнал активен"
    } else {
        "Уровень сигнала"
    };

    let content = column![
        row![
            icons::icon(IconKind::Settings, 16.0, pal.brand_text),
            text("Устройства звонка")
                .size(16)
                .font(style::font_bold())
                .color(pal.text_primary),
            space::horizontal(),
            button(
                row![
                    icons::icon(IconKind::Refresh, 12.0, pal.text_secondary),
                    text("Обновить").size(11).color(pal.text_secondary),
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            )
            .padding([4, 9])
            .style(move |_, status| style::outline_button(&p_ref, status))
            .on_press(Action::RefreshAudioDevices),
            button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::CloseModal),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        column![
            row![
                icons::icon(IconKind::Mic, 14.0, pal.text_secondary),
                text("Микрофон")
                    .size(12)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
                space::horizontal(),
                text(level_label).size(10).color(pal.text_muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            meter,
            render_device_options_list(
                &ws.audio_input_devices,
                ws.selected_input_device.as_deref(),
                true,
                pal,
            ),
        ]
        .spacing(6),
        style::divider_h(pal),
        column![
            row![
                icons::icon(IconKind::Speaker, 14.0, pal.text_secondary),
                text("Вывод звука")
                    .size(12)
                    .font(style::font_semibold())
                    .color(pal.text_secondary),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            render_device_options_list(
                &ws.audio_output_devices,
                ws.selected_output_device.as_deref(),
                false,
                pal,
            ),
        ]
        .spacing(6),
    ]
    .spacing(12)
    .width(Length::Fill);

    style::modal_card(
        pal,
        modal_w,
        if modal_w < 400.0 { 16 } else { 20 },
        container(style::styled_scroll(pal, content).height(Length::Shrink)).max_height(max_body_h),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Discord-style monitor and window picker modal with live thumbnails"
)]
pub(super) fn render_screen_source_picker_modal<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let p_refresh = *pal;
    let modal_w = (ws.window_width - 40.0).clamp(320.0, 680.0);
    let max_body_h = (ws.window_height - 170.0).clamp(220.0, 520.0);

    let header = row![
        column![
            text("Выберите экран или окно")
                .size(16)
                .font(style::font_bold())
                .color(pal.text_primary),
            text("Выберите качество, лимит длительности и источник показа")
                .size(11)
                .color(pal.text_muted),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(icons::icon(IconKind::Refresh, 15.0, pal.text_secondary))
            .padding(6)
            .style(move |_, status| style::ghost_button_style(&p_refresh, status))
            .on_press(Action::OpenScreenSourcePicker),
        button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
            .padding(6)
            .style(move |_, status| style::ghost_button_style(&p_close, status))
            .on_press(Action::CloseModal),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let mut preset_row = row![
        text("Качество:")
            .size(11)
            .font(style::font_medium())
            .color(pal.text_secondary)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    for preset in crate::screen_share::ScreenSharePreset::ALL {
        let active = ws.screen_preset == preset;
        let p_c = *pal;
        preset_row = preset_row.push(
            button(
                text(preset.label())
                    .size(11)
                    .font(style::font_medium())
                    .color(if active {
                        Color::WHITE
                    } else {
                        pal.text_secondary
                    }),
            )
            .padding([4, 9])
            .style(move |_, status| {
                if active {
                    style::primary_button(&p_c, true, status)
                } else {
                    style::outline_button(&p_c, status)
                }
            })
            .on_press(Action::SetScreenPreset(preset)),
        );
    }

    let mut limit_row = row![
        text("Лимит:")
            .size(11)
            .font(style::font_medium())
            .color(pal.text_secondary)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    for limit in crate::screen_share::ScreenTimeLimit::ALL {
        let active = ws.screen_time_limit == limit;
        let p_c = *pal;
        limit_row = limit_row.push(
            button(
                text(limit.label())
                    .size(11)
                    .font(style::font_medium())
                    .color(if active {
                        Color::WHITE
                    } else {
                        pal.text_secondary
                    }),
            )
            .padding([4, 9])
            .style(move |_, status| {
                if active {
                    style::primary_button(&p_c, true, status)
                } else {
                    style::outline_button(&p_c, status)
                }
            })
            .on_press(Action::SetScreenTimeLimit(limit)),
        );
    }

    let mut body = column![].spacing(12).width(Length::Fill);
    if ws.screen_sources_loading {
        body = body.push(
            container(
                text("Сканируем экраны и окна…")
                    .size(13)
                    .color(pal.text_muted),
            )
            .width(Length::Fill)
            .padding([36, 0])
            .align_x(Alignment::Center),
        );
    } else if ws.screen_sources.is_empty() {
        body = body.push(
            container(
                text("Не удалось найти доступные экраны или окна.")
                    .size(13)
                    .color(pal.text_muted),
            )
            .width(Length::Fill)
            .padding([36, 0])
            .align_x(Alignment::Center),
        );
    } else {
        for (kind, heading) in [
            (crate::screen_share::ScreenSourceKind::Monitor, "ЭКРАНЫ"),
            (crate::screen_share::ScreenSourceKind::Window, "ОКНА"),
        ] {
            let group: Vec<_> = ws
                .screen_sources
                .iter()
                .filter(|s| s.kind == kind)
                .collect();
            if group.is_empty() {
                continue;
            }
            body = body.push(
                text(heading)
                    .size(10)
                    .font(style::font_semibold())
                    .color(pal.text_muted),
            );
            let mut grid = column![].spacing(8).width(Length::Fill);
            for chunk in group.chunks(2) {
                let mut r = row![].spacing(10).width(Length::Fill);
                for src in chunk {
                    let p_card = *pal;
                    let thumb_el: Element<'a, Action> = if let Some(handle) = &src.thumb {
                        container(
                            iced::widget::image(handle.clone())
                                .content_fit(iced::ContentFit::Contain)
                                .width(Length::Fill)
                                .height(Length::Fixed(122.0)),
                        )
                        .width(Length::Fill)
                        .height(Length::Fixed(122.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(|_| container::Style {
                            background: Some(iced::Color::from_rgb(0.06, 0.07, 0.09).into()),
                            border: Border {
                                radius: border::Radius::from(8.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .into()
                    } else {
                        container(icons::icon(IconKind::Eye, 24.0, pal.text_muted))
                            .width(Length::Fill)
                            .height(Length::Fixed(122.0))
                            .align_x(Alignment::Center)
                            .align_y(Alignment::Center)
                            .into()
                    };
                    r = r.push(
                        button(
                            column![
                                thumb_el,
                                row![
                                    container(
                                        text(src.title.as_str())
                                            .size(12)
                                            .font(style::font_medium())
                                            .wrapping(text::Wrapping::None)
                                            .color(pal.text_primary),
                                    )
                                    .width(Length::Fill)
                                    .clip(true),
                                    style::pill_badge(
                                        format!("{}×{}", src.width, src.height),
                                        pal.pill_bg,
                                        pal.text_muted,
                                    ),
                                ]
                                .spacing(6)
                                .width(Length::Fill)
                                .align_y(Alignment::Center),
                            ]
                            .spacing(6)
                            .width(Length::Fill),
                        )
                        .width(Length::FillPortion(1))
                        .padding(8)
                        .style(move |_, status| style::picker_row_style(&p_card, false, status))
                        .on_press(Action::SelectScreenSource(src.id.clone())),
                    );
                }
                if chunk.len() == 1 {
                    r = r.push(space::horizontal().width(Length::FillPortion(1)));
                }
                grid = grid.push(r);
            }
            body = body.push(grid);
        }
    }

    let p_audio = *pal;
    let audio_row = row![
        button(
            row![
                icons::icon(
                    if ws.screen_share_audio {
                        IconKind::Speaker
                    } else {
                        IconKind::SpeakerMute
                    },
                    13.0,
                    if ws.screen_share_audio {
                        Color::WHITE
                    } else {
                        pal.text_secondary
                    },
                ),
                text(if ws.screen_share_audio {
                    "Звук системы: вкл"
                } else {
                    "Звук системы: выкл"
                })
                .size(11)
                .font(style::font_medium())
                .color(if ws.screen_share_audio {
                    Color::WHITE
                } else {
                    pal.text_secondary
                }),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([4, 10])
        .style(move |_, status| {
            if ws.screen_share_audio {
                style::primary_button(&p_audio, true, status)
            } else {
                style::outline_button(&p_audio, status)
            }
        })
        .on_press(Action::ToggleScreenShareAudio),
        text("На 1 ПК с 2 клиентами выключайте, чтобы не было эха")
            .size(10)
            .color(pal.text_muted),
    ]
    .spacing(8)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    style::modal_card(
        pal,
        modal_w,
        18,
        column![
            header,
            row![preset_row, space::horizontal(), limit_row]
                .spacing(10)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            audio_row,
            style::divider_h(pal),
            container(style::styled_scroll(pal, body).height(Length::Shrink))
                .max_height(max_body_h),
        ]
        .spacing(12),
    )
}
