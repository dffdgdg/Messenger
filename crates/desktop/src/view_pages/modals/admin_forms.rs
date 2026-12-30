//! Modal builders extracted from `view_pages::modals`.

use super::{password_field_with_eye, selector_field};
use iced::widget::{button, column, container, row, space, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::ids::{DepartmentId, UserId};

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, ChangePasswordDraft, PasswordField, PickerTarget, Workspace};

pub(super) fn render_danger_confirm_modal<'a>(
    title: &'a str,
    description: &'a str,
    expected: &'a str,
    confirm_label: &'a str,
    confirm_input: &'a str,
    pal: &Palette,
) -> Element<'a, Action> {
    let matches = confirm_input.trim() == expected.trim();
    let p_in = *pal;
    let p_out = *pal;
    let p_danger = *pal;
    let chip_bg = pal.surface_alt;
    let chip_border = pal.border_strong;

    style::modal_card(
        pal,
        420.0,
        24,
        column![
            row![
                icons::icon(IconKind::Warn, 22.0, pal.warn),
                text(title)
                    .size(17)
                    .font(style::font_bold())
                    .color(pal.text_primary),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            text(description).size(13).color(pal.text_secondary),
            column![
                text("Для подтверждения введите точно как указано:")
                    .size(12)
                    .color(pal.text_muted),
                container(
                    text(expected)
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                )
                .padding([5, 10])
                .style(move |_| container::Style {
                    background: Some(chip_bg.into()),
                    border: Border {
                        radius: border::Radius::from(7.0),
                        width: 1.0,
                        color: chip_border,
                    },
                    ..Default::default()
                }),
            ]
            .spacing(6),
            text_input(expected, confirm_input)
                .on_input(Action::DangerConfirmInput)
                .on_submit(Action::ExecuteDangerConfirm)
                .padding([9, 12])
                .size(13)
                .style(move |_, status| style::search_input_style(&p_in, status)),
            row![
                space::horizontal(),
                button(
                    text("Отмена")
                        .size(13)
                        .font(style::font_medium())
                        .color(pal.brand_text),
                )
                .padding([8, 20])
                .style(move |_, status| style::outline_button(&p_out, status))
                .on_press(Action::CloseModal),
                button(
                    text(confirm_label)
                        .size(13)
                        .font(style::font_semibold())
                        .color(if matches {
                            Color::WHITE
                        } else {
                            pal.text_muted
                        }),
                )
                .padding([8, 20])
                .style(move |_, status| {
                    if matches {
                        style::danger_button(&p_danger, status)
                    } else {
                        style::primary_button(&p_danger, false, status)
                    }
                })
                .on_press_maybe(matches.then_some(Action::ExecuteDangerConfirm)),
                space::horizontal(),
            ]
            .spacing(10),
        ]
        .spacing(14),
    )
}

