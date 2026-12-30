use iced::widget::{button, column, container, row, space, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::enums::UiTheme;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Settings page cards with 4 themes and accent color swatches"
)]
pub fn render_settings_page<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let compact = ws.window_width < 660.0;
    let theme_cards: Element<'a, Action> = if compact {
        column![
            row![
                theme_card(pal, UiTheme::Light, ws.settings.theme == UiTheme::Light),
                theme_card(pal, UiTheme::Dark, ws.settings.theme == UiTheme::Dark),
            ]
            .spacing(10)
            .width(Length::Fill),
            row![
                theme_card(pal, UiTheme::Colored, ws.settings.theme == UiTheme::Colored),
                theme_card(pal, UiTheme::System, ws.settings.theme == UiTheme::System),
            ]
            .spacing(10)
            .width(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill)
        .into()
    } else {
        row![
            theme_card(pal, UiTheme::Light, ws.settings.theme == UiTheme::Light),
            theme_card(pal, UiTheme::Dark, ws.settings.theme == UiTheme::Dark),
            theme_card(pal, UiTheme::Colored, ws.settings.theme == UiTheme::Colored),
            theme_card(pal, UiTheme::System, ws.settings.theme == UiTheme::System),
        ]
        .spacing(10)
        .width(Length::Fill)
        .into()
    };

    let mut swatch_items: Vec<Element<'a, Action>> =
        Vec::with_capacity(style::ACCENT_PRESETS.len() + 1);
    for &rgb in style::ACCENT_PRESETS {
        let selected = rgb == ws.accent_rgb;
        let col = Color::from_rgb8(rgb.0, rgb.1, rgb.2);
        let ring = if selected { col } else { Color::TRANSPARENT };
        let p_sw = *pal;
        swatch_items.push(
            button(
                container(
                    container(space::horizontal())
                        .width(Length::Fixed(24.0))
                        .height(Length::Fixed(24.0))
                        .style(move |_| container::Style {
                            background: Some(col.into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                )
                .padding(3)
                .style(move |_| container::Style {
                    border: Border {
                        radius: border::Radius::from(999.0),
                        width: if selected { 2.0 } else { 0.0 },
                        color: ring,
                    },
                    ..Default::default()
                }),
            )
            .padding(0)
            .style(move |_, status| style::ghost_button_style(&p_sw, status))
            .on_press(Action::SetAccentRgb(rgb))
            .into(),
        );
    }
    let is_custom = !style::ACCENT_PRESETS.contains(&ws.accent_rgb);
    let custom_ring = if is_custom {
        pal.brand
    } else {
        Color::TRANSPARENT
    };
    let p_rb = *pal;
    swatch_items.push(
        button(
            container(icons::rainbow_swatch())
                .padding(3)
                .style(move |_| container::Style {
                    border: Border {
                        radius: border::Radius::from(999.0),
                        width: if is_custom { 2.0 } else { 0.0 },
                        color: custom_ring,
                    },
                    ..Default::default()
                }),
        )
        .padding(0)
        .style(move |_, status| style::ghost_button_style(&p_rb, status))
        .on_press(Action::OpenColorPickerModal)
        .into(),
    );
    let swatches: Element<'a, Action> = if compact {
        let mid = swatch_items.len().div_ceil(2);
        let second = swatch_items.split_off(mid);
        column![
            row(swatch_items).spacing(10).align_y(Alignment::Center),
            row(second).spacing(10).align_y(Alignment::Center),
        ]
        .spacing(8)
        .align_x(Alignment::Center)
        .into()
    } else {
        row(swatch_items)
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
    };

    let short_name = ws
        .user
        .name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&ws.user.username);
    let p_name_col = *pal;
    let p_danger = *pal;
    let p_out = *pal;
    let notif_label = if ws.settings.notifications_enabled {
        "Вкл"
    } else {
        "Выкл"
    };

    let body = column![
        column![
            text("Настройки")
                .size(26)
                .font(style::font_bold())
                .color(pal.text_primary),
            text("Параметры внешнего вида и поведения приложения")
                .size(13)
                .color(pal.text_muted),
        ]
        .spacing(4),
        space::vertical().height(Length::Fixed(6.0)),
        text("Темы")
            .size(14)
            .font(style::font_semibold())
            .color(pal.text_secondary),
        style::soft_card(
            pal,
            14.0,
            18,
            column![
                theme_cards,
                container(swatches)
                    .width(Length::Fill)
                    .padding([4, 0])
                    .align_x(Alignment::Center),
            ]
            .spacing(16)
            .width(Length::Fill),
        ),
        style::soft_card(
            pal,
            14.0,
            14,
            column![
                button(
                    row![
                        icons::icon(IconKind::Edit, 16.0, pal.text_secondary),
                        text("Цвет имени и акцента")
                            .size(13)
                            .color(pal.text_primary),
                        space::horizontal(),
                        container(
                            text(short_name)
                                .size(12)
                                .font(style::font_semibold())
                                .color(pal.brand_text),
                        )
                        .padding([3, 10])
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
                        }),
                    ]
                    .spacing(10)
                    .width(Length::Fill)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([8, 6])
                .style(move |_, status| style::ghost_button_style(&p_name_col, status))
                .on_press(Action::OpenColorPickerModal),
                style::divider_h(pal),
                if compact {
                    Element::from(
                        column![
                            row![
                                icons::icon(IconKind::At, 16.0, pal.text_secondary),
                                text("Семейство шрифтов").size(13).color(pal.text_primary),
                            ]
                            .spacing(10)
                            .align_y(Alignment::Center),
                            text("Segoe UI (по умолчанию)")
                                .size(12)
                                .color(pal.text_muted),
                        ]
                        .spacing(3)
                        .padding([8, 6])
                        .width(Length::Fill),
                    )
                } else {
                    row![
                        icons::icon(IconKind::At, 16.0, pal.text_secondary),
                        text("Семейство шрифтов").size(13).color(pal.text_primary),
                        space::horizontal(),
                        text("Segoe UI (по умолчанию)")
                            .size(12)
                            .color(pal.text_muted),
                    ]
                    .spacing(10)
                    .padding([8, 6])
                    .width(Length::Fill)
                    .align_y(Alignment::Center)
                    .into()
                },
            ]
            .spacing(2)
            .width(Length::Fill),
        ),
        space::vertical().height(Length::Fixed(4.0)),
        text("Уведомления")
            .size(14)
            .font(style::font_semibold())
            .color(pal.text_secondary),
        style::soft_card(
            pal,
            14.0,
            18,
            row![
                icons::icon(IconKind::Bell, 20.0, pal.text_primary),
                column![
                    text("Push-уведомления")
                        .size(14)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text("Системные уведомления Windows, когда окно не в фокусе")
                        .size(12)
                        .color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                style::toggle_switch(
                    pal,
                    ws.settings.notifications_enabled,
                    Action::ToggleNotifications(!ws.settings.notifications_enabled),
                ),
                text(notif_label)
                    .size(12)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
            ]
            .spacing(12)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ),
        style::soft_card(
            pal,
            14.0,
            18,
            row![
                icons::icon(IconKind::Chat, 20.0, pal.text_primary),
                column![
                    text("Всплывающие карточки в окне")
                        .size(14)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text(
                        "Показывать компактные уведомления из других чатов с переходом в один клик"
                    )
                    .size(12)
                    .color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                style::toggle_switch(
                    pal,
                    ws.in_app_popups_enabled,
                    Action::ToggleInAppPopups(!ws.in_app_popups_enabled),
                ),
            ]
            .spacing(12)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ),
        style::soft_card(pal, 14.0, 18, {
            let p_dec = *pal;
            let p_inc = *pal;
            let p_msg = *pal;
            let p_ment = *pal;
            let p_ring = *pal;
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "sound_volume clamped to 0.0..=1.0"
            )]
            let vol_pct = (ws.sound_volume * 100.0).round() as u32;
            column![
                row![
                    icons::icon(
                        if ws.sounds_enabled {
                            IconKind::Speaker
                        } else {
                            IconKind::SpeakerMute
                        },
                        20.0,
                        pal.text_primary,
                    ),
                    column![
                        text("Звуки уведомлений")
                            .size(14)
                            .font(style::font_semibold())
                            .color(pal.text_primary),
                        text("Мягкие встроенные сигналы для сообщений, упоминаний и звонков")
                            .size(12)
                            .color(pal.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    style::toggle_switch(
                        pal,
                        ws.sounds_enabled,
                        Action::ToggleSoundsEnabled(!ws.sounds_enabled),
                    ),
                ]
                .spacing(12)
                .width(Length::Fill)
                .align_y(Alignment::Center),
                style::divider_h(pal),
                row![
                    text("Сообщения и упоминания")
                        .size(13)
                        .color(pal.text_primary),
                    space::horizontal(),
                    style::toggle_switch(
                        pal,
                        ws.sound_messages,
                        Action::ToggleSoundMessages(!ws.sound_messages),
                    ),
                ]
                .width(Length::Fill)
                .align_y(Alignment::Center),
                row![
                    text("Звонки, мут и показ экрана")
                        .size(13)
                        .color(pal.text_primary),
                    space::horizontal(),
                    style::toggle_switch(
                        pal,
                        ws.sound_calls,
                        Action::ToggleSoundCalls(!ws.sound_calls),
                    ),
                ]
                .width(Length::Fill)
                .align_y(Alignment::Center),
                row![
                    text("Тихий звук при отправке")
                        .size(13)
                        .color(pal.text_primary),
                    space::horizontal(),
                    style::toggle_switch(
                        pal,
                        ws.sound_sent,
                        Action::ToggleSoundSent(!ws.sound_sent),
                    ),
                ]
                .width(Length::Fill)
                .align_y(Alignment::Center),
                style::divider_h(pal),
                row![
                    text("Громкость").size(13).color(pal.text_secondary),
                    button(text("−").size(13).color(pal.text_primary))
                        .padding([2, 9])
                        .style(move |_, status| style::outline_button(&p_dec, status))
                        .on_press(Action::StepSoundVolume(-10)),
                    text(format!("{vol_pct}%"))
                        .size(12)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    button(text("+").size(13).color(pal.text_primary))
                        .padding([2, 9])
                        .style(move |_, status| style::outline_button(&p_inc, status))
                        .on_press(Action::StepSoundVolume(10)),
                    space::horizontal(),
                    text("Проверка:").size(11).color(pal.text_muted),
                    button(text("Сообщение").size(11).color(pal.text_secondary))
                        .padding([4, 9])
                        .style(move |_, status| style::outline_button(&p_msg, status))
                        .on_press(Action::PreviewSound(crate::sounds::SoundEvent::Message)),
                    button(text("Упоминание").size(11).color(pal.text_secondary))
                        .padding([4, 9])
                        .style(move |_, status| style::outline_button(&p_ment, status))
                        .on_press(Action::PreviewSound(crate::sounds::SoundEvent::Mention)),
                    button(text("Звонок").size(11).color(pal.text_secondary))
                        .padding([4, 9])
                        .style(move |_, status| style::outline_button(&p_ring, status))
                        .on_press(Action::PreviewSound(
                            crate::sounds::SoundEvent::IncomingCall
                        )),
                ]
                .spacing(6)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            ]
            .spacing(10)
            .width(Length::Fill)
        }),
        style::soft_card(pal, 14.0, 18, {
            let p_h1 = *pal;
            let p_h2 = *pal;
            let p_h3 = *pal;
            let p_h4 = *pal;
            let hour_stepper = |label: &'static str,
                                hour: u8,
                                on_dec: Action,
                                on_inc: Action,
                                p_dec: Palette,
                                p_inc: Palette|
             -> Element<'a, Action> {
                row![
                    text(label).size(12).color(pal.text_secondary),
                    button(text("−").size(13).color(pal.text_primary))
                        .padding([2, 8])
                        .style(move |_, status| style::outline_button(&p_dec, status))
                        .on_press(on_dec),
                    text(format!("{hour:02}:00"))
                        .size(12)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    button(text("+").size(13).color(pal.text_primary))
                        .padding([2, 8])
                        .style(move |_, status| style::outline_button(&p_inc, status))
                        .on_press(on_inc),
                ]
                .spacing(6)
                .align_y(Alignment::Center)
                .into()
            };
            column![
                row![
                    icons::icon(IconKind::BellOff, 20.0, pal.text_primary),
                    column![
                        text("Тихие часы")
                            .size(14)
                            .font(style::font_semibold())
                            .color(pal.text_primary),
                        text("Отключать всплывающие уведомления по расписанию")
                            .size(12)
                            .color(pal.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    style::toggle_switch(
                        pal,
                        ws.quiet_hours_enabled,
                        Action::ToggleQuietHours(!ws.quiet_hours_enabled),
                    ),
                ]
                .spacing(12)
                .width(Length::Fill)
                .align_y(Alignment::Center),
                row![
                    hour_stepper(
                        "С",
                        ws.quiet_hours_start,
                        Action::StepQuietHourStart(-1),
                        Action::StepQuietHourStart(1),
                        p_h1,
                        p_h2,
                    ),
                    hour_stepper(
                        "До",
                        ws.quiet_hours_end,
                        Action::StepQuietHourEnd(-1),
                        Action::StepQuietHourEnd(1),
                        p_h3,
                        p_h4,
                    ),
                ]
                .spacing(18)
                .align_y(Alignment::Center),
            ]
            .spacing(12)
            .width(Length::Fill)
        }),
        space::vertical().height(Length::Fixed(4.0)),
        text("Сообщения")
            .size(14)
            .font(style::font_semibold())
            .color(pal.text_secondary),
        style::soft_card(
            pal,
            14.0,
            18,
            row![
                icons::icon(IconKind::Send, 18.0, pal.text_primary),
                column![
                    text("Отправлять по Ctrl+Enter")
                        .size(14)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text(if ws.send_with_ctrl_enter {
                        "Enter — новая строка, Ctrl+Enter — отправка"
                    } else {
                        "Enter — отправка, Shift+Enter — новая строка"
                    })
                    .size(12)
                    .color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                style::toggle_switch(
                    pal,
                    ws.send_with_ctrl_enter,
                    Action::ToggleSendWithCtrlEnter(!ws.send_with_ctrl_enter),
                ),
            ]
            .spacing(12)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ),
        style::soft_card(
            pal,
            14.0,
            18,
            row![
                icons::icon(IconKind::WinMin, 18.0, pal.text_primary),
                column![
                    text("Сворачивать в трей при закрытии")
                        .size(14)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text("Полный выход доступен через меню иконки в трее")
                        .size(12)
                        .color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                style::toggle_switch(
                    pal,
                    ws.minimize_to_tray,
                    Action::ToggleMinimizeToTray(!ws.minimize_to_tray),
                ),
            ]
            .spacing(12)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ),
        space::vertical().height(Length::Fixed(4.0)),
        text("Звук и звонки")
            .size(14)
            .font(style::font_semibold())
            .color(pal.text_secondary),
        style::soft_card(pal, 14.0, 16, {
            let p_mic = *pal;
            let p_out_d = *pal;
            let p_ref = *pal;
            let in_label = ws
                .selected_input_device
                .as_deref()
                .unwrap_or("По умолчанию (система)");
            let out_label = ws
                .selected_output_device
                .as_deref()
                .unwrap_or("По умолчанию (система)");
            let mic_btn = button(
                row![
                    container(
                        text(format::truncate_chars(in_label, 30))
                            .size(12)
                            .wrapping(text::Wrapping::None)
                            .color(pal.text_secondary),
                    )
                    .width(if compact {
                        Length::Fill
                    } else {
                        Length::Shrink
                    })
                    .clip(true),
                    icons::icon(IconKind::ChevronDown, 12.0, pal.text_muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(if compact {
                Length::Fill
            } else {
                Length::Shrink
            })
            .padding([6, 12])
            .style(move |_, status| style::selector_field_style(&p_mic, status))
            .on_press(Action::OpenAudioDevicePicker { is_input: true });

            let out_btn = button(
                row![
                    container(
                        text(format::truncate_chars(out_label, 30))
                            .size(12)
                            .wrapping(text::Wrapping::None)
                            .color(pal.text_secondary),
                    )
                    .width(if compact {
                        Length::Fill
                    } else {
                        Length::Shrink
                    })
                    .clip(true),
                    icons::icon(IconKind::ChevronDown, 12.0, pal.text_muted),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(if compact {
                Length::Fill
            } else {
                Length::Shrink
            })
            .padding([6, 12])
            .style(move |_, status| style::selector_field_style(&p_out_d, status))
            .on_press(Action::OpenAudioDevicePicker { is_input: false });

            let refresh_btn = button(
                row![
                    icons::icon(IconKind::Refresh, 12.0, pal.text_secondary),
                    text("Обновить").size(11).color(pal.text_secondary),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            )
            .padding([4, 10])
            .style(move |_, status| style::outline_button(&p_ref, status))
            .on_press(Action::RefreshAudioDevices);

            let mic_row: Element<'a, Action> = if compact {
                column![
                    row![
                        icons::icon(IconKind::Mic, 16.0, pal.text_secondary),
                        text("Микрофон").size(13).color(pal.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    mic_btn,
                ]
                .spacing(6)
                .padding([4, 2])
                .width(Length::Fill)
                .into()
            } else {
                row![
                    icons::icon(IconKind::Mic, 16.0, pal.text_secondary),
                    text("Микрофон").size(13).color(pal.text_primary),
                    space::horizontal(),
                    mic_btn,
                ]
                .spacing(10)
                .padding([4, 2])
                .width(Length::Fill)
                .align_y(Alignment::Center)
                .into()
            };

            let out_row: Element<'a, Action> = if compact {
                column![
                    row![
                        icons::icon(IconKind::Phone, 16.0, pal.text_secondary),
                        text("Вывод звука").size(13).color(pal.text_primary),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                    out_btn,
                ]
                .spacing(6)
                .padding([4, 2])
                .width(Length::Fill)
                .into()
            } else {
                row![
                    icons::icon(IconKind::Phone, 16.0, pal.text_secondary),
                    text("Вывод звука").size(13).color(pal.text_primary),
                    space::horizontal(),
                    out_btn,
                ]
                .spacing(10)
                .padding([4, 2])
                .width(Length::Fill)
                .align_y(Alignment::Center)
                .into()
            };

            let foot_row: Element<'a, Action> = if compact {
                column![
                    text("Изменения применятся к следующему звонку")
                        .size(11)
                        .color(pal.text_muted),
                    refresh_btn,
                ]
                .spacing(8)
                .padding([4, 2])
                .width(Length::Fill)
                .into()
            } else {
                row![
                    text("Изменения применятся к следующему звонку")
                        .size(11)
                        .color(pal.text_muted),
                    space::horizontal(),
                    refresh_btn,
                ]
                .padding([4, 2])
                .width(Length::Fill)
                .align_y(Alignment::Center)
                .into()
            };

            column![
                mic_row,
                style::divider_h(pal),
                out_row,
                style::divider_h(pal),
                foot_row,
            ]
            .spacing(6)
            .width(Length::Fill)
        },),
        space::vertical().height(Length::Fixed(4.0)),
        render_debug_roles_card(ws, pal),
        space::vertical().height(Length::Fixed(4.0)),
        text("Данные")
            .size(14)
            .font(style::font_semibold())
            .color(pal.text_secondary),
        style::soft_card(
            pal,
            14.0,
            18,
            row![
                icons::icon(IconKind::Trash, 20.0, pal.text_primary),
                column![
                    text("Очистить кэш")
                        .size(14)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text("Удалить локальные данные и освободить место")
                        .size(12)
                        .color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(
                    text("Очистить")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([8, 18])
                .style(move |_, status| style::danger_button(&p_danger, status))
                .on_press(Action::ClearCache),
            ]
            .spacing(12)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ),
        space::vertical().height(Length::Fixed(4.0)),
        style::soft_card(
            pal,
            14.0,
            18,
            row![
                icons::icon(IconKind::Logout, 18.0, pal.text_secondary),
                column![
                    text("Аккаунт")
                        .size(14)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text(format!("Вы вошли как @{}", ws.user.username))
                        .size(12)
                        .color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(
                    text("Выйти")
                        .size(13)
                        .font(style::font_medium())
                        .color(pal.text_secondary),
                )
                .padding([8, 18])
                .style(move |_, status| style::outline_button(&p_out, status))
                .on_press(Action::Logout),
            ]
            .spacing(12)
            .width(Length::Fill)
            .align_y(Alignment::Center),
        ),
    ]
    .spacing(12)
    .max_width(660.0)
    .width(Length::Fill);

    let page_pad = if compact { [16, 14] } else { [28, 28] };
    style::styled_scroll(
        pal,
        container(body)
            .width(Length::Fill)
            .padding(page_pad)
            .align_x(Alignment::Center),
    )
    .height(Length::Fill)
    .width(Length::Fill)
    .into()
}

fn theme_card<'a>(pal: &Palette, theme: UiTheme, selected: bool) -> Element<'a, Action> {
    let border_col = if selected { pal.brand } else { pal.border };
    let hover_border = if selected {
        pal.brand
    } else {
        pal.border_strong
    };
    let bg = if selected {
        pal.brand_soft
    } else {
        pal.surface
    };
    let radio_ring = if selected {
        pal.brand
    } else {
        pal.border_strong
    };
    let dot_fill = if selected {
        pal.brand
    } else {
        Color::TRANSPARENT
    };

    let radio = container(style::status_dot(dot_fill, 6.0))
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(14.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            border: Border {
                radius: border::Radius::from(999.0),
                width: 1.5,
                color: radio_ring,
            },
            ..Default::default()
        });

    let label_col = if selected {
        pal.brand_text
    } else {
        pal.text_secondary
    };
    let footer = row![
        radio,
        text(format::format_theme_label(theme))
            .size(12)
            .wrapping(text::Wrapping::None)
            .font(if selected {
                style::font_semibold()
            } else {
                style::font_medium()
            })
            .color(label_col),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    let card = column![
        icons::theme_preview(theme, pal.brand),
        style::divider_h(pal),
        container(footer)
            .width(Length::Fill)
            .padding([9, 6])
            .clip(true)
            .align_x(Alignment::Center)
            .style(move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius {
                        top_left: 0.0,
                        top_right: 0.0,
                        bottom_left: 9.0,
                        bottom_right: 9.0,
                    },
                    ..Default::default()
                },
                ..Default::default()
            }),
    ];

    let surface = pal.surface;
    let outer_bg = if selected { pal.brand_soft } else { surface };
    button(container(card).padding(2).width(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .style(move |_, status| button::Style {
            background: Some(outer_bg.into()),
            border: Border {
                radius: border::Radius::from(12.0),
                width: if selected { 2.0 } else { 1.0 },
                color: if matches!(status, button::Status::Hovered) {
                    hover_border
                } else {
                    border_col
                },
            },
            ..Default::default()
        })
        .on_press(Action::SetTheme(theme))
        .into()
}

fn debug_role_row<'a>(
    pal: &Palette,
    kind: IconKind,
    title: &'static str,
    server_enabled: bool,
    ui_enabled: bool,
    on_toggle: Action,
) -> Element<'a, Action> {
    let p_sw = *pal;
    row![
        icons::icon(kind, 16.0, pal.text_secondary),
        column![
            text(title)
                .size(13)
                .font(style::font_medium())
                .color(pal.text_primary),
            text(if server_enabled {
                "На сервере: включена"
            } else {
                "На сервере: выключена"
            })
            .size(11)
            .color(pal.text_muted),
        ]
        .spacing(1)
        .width(Length::Fill),
        style::toggle_switch(&p_sw, ui_enabled, on_toggle),
    ]
    .spacing(10)
    .width(Length::Fill)
    .align_y(Alignment::Center)
    .into()
}

fn render_debug_roles_card<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let active_override = ws.debug_roles_override.is_some();
    let p_reset = *pal;

    let status_badge = if active_override {
        style::pill_badge("ПЕРЕОПРЕДЕЛЕНО".to_owned(), pal.warn, Color::WHITE)
    } else {
        style::pill_badge("DEV".to_owned(), pal.brand_soft, pal.brand_text)
    };

    column![
        row![
            text("Отладка интерфейса")
                .size(14)
                .font(style::font_semibold())
                .color(pal.text_secondary),
            status_badge,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        style::soft_card(
            pal,
            14.0,
            16,
            column![
                text("Локально переключает видимость вкладок и кнопок в этом окне. Сервер всегда проверяет реальные права.")
                    .size(12)
                    .color(pal.text_muted),
                debug_role_row(
                    pal,
                    IconKind::Admin,
                    "Роль «Администратор»",
                    ws.real_roles.is_admin,
                    ws.user.roles.is_admin,
                    Action::ToggleDebugAdminRole,
                ),
                style::divider_h(pal),
                debug_role_row(
                    pal,
                    IconKind::Department,
                    "Роль «Руководитель отдела»",
                    ws.real_roles.is_department_head,
                    ws.user.roles.is_department_head,
                    Action::ToggleDebugHeadRole,
                ),
                row![
                    space::horizontal(),
                    button(
                        text("Сбросить к серверным")
                            .size(12)
                            .font(style::font_medium())
                            .color(if active_override {
                                pal.text_primary
                            } else {
                                pal.text_muted
                            }),
                    )
                    .padding([6, 12])
                    .style(move |_, status| style::outline_button(&p_reset, status))
                    .on_press_maybe(active_override.then_some(Action::ResetDebugRoles)),
                ]
                .width(Length::Fill),
            ]
            .spacing(12)
            .width(Length::Fill),
        ),
    ]
    .spacing(8)
    .width(Length::Fill)
    .into()
}
