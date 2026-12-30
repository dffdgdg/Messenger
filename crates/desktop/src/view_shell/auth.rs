use super::chrome::{draggable_gap, render_window_controls};

use iced::widget::canvas::Canvas;
use iced::widget::{
    button, checkbox, column, container, mouse_area, row, space, stack, text, text_input,
};
use iced::{Alignment, Border, Color, Element, Length, border};

use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, MessengerApp};
pub(super) fn render_restoring<'a>(app: &'a MessengerApp, pal: &Palette) -> Element<'a, Action> {
    let bg = pal.window_bg;
    let header = row![
        container(
            text("ВнутрьСеть")
                .size(13)
                .font(style::font_bold())
                .color(pal.text_primary),
        )
        .padding([0, 14]),
        draggable_gap(space::horizontal(), 38.0),
        render_window_controls(app, pal, 38.0),
    ]
    .align_y(Alignment::Center);

    let body = column![
        icons::brand_logo(58.0),
        text("ВнутрьСеть")
            .size(22)
            .font(style::font_bold())
            .color(pal.text_primary),
        text("Восстановление сессии…")
            .size(13)
            .color(pal.text_muted),
    ]
    .spacing(10)
    .align_x(Alignment::Center);

    container(column![
        header,
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_| container::Style {
        background: Some(bg.into()),
        ..Default::default()
    })
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for frameless login screen and server URL toggle"
)]
pub(super) fn render_login<'a>(app: &'a MessengerApp, pal: &Palette) -> Element<'a, Action> {
    let label_col = pal.text_secondary;
    let p_in1 = *pal;
    let p_in2 = *pal;
    let p_eye = *pal;
    let p_ghost = *pal;
    let eye_kind = if app.show_password {
        IconKind::EyeOff
    } else {
        IconKind::Eye
    };
    let mut fields = column![
        column![
            icons::brand_logo(56.0),
            text("ВнутрьСеть")
                .size(23)
                .font(style::font_bold())
                .color(pal.text_primary),
            text("Войдите в свой аккаунт")
                .size(13)
                .color(pal.text_muted),
        ]
        .spacing(6)
        .width(Length::Fill)
        .align_x(Alignment::Center),
        space::vertical().height(Length::Fixed(10.0)),
        column![
            text("Логин")
                .size(12)
                .font(style::font_medium())
                .color(label_col),
            text_input("Введите логин", &app.username)
                .id(iced::widget::Id::new(crate::LOGIN_USER_ID))
                .on_input(Action::UsernameChanged)
                .on_submit(Action::SubmitLogin)
                .padding([11, 12])
                .size(13)
                .style(move |_, status| style::login_input_style(&p_in1, status)),
        ]
        .spacing(5),
        column![
            text("Пароль")
                .size(12)
                .font(style::font_medium())
                .color(label_col),
            stack![
                text_input("Введите пароль", &app.password)
                    .secure(!app.show_password)
                    .on_input(Action::PasswordChanged)
                    .on_submit(Action::SubmitLogin)
                    .padding(iced::Padding {
                        top: 11.0,
                        right: 40.0,
                        bottom: 11.0,
                        left: 12.0,
                    })
                    .size(13)
                    .style(move |_, status| style::login_input_style(&p_in2, status)),
                container(
                    button(icons::icon(eye_kind, 16.0, pal.text_muted))
                        .padding(6)
                        .style(move |_, status| style::ghost_button_style(&p_eye, status))
                        .on_press(Action::ToggleShowPassword),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 6.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .align_x(Alignment::End)
                .align_y(Alignment::Center),
            ],
        ]
        .spacing(5),
        row![
            checkbox(app.remember_me)
                .label("Запомнить меня")
                .on_toggle(Action::RememberMeToggled)
                .size(16)
                .text_size(12),
            space::horizontal(),
            button(icons::icon(IconKind::Settings, 16.0, pal.text_muted))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_ghost, status))
                .on_press(Action::OpenServerModal),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12);

    if let Some(notice) = &app.login_notice {
        let ok = pal.ok;
        fields = fields.push(
            container(text(notice.as_str()).size(12).color(ok))
                .padding([8, 10])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Color::from_rgba(0.086, 0.639, 0.29, 0.09).into()),
                    border: Border {
                        radius: border::Radius::from(8.0),
                        width: 1.0,
                        color: ok,
                    },
                    ..Default::default()
                }),
        );
    }

    if let Some(err) = &app.error_banner {
        let danger = pal.danger;
        fields = fields.push(
            container(text(err.as_str()).size(12).color(danger))
                .padding([8, 10])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Color::from_rgba(0.86, 0.15, 0.15, 0.09).into()),
                    border: Border {
                        radius: border::Radius::from(8.0),
                        width: 1.0,
                        color: danger,
                    },
                    ..Default::default()
                }),
        );
    }

    let submit_label = if app.is_busy {
        "Вход…"
    } else {
        "Войти"
    };
    let p_btn = *pal;
    let active = !app.is_busy;
    fields = fields.push(
        button(
            container(
                text(submit_label)
                    .size(14)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .width(Length::Fill)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([12, 16])
        .style(move |_, status| style::primary_button(&p_btn, active, status))
        .on_press_maybe(active.then_some(Action::SubmitLogin)),
    );

    let card = style::elevated_card(pal, 392.0, 18.0, 32, fields);

    let backdrop = Canvas::new(icons::LoginBackdrop)
        .width(Length::Fill)
        .height(Length::Fill);

    let title_bar = row![
        container(
            text("ВнутрьСеть")
                .size(13)
                .font(style::font_bold())
                .color(pal.text_primary),
        )
        .padding([0, 16]),
        draggable_gap(space::horizontal(), 38.0),
        render_window_controls(app, pal, 38.0),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let centered = container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center);

    let mut layers = stack![
        backdrop,
        column![title_bar, centered]
            .width(Length::Fill)
            .height(Length::Fill),
    ];

    if app.show_server_modal {
        let p_in = *pal;
        let p_out = *pal;
        let p_save = *pal;
        let p_x = *pal;
        let modal = mouse_area(style::modal_card(
            pal,
            390.0,
            24,
            column![
                row![
                    text("Подключение к серверу")
                        .size(16)
                        .font(style::font_bold())
                        .color(pal.text_primary),
                    space::horizontal(),
                    button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                        .padding(4)
                        .style(move |_, status| style::ghost_button_style(&p_x, status))
                        .on_press(Action::CloseServerModal),
                ]
                .align_y(Alignment::Center),
                column![
                    text("Адрес API-сервера")
                        .size(12)
                        .font(style::font_medium())
                        .color(pal.text_secondary),
                    text_input("http://127.0.0.1:8080", &app.server_url_draft)
                        .on_input(Action::ServerUrlDraftChanged)
                        .on_submit(Action::SaveServerModal)
                        .padding([10, 12])
                        .size(13)
                        .style(move |_, status| style::login_input_style(&p_in, status)),
                ]
                .spacing(6),
                row![
                    space::horizontal(),
                    button(
                        text("Отмена")
                            .size(13)
                            .font(style::font_medium())
                            .color(pal.text_secondary),
                    )
                    .padding([8, 18])
                    .style(move |_, status| style::outline_button(&p_out, status))
                    .on_press(Action::CloseServerModal),
                    button(
                        text("Сохранить")
                            .size(13)
                            .font(style::font_semibold())
                            .color(Color::WHITE),
                    )
                    .padding([8, 18])
                    .style(move |_, status| style::primary_button(&p_save, true, status))
                    .on_press(Action::SaveServerModal),
                ]
                .spacing(10),
            ]
            .spacing(14),
        ))
        .on_press(Action::Noop);
        let backdrop_col = pal.backdrop;
        layers = layers.push(
            mouse_area(
                container(modal)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(move |_| container::Style {
                        background: Some(backdrop_col.into()),
                        ..Default::default()
                    }),
            )
            .on_press(Action::CloseServerModal),
        );
    }

    layers.into()
}
