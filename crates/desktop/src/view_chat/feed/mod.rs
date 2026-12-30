mod header;
mod message_list;
mod message_row;
mod overlays;

pub(super) use self::header::{can_add_in_chat, can_pin_in_chat, can_send_in_chat};

use self::header::{render_chat_header, render_more_menu_dropdown, render_pinned_banner};
use self::message_list::render_message_feed;
use self::overlays::{
    render_mention_autocomplete, render_message_context_menu_overlay,
    render_shortcode_autocomplete, render_sticky_date_overlay,
};
use super::composer::render_composer;

use iced::widget::{button, column, container, mouse_area, row, space, stack, text};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::chat::ChatDto;

use crate::emoji_picker;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for chat center column with header, banners, feed, scroll FAB, and composer"
)]
pub(super) fn render_chat_center<'a>(
    ws: &'a Workspace,
    chat: &'a ChatDto,
    pal: &Palette,
) -> Element<'a, Action> {
    let mut below_header = column![];

    if let Some(call_state) = &ws.chat_active_call
        && ws
            .active_call
            .as_ref()
            .is_none_or(|c| c.call_id != call_state.call_id)
    {
        let bg = pal.brand_soft;
        let fg = pal.brand_text;
        let p_btn = *pal;
        below_header = below_header.push(
            container(
                row![
                    icons::icon(IconKind::Phone, 15.0, fg),
                    text(format!(
                        "Активный звонок ({} уч.)",
                        call_state.participant_ids.len()
                    ))
                    .size(12)
                    .font(style::font_medium())
                    .color(fg),
                    space::horizontal(),
                    button(
                        text("Присоединиться")
                            .size(12)
                            .font(style::font_semibold())
                            .color(Color::WHITE),
                    )
                    .padding([5, 12])
                    .style(move |_, status| style::primary_button(&p_btn, true, status))
                    .on_press(Action::JoinActiveCall(call_state.call_id)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 16])
            .style(move |_| container::Style {
                background: Some(bg.into()),
                ..Default::default()
            }),
        );
    }

    let pinned_count = ws.chat_counts.as_ref().map_or_else(
        || ws.messages.iter().filter(|m| m.pinned_at.is_some()).count(),
        |c| usize::try_from(c.pinned).unwrap_or(0),
    );
    if pinned_count > 0
        && let Some(pinned) = ws
            .pinned_messages
            .first()
            .or_else(|| ws.messages.iter().rev().find(|m| m.pinned_at.is_some()))
    {
        below_header = below_header.push(render_pinned_banner(ws, pinned, pinned_count, pal));
        below_header = below_header.push(style::divider_h(pal));
    }

    let feed_bg = pal.feed_bg;
    let fab_ease = style::ease_out_cubic(ws.anim.fab);
    let fab_overlay: Element<'a, Action> =
        if (ws.show_scroll_down || fab_ease > 0.02) && !ws.emoji_picker_open {
            let p_fab = *pal;
            let bg_fab = Color {
                a: fab_ease,
                ..pal.surface
            };
            let bcol_fab = Color {
                a: fab_ease,
                ..pal.border_strong
            };
            let ic_fab = Color {
                a: fab_ease,
                ..pal.text_primary
            };
            let sa = if pal.is_light { 0.14 } else { 0.44 } * fab_ease;
            container(
                button(
                    container(icons::icon(IconKind::ArrowDown, 16.0, ic_fab))
                        .width(Length::Fixed(38.0))
                        .height(Length::Fixed(38.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center)
                        .style(move |_| container::Style {
                            background: Some(bg_fab.into()),
                            border: Border {
                                radius: border::Radius::from(999.0),
                                width: 1.0,
                                color: bcol_fab,
                            },
                            shadow: iced::Shadow {
                                color: Color::from_rgba(0.0, 0.0, 0.0, sa),
                                offset: iced::Vector::new(0.0, 5.0),
                                blur_radius: 16.0,
                            },
                            ..Default::default()
                        }),
                )
                .padding(0)
                .style(move |_, status| style::ghost_button_style(&p_fab, status))
                .on_press(Action::ScrollFeedToBottom),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 20.0,
                bottom: 4.0 + 10.0 * fab_ease,
                left: 0.0,
            })
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .into()
        } else {
            container(space::horizontal())
                .width(Length::Fixed(0.0))
                .height(Length::Fixed(0.0))
                .into()
        };

    let emoji_overlay: Element<'a, Action> = if ws.emoji_picker_open {
        container(emoji_picker::render_emoji_picker(ws, pal))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: 0.0,
                right: 20.0,
                bottom: 8.0,
                left: 0.0,
            })
            .align_x(Alignment::End)
            .align_y(Alignment::End)
            .into()
    } else {
        container(space::horizontal())
            .width(Length::Fixed(0.0))
            .height(Length::Fixed(0.0))
            .into()
    };

    let mention_overlay = render_mention_autocomplete(ws, pal);
    let shortcode_overlay = render_shortcode_autocomplete(ws, pal);
    let sticky_date_overlay = render_sticky_date_overlay(ws, pal);
    let msg_menu_overlay = render_message_context_menu_overlay(ws, chat, pal);

    // Always keep `render_message_feed` mounted inside the same `stack!` layer 0 so toggling
    // overlays (sticky date, scroll-down FAB, emoji picker, @mention, :shortcode:, or context menu) never resets Scrollable state.
    let feed_view: Element<'a, Action> = stack![
        render_message_feed(ws, chat, pal),
        sticky_date_overlay,
        fab_overlay,
        mention_overlay,
        shortcode_overlay,
        emoji_overlay,
        msg_menu_overlay
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    let feed_area = container(column![feed_view, render_composer(ws, pal)])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(feed_bg.into()),
            ..Default::default()
        });

    below_header = below_header.push(feed_area);

    let body: Element<'a, Action> = if ws.more_menu_open {
        let menu_ease = style::ease_out_cubic(ws.anim.menu);
        stack![
            below_header,
            mouse_area(
                container(space::horizontal())
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .on_press(Action::ToggleMoreMenu),
            container(render_more_menu_dropdown(ws, chat, pal, menu_ease))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(iced::Padding {
                    top: 14.0 - 8.0 * menu_ease,
                    right: 18.0,
                    bottom: 0.0,
                    left: 0.0,
                })
                .align_x(Alignment::End)
                .align_y(Alignment::Start),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        below_header.into()
    };

    column![
        render_chat_header(ws, chat, pal),
        style::divider_h(pal),
        body
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
