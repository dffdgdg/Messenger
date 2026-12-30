use super::call_overlays::render_mini_call_widget;

use iced::widget::{button, column, container, mouse_area, row, space, stack, text, text_input};
use iced::window::Direction;
use iced::{Alignment, Border, Color, Element, Length, border, mouse};

use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, MessengerApp, NavSection, Workspace, WsStatus};
pub(super) fn render_window_controls<'a>(
    app: &MessengerApp,
    pal: &Palette,
    height: f32,
) -> Element<'a, Action> {
    let p_min = *pal;
    let p_max = *pal;
    let p_cls = *pal;
    let icon_fg = pal.text_primary;
    let close_fg = if app.close_hovered {
        Color::WHITE
    } else {
        pal.text_primary
    };
    let max_kind = if app.is_maximized {
        IconKind::WinRestore
    } else {
        IconKind::WinMax
    };

    let min_btn = button(
        container(icons::icon(IconKind::WinMin, 11.0, icon_fg))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(46.0))
    .height(Length::Fixed(height))
    .padding(0)
    .style(move |_, status| style::window_btn_style(&p_min, status))
    .on_press(Action::MinimizeWindow);

    let max_btn = button(
        container(icons::icon(max_kind, 11.0, icon_fg))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .width(Length::Fixed(46.0))
    .height(Length::Fixed(height))
    .padding(0)
    .style(move |_, status| style::window_btn_style(&p_max, status))
    .on_press(Action::ToggleMaximizeWindow);

    let close_btn = mouse_area(
        button(
            container(icons::icon(IconKind::WinClose, 11.0, close_fg))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .width(Length::Fixed(46.0))
        .height(Length::Fixed(height))
        .padding(0)
        .style(move |_, status| style::window_close_style(&p_cls, status))
        .on_press(Action::CloseWindow),
    )
    .on_enter(Action::CloseHoverChanged(true))
    .on_exit(Action::CloseHoverChanged(false));

    row![min_btn, max_btn, close_btn]
        .height(Length::Fixed(height))
        .align_y(Alignment::Center)
        .into()
}

pub(super) fn draggable_gap<'a>(
    content: impl Into<Element<'a, Action>>,
    height: f32,
) -> Element<'a, Action> {
    mouse_area(
        container(content)
            .width(Length::Fill)
            .height(Length::Fixed(height))
            .align_y(Alignment::Center),
    )
    .on_press(Action::DragWindow)
    .on_double_click(Action::ToggleMaximizeWindow)
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for 8-direction frameless window resize handles"
)]
pub(super) fn wrap_with_window_edges<'a>(
    content: Element<'a, Action>,
    is_maximized: bool,
    pal: &Palette,
) -> Element<'a, Action> {
    let border_col = if is_maximized {
        Color::TRANSPARENT
    } else {
        pal.border_strong
    };
    let bordered = container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            border: Border {
                width: if is_maximized { 0.0 } else { 1.0 },
                color: border_col,
                ..Default::default()
            },
            ..Default::default()
        });

    if is_maximized {
        return bordered.into();
    }

    let edge = 5.0;
    let corner = 10.0;
    let top = mouse_area(
        container(text(""))
            .width(Length::Fill)
            .height(Length::Fixed(edge)),
    )
    .interaction(mouse::Interaction::ResizingVertically)
    .on_press(Action::ResizeWindow(Direction::North));

    let bottom = mouse_area(
        container(text(""))
            .width(Length::Fill)
            .height(Length::Fixed(edge)),
    )
    .interaction(mouse::Interaction::ResizingVertically)
    .on_press(Action::ResizeWindow(Direction::South));

    let left = mouse_area(
        container(text(""))
            .width(Length::Fixed(edge))
            .height(Length::Fill),
    )
    .interaction(mouse::Interaction::ResizingHorizontally)
    .on_press(Action::ResizeWindow(Direction::West));

    let right = mouse_area(
        container(text(""))
            .width(Length::Fixed(edge))
            .height(Length::Fill),
    )
    .interaction(mouse::Interaction::ResizingHorizontally)
    .on_press(Action::ResizeWindow(Direction::East));

    let nw = mouse_area(
        container(text(""))
            .width(Length::Fixed(corner))
            .height(Length::Fixed(corner)),
    )
    .interaction(mouse::Interaction::ResizingDiagonallyDown)
    .on_press(Action::ResizeWindow(Direction::NorthWest));

    let ne = mouse_area(
        container(text(""))
            .width(Length::Fixed(corner))
            .height(Length::Fixed(corner)),
    )
    .interaction(mouse::Interaction::ResizingDiagonallyUp)
    .on_press(Action::ResizeWindow(Direction::NorthEast));

    let sw = mouse_area(
        container(text(""))
            .width(Length::Fixed(corner))
            .height(Length::Fixed(corner)),
    )
    .interaction(mouse::Interaction::ResizingDiagonallyUp)
    .on_press(Action::ResizeWindow(Direction::SouthWest));

    let se = mouse_area(
        container(text(""))
            .width(Length::Fixed(corner))
            .height(Length::Fixed(corner)),
    )
    .interaction(mouse::Interaction::ResizingDiagonallyDown)
    .on_press(Action::ResizeWindow(Direction::SouthEast));

    stack![
        bordered,
        container(top)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::Start),
        container(bottom)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Alignment::End),
        container(left)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Start),
        container(right)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End),
        container(nw)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Start)
            .align_y(Alignment::Start),
        container(ne)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::Start),
        container(sw)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Start)
            .align_y(Alignment::End),
        container(se)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::End),
    ]
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for custom frameless title bar with responsive search and RTT pill"
)]
pub(super) fn render_top_bar<'a>(
    app: &'a MessengerApp,
    ws: &'a Workspace,
    pal: &Palette,
    layout: &crate::ResponsiveLayout,
) -> Element<'a, Action> {
    let can_back = ws.nav_index > 0;
    let can_fwd = ws.nav_index + 1 < ws.nav_history.len();
    let p_back = *pal;
    let p_fwd = *pal;
    let back_col = if can_back {
        pal.text_secondary
    } else {
        pal.border_strong
    };
    let fwd_col = if can_fwd {
        pal.text_secondary
    } else {
        pal.border_strong
    };

    let mut center = row![
        button(icons::icon(IconKind::ChevronLeft, 15.0, back_col))
            .padding(6)
            .style(move |_, status| style::ghost_button_style(&p_back, status))
            .on_press_maybe(can_back.then_some(Action::NavBack)),
        button(icons::icon(IconKind::ChevronRight, 15.0, fwd_col))
            .padding(6)
            .style(move |_, status| style::ghost_button_style(&p_fwd, status))
            .on_press_maybe(can_fwd.then_some(Action::NavForward)),
    ]
    .spacing(2)
    .align_y(Alignment::Center);

    if layout.show_top_search {
        let p_in = *pal;
        let p_clr = *pal;
        let show_clear = ws.global_search_open || !ws.global_search_query.is_empty();
        let search_pill: Element<'a, Action> = if ws.global_search_open {
            container(
                stack![
                    text_input("Поиск в чатах... (Ctrl+K)", &ws.global_search_query)
                        .id(iced::widget::Id::new(crate::GLOBAL_SEARCH_ID))
                        .on_input(Action::GlobalSearchQueryChanged)
                        .on_submit(Action::SearchNavActivate(
                            crate::types::SearchOrigin::TopDropdown,
                        ))
                        .padding(iced::Padding {
                            top: 6.0,
                            right: if show_clear { 30.0 } else { 12.0 },
                            bottom: 6.0,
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
                    if show_clear {
                        Element::from(
                            container(
                                button(icons::icon(IconKind::Close, 12.0, pal.text_muted))
                                    .padding(3)
                                    .style(move |_, status| {
                                        style::ghost_button_style(&p_clr, status)
                                    })
                                    .on_press(Action::CloseGlobalSearch),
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
                        )
                    } else {
                        Element::from(space::horizontal())
                    },
                ]
                .width(Length::Fixed(360.0)),
            )
            .into()
        } else {
            let label = if ws.global_search_query.is_empty() {
                "Поиск в чатах... (Ctrl+K)"
            } else {
                ws.global_search_query.as_str()
            };
            let label_col = if ws.global_search_query.is_empty() {
                pal.text_muted
            } else {
                pal.text_primary
            };
            button(
                row![
                    icons::icon(IconKind::Search, 14.0, pal.text_muted),
                    container(
                        text(label)
                            .size(12)
                            .wrapping(text::Wrapping::None)
                            .color(label_col),
                    )
                    .width(Length::Fill)
                    .clip(true),
                ]
                .spacing(7)
                .width(Length::Fill)
                .align_y(Alignment::Center),
            )
            .width(Length::Fixed(360.0))
            .padding([6, 11])
            .style(move |_, status| style::selector_field_style(&p_in, status))
            .on_press(Action::OpenGlobalSearch)
            .into()
        };
        center = center
            .push(space::horizontal().width(Length::Fixed(6.0)))
            .push(search_pill);
    }

    let mut brand_row = row![icons::brand_logo(22.0)]
        .spacing(8)
        .align_y(Alignment::Center);
    if layout.show_top_brand_text {
        brand_row = brand_row.push(
            text("ВнутрьСеть")
                .size(14)
                .font(style::font_bold())
                .color(pal.text_primary),
        );
    }

    match ws.ws_status {
        WsStatus::Connected => {
            if layout.show_top_brand_text
                && let Some(rtt) = ws.ping_rtt_ms
            {
                let rtt_col = if rtt < 80 {
                    pal.ok
                } else if rtt < 200 {
                    pal.warn
                } else {
                    pal.danger
                };
                brand_row = brand_row.push(
                    container(
                        row![
                            style::status_dot(rtt_col, 5.0),
                            text(format!("{rtt} мс")).size(10).color(pal.text_muted),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    )
                    .padding([2, 7])
                    .style({
                        let p = *pal;
                        move |_| container::Style {
                            background: Some(p.surface_alt.into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                width: 1.0,
                                color: p.border,
                            },
                            ..Default::default()
                        }
                    }),
                );
            }
        }
        WsStatus::Connecting => {
            brand_row = brand_row.push(icons::pulse_dot(pal.warn, 12.0, ws.anim.pulse_phase));
        }
        WsStatus::Offline => {
            brand_row = brand_row.push(style::status_dot(pal.danger, 6.0));
        }
    }

    let bar_bg = pal.window_bg;
    let bar = row![
        draggable_gap(container(brand_row).padding([0, 14]), 50.0),
        center,
        draggable_gap(space::horizontal(), 50.0),
        render_window_controls(app, pal, 50.0),
    ]
    .width(Length::Fill)
    .height(Length::Fixed(50.0))
    .align_y(Alignment::Center);

    container(bar)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(bar_bg.into()),
            ..Default::default()
        })
        .into()
}

