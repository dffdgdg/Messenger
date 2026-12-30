use super::modals::selector_field;
use iced::widget::canvas::Canvas;
use iced::widget::{button, column, container, row, space, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::ids::UserId;
use messenger_protocol::user::UserSummaryDto;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{
    Action, ColorPickerDraft, EditEmployeeDraft, PickerItemId, PickerState, PickerTarget,
    Workspace, view_chat,
};

#[expect(
    clippy::too_many_lines,
    reason = "Telegram-style searchable single/multi picker modal layered above parent dialogs"
)]
pub fn render_picker_overlay<'a>(
    ws: &'a Workspace,
    picker: &'a PickerState,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_in = *pal;
    let p_out = *pal;
    let p_save = *pal;
    let p_x = *pal;
    let filter = picker.search.trim().to_lowercase();

    let count_badge: Element<'a, Action> = if picker.multi {
        text(format!("{}", picker.selected.len()))
            .size(12)
            .font(style::font_medium())
            .color(pal.text_muted)
            .into()
    } else {
        space::horizontal().width(Length::Fixed(0.0)).into()
    };

    let mut list = column![].spacing(3).width(Length::Fill);

    match &picker.target {
        PickerTarget::CreateGroupMembers
        | PickerTarget::AddDeptMembers { .. }
        | PickerTarget::KanbanAssignee { .. }
        | PickerTarget::CreateDeptHead
        | PickerTarget::EditDeptHead
        | PickerTarget::SearchSender
        | PickerTarget::AuditActor => {
            let show_none = matches!(
                picker.target,
                PickerTarget::CreateDeptHead
                    | PickerTarget::EditDeptHead
                    | PickerTarget::KanbanAssignee { .. }
                    | PickerTarget::SearchSender
                    | PickerTarget::AuditActor
            );
            let exclude_dept = match picker.target {
                PickerTarget::AddDeptMembers { dept_id } => Some(dept_id),
                _ => None,
            };
            let exclude_self = matches!(picker.target, PickerTarget::CreateGroupMembers);

            let (none_title, none_sub) = if matches!(picker.target, PickerTarget::AuditActor) {
                if ws.audit_adv_filter.department_id.is_some() {
                    ("Любой сотрудник", "Все сотрудники выбранного отдела")
                } else {
                    ("Любой сотрудник", "Снять выбор")
                }
            } else {
                ("Не назначен", "Снять выбор")
            };
            if show_none
                && (filter.is_empty()
                    || "нет".contains(&filter)
                    || none_title.to_lowercase().contains(&filter))
            {
                let sel = picker.selected.contains(&PickerItemId::NoneOpt);
                list = list.push(picker_row(
                    pal,
                    container(icons::icon(IconKind::Close, 14.0, pal.text_muted))
                        .width(Length::Fixed(34.0))
                        .height(Length::Fixed(34.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .into(),
                    none_title.to_owned(),
                    none_sub.to_owned(),
                    sel,
                    picker.multi,
                    Action::PickerToggleItem(PickerItemId::NoneOpt),
                ));
            }

            let allowed_members = if matches!(picker.target, PickerTarget::SearchSender) {
                let target_cid = if ws.panel_search.draft_scope == crate::SearchScope::ThisChat {
                    ws.selected_chat_id
                } else {
                    ws.panel_search.draft_filters.chat_id
                };
                target_cid.and_then(|cid| crate::known_chat_members(ws, cid))
            } else {
                None
            };

            let only_dept = match picker.target {
                PickerTarget::KanbanAssignee { dept_id } => Some(dept_id),
                _ => None,
            };
            let dept_head_id = only_dept.and_then(|did| {
                ws.departments
                    .iter()
                    .find(|d| d.id == did)
                    .and_then(|d| d.head_id)
            });
            let audit_dept = if matches!(picker.target, PickerTarget::AuditActor) {
                ws.audit_adv_filter
                    .department_id
                    .and_then(|did| ws.departments.iter().find(|d| d.id == did))
            } else {
                None
            };

            let is_audit_actor = matches!(picker.target, PickerTarget::AuditActor);
            let mut users: Vec<&UserSummaryDto> = ws
                .users
                .values()
                .filter(|u| is_audit_actor || !u.is_banned)
                .filter(|u| !exclude_self || u.id != ws.user.id)
                .filter(|u| exclude_dept.is_none_or(|did| u.department_id != Some(did)))
                .filter(|u| {
                    only_dept.is_none_or(|did| {
                        u.department_id == Some(did) || dept_head_id == Some(u.id)
                    })
                })
                .filter(|u| {
                    audit_dept
                        .is_none_or(|dept| crate::types::audit_user_matches_department(u, dept))
                })
                .filter(|u| {
                    allowed_members
                        .as_ref()
                        .is_none_or(|set| set.contains(&u.id))
                })
                .collect();
            users.sort_by_key(|u| format::format_display_name(u));

            for u in users {
                let name = format::format_display_name(u);
                if !filter.is_empty()
                    && !name.to_lowercase().contains(&filter)
                    && !u.username.to_lowercase().contains(&filter)
                {
                    continue;
                }
                let mut dept_sub = u
                    .department_id
                    .and_then(|did| ws.departments.iter().find(|d| d.id == did))
                    .map_or_else(
                        || format!("@{}", u.username),
                        |d| format!("@{} · {}", u.username, d.name),
                    );
                if u.is_banned {
                    dept_sub.push_str(" · заблокирован");
                }
                let item_id = PickerItemId::User(u.id);
                let sel = picker.selected.contains(&item_id);
                list = list.push(picker_row(
                    pal,
                    view_chat::render_user_avatar_plain(ws, u.id, 34.0),
                    name,
                    dept_sub,
                    sel,
                    picker.multi,
                    Action::PickerToggleItem(item_id),
                ));
            }
        }
        PickerTarget::AddEmployeeDepartment
        | PickerTarget::EditEmployeeDepartment
        | PickerTarget::CreateDeptParent
        | PickerTarget::EditDeptParent { .. }
        | PickerTarget::SearchDepartment
        | PickerTarget::AuditDepartment => {
            let none_label = if matches!(
                picker.target,
                PickerTarget::AddEmployeeDepartment
                    | PickerTarget::EditEmployeeDepartment
                    | PickerTarget::SearchDepartment
                    | PickerTarget::AuditDepartment
            ) {
                if matches!(
                    picker.target,
                    PickerTarget::SearchDepartment | PickerTarget::AuditDepartment
                ) {
                    "Любой отдел"
                } else {
                    "Без отдела"
                }
            } else {
                "Корень (без родителя)"
            };
            let exclude_dept = match picker.target {
                PickerTarget::EditDeptParent { exclude_dept_id } => Some(exclude_dept_id),
                _ => None,
            };

            let none_sub = if matches!(picker.target, PickerTarget::AuditDepartment) {
                if ws.audit_adv_filter.actor_id.is_some() {
                    "Все отделы выбранного сотрудника"
                } else {
                    "Все отделы организации"
                }
            } else {
                "Верхний уровень"
            };
            let audit_actor = if matches!(picker.target, PickerTarget::AuditDepartment) {
                ws.audit_adv_filter
                    .actor_id
                    .and_then(|uid| ws.users.get(&uid))
            } else {
                None
            };

            if filter.is_empty() || none_label.to_lowercase().contains(&filter) {
                let sel = picker.selected.contains(&PickerItemId::NoneOpt);
                let bg = pal.pill_bg;
                list = list.push(picker_row(
                    pal,
                    container(icons::icon(IconKind::Department, 15.0, pal.text_muted))
                        .width(Length::Fixed(34.0))
                        .height(Length::Fixed(34.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(bg.into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .into(),
                    none_label.to_owned(),
                    none_sub.to_owned(),
                    sel,
                    picker.multi,
                    Action::PickerToggleItem(PickerItemId::NoneOpt),
                ));
            }

            for d in &ws.departments {
                if exclude_dept == Some(d.id) {
                    continue;
                }
                if let Some(actor) = audit_actor
                    && !crate::types::audit_department_matches_actor(d, actor)
                {
                    continue;
                }
                if !filter.is_empty() && !d.name.to_lowercase().contains(&filter) {
                    continue;
                }
                let head_sub = d.head_id.map_or_else(
                    || "Нет руководителя".to_owned(),
                    |hid| format!("Рук.: {}", format::resolve_user_name(&ws.users, hid)),
                );
                let item_id = PickerItemId::Dept(d.id);
                let sel = picker.selected.contains(&item_id);
                let bg = pal.brand_soft;
                list = list.push(picker_row(
                    pal,
                    container(icons::icon(IconKind::Department, 15.0, pal.brand))
                        .width(Length::Fixed(34.0))
                        .height(Length::Fixed(34.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(bg.into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .into(),
                    d.name.clone(),
                    head_sub,
                    sel,
                    picker.multi,
                    Action::PickerToggleItem(item_id),
                ));
            }
        }
        PickerTarget::AuditAction => {
            let none_sub = if ws.audit_filter == crate::AuditLogFilter::All {
                "Снять ограничение по действию"
            } else {
                "Все действия выбранной категории"
            };
            if filter.is_empty() || "любое".contains(&filter) {
                let sel = picker.selected.contains(&PickerItemId::NoneOpt);
                list = list.push(picker_row(
                    pal,
                    container(icons::icon(IconKind::Close, 14.0, pal.text_muted))
                        .width(Length::Fixed(34.0))
                        .height(Length::Fixed(34.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .into(),
                    "Любое действие".to_owned(),
                    none_sub.to_owned(),
                    sel,
                    picker.multi,
                    Action::PickerToggleItem(PickerItemId::NoneOpt),
                ));
            }
            for (idx, opt) in crate::types::AUDIT_ACTION_OPTIONS
                .iter()
                .enumerate()
                .filter(|(_, opt)| {
                    crate::types::audit_action_matches_category(opt.code, ws.audit_filter)
                })
            {
                if !filter.is_empty()
                    && !opt.label.to_lowercase().contains(&filter)
                    && !opt.code.to_lowercase().contains(&filter)
                    && !opt.hint.to_lowercase().contains(&filter)
                {
                    continue;
                }
                let item_id = PickerItemId::AuditAction(idx);
                let sel = picker.selected.contains(&item_id);
                let bg = pal.brand_soft;
                list = list.push(picker_row(
                    pal,
                    container(icons::icon(IconKind::Filter, 14.0, pal.brand))
                        .width(Length::Fixed(34.0))
                        .height(Length::Fixed(34.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(bg.into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        })
                        .into(),
                    opt.label.to_owned(),
                    opt.hint.to_owned(),
                    sel,
                    picker.multi,
                    Action::PickerToggleItem(item_id),
                ));
            }
        }
        PickerTarget::SearchChat => {
            if filter.is_empty() || "любой".contains(&filter) {
                let sel = picker.selected.contains(&PickerItemId::NoneOpt);
                list = list.push(picker_row(
                    pal,
                    container(icons::icon(IconKind::Chat, 15.0, pal.text_muted))
                        .width(Length::Fixed(34.0))
                        .height(Length::Fixed(34.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .into(),
                    "Любой чат".to_owned(),
                    "Искать во всех чатах".to_owned(),
                    sel,
                    picker.multi,
                    Action::PickerToggleItem(PickerItemId::NoneOpt),
                ));
            }
            let required_sender = ws.panel_search.draft_filters.sender_id;
            for c in &ws.chats {
                if ws.panel_search.draft_scope == crate::SearchScope::Chats
                    && c.chat_type == messenger_protocol::enums::ChatType::Direct
                {
                    continue;
                }
                if let Some(sid) = required_sender
                    && let Some(members) = crate::known_chat_members(ws, c.id)
                    && !members.contains(&sid)
                {
                    continue;
                }
                let title = format::format_chat_title(c, &ws.users);
                if !filter.is_empty() && !title.to_lowercase().contains(&filter) {
                    continue;
                }
                let item_id = PickerItemId::Chat(c.id);
                let sel = picker.selected.contains(&item_id);
                let sub = match c.chat_type {
                    messenger_protocol::enums::ChatType::Direct => "Личный диалог",
                    messenger_protocol::enums::ChatType::Group => "Групповой чат",
                    messenger_protocol::enums::ChatType::Department => "Чат отдела",
                    messenger_protocol::enums::ChatType::DepartmentHeads => "Руководители отделов",
                };
                list = list.push(picker_row(
                    pal,
                    view_chat::render_chat_avatar(ws, c, 34.0),
                    title,
                    sub.to_owned(),
                    sel,
                    picker.multi,
                    Action::PickerToggleItem(item_id),
                ));
            }
        }
    }

    let search_bar = stack![
        text_input("Поиск…", &picker.search)
            .on_input(Action::PickerSearchChanged)
            .padding(iced::Padding {
                top: 8.0,
                right: 10.0,
                bottom: 8.0,
                left: 32.0,
            })
            .size(13)
            .style(move |_, status| style::icon_search_input_style(&p_in, status)),
        container(icons::icon(IconKind::Search, 14.0, pal.text_muted))
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 11.0,
            })
            .align_y(Alignment::Center),
    ]
    .width(Length::Fill);

    style::modal_card(
        pal,
        396.0,
        20,
        column![
            row![
                text(picker.title.as_str())
                    .size(16)
                    .font(style::font_bold())
                    .color(pal.text_primary),
                count_badge,
                space::horizontal(),
                button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_x, status))
                    .on_press(Action::PickerClose),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            search_bar,
            container(style::styled_scroll(pal, list).height(Length::Fixed(340.0)))
                .width(Length::Fill),
            style::divider_h(pal),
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
                .on_press(Action::PickerClose),
                button(
                    text("Сохранить")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([8, 18])
                .style(move |_, status| style::primary_button(&p_save, true, status))
                .on_press(Action::PickerConfirm),
            ]
            .spacing(10),
        ]
        .spacing(12),
    )
}

fn picker_row<'a>(
    pal: &Palette,
    avatar: Element<'a, Action>,
    title: String,
    subtitle: String,
    selected: bool,
    multi: bool,
    on_press: Action,
) -> Element<'a, Action> {
    let p_row = *pal;
    let brand = pal.brand;
    let border_col = if selected { brand } else { pal.border_strong };
    let indicator: Element<'a, Action> = container(if selected {
        icons::icon(
            IconKind::Check,
            11.0,
            if multi { Color::WHITE } else { brand },
        )
    } else {
        space::horizontal().width(Length::Fixed(0.0)).into()
    })
    .width(Length::Fixed(20.0))
    .height(Length::Fixed(20.0))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(
            if selected && multi {
                brand
            } else {
                Color::TRANSPARENT
            }
            .into(),
        ),
        border: Border {
            radius: border::Radius::from(if multi { 6.0 } else { 999.0 }),
            width: 1.5,
            color: border_col,
        },
        ..Default::default()
    })
    .into();

    button(
        row![
            avatar,
            column![
                container(
                    text(title)
                        .size(13)
                        .font(style::font_semibold())
                        .wrapping(text::Wrapping::None)
                        .color(pal.text_primary),
                )
                .width(Length::Fill)
                .clip(true),
                container(
                    text(subtitle)
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .color(pal.text_muted),
                )
                .width(Length::Fill)
                .clip(true),
            ]
            .spacing(1)
            .width(Length::Fill),
            indicator,
        ]
        .spacing(10)
        .width(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 10])
    .style(move |_, status| style::picker_row_style(&p_row, selected, status))
    .on_press(on_press)
    .into()
}

pub(super) fn render_reset_password_modal<'a>(
    user_id: UserId,
    label: &'a str,
    new_password: &'a str,
    show_password: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_in = *pal;
    let p_eye = *pal;
    let p_btn = *pal;
    let p_out = *pal;
    let valid = new_password.len() >= 8;
    style::modal_card(
        pal,
        380.0,
        24,
        column![
            text(format!("Сброс пароля: {label}"))
                .size(16)
                .font(style::font_bold())
                .color(pal.text_primary),
            stack![
                text_input("Новый пароль (мин. 8 символов)", new_password)
                    .secure(!show_password)
                    .on_input(Action::ResetPasswordInputChanged)
                    .padding(iced::Padding {
                        top: 9.0,
                        right: 38.0,
                        bottom: 9.0,
                        left: 12.0,
                    })
                    .size(13)
                    .style(move |_, status| style::search_input_style(&p_in, status)),
                container(
                    button(icons::icon(
                        if show_password {
                            IconKind::EyeOff
                        } else {
                            IconKind::Eye
                        },
                        15.0,
                        pal.text_muted,
                    ))
                    .padding(5)
                    .style(move |_, status| style::ghost_button_style(&p_eye, status))
                    .on_press(Action::ToggleResetPasswordVisible),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 5.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .align_x(Alignment::End)
                .align_y(Alignment::Center),
            ],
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
                    text("Сбросить")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([8, 18])
                .style(move |_, status| style::primary_button(&p_btn, valid, status))
                .on_press_maybe(valid.then_some(Action::SubmitResetPassword(user_id))),
            ]
            .spacing(10),
        ]
        .spacing(14),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Edit Employee admin modal with department picker and quick actions"
)]
pub(super) fn render_edit_employee_modal<'a>(
    ws: &'a Workspace,
    draft: &'a EditEmployeeDraft,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_in1 = *pal;
    let p_in2 = *pal;
    let p_in3 = *pal;
    let p_out = *pal;
    let p_btn = *pal;
    let p_x = *pal;
    let p_pw = *pal;
    let p_msg = *pal;
    let p_block = *pal;

    let user_opt = ws.users.get(&draft.user_id);
    let is_self = draft.user_id == ws.user.id;
    let is_banned = user_opt.is_some_and(|u| u.is_banned);
    let is_admin = user_opt.is_some_and(|u| u.roles.is_admin);
    let is_head = user_opt.is_some_and(|u| u.roles.is_department_head);
    let dept_label = draft
        .department_id
        .and_then(|id| ws.departments.iter().find(|d| d.id == id))
        .map_or_else(
            || "Без отдела".to_owned(),
            |d| {
                if d.is_admin_department {
                    format!("{} (админ-отдел)", d.name)
                } else {
                    d.name.clone()
                }
            },
        );

    let mut badges = row![
        text(format!("@{}", draft.username))
            .size(12)
            .color(pal.text_muted),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if is_admin {
        badges = badges.push(style::pill_badge(
            "Админ".to_owned(),
            pal.brand_soft,
            pal.brand_text,
        ));
    }
    if is_head {
        badges = badges.push(style::pill_badge(
            "Рук. отдела".to_owned(),
            Color::from_rgba(0.086, 0.639, 0.29, 0.14),
            pal.ok,
        ));
    }
    if is_banned {
        badges = badges.push(style::pill_badge(
            "Блок".to_owned(),
            Color::from_rgba(0.86, 0.15, 0.15, 0.14),
            pal.danger,
        ));
    }

    let mut quick_row = row![
        button(
            row![
                icons::icon(IconKind::Lock, 13.0, pal.text_secondary),
                text("Сбросить пароль").size(12).color(pal.text_primary),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .style(move |_, status| style::outline_button(&p_pw, status))
        .on_press(Action::OpenResetPasswordModal {
            user_id: draft.user_id,
            label: user_opt.map_or_else(|| draft.username.clone(), format::format_display_name),
        }),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    if !is_self {
        quick_row = quick_row.push(
            button(
                row![
                    icons::icon(IconKind::Chat, 13.0, pal.text_secondary),
                    text("Написать").size(12).color(pal.text_primary),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([6, 10])
            .style(move |_, status| style::outline_button(&p_msg, status))
            .on_press(Action::StartDirectWith(draft.user_id)),
        );
        quick_row = quick_row.push(
            button(
                text(if is_banned {
                    "Разблокировать"
                } else {
                    "Заблокировать"
                })
                .size(12)
                .color(if is_banned { pal.ok } else { pal.danger }),
            )
            .padding([6, 10])
            .style(move |_, status| style::outline_button(&p_block, status))
            .on_press(Action::AdminToggleBan {
                user_id: draft.user_id,
                banned: !is_banned,
            }),
        );
    }

    style::modal_card(
        pal,
        440.0,
        24,
        column![
            row![
                column![
                    text("Редактирование сотрудника")
                        .size(17)
                        .font(style::font_bold())
                        .color(pal.text_primary),
                    badges,
                ]
                .spacing(3),
                space::horizontal(),
                button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_x, status))
                    .on_press(Action::CloseModal),
            ]
            .align_y(Alignment::Start),
            text_input("Фамилия", &draft.surname)
                .on_input(|v| Action::EditEmployeeField {
                    field: crate::EmployeeField::Surname,
                    value: v,
                })
                .padding([8, 10])
                .size(12)
                .style(move |_, status| style::search_input_style(&p_in1, status)),
            row![
                text_input("Имя", &draft.name)
                    .on_input(|v| Action::EditEmployeeField {
                        field: crate::EmployeeField::Name,
                        value: v,
                    })
                    .padding([8, 10])
                    .size(12)
                    .style(move |_, status| style::search_input_style(&p_in2, status)),
                text_input("Отчество", &draft.midname)
                    .on_input(|v| Action::EditEmployeeField {
                        field: crate::EmployeeField::Midname,
                        value: v,
                    })
                    .padding([8, 10])
                    .size(12)
                    .style(move |_, status| style::search_input_style(&p_in3, status)),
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
                    Action::OpenPicker(PickerTarget::EditEmployeeDepartment),
                ),
                text("Права администратора определяются принадлежностью к админ-отделу.")
                    .size(11)
                    .color(pal.text_muted),
            ]
            .spacing(5),
            style::divider_h(pal),
            quick_row,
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
                .style(move |_, status| style::primary_button(&p_btn, true, status))
                .on_press(Action::SubmitEditEmployee),
            ]
            .spacing(10),
        ]
        .spacing(12),
    )
}

#[expect(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "Iced Telegram-style HSL/RGB/Hex custom accent color picker modal"
)]
pub(super) fn render_color_picker_modal<'a>(
    draft: &'a ColorPickerDraft,
    pal: &Palette,
) -> Element<'a, Action> {
    let rgb = draft.current_rgb();
    let preview_col = Color::from_rgb8(rgb.0, rgb.1, rgb.2);
    let p_hex = *pal;
    let p_out = *pal;
    let p_save = *pal;
    let p_x = *pal;

    let spectrum = container(
        Canvas::new(icons::SpectrumPicker {
            hue: draft.hue,
            sat: draft.sat,
            lightness: draft.lightness,
            on_pick: Action::ColorPickerHsChanged,
        })
        .width(Length::Fixed(248.0))
        .height(Length::Fixed(196.0)),
    )
    .clip(true)
    .style(|_| container::Style {
        border: Border {
            radius: border::Radius::from(8.0),
            width: 1.0,
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.20),
        },
        ..Default::default()
    });

    let slider = container(
        Canvas::new(icons::LightnessPicker {
            hue: draft.hue,
            sat: draft.sat,
            lightness: draft.lightness,
            on_pick: Action::ColorPickerLightnessChanged,
        })
        .width(Length::Fixed(248.0))
        .height(Length::Fixed(20.0)),
    )
    .clip(true);

    let kv = |label: &'static str, val: String, unit: &'static str| {
        row![
            text(label)
                .size(11)
                .color(pal.text_muted)
                .width(Length::Fixed(14.0)),
            text(val)
                .size(12)
                .font(style::font_medium())
                .color(pal.text_primary)
                .width(Length::Fixed(34.0)),
            text(unit).size(11).color(pal.text_muted),
        ]
        .spacing(4)
        .align_y(Alignment::Center)
    };

    let side_panel = column![
        container(space::horizontal())
            .width(Length::Fill)
            .height(Length::Fixed(64.0))
            .style(move |_| container::Style {
                background: Some(preview_col.into()),
                border: Border {
                    radius: border::Radius::from(8.0),
                    width: 1.0,
                    color: Color::from_rgba(0.0, 0.0, 0.0, 0.16),
                },
                ..Default::default()
            }),
        kv("H", format!("{}", draft.hue.round() as i32), "°"),
        kv("S", format!("{}", (draft.sat * 100.0).round() as i32), "%"),
        kv(
            "L",
            format!("{}", (draft.lightness * 100.0).round() as i32),
            "%",
        ),
        style::divider_h(pal),
        kv("R", rgb.0.to_string(), ""),
        kv("G", rgb.1.to_string(), ""),
        kv("B", rgb.2.to_string(), ""),
        row![
            text("#").size(12).color(pal.text_muted),
            text_input("2563eb", &draft.hex)
                .on_input(Action::ColorPickerHexChanged)
                .padding([4, 6])
                .size(12)
                .style(move |_, status| style::search_input_style(&p_hex, status)),
        ]
        .spacing(4)
        .align_y(Alignment::Center),
    ]
    .spacing(5)
    .width(Length::Fixed(108.0));

    style::modal_card(
        pal,
        420.0,
        22,
        column![
            row![
                text("Выберите акцентный цвет")
                    .size(16)
                    .font(style::font_bold())
                    .color(pal.text_primary),
                space::horizontal(),
                button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_x, status))
                    .on_press(Action::CloseModal),
            ]
            .align_y(Alignment::Center),
            row![column![spectrum, slider].spacing(10), side_panel,]
                .spacing(14)
                .align_y(Alignment::Start),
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
                .style(move |_, status| style::primary_button(&p_save, true, status))
                .on_press(Action::SaveColorPicker),
            ]
            .spacing(10),
        ]
        .spacing(14),
    )
}

