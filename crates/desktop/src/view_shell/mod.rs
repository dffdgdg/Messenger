//! Frameless application shell matching **`ВнутрьСеть`** with native-style caption controls & resize edges.

mod auth;
mod call_overlays;
mod chrome;
mod overlays;

use self::auth::{render_login, render_restoring};
use self::call_overlays::{render_incoming_call_overlay, render_stage_pip_overlay};
use self::chrome::{
    render_compact_bottom_nav, render_left_rail, render_top_bar, wrap_with_window_edges,
};
use self::overlays::{render_lightbox_overlay, render_notification_stack, render_toast};

use iced::widget::{column, container, mouse_area, row, space, stack, text};
use iced::{Alignment, Border, Color, Element, Length, border};

use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{
    Action, ActiveModal, MessengerApp, NavSection, Screen, Workspace, view_chat, view_pages,
};
pub fn render_app<'a>(app: &'a MessengerApp, pal: &Palette) -> Element<'a, Action> {
    let inner = match &app.screen {
        Screen::Restoring => render_restoring(app, pal),
        Screen::Login => render_login(app, pal),
        Screen::Workspace(ws) => render_workspace(app, ws, pal),
    };
    wrap_with_window_edges(inner, app.is_maximized, pal)
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for workspace shell, toast, drag-drop overlay, and modal backdrop"
)]
fn render_workspace<'a>(
    app: &'a MessengerApp,
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let layout = ws.responsive_layout();
    let top_bar = render_top_bar(app, ws, pal, &layout);

    let main_inner: Element<'a, Action> = match ws.section {
        NavSection::Chats | NavSection::Contacts => view_chat::render_chat_workspace(ws, pal),
        NavSection::Department => view_pages::render_departments_page(ws, pal),
        NavSection::Calls => view_pages::render_call_history_page(ws, pal),
        NavSection::Profile => view_pages::render_profile_page(ws, pal),
        NavSection::Settings => view_pages::render_settings_page(ws, pal),
        NavSection::Admin => view_pages::render_admin_page(ws, pal),
        NavSection::Call => view_pages::render_call_page(ws, pal),
    };

    let surface = pal.surface;
    let border_col = pal.border;
    let frame_bg = pal.window_bg;

    let main_card = if layout.show_rail {
        container(main_inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(1)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(surface.into()),
                border: Border {
                    radius: border::Radius::from(14.0),
                    width: 1.0,
                    color: border_col,
                },
                ..Default::default()
            })
    } else {
        container(main_inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true)
            .style(move |_| container::Style {
                background: Some(surface.into()),
                ..Default::default()
            })
    };

    let body: Element<'a, Action> = if layout.show_rail {
        let card_wrap = container(main_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 8.0,
                bottom: 8.0,
                left: 0.0,
            });
        row![render_left_rail(ws, pal), card_wrap]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        main_card.into()
    };

    let show_bottom_nav = !layout.show_rail
        && (layout.list_full_width
            || !matches!(ws.section, NavSection::Chats | NavSection::Contacts));
    let mut shell_col = column![top_bar];
    if !layout.show_rail {
        shell_col = shell_col.push(style::divider_h(pal));
    }
    shell_col = shell_col.push(body);
    if show_bottom_nav {
        shell_col = shell_col.push(style::divider_h(pal));
        shell_col = shell_col.push(render_compact_bottom_nav(ws, pal));
    }

    let base_view = container(shell_col)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(frame_bg.into()),
            ..Default::default()
        });

    let mut content_stack = stack![base_view];

    if let Some(note) = &ws.status_note {
        content_stack = content_stack.push(render_toast(note, pal, ws.anim.toast));
    }

    if !ws.notifications.is_empty() {
        content_stack = content_stack.push(render_notification_stack(ws, pal));
    }

    if ws.global_search_open && layout.show_top_search {
        let dismiss_layer = mouse_area(
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Action::CloseGlobalSearch);
        let dropdown_card =
            mouse_area(view_chat::render_global_search_dropdown(ws, pal)).on_press(Action::Noop);
        let positioned = container(dropdown_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 46.0,
                right: 16.0,
                bottom: 16.0,
                left: 16.0,
            })
            .align_x(Alignment::Center)
            .align_y(Alignment::Start);
        content_stack = content_stack.push(dismiss_layer).push(positioned);
    }

    if ws.drag_file_hover {
        let brand = pal.brand;
        let bg = pal.surface;
        let (icon_kind, title, subtitle) = match ws.section {
            NavSection::Profile => (
                IconKind::Photo,
                "Отпустите фото, чтобы обновить аватар",
                "Поддерживаются PNG, JPG, WebP, GIF и BMP",
            ),
            NavSection::Chats | NavSection::Contacts if ws.selected_chat_id.is_some() => (
                IconKind::Clip,
                "Отпустите файл, чтобы прикрепить к сообщению",
                "Поддерживаются фото, документы и архивы",
            ),
            _ => (
                IconKind::Chat,
                "Откройте чат или раздел Профиль",
                "В чате файл прикрепится к сообщению, в Профиле — обновит аватар",
            ),
        };
        content_stack = content_stack.push(
            container(
                container(
                    column![
                        icons::icon(icon_kind, 34.0, brand),
                        text(title)
                            .size(15)
                            .font(style::font_semibold())
                            .color(pal.text_primary),
                        text(subtitle).size(12).color(pal.text_muted),
                    ]
                    .spacing(8)
                    .align_x(Alignment::Center),
                )
                .padding([28, 36])
                .style(move |_| container::Style {
                    background: Some(bg.into()),
                    border: Border {
                        radius: border::Radius::from(16.0),
                        width: 2.0,
                        color: brand,
                    },
                    ..Default::default()
                }),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style({
                let backdrop = pal.backdrop;
                move |_| container::Style {
                    background: Some(backdrop.into()),
                    ..Default::default()
                }
            }),
        );
    }

    if let Some(inc) = &ws.incoming_call
        && ws.active_call.is_none()
    {
        content_stack = content_stack.push(render_incoming_call_overlay(
            ws,
            inc,
            pal,
            ws.anim.pulse_phase,
        ));
    }

    if !matches!(ws.modal, ActiveModal::None) {
        let ease = style::ease_out_cubic(ws.anim.modal);
        let backdrop_col = Color {
            a: pal.backdrop.a * ease,
            ..pal.backdrop
        };
        let lift = (1.0 - ease) * 20.0;
        let modal_body = mouse_area(view_pages::render_modal(ws, pal)).on_press(Action::Noop);
        let overlay = mouse_area(
            container(modal_body)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: lift,
                    right: 0.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(backdrop_col.into()),
                    ..Default::default()
                }),
        )
        .on_press(Action::CloseModal);
        content_stack = content_stack.push(overlay);
    }

    if let Some(picker) = &ws.picker {
        let ease = style::ease_out_cubic(ws.anim.picker);
        let backdrop_col = Color::from_rgba(0.03, 0.05, 0.10, 0.45 * ease);
        let lift = (1.0 - ease) * 16.0;
        let picker_body =
            mouse_area(view_pages::render_picker_overlay(ws, picker, pal)).on_press(Action::Noop);
        let picker_overlay = mouse_area(
            container(picker_body)
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: lift,
                    right: 0.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    background: Some(backdrop_col.into()),
                    ..Default::default()
                }),
        )
        .on_press(Action::PickerClose);
        content_stack = content_stack.push(picker_overlay);
    }

    if let Some(lb) = &ws.lightbox {
        content_stack = content_stack.push(render_lightbox_overlay(ws, lb, pal));
    }

    if let Some(drag) = &ws.kanban_drag
        && drag.started
    {
        content_stack = content_stack.push(view_pages::kanban::render_drag_ghost(drag, pal));
    }

    if let Some(call) = &ws.active_call
        && call.pip_open
        && let Some(pres) = &call.presentation
        && (ws.section != NavSection::Call || call.stage_collapsed)
    {
        content_stack = content_stack.push(render_stage_pip_overlay(ws, call, pres, pal));
    }

    content_stack.into()
}