pub(super) fn render_compact_bottom_nav<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let unread_total: u64 = ws.chats.iter().map(|c| c.unread_count).sum();
    let item = |kind: IconKind, target: NavSection, badge: u64| -> Element<'a, Action> {
        let active = ws.section == target;
        let fg = if active {
            Color::WHITE
        } else {
            pal.text_secondary
        };
        let p = *pal;
        let ic: Element<'a, Action> = if badge > 0 {
            let label = if badge > 99 {
                "99+".to_owned()
            } else {
                badge.to_string()
            };
            let pill_bg = if active { Color::WHITE } else { pal.danger };
            let badge_text = if active { pal.brand } else { Color::WHITE };
            stack![
                container(icons::icon_state(kind, 18.0, fg, active))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center),
                container(
                    container(
                        text(label)
                            .size(9)
                            .font(style::font_bold())
                            .color(badge_text),
                    )
                    .padding([0, 3])
                    .style(move |_| container::Style {
                        background: Some(pill_bg.into()),
                        border: Border {
                            radius: border::Radius::from(999.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::End)
                .align_y(Alignment::Start),
            ]
            .width(Length::Fixed(34.0))
            .height(Length::Fixed(22.0))
            .into()
        } else {
            icons::icon_state(kind, 18.0, fg, active)
        };
        button(container(ic).width(Length::Fill).align_x(Alignment::Center))
            .width(Length::Fill)
            .padding([7, 4])
            .style(move |_, status| style::nav_item_style(&p, active, status))
            .on_press(Action::Navigate(target))
            .into()
    };

    let mut bar = row![
        item(IconKind::Chat, NavSection::Chats, unread_total),
        item(IconKind::Contacts, NavSection::Contacts, 0),
        item(IconKind::Department, NavSection::Department, 0),
        item(IconKind::Phone, NavSection::Calls, ws.unseen_missed_calls),
        item(IconKind::Profile, NavSection::Profile, 0),
        item(IconKind::Settings, NavSection::Settings, 0),
    ]
    .spacing(4)
    .padding([4, 8])
    .width(Length::Fill)
    .align_y(Alignment::Center);
    if ws.user.roles.is_admin {
        bar = bar.push(item(IconKind::Admin, NavSection::Admin, 0));
    }
    let bg = pal.window_bg;
    container(bar)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            ..Default::default()
        })
        .into()
}

