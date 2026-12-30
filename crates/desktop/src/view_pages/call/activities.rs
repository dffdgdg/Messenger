use iced::widget::{button, column, container, row, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};
use messenger_protocol::ids::UserId;

use crate::format;
use crate::style::{self, Palette};
use crate::{Action, Workspace};
#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for synchronized call timer controls and presets"
)]
pub(super) fn render_shared_timer_stage<'a>(
    duration_secs: u32,
    remaining_secs: u32,
    running: bool,
    updated_at_ms: i64,
    pal: &Palette,
) -> Element<'a, Action> {
    use messenger_protocol::call::CallActivityAction;

    let now_ms = chrono::Utc::now().timestamp_millis();
    let elapsed = if running {
        ((now_ms - updated_at_ms).max(0) / 1000).cast_unsigned()
    } else {
        0
    };
    let rem = u64::from(remaining_secs).saturating_sub(elapsed);
    let p_tog = *pal;
    let p_rst = *pal;

    let mut presets = row![].spacing(8).align_y(Alignment::Center);
    for (label, secs) in [
        ("5 мин", 5 * 60),
        ("15 мин", 15 * 60),
        ("25 мин", 25 * 60),
        ("45 мин", 45 * 60),
    ] {
        let active = duration_secs == secs;
        let p_p = *pal;
        presets = presets.push(
            button(
                text(label)
                    .size(12)
                    .font(style::font_medium())
                    .color(if active {
                        Color::WHITE
                    } else {
                        pal.text_secondary
                    }),
            )
            .padding([6, 12])
            .style(move |_, status| {
                if active {
                    style::primary_button(&p_p, true, status)
                } else {
                    style::outline_button(&p_p, status)
                }
            })
            .on_press(Action::CallActivitySend(CallActivityAction::TimerReset {
                duration_secs: secs,
            })),
        );
    }

    container(style::surface_card(
        pal,
        18.0,
        28,
        column![
            text("ОБЩИЙ ТАЙМЕР")
                .size(11)
                .font(style::font_semibold())
                .color(pal.text_muted),
            text(crate::screen_share::format_countdown(rem))
                .size(64)
                .font(style::font_bold())
                .color(if rem == 0 {
                    pal.danger
                } else {
                    pal.text_primary
                }),
            text(if rem == 0 {
                "Время вышло!"
            } else if running {
                "Идёт синхронный отсчёт для всех участников"
            } else {
                "На паузе"
            })
            .size(13)
            .color(pal.text_secondary),
            row![
                button(
                    text(if running { "Пауза" } else { "Старт" })
                        .size(13)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([9, 22])
                .style(move |_, status| style::primary_button(&p_tog, true, status))
                .on_press(Action::CallActivitySend(CallActivityAction::TimerToggle)),
                button(
                    text("Сброс")
                        .size(13)
                        .font(style::font_medium())
                        .color(pal.text_secondary),
                )
                .padding([9, 18])
                .style(move |_, status| style::outline_button(&p_rst, status))
                .on_press(Action::CallActivitySend(
                    CallActivityAction::TimerReset { duration_secs }
                )),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            presets,
        ]
        .spacing(16)
        .align_x(Alignment::Center),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "collaborative Fibonacci planning poker activity stage with hidden cards until reveal"
)]
pub(super) fn render_planning_poker_stage<'a>(
    ws: &'a Workspace,
    call: &'a crate::ActiveCallSession,
    topic: &'a str,
    revealed: bool,
    voted_user_ids: &'a [UserId],
    revealed_votes: &'a std::collections::BTreeMap<UserId, String>,
    pal: &Palette,
) -> Element<'a, Action> {
    use messenger_protocol::call::CallActivityAction;

    let p_in = *pal;
    let p_rev = *pal;
    let p_rst = *pal;
    let my_voted = voted_user_ids.contains(&ws.user.id);
    let my_revealed_card = revealed_votes.get(&ws.user.id).map(String::as_str);

    let mut deck = row![].spacing(8).align_y(Alignment::Center);
    for card in ["1", "2", "3", "5", "8", "13", "21", "?"] {
        let selected = my_revealed_card == Some(card);
        let p_c = *pal;
        deck = deck.push(
            button(
                container(
                    text(card)
                        .size(18)
                        .font(style::font_bold())
                        .color(if selected {
                            Color::WHITE
                        } else {
                            pal.text_primary
                        }),
                )
                .width(Length::Fixed(48.0))
                .height(Length::Fixed(64.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .padding(0)
            .style(move |_, status| {
                if selected {
                    style::primary_button(&p_c, true, status)
                } else {
                    style::outline_button(&p_c, status)
                }
            })
            .on_press_maybe((!revealed).then(|| {
                Action::CallActivitySend(CallActivityAction::PokerVote {
                    card: card.to_owned(),
                })
            })),
        );
    }

    let mut votes_row = row![].spacing(10).align_y(Alignment::Center);
    let mut numeric_sum = 0_u32;
    let mut numeric_count = 0_u32;
    for &uid in &call.participants {
        let name = format::resolve_user_name(&ws.users, uid);
        let has_vote = voted_user_ids.contains(&uid);
        let card_label = if revealed {
            if let Some(val) = revealed_votes.get(&uid) {
                if let Ok(n) = val.parse::<u32>() {
                    numeric_sum = numeric_sum.saturating_add(n);
                    numeric_count = numeric_count.saturating_add(1);
                }
                val.as_str()
            } else {
                "—"
            }
        } else if has_vote {
            "✓"
        } else {
            "…"
        };
        let fill = if revealed && has_vote {
            pal.brand_soft
        } else if has_vote {
            Color::from_rgba(pal.ok.r, pal.ok.g, pal.ok.b, 0.16)
        } else {
            pal.pill_bg
        };
        let fg = if revealed && has_vote {
            pal.brand_text
        } else if has_vote {
            pal.ok
        } else {
            pal.text_muted
        };
        votes_row = votes_row.push(
            column![
                container(text(card_label).size(18).font(style::font_bold()).color(fg))
                    .width(Length::Fixed(48.0))
                    .height(Length::Fixed(60.0))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .style(move |_| container::Style {
                        background: Some(fill.into()),
                        border: Border {
                            radius: border::Radius::from(10.0),
                            width: 1.0,
                            color: fg,
                        },
                        ..Default::default()
                    }),
                container(
                    text(name)
                        .size(10)
                        .wrapping(text::Wrapping::None)
                        .color(pal.text_secondary),
                )
                .width(Length::Fixed(72.0))
                .align_x(Alignment::Center)
                .clip(true),
            ]
            .spacing(4)
            .align_x(Alignment::Center),
        );
    }

    let summary_text = if revealed {
        if numeric_count > 0 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "displaying simple arithmetic mean of poker estimates"
            )]
            let avg = (numeric_sum as f32) / (numeric_count as f32);
            format!("Карты вскрыты · среднее: {avg:.1}")
        } else {
            "Карты вскрыты".to_owned()
        }
    } else if my_voted {
        format!(
            "Ваш голос принят · проголосовали: {} / {}",
            voted_user_ids.len(),
            call.participants.len().max(1)
        )
    } else {
        format!(
            "Выберите оценку · проголосовали: {} / {}",
            voted_user_ids.len(),
            call.participants.len().max(1)
        )
    };

    let next_topic = if call.poker_topic_draft.trim().is_empty() {
        topic.to_owned()
    } else {
        call.poker_topic_draft.trim().to_owned()
    };

    container(style::surface_card(
        pal,
        18.0,
        24,
        column![
            text("ПОКЕР ПЛАНИРОВАНИЯ")
                .size(11)
                .font(style::font_semibold())
                .color(pal.text_muted),
            text(if topic.is_empty() {
                "Оценка задачи"
            } else {
                topic
            })
            .size(20)
            .font(style::font_bold())
            .color(pal.text_primary),
            text(summary_text).size(12).color(pal.text_secondary),
            votes_row,
            deck,
            row![
                text_input("Тема следующего раунда…", &call.poker_topic_draft)
                    .on_input(Action::PokerTopicDraftChanged)
                    .padding([7, 10])
                    .size(12)
                    .width(Length::Fixed(220.0))
                    .style(move |_, status| style::login_input_style(&p_in, status)),
                button(
                    text("Вскрыть карты")
                        .size(12)
                        .font(style::font_semibold())
                        .color(Color::WHITE),
                )
                .padding([8, 14])
                .style(move |_, status| style::primary_button(&p_rev, !revealed, status))
                .on_press_maybe(
                    (!revealed)
                        .then_some(Action::CallActivitySend(CallActivityAction::PokerReveal,)),
                ),
                button(
                    text("Новый раунд")
                        .size(12)
                        .font(style::font_medium())
                        .color(pal.text_secondary),
                )
                .padding([8, 14])
                .style(move |_, status| style::outline_button(&p_rst, status))
                .on_press(Action::CallActivitySend(
                    CallActivityAction::PokerReset { topic: next_topic }
                )),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(14)
        .align_x(Alignment::Center),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .into()
}