pub(super) fn render_forward_modal<'a>(
    ws: &'a Workspace,
    preview: &'a str,
    comment: &'a str,
    search: &'a str,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let p_in = *pal;
    let p_srch = *pal;
    let filter = search.trim().to_lowercase();
    let mut chat_list = column![].spacing(4);
    for chat in &ws.chats {
        let title = format::format_chat_title(chat, &ws.users);
        if !filter.is_empty() && !title.to_lowercase().contains(&filter) {
            continue;
        }
        let p_row = *pal;
        chat_list = chat_list.push(
            button(
                row![
                    view_chat::render_chat_avatar(ws, chat, 34.0),
                    container(
                        text(title)
                            .size(13)
                            .font(style::font_medium())
                            .wrapping(text::Wrapping::None)
                            .color(pal.text_primary),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    icons::icon(IconKind::Forward, 14.0, pal.brand_text),
                ]
                .spacing(10)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(move |_, status| style::ghost_button_style(&p_row, status))
            .on_press(Action::ForwardToChat(chat.id)),
        );
    }

    let search_bar = stack![
        text_input("Поиск чата…", search)
            .on_input(Action::ForwardSearchChanged)
            .padding(iced::Padding {
                top: 7.0,
                right: 10.0,
                bottom: 7.0,
                left: 30.0,
            })
            .size(12)
            .style(move |_, status| style::icon_search_input_style(&p_srch, status)),
        container(icons::icon(IconKind::Search, 14.0, pal.text_muted))
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 10.0,
            })
            .align_y(Alignment::Center),
    ]
    .width(Length::Fill);

    style::modal_card(
        pal,
        420.0,
        22,
        column![
            row![
                text("Переслать сообщение")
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
            style::soft_card(
                pal,
                10.0,
                10,
                text(if preview.is_empty() {
                    "Вложение / опрос"
                } else {
                    preview
                })
                .size(12)
                .color(pal.text_secondary),
            ),
            text_input("Комментарий (необязательно)", comment)
                .on_input(Action::ForwardCommentChanged)
                .padding([8, 10])
                .size(12)
                .style(move |_, status| style::search_input_style(&p_in, status)),
            search_bar,
            container(style::styled_scroll(pal, chat_list).height(Length::Fixed(240.0)))
                .width(Length::Fill),
        ]
        .spacing(10),
    )
}