pub(super) fn render_create_group_modal<'a>(
    ws: &'a Workspace,
    name: &'a str,
    selected: &[UserId],
    pal: &Palette,
) -> Element<'a, Action> {
    let p_in = *pal;
    let p_btn = *pal;
    let p_out = *pal;
    let members_label = if selected.is_empty() {
        "Выбрать участников…".to_owned()
    } else if selected.len() <= 2 {
        selected
            .iter()
            .map(|&uid| format::resolve_user_name(&ws.users, uid))
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        format!("Выбрано участников: {}", selected.len())
    };
    let valid = !name.trim().is_empty();

    style::modal_card(
        pal,
        400.0,
        24,
        column![
            text("Новая группа")
                .size(17)
                .font(style::font_bold())
                .color(pal.text_primary),
            text_input("Название группы", name)
                .on_input(Action::CreateGroupNameChanged)
                .padding([9, 12])
                .size(13)
                .style(move |_, status| style::search_input_style(&p_in, status)),
            column![
                text("Участники")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_muted),
                selector_field(
                    pal,
                    members_label,
                    selected.is_empty(),
                    Action::OpenPicker(PickerTarget::CreateGroupMembers),
                ),
            ]
            .spacing(5),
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
                .on_press(Action::CloseModal),
                button(
                    text("Создать")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([8, 18])
                .style(move |_, status| style::primary_button(&p_btn, valid, status))
                .on_press_maybe(valid.then_some(Action::SubmitCreateGroup)),
            ]
            .spacing(10),
        ]
        .spacing(14),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Add Employee modal form with password toggle and dept picker trigger"
)]
pub(super) fn render_add_employee_modal<'a>(
    ws: &'a Workspace,
    draft: &'a crate::AddEmployeeDraft,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_in1 = *pal;
    let p_in2 = *pal;
    let p_eye = *pal;
    let p_in3 = *pal;
    let p_in4 = *pal;
    let p_in5 = *pal;
    let p_btn = *pal;
    let p_out = *pal;
    let dept_label = draft
        .department_id
        .and_then(|id| ws.departments.iter().find(|d| d.id == id))
        .map_or_else(|| "Без отдела".to_owned(), |d| d.name.clone());

    let can_submit = !draft.username.trim().is_empty() && draft.password.len() >= 8;
    style::modal_card(
        pal,
        420.0,
        24,
        column![
            text("Новый сотрудник")
                .size(17)
                .font(style::font_bold())
                .color(pal.text_primary),
            text_input("Логин (username)", &draft.username)
                .on_input(|v| Action::AddEmployeeField {
                    field: crate::EmployeeField::Username,
                    value: v,
                })
                .padding([8, 10])
                .size(12)
                .style(move |_, status| style::search_input_style(&p_in1, status)),
            stack![
                text_input("Пароль (мин. 8 символов)", &draft.password)
                    .secure(!draft.show_password)
                    .on_input(|v| Action::AddEmployeeField {
                        field: crate::EmployeeField::Password,
                        value: v,
                    })
                    .padding(iced::Padding {
                        top: 8.0,
                        right: 36.0,
                        bottom: 8.0,
                        left: 10.0,
                    })
                    .size(12)
                    .style(move |_, status| style::search_input_style(&p_in2, status)),
                container(
                    button(icons::icon(
                        if draft.show_password {
                            IconKind::EyeOff
                        } else {
                            IconKind::Eye
                        },
                        15.0,
                        pal.text_muted,
                    ))
                    .padding(5)
                    .style(move |_, status| style::ghost_button_style(&p_eye, status))
                    .on_press(Action::ToggleAddEmployeePasswordVisible),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 4.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .align_x(Alignment::End)
                .align_y(Alignment::Center),
            ],
            text_input("Фамилия", &draft.surname)
                .on_input(|v| Action::AddEmployeeField {
                    field: crate::EmployeeField::Surname,
                    value: v,
                })
                .padding([8, 10])
                .size(12)
                .style(move |_, status| style::search_input_style(&p_in3, status)),
            row![
                text_input("Имя", &draft.name)
                    .on_input(|v| Action::AddEmployeeField {
                        field: crate::EmployeeField::Name,
                        value: v,
                    })
                    .padding([8, 10])
                    .size(12)
                    .style(move |_, status| style::search_input_style(&p_in4, status)),
                text_input("Отчество", &draft.midname)
                    .on_input(|v| Action::AddEmployeeField {
                        field: crate::EmployeeField::Midname,
                        value: v,
                    })
                    .padding([8, 10])
                    .size(12)
                    .style(move |_, status| style::search_input_style(&p_in5, status)),
            ]
            .spacing(8),
            column![
                text("Отдел")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_muted),
                selector_field(
                    pal,
                    dept_label,
                    draft.department_id.is_none(),
                    Action::OpenPicker(PickerTarget::AddEmployeeDepartment),
                ),
                text("Права администратора выдаются автоматически при выборе админ-отдела.")
                    .size(11)
                    .color(pal.text_muted),
            ]
            .spacing(5),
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
                .on_press(Action::CloseModal),
                button(
                    text("Создать")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([8, 18])
                .style(move |_, status| style::primary_button(&p_btn, can_submit, status))
                .on_press_maybe(can_submit.then_some(Action::SubmitAddEmployee)),
            ]
            .spacing(10),
        ]
        .spacing(10),
    )
}

pub(super) fn render_create_dept_modal<'a>(
    ws: &'a Workspace,
    draft: &'a crate::CreateDeptDraft,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_in = *pal;
    let p_btn = *pal;
    let p_out = *pal;
    let can_submit = !draft.name.trim().is_empty();

    let parent_label = draft
        .parent_department_id
        .and_then(|id| ws.departments.iter().find(|d| d.id == id))
        .map_or_else(|| "Корень (без родителя)".to_owned(), |d| d.name.clone());
    let head_label = draft.head_id.map_or_else(
        || "Не назначен".to_owned(),
        |id| format::resolve_user_name(&ws.users, id),
    );

    style::modal_card(
        pal,
        420.0,
        24,
        column![
            text("Новый отдел")
                .size(17)
                .font(style::font_bold())
                .color(pal.text_primary),
            text_input("Название отдела", &draft.name)
                .on_input(Action::CreateDeptNameChanged)
                .padding([9, 12])
                .size(13)
                .style(move |_, status| style::search_input_style(&p_in, status)),
            column![
                text("Родительский отдел")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_muted),
                selector_field(
                    pal,
                    parent_label,
                    draft.parent_department_id.is_none(),
                    Action::OpenPicker(PickerTarget::CreateDeptParent),
                ),
            ]
            .spacing(5),
            column![
                text("Руководитель")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_muted),
                selector_field(
                    pal,
                    head_label,
                    draft.head_id.is_none(),
                    Action::OpenPicker(PickerTarget::CreateDeptHead),
                ),
            ]
            .spacing(5),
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
                .on_press(Action::CloseModal),
                button(
                    text("Создать")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([8, 18])
                .style(move |_, status| style::primary_button(&p_btn, can_submit, status))
                .on_press_maybe(can_submit.then_some(Action::SubmitCreateDept)),
            ]
            .spacing(10),
        ]
        .spacing(12),
    )
}