pub(super) fn render_left_rail<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let my_dot_color = pal.status_color(true, ws.user.status_type);
    let unread_total: u64 = ws.chats.iter().map(|c| c.unread_count).sum();

    let mut items = column![
        rail_item(
            pal,
            IconKind::Chat,
            "Чаты",
            ws.section == NavSection::Chats,
            NavSection::Chats,
            None,
            unread_total,
        ),
        rail_item(
            pal,
            IconKind::Contacts,
            "Контакты",
            ws.section == NavSection::Contacts,
            NavSection::Contacts,
            None,
            0,
        ),
        rail_item(
            pal,
            IconKind::Department,
            "Отдел",
            ws.section == NavSection::Department,
            NavSection::Department,
            None,
            0,
        ),
        rail_item(
            pal,
            IconKind::Phone,
            "Звонки",
            ws.section == NavSection::Calls,
            NavSection::Calls,
            None,
            ws.unseen_missed_calls,
        ),
        space::vertical(),
        rail_item(
            pal,
            IconKind::Profile,
            "Профиль",
            ws.section == NavSection::Profile,
            NavSection::Profile,
            Some(my_dot_color),
            0,
        ),
        rail_item(
            pal,
            IconKind::Settings,
            "Настройки",
            ws.section == NavSection::Settings,
            NavSection::Settings,
            None,
            0,
        ),
    ]
    .spacing(4)
    .padding([4, 5])
    .width(Length::Fixed(72.0))
    .height(Length::Fill)
    .align_x(Alignment::Center);

    if ws.user.roles.is_admin {
        items = items.push(rail_item(
            pal,
            IconKind::Admin,
            "Админ",
            ws.section == NavSection::Admin,
            NavSection::Admin,
            None,
            0,
        ));
    }

    if let Some(call) = &ws.active_call {
        items = items.push(space::vertical().height(Length::Fixed(6.0)));
        items = items.push(render_mini_call_widget(call, pal, ws.anim.pulse_phase));
    }

    let bg = pal.window_bg;
    container(items)
        .width(Length::Fixed(72.0))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            ..Default::default()
        })
        .into()
}

