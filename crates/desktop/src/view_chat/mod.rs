//! Chat & Contacts workspace matching **`ВнутрьСеть`**: collapsible list, grouped feed, composer, drawer.

mod avatars;
mod cards;
mod composer;
mod drawer;
mod feed;
mod list_panel;

pub use avatars::{render_chat_avatar, render_user_avatar_plain, render_user_avatar_with_dot};
use drawer::render_right_drawer;
use feed::render_chat_center;
pub use list_panel::{SearchHitTarget, collect_search_targets, render_global_search_dropdown};
use list_panel::{
    render_collapsed_strip, render_empty_center, render_expanded_list, render_search_panel,
};

use iced::widget::{container, mouse_area, row, space, stack};
use iced::{Alignment, Border, Color, Element, Length};
use messenger_protocol::chat::ChatDto;

use crate::style::{self, Palette};
use crate::{Action, ResizePanel, Workspace};

pub fn render_chat_workspace<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let layout_cfg = ws.responsive_layout();
    let mut layout = row![].width(Length::Fill).height(Length::Fill);

    if layout_cfg.show_list {
        let panel_width = if layout_cfg.list_full_width {
            None
        } else {
            Some(layout_cfg.effective_list_width)
        };
        let list_panel = if ws.list_collapsed && !layout_cfg.list_full_width {
            render_collapsed_strip(ws, pal)
        } else if ws.panel_search.active {
            render_search_panel(ws, pal, panel_width, layout_cfg.effective_list_width)
        } else {
            render_expanded_list(ws, pal, panel_width, layout_cfg.effective_list_width)
        };
        layout = layout.push(list_panel);
        if layout_cfg.show_chat && !layout_cfg.list_full_width {
            layout = layout.push(style::resize_splitter(
                pal,
                ws.resizing_panel == Some(ResizePanel::ChatsList),
                Action::StartResize(ResizePanel::ChatsList),
            ));
        }
    }

    if layout_cfg.show_chat {
        if ws.narrow_show_drawer
            && !layout_cfg.can_show_drawer
            && !layout_cfg.show_list
            && let Some(cid) = ws.selected_chat_id
            && let Some(chat) = ws.chats.iter().find(|c| c.id == cid)
        {
            layout = layout.push(render_right_drawer(ws, chat, pal, true));
        } else {
            let center = ws.selected_chat_id.and_then(|cid| {
                ws.chats
                    .iter()
                    .find(|c| c.id == cid)
                    .map(|chat| render_chat_center(ws, chat, pal))
            });
            let center_el = center.unwrap_or_else(|| render_empty_center(pal));

            if ws.narrow_show_drawer
                && !layout_cfg.can_show_drawer
                && layout_cfg.show_list
                && let Some(cid) = ws.selected_chat_id
                && let Some(chat) = ws.chats.iter().find(|c| c.id == cid)
            {
                layout = layout.push(render_overlay_right_drawer(ws, chat, pal, center_el));
            } else {
                layout = layout.push(center_el);

                let drawer_ease = style::ease_out_cubic(ws.anim.drawer);
                if layout_cfg.can_show_drawer
                    && (layout_cfg.show_drawer || drawer_ease > 0.01)
                    && let Some(cid) = ws.selected_chat_id
                    && let Some(chat) = ws.chats.iter().find(|c| c.id == cid)
                {
                    let w = (318.0 * drawer_ease).round();
                    if w >= 2.0 {
                        layout = layout.push(style::divider_v(pal));
                        layout = layout.push(
                            container(render_right_drawer(ws, chat, pal, false))
                                .width(Length::Fixed(w))
                                .height(Length::Fill)
                                .clip(true),
                        );
                    }
                }
            }
        }
    }

    layout.into()
}

fn render_overlay_right_drawer<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
    center_el: Element<'a, Action>,
) -> Element<'a, Action> {
    let bg = pal.surface;
    let border_col = pal.border;
    let shadow_a = if pal.is_light { 0.16 } else { 0.45 };
    let scrim = Color::from_rgba(0.0, 0.0, 0.0, if pal.is_light { 0.18 } else { 0.34 });
    let overlay_drawer = container(render_right_drawer(ws, chat, pal, false))
        .width(Length::Fixed(318.0))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                width: 1.0,
                color: border_col,
                ..Default::default()
            },
            shadow: iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, shadow_a),
                offset: iced::Vector::new(-4.0, 0.0),
                blur_radius: 18.0,
            },
            ..Default::default()
        });
    let overlay_layer = stack![
        mouse_area(
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(scrim.into()),
                    ..Default::default()
                }),
        )
        .on_press(Action::NarrowShowDrawer(false)),
        container(overlay_drawer)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::End),
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    stack![center_el, overlay_layer]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
