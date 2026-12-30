use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{Alignment, Color, Element, Length};
use messenger_protocol::enums::UserStatusType;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, ProfileEditSection, Workspace, view_chat};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for stacked Profile page cards"
)]
pub fn render_profile_page<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let compact = ws.window_width < 560.0;
    let p_g1 = *pal;
    let p_g2 = *pal;
    let p_g3 = *pal;
    let p_btn = *pal;
    let p_out = *pal;
    let p_in1 = *pal;
    let p_in2 = *pal;
    let p_in3 = *pal;
    let p_av = *pal;
    let p_cp = *pal;
    let my_dot = pal.status_color(true, ws.user.status_type);
    let dept_label = ws
        .user
        .department_id
        .and_then(|did| ws.departments.iter().find(|d| d.id == did))
        .map_or_else(|| "Не указан".to_owned(), |d| d.name.clone());

    let mut hero = column![
        row![
            button(view_chat::render_user_avatar_plain(
                ws,
                ws.user.id,
                if compact { 56.0 } else { 72.0 },
            ))
            .padding(0)
            .style(move |_, status| style::ghost_button_style(&p_av, status))
            .on_press(Action::PickAvatarFile),
            column![
                text(format::format_display_name(&ws.user))
                    .size(if compact { 17 } else { 20 })
                    .font(style::font_bold())
                    .color(pal.text_primary),
                row![
                    text(format!("@ {}", ws.user.username))
                        .size(13)
                        .color(pal.text_muted),
                    if ws.user.roles.is_admin {
                        style::pill_badge(
                            "Администратор".to_owned(),
                            pal.brand_soft,
                            pal.brand_text,
                        )
                    } else {
                        text("").size(1).into()
                    },
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(4)
            .width(Length::Fill),
            button(icons::icon(IconKind::Edit, 15.0, pal.text_muted))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_g1, status))
                .on_press(Action::ToggleProfileEdit(ProfileEditSection::Avatar)),
        ]
        .spacing(if compact { 12 } else { 16 })
        .width(Length::Fill)
        .align_y(Alignment::Center),
    ]
    .spacing(10)
    .width(Length::Fill);

    if ws.profile_edit == ProfileEditSection::Avatar {
        let mut av_row = row![
            button(
                row![
                    icons::icon(IconKind::Photo, 14.0, Color::WHITE),
                    text("Выбрать фото…")
                        .size(12)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 14])
            .style(move |_, status| style::primary_button(&p_btn, true, status))
            .on_press(Action::PickAvatarFile),
            text("или перетащите фото в окно")
                .size(11)
                .color(pal.text_muted),
            space::horizontal(),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        if ws.user.avatar_url.is_some() {
            let p_del = *pal;
            av_row = av_row.push(
                button(
                    text("Удалить")
                        .size(12)
                        .font(style::font_medium())
                        .color(pal.danger),
                )
                .padding([7, 12])
                .style(move |_, status| style::outline_button(&p_del, status))
                .on_press(Action::DeleteAvatar),
            );
        }
        hero = hero.push(av_row);
    }

    let mut status_card = column![
        row![
            style::status_dot(my_dot, 10.0),
            text("Статус")
                .size(13)
                .font(style::font_semibold())
                .color(pal.text_primary),
            space::horizontal(),
            button(icons::icon(IconKind::Edit, 15.0, pal.text_muted))
                .padding(5)
                .style(move |_, status| style::ghost_button_style(&p_g2, status))
                .on_press(Action::ToggleProfileEdit(ProfileEditSection::Status)),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::Center),
        text(format::format_status_label(ws.user.status_type))
            .size(13)
            .color(pal.text_secondary),
    ]
    .spacing(8)
    .width(Length::Fill);

    if ws.profile_edit == ProfileEditSection::Status {
        let opts = [
            UserStatusType::Online,
            UserStatusType::Away,
            UserStatusType::Busy,
            UserStatusType::DoNotDisturb,
        ];
        let mut picker = row![].spacing(8);
        for st in opts {
            let active = ws.user.status_type == st;
            let p_st = *pal;
            picker = picker.push(
                button(
                    row![
                        style::status_dot(pal.status_color(true, st), 8.0),
                        text(format::format_status_label(st))
                            .size(11)
                            .font(style::font_medium())
                            .color(if active {
                                Color::WHITE
                            } else {
                                pal.text_secondary
                            }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 10])
                .style(move |_, status| {
                    if active {
                        style::primary_button(&p_st, true, status)
                    } else {
                        style::outline_button(&p_st, status)
                    }
                })
                .on_press(Action::SetStatus(st)),
            );
        }
        status_card = status_card.push(picker);
    }

    let mut personal_card = column![
        row![
            icons::icon(IconKind::Profile, 15.0, pal.brand),
            text("Личные данные")
                .size(13)
                .font(style::font_semibold())
                .color(pal.text_primary),
            space::horizontal(),
            button(icons::icon(IconKind::Edit, 15.0, pal.text_muted))
                .padding(5)
                .style(move |_, status| style::ghost_button_style(&p_g3, status))
                .on_press(Action::ToggleProfileEdit(ProfileEditSection::Personal)),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::Center),
    ]
    .spacing(10)
    .width(Length::Fill);

    if ws.profile_edit == ProfileEditSection::Personal {
        let p_save = *pal;
        personal_card = personal_card.push(
            column![
                text_input("Фамилия", &ws.profile_surname)
                    .on_input(Action::ProfileSurnameChanged)
                    .padding([8, 10])
                    .size(13)
                    .style(move |_, status| style::search_input_style(&p_in1, status)),
                text_input("Имя", &ws.profile_name)
                    .on_input(Action::ProfileNameChanged)
                    .padding([8, 10])
                    .size(13)
                    .style(move |_, status| style::search_input_style(&p_in2, status)),
                text_input("Отчество", &ws.profile_midname)
                    .on_input(Action::ProfileMidnameChanged)
                    .padding([8, 10])
                    .size(13)
                    .style(move |_, status| style::search_input_style(&p_in3, status)),
                row![
                    button(
                        text("Сохранить")
                            .size(12)
                            .font(style::font_semibold())
                            .color(Color::WHITE),
                    )
                    .padding([7, 16])
                    .style(move |_, status| style::primary_button(&p_save, true, status))
                    .on_press(Action::SaveProfile),
                    button(
                        text("Отмена")
                            .size(12)
                            .font(style::font_medium())
                            .color(pal.text_secondary),
                    )
                    .padding([7, 16])
                    .style(move |_, status| style::outline_button(&p_out, status))
                    .on_press(Action::ToggleProfileEdit(ProfileEditSection::None)),
                ]
                .spacing(8),
            ]
            .spacing(8),
        );
    } else {
        personal_card = personal_card
            .push(info_kv_row(
                pal,
                "Фамилия",
                ws.user.surname.as_deref().unwrap_or("Не указано"),
            ))
            .push(info_kv_row(
                pal,
                "Имя",
                ws.user.name.as_deref().unwrap_or("Не указано"),
            ))
            .push(info_kv_row(
                pal,
                "Отчество",
                ws.user.midname.as_deref().unwrap_or("Не указано"),
            ));
    }

    let body = column![
        column![
            text("Профиль")
                .size(26)
                .font(style::font_bold())
                .color(pal.text_primary),
            text("Управление личными данными и безопасностью")
                .size(13)
                .color(pal.text_muted),
        ]
        .spacing(4),
        style::soft_card(pal, 14.0, 20, hero),
        style::soft_card(pal, 14.0, 18, status_card),
        style::soft_card(pal, 14.0, 18, personal_card),
        style::soft_card(
            pal,
            14.0,
            18,
            column![
                row![
                    icons::icon(IconKind::At, 15.0, pal.brand),
                    text("Имя пользователя")
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    space::horizontal(),
                    button(icons::icon(IconKind::Copy, 14.0, pal.text_muted))
                        .padding(5)
                        .style(move |_, status| style::ghost_button_style(&p_cp, status))
                        .on_press(Action::CopyText(format!("@{}", ws.user.username))),
                ]
                .spacing(8)
                .width(Length::Fill)
                .align_y(Alignment::Center),
                info_kv_row(pal, "Username", &format!("@ {}", ws.user.username)),
            ]
            .spacing(8)
            .width(Length::Fill),
        ),
        style::soft_card(
            pal,
            14.0,
            18,
            column![
                row![
                    icons::icon(IconKind::Lock, 15.0, pal.brand),
                    text("Безопасность")
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    space::horizontal(),
                    button(icons::icon(IconKind::Edit, 14.0, pal.text_muted))
                        .padding(5)
                        .style({
                            let p_pw = *pal;
                            move |_, status| style::ghost_button_style(&p_pw, status)
                        })
                        .on_press(Action::OpenChangePasswordModal),
                ]
                .spacing(8)
                .width(Length::Fill)
                .align_y(Alignment::Center),
                info_kv_row(pal, "Пароль", "••••••••••••"),
                {
                    let change_password_btn = button(
                        text("Изменить пароль")
                            .size(12)
                            .wrapping(text::Wrapping::None)
                            .font(style::font_medium())
                            .color(pal.brand_text),
                    )
                    .padding([6, 12])
                    .style({
                        let p_pw_btn = *pal;
                        move |_, status| style::outline_button(&p_pw_btn, status)
                    })
                    .on_press(Action::OpenChangePasswordModal);
                    if compact {
                        Element::from(
                            column![
                                text("После смены пароля потребуется повторный вход в аккаунт.")
                                    .size(11)
                                    .color(pal.text_muted),
                                change_password_btn,
                            ]
                            .spacing(10)
                            .width(Length::Fill),
                        )
                    } else {
                        row![
                            text("После смены пароля потребуется повторный вход в аккаунт.")
                                .size(11)
                                .color(pal.text_muted)
                                .width(Length::Fill),
                            change_password_btn,
                        ]
                        .spacing(8)
                        .width(Length::Fill)
                        .align_y(Alignment::Center)
                        .into()
                    }
                },
                style::divider_h(pal),
                row![
                    column![
                        text("Активные сессии")
                            .size(13)
                            .font(style::font_medium())
                            .color(pal.text_primary),
                        text("Просмотр устройств и завершение остальных входов")
                            .size(11)
                            .color(pal.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(
                        text("Сессии…")
                            .size(12)
                            .wrapping(text::Wrapping::None)
                            .font(style::font_medium())
                            .color(pal.brand_text),
                    )
                    .padding([6, 12])
                    .style({
                        let p_sess = *pal;
                        move |_, status| style::outline_button(&p_sess, status)
                    })
                    .on_press(Action::OpenActiveSessions),
                ]
                .spacing(8)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            ]
            .spacing(8)
            .width(Length::Fill),
        ),
        style::soft_card(
            pal,
            14.0,
            18,
            column![
                row![
                    icons::icon(IconKind::Department, 15.0, pal.brand),
                    text("Отдел")
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(dept_label).size(13).color(pal.text_secondary),
            ]
            .spacing(8)
            .width(Length::Fill),
        ),
    ]
    .spacing(12)
    .max_width(560.0)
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

fn info_kv_row<'a>(pal: &Palette, k: &'static str, v: &str) -> Element<'a, Action> {
    row![
        container(text(k).size(12).color(pal.text_muted)).width(Length::Fixed(104.0)),
        container(
            text(v.to_owned())
                .size(13)
                .font(style::font_medium())
                .color(pal.text_primary),
        )
        .width(Length::Fill),
    ]
    .align_y(Alignment::Center)
    .into()
}