fn rail_item<'a>(
    pal: &Palette,
    kind: IconKind,
    label: &'static str,
    active: bool,
    target: NavSection,
    dot_color: Option<Color>,
    badge_count: u64,
) -> Element<'a, Action> {
    let fg = if active { Color::WHITE } else { pal.text_muted };
    let ic: Element<'a, Action> = if let Some(dc) = dot_color {
        stack![
            container(icons::icon_state(kind, 20.0, fg, active)).padding([2, 4]),
            container(style::status_dot_ringed(
                dc,
                if active { pal.brand } else { pal.window_bg },
                10.0
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::Start),
        ]
        .width(Length::Fixed(28.0))
        .height(Length::Fixed(24.0))
        .into()
    } else if badge_count > 0 {
        let label_num = if badge_count > 99 {
            "99+".to_owned()
        } else {
            badge_count.to_string()
        };
        let pill_bg = if active { Color::WHITE } else { pal.danger };
        let pill_text = if active { pal.brand } else { Color::WHITE };
        stack![
            container(icons::icon_state(kind, 20.0, fg, active))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            container(
                container(
                    text(label_num)
                        .size(9)
                        .font(style::font_bold())
                        .color(pill_text),
                )
                .padding([1, 4])
                .style(move |_| container::Style {
                    background: Some(pill_bg.into()),
                    border: Border {
                        radius: border::Radius::from(999.0),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End)
            .align_y(Alignment::Start),
        ]
        .width(Length::Fixed(38.0))
        .height(Length::Fixed(24.0))
        .into()
    } else {
        icons::icon_state(kind, 20.0, fg, active)
    };

    let body = column![
        ic,
        text(label)
            .size(10)
            .font(if active {
                style::font_semibold()
            } else {
                style::font_medium()
            })
            .color(fg),
    ]
    .spacing(3)
    .align_x(Alignment::Center);

    let p = *pal;
    button(
        container(body)
            .width(Length::Fill)
            .align_x(Alignment::Center),
    )
    .width(Length::Fixed(62.0))
    .padding([9, 3])
    .style(move |_, status| style::nav_item_style(&p, active, status))
    .on_press(Action::Navigate(target))
    .into()
}
