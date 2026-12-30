use iced::widget::{button, column, container, row, space, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::department::DepartmentDto;
use messenger_protocol::user::UserSummaryDto;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, AdminSection, PickerTarget, ResizePanel, Workspace, view_chat};

/// **Администрирование** with resizable + compact collapsible sub-sidebar, clean employees & tree depts.
#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for resizable Admin sub-sidebar and active section"
)]
pub fn render_admin_page<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    if !ws.user.roles.is_admin {
        return container(
            text("Недостаточно прав")
                .size(16)
                .font(style::font_semibold())
                .color(pal.danger),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into();
    }

    let p_s1 = *pal;
    let p_s2 = *pal;
    let p_s3 = *pal;
    let p_menu = *pal;
    let emp_active = ws.admin_section == AdminSection::Employees;
    let dept_active = ws.admin_section == AdminSection::Departments;
    let audit_active = ws.admin_section == AdminSection::AuditLog;

    let admin_compact = ws.admin_sidebar_collapsed || ws.window_width < 760.0;
    let sub_sidebar: Element<'a, Action> = if admin_compact {
        container(
            column![
                button(icons::icon(IconKind::Menu, 18.0, pal.text_secondary))
                    .padding(8)
                    .style(move |_, status| style::ghost_button_style(&p_menu, status))
                    .on_press(Action::ToggleAdminSidebarCollapsed),
                space::vertical().height(Length::Fixed(8.0)),
                button(icons::icon_state(
                    IconKind::Group,
                    18.0,
                    if emp_active {
                        pal.brand_text
                    } else {
                        pal.text_secondary
                    },
                    emp_active,
                ))
                .padding(10)
                .style(move |_, status| style::subnav_style(&p_s1, emp_active, status))
                .on_press(Action::SwitchAdminSection(AdminSection::Employees)),
                button(icons::icon_state(
                    IconKind::Department,
                    18.0,
                    if dept_active {
                        pal.brand_text
                    } else {
                        pal.text_secondary
                    },
                    dept_active,
                ))
                .padding(10)
                .style(move |_, status| style::subnav_style(&p_s2, dept_active, status))
                .on_press(Action::SwitchAdminSection(AdminSection::Departments)),
                button(icons::icon_state(
                    IconKind::File,
                    18.0,
                    if audit_active {
                        pal.brand_text
                    } else {
                        pal.text_secondary
                    },
                    audit_active,
                ))
                .padding(10)
                .style(move |_, status| style::subnav_style(&p_s3, audit_active, status))
                .on_press(Action::SwitchAdminSection(AdminSection::AuditLog)),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .width(Length::Fixed(64.0))
        .height(Length::Fill)
        .padding([16, 6])
        .style({
            let bg = pal.surface_alt;
            move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius {
                        top_left: 13.0,
                        bottom_left: 13.0,
                        top_right: 0.0,
                        bottom_right: 0.0,
                    },
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .into()
    } else {
        container(
            column![
                row![
                    column![
                        text("Администрирование")
                            .size(16)
                            .font(style::font_bold())
                            .color(pal.text_primary),
                        text("Управление системой").size(11).color(pal.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    button(icons::icon(IconKind::Menu, 16.0, pal.text_secondary))
                        .padding(6)
                        .style(move |_, status| style::ghost_button_style(&p_menu, status))
                        .on_press(Action::ToggleAdminSidebarCollapsed),
                ]
                .align_y(Alignment::Center),
                space::vertical().height(Length::Fixed(8.0)),
                text("РАЗДЕЛЫ")
                    .size(10)
                    .font(style::font_semibold())
                    .color(pal.text_muted),
                button(
                    row![
                        icons::icon_state(
                            IconKind::Group,
                            16.0,
                            if emp_active {
                                pal.brand_text
                            } else {
                                pal.text_secondary
                            },
                            emp_active,
                        ),
                        text("Сотрудники").size(13).font(if emp_active {
                            style::font_semibold()
                        } else {
                            style::font_medium()
                        }),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([9, 12])
                .style(move |_, status| style::subnav_style(&p_s1, emp_active, status))
                .on_press(Action::SwitchAdminSection(AdminSection::Employees)),
                button(
                    row![
                        icons::icon_state(
                            IconKind::Department,
                            16.0,
                            if dept_active {
                                pal.brand_text
                            } else {
                                pal.text_secondary
                            },
                            dept_active,
                        ),
                        text("Отделы").size(13).font(if dept_active {
                            style::font_semibold()
                        } else {
                            style::font_medium()
                        }),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([9, 12])
                .style(move |_, status| style::subnav_style(&p_s2, dept_active, status))
                .on_press(Action::SwitchAdminSection(AdminSection::Departments)),
                button(
                    row![
                        icons::icon_state(
                            IconKind::File,
                            16.0,
                            if audit_active {
                                pal.brand_text
                            } else {
                                pal.text_secondary
                            },
                            audit_active,
                        ),
                        text("Журнал аудита").size(13).font(if audit_active {
                            style::font_semibold()
                        } else {
                            style::font_medium()
                        }),
                    ]
                    .spacing(10)
                    .align_y(Alignment::Center),
                )
                .width(Length::Fill)
                .padding([9, 12])
                .style(move |_, status| style::subnav_style(&p_s3, audit_active, status))
                .on_press(Action::SwitchAdminSection(AdminSection::AuditLog)),
            ]
            .spacing(8),
        )
        .width(Length::Fixed(ws.admin_sidebar_width))
        .height(Length::Fill)
        .padding([18, 12])
        .style({
            let bg = pal.surface_alt;
            move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius {
                        top_left: 13.0,
                        bottom_left: 13.0,
                        top_right: 0.0,
                        bottom_right: 0.0,
                    },
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .into()
    };

    let splitter = style::resize_splitter(
        pal,
        ws.resizing_panel == Some(ResizePanel::AdminSidebar),
        Action::StartResize(ResizePanel::AdminSidebar),
    );
    let right = match ws.admin_section {
        AdminSection::Employees => render_admin_employees(ws, pal),
        AdminSection::Departments => render_admin_departments(ws, pal),
        AdminSection::AuditLog => render_admin_audit_log(ws, pal),
    };

    row![sub_sidebar, splitter, right]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for minimalist Admin employees directory"
)]
fn render_admin_employees<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let p_in = *pal;
    let p_btn = *pal;
    let p_ghost = *pal;

    let toolbar = style::surface_card(
        pal,
        12.0,
        10,
        row![
            stack![
                text_input("Поиск...", &ws.admin_search_query)
                    .on_input(Action::AdminSearchChanged)
                    .padding(iced::Padding {
                        top: 7.0,
                        right: 12.0,
                        bottom: 7.0,
                        left: 32.0,
                    })
                    .size(12)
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
            .width(Length::Fill),
            button(icons::icon(IconKind::Refresh, 16.0, pal.text_secondary))
                .padding(8)
                .style(move |_, status| style::ghost_button_style(&p_ghost, status))
                .on_press(Action::RefreshAll),
            button(
                row![
                    icons::icon(IconKind::Plus, 14.0, Color::WHITE),
                    text("Добавить")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 16])
            .style(move |_, status| style::primary_button(&p_btn, true, status))
            .on_press(Action::OpenAddEmployeeModal),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );

    let filter = ws.admin_search_query.trim().to_lowercase();
    let matches_filter = |u: &&UserSummaryDto| {
        filter.is_empty()
            || format::format_display_name(u)
                .to_lowercase()
                .contains(&filter)
            || u.username.to_lowercase().contains(&filter)
    };

    let mut groups = column![].spacing(14).width(Length::Fill);
    for dept in &ws.departments {
        let mut users: Vec<&UserSummaryDto> = ws
            .users
            .values()
            .filter(|u| u.department_id == Some(dept.id))
            .filter(matches_filter)
            .collect();
        if users.is_empty() {
            continue;
        }
        users.sort_by_key(|u| format::format_display_name(u));
        groups = groups.push(render_admin_dept_group(ws, &dept.name, &users, pal));
    }

    let mut unassigned: Vec<&UserSummaryDto> = ws
        .users
        .values()
        .filter(|u| u.department_id.is_none())
        .filter(matches_filter)
        .collect();
    if !unassigned.is_empty() {
        unassigned.sort_by_key(|u| format::format_display_name(u));
        groups = groups.push(render_admin_dept_group(ws, "Без отдела", &unassigned, pal));
    }

    let content = column![
        column![
            text("Сотрудники")
                .size(24)
                .font(style::font_bold())
                .color(pal.text_primary),
            text("Управление учётными записями")
                .size(12)
                .color(pal.text_muted),
        ]
        .spacing(2),
        toolbar,
        style::surface_card(pal, 14.0, 16, groups),
    ]
    .spacing(14)
    .width(Length::Fill);

    style::styled_scroll(
        pal,
        container(content).padding([24, 24]).width(Length::Fill),
    )
    .height(Length::Fill)
    .width(Length::Fill)
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for grouped admin employee department card"
)]
fn render_admin_dept_group<'a>(
    ws: &'a Workspace,
    title: &str,
    users: &[&'a UserSummaryDto],
    pal: &Palette,
) -> Element<'a, Action> {
    let mut card = column![
        row![
            container(icons::icon(IconKind::Department, 15.0, pal.brand))
                .padding(6)
                .style({
                    let bg = pal.brand_soft;
                    move |_| container::Style {
                        background: Some(bg.into()),
                        border: Border {
                            radius: border::Radius::from(7.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }
                }),
            text(title.to_owned())
                .size(15)
                .font(style::font_semibold())
                .color(pal.text_primary),
            style::pill_badge(users.len().to_string(), pal.pill_bg, pal.text_secondary),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
        style::divider_h(pal),
    ]
    .spacing(4)
    .width(Length::Fill);

    for (idx, u) in users.iter().enumerate() {
        if idx > 0 {
            card = card.push(style::divider_h(pal));
        }
        let is_self = u.id == ws.user.id;
        let p_row = *pal;
        let p_msg = *pal;
        let p_pw = *pal;
        let p_ban = *pal;
        let mut r = row![
            view_chat::render_user_avatar_plain(ws, u.id, 38.0),
            column![
                row![
                    text(format::format_display_name(u))
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    if u.roles.is_admin {
                        style::pill_badge("Админ".to_owned(), pal.brand_soft, pal.brand_text)
                    } else {
                        text("").size(1).into()
                    },
                    if u.roles.is_department_head {
                        style::pill_badge(
                            "Рук. отдела".to_owned(),
                            Color::from_rgba(0.086, 0.639, 0.29, 0.14),
                            pal.ok,
                        )
                    } else {
                        text("").size(1).into()
                    },
                    if u.is_banned {
                        style::pill_badge(
                            "Блок".to_owned(),
                            Color::from_rgba(0.86, 0.15, 0.15, 0.14),
                            pal.danger,
                        )
                    } else {
                        text("").size(1).into()
                    },
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text(format!("@{}", u.username))
                    .size(11)
                    .color(pal.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill)
        .align_y(Alignment::Center);

        if !is_self {
            r = r.push(
                button(icons::icon(IconKind::Chat, 14.0, pal.text_secondary))
                    .padding(6)
                    .style(move |_, status| style::ghost_button_style(&p_msg, status))
                    .on_press(Action::StartDirectWith(u.id)),
            );
            r = r.push(
                button(icons::icon(
                    IconKind::Trash,
                    14.0,
                    if u.is_banned { pal.ok } else { pal.danger },
                ))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_ban, status))
                .on_press(Action::AdminToggleBan {
                    user_id: u.id,
                    banned: !u.is_banned,
                }),
            );
        }
        r = r.push(
            button(icons::icon(IconKind::Lock, 14.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_pw, status))
                .on_press(Action::OpenResetPasswordModal {
                    user_id: u.id,
                    label: format::format_display_name(u),
                }),
        );
        card = card.push(
            button(r)
                .width(Length::Fill)
                .padding([6, 6])
                .style(move |_, status| style::ghost_button_style(&p_row, status))
                .on_press(Action::OpenEditEmployeeModal(u.id)),
        );
    }

    card.into()
}

/// **Админ → Отделы** hierarchical tree matching screenshot (`parent_department_id`).
fn render_admin_departments<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let p_in = *pal;
    let p_ref = *pal;
    let p_btn = *pal;

    let toolbar = style::surface_card(
        pal,
        12.0,
        10,
        row![
            stack![
                text_input("Поиск...", &ws.admin_dept_search_query)
                    .on_input(Action::AdminDeptSearchChanged)
                    .padding(iced::Padding {
                        top: 7.0,
                        right: 12.0,
                        bottom: 7.0,
                        left: 32.0,
                    })
                    .size(12)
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
            .width(Length::Fill),
            button(icons::icon(IconKind::Refresh, 16.0, pal.text_secondary))
                .padding(8)
                .style(move |_, status| style::ghost_button_style(&p_ref, status))
                .on_press(Action::RefreshAll),
            button(
                container(icons::icon(IconKind::Plus, 15.0, Color::WHITE))
                    .width(Length::Fixed(18.0))
                    .height(Length::Fixed(18.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
            )
            .padding([8, 12])
            .style(move |_, status| style::primary_button(&p_btn, true, status))
            .on_press(Action::OpenCreateDeptModal),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    );

    let filter = ws.admin_dept_search_query.trim().to_lowercase();
    let mut tree = column![].spacing(8).width(Length::Fill);

    if filter.is_empty() {
        let roots: Vec<&DepartmentDto> = ws
            .departments
            .iter()
            .filter(|d| d.parent_department_id.is_none())
            .collect();
        for root in roots {
            tree = tree.push(render_dept_tree_node(ws, root, 0, pal));
        }
    } else {
        for dept in &ws.departments {
            if dept.name.to_lowercase().contains(&filter) {
                tree = tree.push(render_dept_tree_node(ws, dept, 0, pal));
            }
        }
    }

    let body = column![
        column![
            text("Отделы")
                .size(24)
                .font(style::font_bold())
                .color(pal.text_primary),
            text("Структура отделов организации")
                .size(12)
                .color(pal.text_muted),
        ]
        .spacing(2),
        toolbar,
        style::surface_card(pal, 14.0, 14, tree),
    ]
    .spacing(14)
    .width(Length::Fill);

    style::styled_scroll(pal, container(body).padding([24, 24]).width(Length::Fill))
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

fn audit_action_badge<'a>(action: &str, pal: &Palette) -> Element<'a, Action> {
    let (label, bg, fg) = match action {
        "user.create" => ("Создание", pal.brand_soft, pal.brand_text),
        "user.update" => ("Профиль", pal.surface_hover, pal.text_secondary),
        "user.ban" => (
            "Бан",
            Color::from_rgba(pal.danger.r, pal.danger.g, pal.danger.b, 0.16),
            pal.danger,
        ),
        "user.unban" => (
            "Разбан",
            Color::from_rgba(pal.ok.r, pal.ok.g, pal.ok.b, 0.16),
            pal.ok,
        ),
        "user.role" => ("Роль", pal.brand_soft, pal.brand_text),
        "user.reset_password" => (
            "Пароль",
            Color::from_rgba(pal.warn.r, pal.warn.g, pal.warn.b, 0.18),
            pal.warn,
        ),
        "department.create" => ("Отдел +", pal.brand_soft, pal.brand_text),
        "department.update" => ("Отдел", pal.surface_hover, pal.text_secondary),
        "department.delete" => (
            "Удаление",
            Color::from_rgba(pal.danger.r, pal.danger.g, pal.danger.b, 0.16),
            pal.danger,
        ),
        "department.member_add" => (
            "Участник +",
            Color::from_rgba(pal.ok.r, pal.ok.g, pal.ok.b, 0.16),
            pal.ok,
        ),
        "department.member_remove" => (
            "Участник −",
            Color::from_rgba(pal.warn.r, pal.warn.g, pal.warn.b, 0.18),
            pal.warn,
        ),
        "kanban.settings" => (
            "Канбан правила",
            Color::from_rgba(pal.warn.r, pal.warn.g, pal.warn.b, 0.18),
            pal.warn,
        ),
        "kanban.create" => ("Задача +", pal.brand_soft, pal.brand_text),
        "kanban.update" => ("Задача", pal.surface_hover, pal.text_secondary),
        "kanban.move" => ("Перенос", pal.brand_soft, pal.brand_text),
        "kanban.archive" => (
            "В архив",
            Color::from_rgba(pal.warn.r, pal.warn.g, pal.warn.b, 0.18),
            pal.warn,
        ),
        "kanban.unarchive" => (
            "Из архива",
            Color::from_rgba(pal.ok.r, pal.ok.g, pal.ok.b, 0.16),
            pal.ok,
        ),
        "kanban.delete" => (
            "Задача −",
            Color::from_rgba(pal.danger.r, pal.danger.g, pal.danger.b, 0.16),
            pal.danger,
        ),
        _ => ("Событие", pal.surface_hover, pal.text_secondary),
    };
    let p_b = *pal;
    let code = action.to_owned();
    button(style::pill_badge(label.to_owned(), bg, fg))
        .padding(0)
        .style(move |_, status| style::ghost_button_style(&p_b, status))
        .on_press(Action::AuditFilterSelectEvent(code))
        .into()
}

fn removable_filter_chip<'a>(
    pal: &Palette,
    label: String,
    field: crate::types::AuditFilterField,
) -> Element<'a, Action> {
    let p = *pal;
    button(
        row![
            text(label)
                .size(11)
                .font(style::font_medium())
                .color(pal.brand_text),
            icons::icon(IconKind::Close, 10.0, pal.brand_text),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([3, 8])
    .style(move |_, status| button::Style {
        background: Some(
            if matches!(status, button::Status::Hovered) {
                p.surface_hover
            } else {
                p.brand_soft
            }
            .into(),
        ),
        border: Border {
            radius: border::Radius::from(999.0),
            width: 1.0,
            color: p.brand,
        },
        ..Default::default()
    })
    .on_press(Action::AuditFilterRemove(field))
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "renders collapsible multi-facet audit log filter panel with pickers and date presets"
)]
fn render_audit_adv_panel<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let af = &ws.audit_adv_filter;
    let p_q = *pal;
    let p_tid = *pal;
    let p_from = *pal;
    let p_to = *pal;
    let p_actor = *pal;
    let p_dept = *pal;
    let p_act = *pal;
    let p_apply = *pal;
    let p_reset = *pal;

    let actor_label = af.actor_id.and_then(|uid| ws.users.get(&uid)).map_or_else(
        || {
            if af.department_id.is_some() {
                "Любой в отделе".to_owned()
            } else {
                "Любой сотрудник".to_owned()
            }
        },
        format::format_display_name,
    );
    let dept_label = af
        .department_id
        .and_then(|did| ws.departments.iter().find(|d| d.id == did))
        .map_or_else(
            || {
                if af.actor_id.is_some() {
                    "Все отделы сотрудника".to_owned()
                } else {
                    "Любой отдел".to_owned()
                }
            },
            |d| d.name.clone(),
        );
    let action_label = af.action.as_deref().map_or_else(
        || {
            if ws.audit_filter == crate::AuditLogFilter::All {
                "Любое действие".to_owned()
            } else {
                "Любое в категории".to_owned()
            }
        },
        |code| crate::types::audit_action_label(code).to_owned(),
    );
    let target_id_caption = match ws.audit_filter {
        crate::AuditLogFilter::All => "ID объекта",
        crate::AuditLogFilter::Users => "ID сотрудника",
        crate::AuditLogFilter::Departments => "ID отдела",
        crate::AuditLogFilter::Kanban => "ID задачи",
    };

    let picker_field = |caption: &'static str,
                        label: String,
                        active: bool,
                        target: PickerTarget,
                        p_sel: Palette|
     -> Element<'a, Action> {
        column![
            text(caption)
                .size(11)
                .font(style::font_medium())
                .color(pal.text_secondary),
            button(
                row![
                    container(text(label).size(12).wrapping(text::Wrapping::None).color(
                        if active {
                            pal.text_primary
                        } else {
                            pal.text_muted
                        }
                    ),)
                    .width(Length::Fill)
                    .clip(true),
                    icons::icon(IconKind::ChevronDown, 13.0, pal.text_muted),
                ]
                .spacing(6)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(move |_, status| style::selector_field_style(&p_sel, status))
            .on_press(Action::OpenPicker(target)),
        ]
        .spacing(4)
        .width(Length::Fill)
        .into()
    };

    let preset_btn = |label: &'static str, days: Option<u32>| -> Element<'a, Action> {
        let p_pr = *pal;
        button(
            text(label)
                .size(11)
                .font(style::font_medium())
                .color(pal.text_secondary),
        )
        .padding([4, 9])
        .style(move |_, status| style::outline_button(&p_pr, status))
        .on_press(Action::AuditFilterPresetDays(days))
        .into()
    };

    let mut panel = column![
        row![
            column![
                text("Поиск по тексту")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                text_input("Описание, @username или код действия…", &af.query)
                    .on_input(Action::AuditFilterQueryChanged)
                    .on_submit(Action::AuditFilterApply)
                    .padding([7, 10])
                    .size(12)
                    .style(move |_, status| style::login_input_style(&p_q, status)),
            ]
            .spacing(4)
            .width(Length::FillPortion(3)),
            column![
                text(target_id_caption)
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                text_input("#ID", &af.target_id_input)
                    .on_input(Action::AuditFilterTargetIdChanged)
                    .on_submit(Action::AuditFilterApply)
                    .padding([7, 10])
                    .size(12)
                    .style(move |_, status| style::login_input_style(&p_tid, status)),
            ]
            .spacing(4)
            .width(Length::FillPortion(1)),
        ]
        .spacing(10)
        .width(Length::Fill),
        row![
            picker_field(
                "Сотрудник (кто выполнил)",
                actor_label,
                af.actor_id.is_some(),
                PickerTarget::AuditActor,
                p_actor,
            ),
            picker_field(
                "Отдел",
                dept_label,
                af.department_id.is_some(),
                PickerTarget::AuditDepartment,
                p_dept,
            ),
            picker_field(
                "Действие",
                action_label,
                af.action.is_some(),
                PickerTarget::AuditAction,
                p_act,
            ),
        ]
        .spacing(10)
        .width(Length::Fill),
        row![
            column![
                text("С даты")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                text_input("ДД.ММ.ГГГГ", &af.date_from_input)
                    .on_input(Action::AuditFilterDateFromChanged)
                    .on_submit(Action::AuditFilterApply)
                    .padding([6, 9])
                    .size(12)
                    .style(move |_, status| style::login_input_style(&p_from, status)),
            ]
            .spacing(4)
            .width(Length::Fixed(128.0)),
            column![
                text("По дату")
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                text_input("ДД.ММ.ГГГГ", &af.date_to_input)
                    .on_input(Action::AuditFilterDateToChanged)
                    .on_submit(Action::AuditFilterApply)
                    .padding([6, 9])
                    .size(12)
                    .style(move |_, status| style::login_input_style(&p_to, status)),
            ]
            .spacing(4)
            .width(Length::Fixed(128.0)),
            row![
                preset_btn("Сегодня", Some(0)),
                preset_btn("7 дн.", Some(7)),
                preset_btn("30 дн.", Some(30)),
                preset_btn("Всё", None),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            space::horizontal(),
            button(
                text("Сбросить")
                    .size(12)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
            )
            .padding([6, 12])
            .style(move |_, status| style::outline_button(&p_reset, status))
            .on_press(Action::AuditFilterReset),
            button(
                text("Применить")
                    .size(12)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .padding([6, 14])
            .style(move |_, status| style::primary_button(&p_apply, true, status))
            .on_press(Action::AuditFilterApply),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::End),
    ]
    .spacing(10)
    .width(Length::Fill);

    if let Some(err) = &af.error {
        panel = panel.push(text(err.as_str()).size(12).color(pal.danger));
    }

    let p_save = *pal;
    let p_pin = *pal;
    let can_save = !ws.audit_preset_name_input.trim().is_empty()
        && (ws.audit_filter != crate::AuditLogFilter::All || af.active_count() > 0)
        && ws.audit_presets.len() < crate::ui_state::MAX_AUDIT_PRESETS;
    panel = panel.push(
        row![
            text_input("Название пресета…", &ws.audit_preset_name_input)
                .on_input(Action::AuditPresetNameChanged)
                .on_submit(Action::AuditPresetSave)
                .padding([5, 9])
                .size(11)
                .width(Length::Fixed(210.0))
                .style(move |_, status| style::login_input_style(&p_pin, status)),
            button(
                text("Сохранить пресет")
                    .size(11)
                    .font(style::font_medium())
                    .color(if can_save {
                        pal.brand_text
                    } else {
                        pal.text_muted
                    }),
            )
            .padding([5, 10])
            .style(move |_, status| style::outline_button(&p_save, status))
            .on_press_maybe(can_save.then_some(Action::AuditPresetSave)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    style::surface_card(pal, 12.0, 12, panel)
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Admin audit log toolbar, advanced filters, entries, and pagination"
)]
fn render_admin_audit_log<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let p_ghost = *pal;
    let p_flt = *pal;
    let p_reset_top = *pal;
    let af = &ws.audit_adv_filter;
    let adv_count = af.active_count();

    let filter_chip = |label: &'static str, mode: crate::AuditLogFilter| -> Element<'a, Action> {
        let active = ws.audit_filter == mode;
        let p_c = *pal;
        button(
            text(label)
                .size(12)
                .font(style::font_medium())
                .wrapping(text::Wrapping::None)
                .color(if active {
                    Color::WHITE
                } else {
                    pal.text_secondary
                }),
        )
        .padding([5, 12])
        .style(move |_, status| {
            if active {
                style::primary_button(&p_c, true, status)
            } else {
                style::outline_button(&p_c, status)
            }
        })
        .on_press(Action::SetAuditFilter(mode))
        .into()
    };

    let flt_active = af.panel_open || adv_count > 0;
    let flt_label = if adv_count > 0 {
        format!("Фильтры ({adv_count})")
    } else {
        "Фильтры".to_owned()
    };

    let p_csv = *pal;
    let p_json = *pal;
    let mut top_row = row![
        filter_chip("Все", crate::AuditLogFilter::All),
        filter_chip("Сотрудники", crate::AuditLogFilter::Users),
        filter_chip("Отделы", crate::AuditLogFilter::Departments),
        filter_chip("Канбан", crate::AuditLogFilter::Kanban),
        space::horizontal(),
        button(
            row![
                icons::icon(
                    IconKind::Filter,
                    13.0,
                    if flt_active {
                        Color::WHITE
                    } else {
                        pal.text_secondary
                    }
                ),
                text(flt_label)
                    .size(12)
                    .font(style::font_medium())
                    .wrapping(text::Wrapping::None)
                    .color(if flt_active {
                        Color::WHITE
                    } else {
                        pal.text_primary
                    }),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([5, 11])
        .style(move |_, status| {
            if flt_active {
                style::primary_button(&p_flt, true, status)
            } else {
                style::outline_button(&p_flt, status)
            }
        })
        .on_press(Action::ToggleAuditFiltersPanel),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    if adv_count > 0 || ws.audit_filter != crate::AuditLogFilter::All {
        top_row = top_row.push(
            button(
                text("Сбросить")
                    .size(12)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
            )
            .padding([5, 10])
            .style(move |_, status| style::outline_button(&p_reset_top, status))
            .on_press(Action::AuditFilterReset),
        );
    }
    top_row = top_row
        .push(
            button(
                text("CSV")
                    .size(12)
                    .font(style::font_medium())
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_primary),
            )
            .padding([5, 10])
            .style(move |_, status| style::outline_button(&p_csv, status))
            .on_press(Action::ExportAuditLogs("csv")),
        )
        .push(
            button(
                text("JSON")
                    .size(12)
                    .font(style::font_medium())
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_primary),
            )
            .padding([5, 10])
            .style(move |_, status| style::outline_button(&p_json, status))
            .on_press(Action::ExportAuditLogs("json")),
        )
        .push(
            button(icons::icon(IconKind::Refresh, 16.0, pal.text_secondary))
                .padding(8)
                .style(move |_, status| style::ghost_button_style(&p_ghost, status))
                .on_press(Action::RefreshAuditLogs),
        );
    let toolbar = style::surface_card(pal, 12.0, 10, top_row);

    let mut active_chips = row![].spacing(6).align_y(Alignment::Center);
    if let Some(code) = &af.action {
        active_chips = active_chips.push(removable_filter_chip(
            pal,
            format!("Действие: {}", crate::types::audit_action_label(code)),
            crate::types::AuditFilterField::Action,
        ));
    }
    if let Some(uid) = af.actor_id {
        let name = ws
            .users
            .get(&uid)
            .map_or_else(|| format!("#{uid}"), format::format_display_name);
        active_chips = active_chips.push(removable_filter_chip(
            pal,
            format!("Сотрудник: {name}"),
            crate::types::AuditFilterField::Actor,
        ));
    }
    if let Some(did) = af.department_id {
        let dname = ws
            .departments
            .iter()
            .find(|d| d.id == did)
            .map_or_else(|| format!("#{did}"), |d| d.name.clone());
        active_chips = active_chips.push(removable_filter_chip(
            pal,
            format!("Отдел: {dname}"),
            crate::types::AuditFilterField::Department,
        ));
    }
    if !af.target_id_input.trim().is_empty() {
        active_chips = active_chips.push(removable_filter_chip(
            pal,
            format!("ID: #{}", af.target_id_input.trim().trim_start_matches('#')),
            crate::types::AuditFilterField::TargetId,
        ));
    }
    if !af.date_from_input.trim().is_empty() {
        active_chips = active_chips.push(removable_filter_chip(
            pal,
            format!("С {}", af.date_from_input.trim()),
            crate::types::AuditFilterField::DateFrom,
        ));
    }
    if !af.date_to_input.trim().is_empty() {
        active_chips = active_chips.push(removable_filter_chip(
            pal,
            format!("По {}", af.date_to_input.trim()),
            crate::types::AuditFilterField::DateTo,
        ));
    }
    if !af.query.trim().is_empty() {
        active_chips = active_chips.push(removable_filter_chip(
            pal,
            format!("«{}»", af.query.trim()),
            crate::types::AuditFilterField::Query,
        ));
    }

    let mut list = column![].spacing(8).width(Length::Fill);
    if let Some(err) = &ws.audit_error {
        list = list.push(
            text(format!("Ошибка загрузки журнала: {err}"))
                .size(13)
                .color(pal.danger),
        );
    } else if ws.audit_loading && ws.audit_logs.is_empty() {
        list = list.push(text("Загрузка журнала…").size(13).color(pal.text_muted));
    } else if ws.audit_logs.is_empty() {
        list = list.push(
            container(
                text("По выбранным фильтрам записей не найдено.")
                    .size(13)
                    .color(pal.text_muted),
            )
            .width(Length::Fill)
            .padding([28, 12])
            .align_x(Alignment::Center),
        );
    } else {
        for entry in &ws.audit_logs {
            let p_actor = *pal;
            let actor_el: Element<'a, Action> = if let Some(aid) = entry.actor_id {
                let label = ws
                    .users
                    .get(&aid)
                    .map(format::format_display_name)
                    .or_else(|| entry.actor_username.as_deref().map(|u| format!("@{u}")))
                    .unwrap_or_else(|| format!("#{aid}"));
                button(
                    text(label)
                        .size(12)
                        .font(style::font_semibold())
                        .color(pal.brand_text),
                )
                .padding([1, 4])
                .style(move |_, status| style::ghost_button_style(&p_actor, status))
                .on_press(Action::OpenUserProfileModal(aid))
                .into()
            } else {
                text(
                    entry
                        .actor_username
                        .as_deref()
                        .map_or_else(|| "Система".to_owned(), |u| format!("@{u}")),
                )
                .size(12)
                .font(style::font_semibold())
                .color(pal.text_secondary)
                .into()
            };

            let mut head_row = row![audit_action_badge(&entry.action, pal), actor_el]
                .spacing(8)
                .align_y(Alignment::Center);
            if let Some(did) = entry.department_id {
                let dname = ws
                    .departments
                    .iter()
                    .find(|d| d.id == did)
                    .map_or_else(|| format!("Отдел #{did}"), |d| d.name.clone());
                let p_dept_b = *pal;
                head_row = head_row.push(
                    button(style::pill_badge(
                        dname,
                        pal.surface_hover,
                        pal.text_secondary,
                    ))
                    .padding(0)
                    .style(move |_, status| style::ghost_button_style(&p_dept_b, status))
                    .on_press(Action::AuditFilterSelectDepartment(did)),
                );
            }
            if let Some(tid) = entry.target_id {
                let p_tgt = *pal;
                head_row = head_row.push(
                    button(
                        text(format!("{} #{tid}", entry.target_type))
                            .size(11)
                            .color(pal.brand_text),
                    )
                    .padding([1, 4])
                    .style(move |_, status| style::ghost_button_style(&p_tgt, status))
                    .on_press(Action::AuditOpenTarget {
                        target_type: entry.target_type.clone(),
                        target_id: tid,
                        department_id: entry.department_id,
                    }),
                );
            }
            head_row = head_row.push(space::horizontal()).push(
                text(format::format_date_time_ru(entry.created_at))
                    .size(11)
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_muted),
            );

            let row_card = style::surface_card(
                pal,
                10.0,
                10,
                column![
                    head_row,
                    text(&entry.summary).size(13).color(pal.text_primary),
                ]
                .spacing(5)
                .width(Length::Fill),
            );
            list = list.push(row_card);
        }

        if ws.audit_has_more {
            let p_more = *pal;
            let btn_label = if ws.audit_loading {
                "Загрузка…"
            } else {
                "Загрузить ещё"
            };
            list = list.push(
                container(
                    button(
                        text(btn_label)
                            .size(12)
                            .font(style::font_medium())
                            .color(pal.text_secondary),
                    )
                    .padding([7, 16])
                    .style(move |_, status| style::outline_button(&p_more, status))
                    .on_press(Action::LoadMoreAuditLogs),
                )
                .width(Length::Fill)
                .padding([6, 0])
                .align_x(Alignment::Center),
            );
        }
    }

    let mut body = column![
        column![
            text("Журнал аудита")
                .size(24)
                .font(style::font_bold())
                .color(pal.text_primary),
            text("История действий с сотрудниками, отделами и канбан-досками (нажмите на метку действия для быстрого фильтра)")
                .size(12)
                .color(pal.text_muted),
        ]
        .spacing(2),
        toolbar,
    ]
    .spacing(12)
    .width(Length::Fill);

    if !ws.audit_presets.is_empty() {
        let mut preset_row = row![
            text("Пресеты:")
                .size(11)
                .font(style::font_medium())
                .color(pal.text_muted),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        for preset in &ws.audit_presets {
            let p_ap = *pal;
            let p_dl = *pal;
            let pid = preset.id;
            let pill = container(
                row![
                    button(
                        text(&preset.name)
                            .size(11)
                            .font(style::font_medium())
                            .wrapping(text::Wrapping::None)
                            .color(pal.text_primary),
                    )
                    .padding([3, 6])
                    .style(move |_, status| style::ghost_button_style(&p_ap, status))
                    .on_press(Action::AuditPresetApply(pid)),
                    button(icons::icon(IconKind::Close, 11.0, pal.text_muted))
                        .padding([3, 4])
                        .style(move |_, status| style::ghost_button_style(&p_dl, status))
                        .on_press(Action::AuditPresetDelete(pid)),
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            )
            .padding([1, 4])
            .style({
                let p_box = *pal;
                move |_| container::Style {
                    background: Some(p_box.surface_alt.into()),
                    border: Border {
                        color: p_box.border,
                        width: 1.0,
                        radius: border::Radius::from(999.0),
                    },
                    ..Default::default()
                }
            });
            preset_row = preset_row.push(pill);
        }
        body = body.push(iced::widget::scrollable(preset_row).direction(
            iced::widget::scrollable::Direction::Horizontal(
                iced::widget::scrollable::Scrollbar::hidden(),
            ),
        ));
    }
    if adv_count > 0 {
        body = body.push(iced::widget::scrollable(active_chips).direction(
            iced::widget::scrollable::Direction::Horizontal(
                iced::widget::scrollable::Scrollbar::hidden(),
            ),
        ));
    }
    if af.panel_open {
        body = body.push(render_audit_adv_panel(ws, pal));
    }
    body = body.push(list);

    style::styled_scroll(pal, container(body).padding([24, 24]).width(Length::Fill))
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for recursive department tree node and actions"
)]
fn render_dept_tree_node<'a>(
    ws: &'a Workspace,
    dept: &'a DepartmentDto,
    depth: u16,
    pal: &Palette,
) -> Element<'a, Action> {
    let children: Vec<&DepartmentDto> = ws
        .departments
        .iter()
        .filter(|d| d.parent_department_id == Some(dept.id))
        .collect();
    let expanded = !ws.collapsed_depts.contains(&dept.id);
    let count = ws
        .users
        .values()
        .filter(|u| u.department_id == Some(dept.id))
        .count();
    let head = dept.head_id.map_or_else(
        || "Нет руководителя".to_owned(),
        |id| format::resolve_user_name(&ws.users, id),
    );

    let p_exp = *pal;
    let p_edit = *pal;
    let p_del = *pal;
    let chevron: Element<'a, Action> = if children.is_empty() {
        space::horizontal().width(Length::Fixed(22.0)).into()
    } else {
        button(icons::icon(
            if expanded {
                IconKind::ChevronDown
            } else {
                IconKind::ChevronRight
            },
            12.0,
            pal.text_muted,
        ))
        .padding(5)
        .style(move |_, status| style::ghost_button_style(&p_exp, status))
        .on_press(Action::ToggleDeptExpanded(dept.id))
        .into()
    };

    let icon_kind = if depth == 0 {
        IconKind::Department
    } else {
        IconKind::Folder
    };
    let icon_col = if depth == 0 {
        pal.brand
    } else {
        pal.text_muted
    };
    let icon_bg = if depth == 0 {
        pal.brand_soft
    } else {
        pal.pill_bg
    };

    let count_el: Element<'a, Action> = if count > 0 {
        container(
            row![
                icons::icon(IconKind::Group, 12.0, pal.brand_text),
                text(count.to_string())
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.brand_text),
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        )
        .padding([3, 8])
        .style({
            let bg = pal.brand_soft;
            move |_| container::Style {
                background: Some(bg.into()),
                border: Border {
                    radius: border::Radius::from(999.0),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .into()
    } else {
        text("Пусто").size(11).color(pal.text_muted).into()
    };

    let node_card = container(
        row![
            chevron,
            container(icons::icon(icon_kind, 15.0, icon_col))
                .padding(7)
                .style(move |_| container::Style {
                    background: Some(icon_bg.into()),
                    border: Border {
                        radius: border::Radius::from(8.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            column![
                row![
                    text(dept.name.as_str())
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    if dept.is_admin_department {
                        style::pill_badge("Админ-отдел".to_owned(), pal.brand_soft, pal.brand_text)
                    } else {
                        text("").size(1).into()
                    },
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                text(head)
                    .size(11)
                    .font(if dept.head_id.is_none() {
                        style::font_italic()
                    } else {
                        style::APP_FONT
                    })
                    .color(pal.text_muted),
            ]
            .spacing(1)
            .width(Length::Fill),
            count_el,
            button(icons::icon(IconKind::Edit, 13.0, pal.text_secondary))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_edit, status))
                .on_press(Action::OpenEditDeptModal(dept.id)),
            button(icons::icon(IconKind::Trash, 13.0, pal.danger))
                .padding(6)
                .style(move |_, status| style::ghost_button_style(&p_del, status))
                .on_press(Action::AdminDeleteDepartment(dept.id)),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([9, 12])
    .style({
        let bg = if depth == 0 {
            pal.surface
        } else {
            pal.surface_alt
        };
        let bcol = if depth == 0 {
            pal.border_strong
        } else {
            pal.border
        };
        move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(10.0),
                width: 1.0,
                color: bcol,
            },
            ..Default::default()
        }
    });

    if children.is_empty() || !expanded || depth >= 4 {
        return node_card.into();
    }

    let mut child_col = column![].spacing(6).width(Length::Fill);
    for ch in children {
        child_col = child_col.push(render_dept_tree_node(ws, ch, depth + 1, pal));
    }

    let tree_line = pal.border_strong;
    let children_block = stack![
        container(child_col)
            .width(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 30.0,
            }),
        container(
            container(space::horizontal())
                .width(Length::Fixed(1.5))
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(tree_line.into()),
                    ..Default::default()
                }),
        )
        .padding(iced::Padding {
            top: 4.0,
            right: 0.0,
            bottom: 4.0,
            left: 17.0,
        })
        .height(Length::Fill),
    ]
    .width(Length::Fill);

    column![node_card, children_block]
        .spacing(6)
        .width(Length::Fill)
        .into()
}
