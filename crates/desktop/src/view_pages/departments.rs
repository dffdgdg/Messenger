use iced::widget::{button, column, container, row, space, stack, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::department::DepartmentDto;
use messenger_protocol::user::UserSummaryDto;

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::types::DeptViewMode;
use crate::{Action, Workspace, view_chat};

/// **Мой отдел** screen matching the user's screenshot: centered `Состав отдела` card & row pills.
#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder matching My Department screenshot layout"
)]
pub fn render_departments_page<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let available: Vec<&DepartmentDto> = ws
        .departments
        .iter()
        .filter(|d| {
            ws.user.roles.is_admin
                || d.head_id == Some(ws.user.id)
                || ws.user.department_id == Some(d.id)
        })
        .collect();

    let active_dept = ws
        .selected_dept_id
        .and_then(|id| available.iter().copied().find(|d| d.id == id))
        .or_else(|| {
            ws.user
                .department_id
                .and_then(|did| available.iter().copied().find(|d| d.id == did))
        })
        .or_else(|| available.first().copied());

    let Some(dept) = active_dept else {
        return container(
            column![
                icons::icon(IconKind::Department, 44.0, pal.border_strong),
                text("Вы пока не прикреплены к отделу")
                    .size(15)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
            ]
            .spacing(10)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into();
    };

    let compact = ws.window_width < 560.0;
    let can_manage = ws.user.roles.is_admin || dept.head_id == Some(ws.user.id);
    let p_ref = *pal;
    let p_btn = *pal;
    let p_in = *pal;

    let mut top_row = row![
        column![
            text("Мой отдел")
                .size(if compact { 20 } else { 24 })
                .font(style::font_bold())
                .color(pal.text_primary),
            row![
                icons::icon(IconKind::Department, 13.0, pal.text_muted),
                text(dept.name.as_str()).size(12).color(pal.text_muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(3)
        .width(Length::Fill),
        button(icons::icon(IconKind::Refresh, 16.0, pal.text_secondary))
            .padding(9)
            .style(move |_, status| style::outline_button(&p_ref, status))
            .on_press(if ws.dept_view_mode == DeptViewMode::Kanban {
                Action::RefreshKanban(dept.id)
            } else {
                Action::RefreshAll
            }),
    ]
    .spacing(10)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    if can_manage && !compact && ws.dept_view_mode == DeptViewMode::Members {
        top_row = top_row.push(
            button(
                row![
                    icons::icon(IconKind::Plus, 14.0, Color::WHITE),
                    text("Добавить сотрудника")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([9, 16])
            .style(move |_, status| style::primary_button(&p_btn, true, status))
            .on_press(Action::OpenAddDeptMemberModal(dept.id)),
        );
    }

    let filter = ws.dept_search_query.trim().to_lowercase();
    let mut members: Vec<&UserSummaryDto> = ws
        .users
        .values()
        .filter(|u| u.department_id == Some(dept.id))
        .filter(|u| {
            filter.is_empty()
                || format::format_display_name(u)
                    .to_lowercase()
                    .contains(&filter)
                || u.username.to_lowercase().contains(&filter)
        })
        .collect();
    members.sort_by_key(|u| format::format_display_name(u));

    let mut rows = column![].spacing(8).width(Length::Fill);
    if members.is_empty() {
        rows = rows.push(
            container(text("Сотрудники не найдены").size(13).color(pal.text_muted))
                .padding([18, 0])
                .width(Length::Fill)
                .align_x(Alignment::Center),
        );
    } else {
        for u in &members {
            let p_send = *pal;
            let p_rm = *pal;
            let p_row = *pal;
            let info_col = if compact {
                column![
                    container(
                        text(format::format_display_name(u))
                            .size(13)
                            .font(style::font_semibold())
                            .wrapping(text::Wrapping::None)
                            .color(pal.text_primary),
                    )
                    .width(Length::Fill)
                    .clip(true),
                    text(format!("@{} · {}", u.username, format::format_last_seen(u)))
                        .size(11)
                        .wrapping(text::Wrapping::None)
                        .color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill)
            } else {
                column![
                    text(format::format_display_name(u))
                        .size(13)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    text(format!("@{}", u.username))
                        .size(11)
                        .color(pal.text_muted),
                ]
                .spacing(1)
                .width(Length::Fill)
            };
            let mut mrow = row![
                view_chat::render_user_avatar_with_dot(ws, u.id, 38.0),
                info_col,
            ]
            .spacing(10)
            .width(Length::Fill)
            .align_y(Alignment::Center);
            if !compact {
                mrow = mrow.push(
                    text(format::format_last_seen(u))
                        .size(11)
                        .color(pal.text_muted),
                );
            }
            if u.id != ws.user.id {
                mrow = mrow.push(
                    button(icons::icon(IconKind::Send, 14.0, pal.text_secondary))
                        .padding(7)
                        .style(move |_, status| style::ghost_button_style(&p_send, status))
                        .on_press(Action::StartDirectWith(u.id)),
                );
            }
            if can_manage && dept.head_id != Some(u.id) {
                mrow = mrow.push(
                    button(icons::icon(IconKind::Close, 13.0, pal.text_muted))
                        .padding(7)
                        .style(move |_, status| style::ghost_button_style(&p_rm, status))
                        .on_press(Action::RemoveDeptMember {
                            dept_id: dept.id,
                            user_id: u.id,
                        }),
                );
            }
            rows = rows.push(
                button(mrow)
                    .width(Length::Fill)
                    .padding([8, 12])
                    .style(move |_, status| button::Style {
                        background: Some(
                            if matches!(status, button::Status::Hovered) {
                                p_row.surface_hover
                            } else {
                                p_row.surface_alt
                            }
                            .into(),
                        ),
                        border: Border {
                            radius: border::Radius::from(10.0),
                            width: 1.0,
                            color: p_row.border,
                        },
                        ..Default::default()
                    })
                    .on_press(Action::OpenUserProfileModal(u.id)),
            );
        }
    }

    let search_box = stack![
        text_input("Поиск...", &ws.dept_search_query)
            .on_input(Action::DeptSearchChanged)
            .padding(iced::Padding {
                top: 6.0,
                right: 10.0,
                bottom: 6.0,
                left: 30.0,
            })
            .size(12)
            .style(move |_, status| style::icon_search_input_style(&p_in, status)),
        container(icons::icon(IconKind::Search, 13.0, pal.text_muted))
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 10.0,
            })
            .align_y(Alignment::Center),
    ]
    .width(if compact {
        Length::Fill
    } else {
        Length::Fixed(190.0)
    });

    let card_head: Element<'a, Action> = if compact {
        column![
            row![
                icons::icon(IconKind::Group, 18.0, pal.brand),
                text("Состав отдела")
                    .size(15)
                    .font(style::font_bold())
                    .color(pal.text_primary),
                style::pill_badge(members.len().to_string(), pal.brand_soft, pal.brand_text),
            ]
            .spacing(8)
            .width(Length::Fill)
            .align_y(Alignment::Center),
            search_box,
        ]
        .spacing(10)
        .width(Length::Fill)
        .into()
    } else {
        row![
            icons::icon(IconKind::Group, 18.0, pal.brand),
            text("Состав отдела")
                .size(15)
                .font(style::font_bold())
                .color(pal.text_primary),
            style::pill_badge(members.len().to_string(), pal.brand_soft, pal.brand_text),
            space::horizontal(),
            search_box,
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into()
    };

    let mut page = column![top_row]
        .spacing(if compact { 14 } else { 18 })
        .width(Length::Fill);
    if can_manage && compact && ws.dept_view_mode == DeptViewMode::Members {
        page = page.push(
            button(
                row![
                    icons::icon(IconKind::Plus, 14.0, Color::WHITE),
                    text("Добавить сотрудника")
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([8, 14])
            .width(Length::Fill)
            .style(move |_, status| style::primary_button(&p_btn, true, status))
            .on_press(Action::OpenAddDeptMemberModal(dept.id)),
        );
    }

    if available.len() > 1 {
        let mut tabs = row![].spacing(6);
        for d in available {
            let selected = d.id == dept.id;
            let p_t = *pal;
            tabs = tabs.push(
                button(
                    text(d.name.as_str())
                        .size(12)
                        .font(style::font_medium())
                        .color(if selected {
                            Color::WHITE
                        } else {
                            pal.text_secondary
                        }),
                )
                .padding([5, 12])
                .style(move |_, status| {
                    if selected {
                        style::primary_button(&p_t, true, status)
                    } else {
                        style::outline_button(&p_t, status)
                    }
                })
                .on_press(Action::SelectMyDept(d.id)),
            );
        }
        page = page.push(tabs);
    }

    let kanban_count = ws.kanban_cards.get(&dept.id).map_or(0, Vec::len);
    let mode_tab =
        |label: &'static str, mode: DeptViewMode, badge: Option<usize>| -> Element<'a, Action> {
            let active = ws.dept_view_mode == mode;
            let p_m = *pal;
            let mut inner = row![
                text(label)
                    .size(13)
                    .font(if active {
                        style::font_semibold()
                    } else {
                        style::font_medium()
                    })
                    .color(if active {
                        Color::WHITE
                    } else {
                        pal.text_secondary
                    }),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if let Some(n) = badge
                && n > 0
            {
                let bg = if active {
                    Color::from_rgba(1.0, 1.0, 1.0, 0.24)
                } else {
                    pal.brand_soft
                };
                let fg = if active { Color::WHITE } else { pal.brand_text };
                inner = inner.push(style::pill_badge(n.to_string(), bg, fg));
            }
            button(inner)
                .padding([6, 14])
                .style(move |_, status| {
                    if active {
                        style::primary_button(&p_m, true, status)
                    } else {
                        style::outline_button(&p_m, status)
                    }
                })
                .on_press(Action::SetDeptViewMode(mode))
                .into()
        };

    page = page.push(
        row![
            mode_tab("Состав", DeptViewMode::Members, Some(members.len())),
            mode_tab(
                "Канбан-доска",
                DeptViewMode::Kanban,
                ws.kanban_loaded_depts
                    .contains(&dept.id)
                    .then_some(kanban_count),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    if ws.dept_view_mode == DeptViewMode::Kanban {
        page = page.push(super::kanban::render_kanban_board(ws, dept, pal, compact));
    } else {
        let member_card = container(style::elevated_card(
            pal,
            580.0,
            16.0,
            if compact { 14 } else { 20 },
            column![card_head, rows].spacing(14).width(Length::Fill),
        ))
        .width(Length::Fill)
        .align_x(Alignment::Center);

        page = page.push(member_card);
    }

    let page_pad = if compact { [16, 14] } else { [24, 28] };
    style::styled_scroll(pal, container(page).width(Length::Fill).padding(page_pad))
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}