pub(super) fn render_edit_dept_modal<'a>(
    ws: &'a Workspace,
    dept_id: DepartmentId,
    name: &'a str,
    parent_department_id: Option<DepartmentId>,
    head_id: Option<UserId>,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_in = *pal;
    let p_btn = *pal;
    let p_out = *pal;
    let valid = !name.trim().is_empty();

    let parent_label = parent_department_id
        .and_then(|id| ws.departments.iter().find(|d| d.id == id))
        .map_or_else(|| "Корень (без родителя)".to_owned(), |d| d.name.clone());
    let head_label = head_id.map_or_else(
        || "Не назначен".to_owned(),
        |id| format::resolve_user_name(&ws.users, id),
    );

    style::modal_card(
        pal,
        420.0,
        24,
        column![
            text("Редактирование отдела")
                .size(17)
                .font(style::font_bold())
                .color(pal.text_primary),
            text_input("Название отдела", name)
                .on_input(Action::EditDeptNameChanged)
                .padding([9, 12])
                .size(13)
                .style(move |_, status| style::search_input_style(&p_in, status)),
            column![
                text("Родительский отдел")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_muted),
                selector_field(
                    pal,
                    parent_label,
                    parent_department_id.is_none(),
                    Action::OpenPicker(PickerTarget::EditDeptParent {
                        exclude_dept_id: dept_id,
                    }),
                ),
            ]
            .spacing(5),
            column![
                text("Руководитель")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_muted),
                selector_field(
                    pal,
                    head_label,
                    head_id.is_none(),
                    Action::OpenPicker(PickerTarget::EditDeptHead),
                ),
            ]
            .spacing(5),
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
                .on_press(Action::CloseModal),
                button(
                    text("Сохранить")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([8, 18])
                .style(move |_, status| style::primary_button(&p_btn, valid, status))
                .on_press_maybe(valid.then_some(Action::SubmitEditDept)),
            ]
            .spacing(10),
        ]
        .spacing(12),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for self-service change-password modal with three eye toggles"
)]
pub(super) fn render_change_password_modal<'a>(
    draft: &'a ChangePasswordDraft,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_out = *pal;
    let p_btn = *pal;
    let p_x = *pal;
    let can_submit = !draft.submitting
        && !draft.current.is_empty()
        && draft.new_password.chars().count() >= 8
        && draft.new_password == draft.confirm_password;

    let mut content = column![
        row![
            text("Смена пароля")
                .size(17)
                .font(style::font_bold())
                .color(pal.text_primary),
            space::horizontal(),
            button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_x, status))
                .on_press(Action::CloseModal),
        ]
        .align_y(Alignment::Center),
        column![
            text("Старый пароль")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            password_field_with_eye(
                pal,
                "Введите текущий пароль",
                &draft.current,
                draft.show_current,
                PasswordField::Current,
                Action::SubmitChangePassword,
            ),
        ]
        .spacing(5),
        column![
            text("Новый пароль")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            password_field_with_eye(
                pal,
                "Минимум 8 символов",
                &draft.new_password,
                draft.show_new,
                PasswordField::New,
                Action::SubmitChangePassword,
            ),
        ]
        .spacing(5),
        column![
            text("Подтвердите новый пароль")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            password_field_with_eye(
                pal,
                "Повторите новый пароль",
                &draft.confirm_password,
                draft.show_confirm,
                PasswordField::Confirm,
                Action::SubmitChangePassword,
            ),
        ]
        .spacing(5),
    ]
    .spacing(12);

    if !draft.confirm_password.is_empty() && draft.new_password != draft.confirm_password {
        content = content.push(text("Пароли не совпадают").size(12).color(pal.danger));
    } else if !draft.new_password.is_empty() && draft.new_password.chars().count() < 8 {
        content = content.push(text("Минимум 8 символов").size(12).color(pal.warn));
    }

    if let Some(err) = &draft.error {
        let danger = pal.danger;
        content = content.push(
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

    content = content.push(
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
            .on_press(Action::CloseModal),
            button(
                text(if draft.submitting {
                    "Сохранение…"
                } else {
                    "Изменить пароль"
                })
                .size(13)
                .font(style::font_semibold())
                .color(Color::WHITE),
            )
            .padding([8, 18])
            .style(move |_, status| style::primary_button(&p_btn, can_submit, status))
            .on_press_maybe(can_submit.then_some(Action::SubmitChangePassword)),
        ]
        .spacing(10),
    );

    style::modal_card(pal, 410.0, 24, content)
}
