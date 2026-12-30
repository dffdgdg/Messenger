//! Modal builders extracted from `view_pages::modals`.

use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{Alignment, Border, Color, Element, Length};
use messenger_protocol::ids::{PollId, UserId};

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace, view_chat};

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Telegram-style poll results dialog grouped by option"
)]
pub(super) fn render_poll_results_modal<'a>(
    ws: &'a Workspace,
    poll_id: PollId,
    question: &'a str,
    pal: &Palette,
) -> Element<'a, Action> {
    let p_close = *pal;
    let poll = ws
        .messages
        .iter()
        .chain(ws.drawer_polls.iter())
        .filter_map(|m| m.poll.as_ref())
        .find(|p| p.id == poll_id);

    let Some(poll) = poll else {
        return style::modal_card(
            pal,
            380.0,
            22,
            column![
                row![
                    text("Результаты")
                        .size(16)
                        .font(style::font_semibold())
                        .color(pal.text_primary),
                    space::horizontal(),
                    button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                        .padding(4)
                        .style(move |_, status| style::ghost_button_style(&p_close, status))
                        .on_press(Action::CloseModal),
                ]
                .align_y(Alignment::Center),
                text("Опрос не найден").size(13).color(pal.text_secondary),
            ]
            .spacing(12),
        );
    };

    let subtitle = if poll.is_anonymous {
        "Анонимный опрос".to_owned()
    } else if poll.total_votes == 0 {
        "Нет голосов".to_owned()
    } else {
        format::ru_plural(poll.total_votes, "голос", "голоса", "голосов")
    };

    let header = container(
        column![
            row![
                text("Результаты")
                    .size(16)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                space::horizontal(),
                button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                    .padding(4)
                    .style(move |_, status| style::ghost_button_style(&p_close, status))
                    .on_press(Action::CloseModal),
            ]
            .width(Length::Fill)
            .align_y(Alignment::Center),
            text(question)
                .size(14)
                .font(style::font_semibold())
                .color(pal.text_primary),
            text(subtitle).size(12).color(pal.text_muted),
        ]
        .spacing(4)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding(iced::Padding {
        top: 18.0,
        right: 22.0,
        bottom: 12.0,
        left: 22.0,
    });

    if poll.is_anonymous {
        return style::modal_card(
            pal,
            410.0,
            0,
            column![
                header,
                container(
                    text("Опрос анонимный — список проголосовавших скрыт.")
                        .size(13)
                        .color(pal.text_secondary),
                )
                .padding(iced::Padding {
                    top: 6.0,
                    right: 22.0,
                    bottom: 22.0,
                    left: 22.0,
                }),
            ]
            .width(Length::Fill),
        );
    }

    let mut sections = column![].spacing(0).width(Length::Fill);
    for opt in &poll.options {
        let pct = format::format_poll_pct(opt.votes_count, poll.total_votes);
        let strip_bg = pal.surface_alt;
        let strip_border = pal.border;
        sections = sections.push(
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fixed(1.0))
                .style(move |_| container::Style {
                    background: Some(strip_border.into()),
                    ..Default::default()
                }),
        );
        sections = sections.push(
            container(
                row![
                    text(format!("{} — {pct}%", opt.text))
                        .size(12)
                        .font(style::font_medium())
                        .color(pal.text_muted),
                    space::horizontal(),
                    text(format::ru_plural(
                        opt.votes_count,
                        "голос",
                        "голоса",
                        "голосов",
                    ))
                    .size(12)
                    .color(pal.text_muted),
                ]
                .align_y(Alignment::Center)
                .width(Length::Fill),
            )
            .width(Length::Fill)
            .padding([8, 22])
            .style(move |_| container::Style {
                background: Some(strip_bg.into()),
                ..Default::default()
            }),
        );
        sections = sections.push(
            container(space::horizontal())
                .width(Length::Fill)
                .height(Length::Fixed(1.0))
                .style(move |_| container::Style {
                    background: Some(strip_border.into()),
                    ..Default::default()
                }),
        );

        let entries: Vec<(UserId, Option<chrono::DateTime<chrono::Utc>>)> = if opt.votes.is_empty()
        {
            opt.voter_ids.iter().map(|&uid| (uid, None)).collect()
        } else {
            opt.votes
                .iter()
                .rev()
                .map(|v| (v.user_id, Some(v.voted_at)))
                .collect()
        };

        for (uid, voted_at) in entries {
            let hover_bg = pal.surface_hover;
            let mut row_el = row![
                view_chat::render_user_avatar_plain(ws, uid, 38.0),
                text(format::resolve_user_name(&ws.users, uid))
                    .size(13)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                space::horizontal(),
            ]
            .spacing(12)
            .align_y(Alignment::Center)
            .width(Length::Fill);

            if let Some(ts) = voted_at {
                row_el = row_el.push(
                    column![
                        text(format::format_date_dmy(ts))
                            .size(11)
                            .color(pal.brand_text),
                        text(format::format_time_hm_short(ts))
                            .size(11)
                            .color(pal.text_primary),
                    ]
                    .spacing(1)
                    .align_x(Alignment::End),
                );
            }

            sections = sections.push(
                button(row_el)
                    .width(Length::Fill)
                    .padding([8, 22])
                    .style(move |_, status| button::Style {
                        background: matches!(status, button::Status::Hovered)
                            .then_some(hover_bg.into()),
                        border: Border::default(),
                        ..Default::default()
                    })
                    .on_press(Action::OpenUserProfileModal(uid)),
            );
        }
    }

    sections = sections.push(space::vertical().height(Length::Fixed(10.0)));
    let body = container(style::styled_scroll(pal, sections).height(Length::Shrink))
        .width(Length::Fill)
        .max_height(460.0);

    style::modal_card(pal, 420.0, 0, column![header, body].width(Length::Fill))
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for structured Create Poll modal with dynamic option inputs"
)]
pub(super) fn render_create_poll_modal<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    let draft = &ws.poll_draft;
    let p_close = *pal;
    let p_q = *pal;
    let p_add = *pal;
    let p_cancel = *pal;
    let p_submit = *pal;
    let can_remove = draft.options.len() > 2;
    let non_empty_opts = draft
        .options
        .iter()
        .filter(|s| !s.trim().is_empty())
        .count();
    let can_submit = !draft.question.trim().is_empty() && non_empty_opts >= 2;

    let mut opts_col = column![].spacing(8).width(Length::Fill);
    for (idx, val) in draft.options.iter().enumerate() {
        let p_opt = *pal;
        let p_rm = *pal;
        let mut r = row![
            text_input(&format!("Вариант {}", idx + 1), val)
                .on_input(move |value| Action::PollOptionChanged { index: idx, value })
                .padding([8, 12])
                .size(13)
                .style(move |_, status| style::login_input_style(&p_opt, status)),
        ]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill);
        if can_remove {
            r = r.push(
                button(icons::icon(IconKind::Close, 14.0, pal.text_muted))
                    .padding(6)
                    .style(move |_, status| style::ghost_button_style(&p_rm, status))
                    .on_press(Action::RemovePollOption(idx)),
            );
        }
        opts_col = opts_col.push(r);
    }

    let mut body = column![
        row![
            text("Новый опрос")
                .size(17)
                .font(style::font_bold())
                .color(pal.text_primary),
            space::horizontal(),
            button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                .padding(4)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::CloseModal),
        ]
        .align_y(Alignment::Center),
        text("ВОПРОС")
            .size(10)
            .font(style::font_semibold())
            .color(pal.text_muted),
        text_input("Задайте вопрос...", &draft.question)
            .on_input(Action::PollQuestionChanged)
            .padding([9, 12])
            .size(13)
            .style(move |_, status| style::login_input_style(&p_q, status)),
        text("ВАРИАНТЫ ОТВЕТА")
            .size(10)
            .font(style::font_semibold())
            .color(pal.text_muted),
        container(style::styled_scroll(pal, opts_col).height(Length::Shrink)).max_height(240.0),
    ]
    .spacing(10)
    .width(Length::Fill);

    if draft.options.len() < 10 {
        body = body.push(
            button(
                row![
                    icons::icon(IconKind::Plus, 14.0, pal.brand_text),
                    text("Добавить вариант")
                        .size(12)
                        .font(style::font_semibold())
                        .color(pal.brand_text),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .padding([7, 12])
            .style(move |_, status| style::outline_button(&p_add, status))
            .on_press(Action::AddPollOption),
        );
    }

    body = body.push(style::soft_card(
        pal,
        12.0,
        12,
        column![
            row![
                text("Анонимный опрос").size(13).color(pal.text_primary),
                space::horizontal(),
                style::toggle_switch(
                    pal,
                    draft.is_anonymous,
                    Action::PollAnonymousToggled(!draft.is_anonymous),
                ),
            ]
            .align_y(Alignment::Center),
            style::divider_h(pal),
            row![
                text("Несколько ответов").size(13).color(pal.text_primary),
                space::horizontal(),
                style::toggle_switch(
                    pal,
                    draft.allows_multiple,
                    Action::PollMultiToggled(!draft.allows_multiple),
                ),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    ));

    body = body.push(
        row![
            space::horizontal(),
            button(text("Отмена").size(13).color(pal.text_secondary))
                .padding([8, 16])
                .style(move |_, status| style::outline_button(&p_cancel, status))
                .on_press(Action::CloseModal),
            button(
                text("Опубликовать")
                    .size(13)
                    .font(style::font_semibold())
                    .color(Color::WHITE),
            )
            .padding([8, 18])
            .style(move |_, status| style::primary_button(&p_submit, can_submit, status))
            .on_press_maybe(can_submit.then_some(Action::SubmitPoll)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    style::modal_card(pal, 430.0, 22, body)
}
