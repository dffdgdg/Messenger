//! Modal builders extracted from `view_pages::modals`.

use iced::widget::{button, column, container, row, space, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, PickerTarget, Workspace};

fn filter_pill<'a>(
    pal: &Palette,
    kind: Option<IconKind>,
    label: &'static str,
    active: bool,
    on_press: Action,
) -> Element<'a, Action> {
    let fg = if active {
        Color::WHITE
    } else {
        pal.text_secondary
    };
    let p = *pal;
    let mut inner = row![].spacing(5).align_y(Alignment::Center);
    if let Some(k) = kind {
        inner = inner.push(icons::icon(k, 13.0, fg));
    }
    inner = inner.push(
        text(label)
            .size(12)
            .wrapping(text::Wrapping::None)
            .font(if active {
                style::font_semibold()
            } else {
                style::font_medium()
            })
            .color(fg),
    );
    button(inner)
        .padding([6, 12])
        .style(move |_, status| {
            if active {
                style::primary_button(&p, true, status)
            } else {
                style::outline_button(&p, status)
            }
        })
        .on_press(on_press)
        .into()
}

fn filter_picker_field<'a>(
    pal: &Palette,
    icon_kind: IconKind,
    value_label: String,
    is_placeholder: bool,
    target: PickerTarget,
) -> Element<'a, Action> {
    let p = *pal;
    button(
        row![
            icons::icon(icon_kind, 15.0, pal.text_muted),
            text(value_label).size(12).color(if is_placeholder {
                pal.text_muted
            } else {
                pal.text_primary
            }),
            space::horizontal(),
            icons::icon(IconKind::ChevronDown, 12.0, pal.text_muted),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .padding([8, 12])
    .style(move |_, status| style::selector_field_style(&p, status))
    .on_press(Action::OpenPicker(target))
    .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for adaptive Search Filters modal matching reference"
)]
pub(super) fn render_search_filters_modal<'a>(
    ws: &'a Workspace,
    pal: &Palette,
) -> Element<'a, Action> {
    use crate::SearchScope;
    use messenger_protocol::features::SearchContentFilter;

    let scope = ws.panel_search.draft_scope;
    let f = &ws.panel_search.draft_filters;
    let p_close = *pal;
    let p_reset = *pal;
    let p_apply = *pal;
    let p_d1 = *pal;
    let p_d2 = *pal;

    let modal_w = (ws.window_width - 28.0).clamp(300.0, 460.0);
    let compact_modal = modal_w < 430.0;
    let scope_content: Element<'a, Action> = if compact_modal {
        let mut r1 = row![
            filter_pill(
                pal,
                Some(IconKind::Search),
                "Все",
                scope == SearchScope::All,
                Action::SetDraftSearchScope(SearchScope::All),
            ),
            filter_pill(
                pal,
                Some(IconKind::Chat),
                "Чаты",
                scope == SearchScope::Chats,
                Action::SetDraftSearchScope(SearchScope::Chats),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let mut r2 = row![filter_pill(
            pal,
            Some(IconKind::Contacts),
            "Контакты",
            scope == SearchScope::Contacts,
            Action::SetDraftSearchScope(SearchScope::Contacts),
        ),]
        .spacing(6)
        .align_y(Alignment::Center);
        if ws.selected_chat_id.is_some() {
            r2 = r2.push(filter_pill(
                pal,
                Some(IconKind::Pin),
                "Этот чат",
                scope == SearchScope::ThisChat,
                Action::SetDraftSearchScope(SearchScope::ThisChat),
            ));
        }
        let _ = &mut r1;
        column![r1, r2].spacing(6).into()
    } else {
        let mut scope_row = row![
            filter_pill(
                pal,
                Some(IconKind::Search),
                "Все",
                scope == SearchScope::All,
                Action::SetDraftSearchScope(SearchScope::All),
            ),
            filter_pill(
                pal,
                Some(IconKind::Chat),
                "Чаты",
                scope == SearchScope::Chats,
                Action::SetDraftSearchScope(SearchScope::Chats),
            ),
            filter_pill(
                pal,
                Some(IconKind::Contacts),
                "Контакты",
                scope == SearchScope::Contacts,
                Action::SetDraftSearchScope(SearchScope::Contacts),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        if ws.selected_chat_id.is_some() {
            scope_row = scope_row.push(filter_pill(
                pal,
                Some(IconKind::Pin),
                "Этот чат",
                scope == SearchScope::ThisChat,
                Action::SetDraftSearchScope(SearchScope::ThisChat),
            ));
        }
        scope_row.into()
    };

    let mut body = column![
        row![
            column![
                text("Фильтры поиска")
                    .size(18)
                    .font(style::font_bold())
                    .color(pal.text_primary),
                text("Уточните параметры поиска")
                    .size(12)
                    .color(pal.text_muted),
            ]
            .spacing(2),
            space::horizontal(),
            button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
                .padding(5)
                .style(move |_, status| style::ghost_button_style(&p_close, status))
                .on_press(Action::CloseModal),
        ]
        .align_y(Alignment::Center),
        text("ОБЛАСТЬ ПОИСКА")
            .size(10)
            .font(style::font_semibold())
            .color(pal.text_muted),
        style::soft_card(pal, 12.0, 10, scope_content),
    ]
    .spacing(10)
    .width(Length::Fill);

    if scope == SearchScope::Contacts {
        let dept_label = f.department_id.map_or_else(
            || "Любой отдел".to_owned(),
            |did| {
                ws.departments
                    .iter()
                    .find(|d| d.id == did)
                    .map_or_else(|| "Любой отдел".to_owned(), |d| d.name.clone())
            },
        );
        body = body
            .push(
                text("ОТДЕЛ")
                    .size(10)
                    .font(style::font_semibold())
                    .color(pal.text_muted),
            )
            .push(filter_picker_field(
                pal,
                IconKind::Department,
                dept_label,
                f.department_id.is_none(),
                PickerTarget::SearchDepartment,
            ))
            .push(
                text("СТАТУС")
                    .size(10)
                    .font(style::font_semibold())
                    .color(pal.text_muted),
            )
            .push(style::soft_card(
                pal,
                12.0,
                10,
                row![
                    filter_pill(
                        pal,
                        None,
                        "Все контакты",
                        !f.online_only,
                        Action::ToggleDraftSearchOnline(false),
                    ),
                    filter_pill(
                        pal,
                        None,
                        "Только в сети",
                        f.online_only,
                        Action::ToggleDraftSearchOnline(true),
                    ),
                ]
                .spacing(6),
            ));
    } else {
        let sender_label = f.sender_id.map_or_else(
            || "Любой пользователь".to_owned(),
            |uid| format::resolve_user_name(&ws.users, uid),
        );
        body = body
            .push(
                text("ОТ КОГО")
                    .size(10)
                    .font(style::font_semibold())
                    .color(pal.text_muted),
            )
            .push(filter_picker_field(
                pal,
                IconKind::Group,
                sender_label,
                f.sender_id.is_none(),
                PickerTarget::SearchSender,
            ));

        if scope != SearchScope::ThisChat {
            let chat_label = f.chat_id.map_or_else(
                || "Любой чат".to_owned(),
                |cid| {
                    ws.chats.iter().find(|c| c.id == cid).map_or_else(
                        || "Любой чат".to_owned(),
                        |c| format::format_chat_title(c, &ws.users),
                    )
                },
            );
            body = body
                .push(
                    text("В ЧАТЕ")
                        .size(10)
                        .font(style::font_semibold())
                        .color(pal.text_muted),
                )
                .push(filter_picker_field(
                    pal,
                    IconKind::Chat,
                    chat_label,
                    f.chat_id.is_none(),
                    PickerTarget::SearchChat,
                ));
        }

        body = body
            .push(
                text("ПЕРИОД")
                    .size(10)
                    .font(style::font_semibold())
                    .color(pal.text_muted),
            )
            .push(style::soft_card(
                pal,
                12.0,
                10,
                row![
                    column![
                        text("С").size(10).color(pal.text_muted),
                        text_input("ДД.ММ.ГГГГ", &f.date_from)
                            .on_input(Action::SetDraftSearchDateFrom)
                            .padding([7, 10])
                            .size(12)
                            .style(move |_, status| style::search_input_style(&p_d1, status)),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                    column![
                        text("По").size(10).color(pal.text_muted),
                        text_input("ДД.ММ.ГГГГ", &f.date_to)
                            .on_input(Action::SetDraftSearchDateTo)
                            .padding([7, 10])
                            .size(12)
                            .style(move |_, status| style::search_input_style(&p_d2, status)),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                ]
                .spacing(10),
            ))
            .push(
                text("ТИП КОНТЕНТА")
                    .size(10)
                    .font(style::font_semibold())
                    .color(pal.text_muted),
            );
        let content_card: Element<'a, Action> = if compact_modal {
            style::soft_card(
                pal,
                12.0,
                10,
                column![
                    row![
                        filter_pill(
                            pal,
                            Some(IconKind::Search),
                            "Любой",
                            f.content_type == SearchContentFilter::Any,
                            Action::SetDraftSearchContent(SearchContentFilter::Any),
                        ),
                        filter_pill(
                            pal,
                            Some(IconKind::File),
                            "Текст",
                            f.content_type == SearchContentFilter::Text,
                            Action::SetDraftSearchContent(SearchContentFilter::Text),
                        ),
                    ]
                    .spacing(6),
                    row![
                        filter_pill(
                            pal,
                            Some(IconKind::Clip),
                            "Файлы",
                            f.content_type == SearchContentFilter::Files,
                            Action::SetDraftSearchContent(SearchContentFilter::Files),
                        ),
                        filter_pill(
                            pal,
                            Some(IconKind::Mic),
                            "Голосовые",
                            f.content_type == SearchContentFilter::Voice,
                            Action::SetDraftSearchContent(SearchContentFilter::Voice),
                        ),
                    ]
                    .spacing(6),
                    row![filter_pill(
                        pal,
                        Some(IconKind::Poll),
                        "Опросы",
                        f.content_type == SearchContentFilter::Polls,
                        Action::SetDraftSearchContent(SearchContentFilter::Polls),
                    ),]
                    .spacing(6),
                ]
                .spacing(6),
            )
        } else {
            style::soft_card(
                pal,
                12.0,
                10,
                column![
                    row![
                        filter_pill(
                            pal,
                            Some(IconKind::Search),
                            "Любой",
                            f.content_type == SearchContentFilter::Any,
                            Action::SetDraftSearchContent(SearchContentFilter::Any),
                        ),
                        filter_pill(
                            pal,
                            Some(IconKind::File),
                            "Текст",
                            f.content_type == SearchContentFilter::Text,
                            Action::SetDraftSearchContent(SearchContentFilter::Text),
                        ),
                        filter_pill(
                            pal,
                            Some(IconKind::Clip),
                            "Файлы",
                            f.content_type == SearchContentFilter::Files,
                            Action::SetDraftSearchContent(SearchContentFilter::Files),
                        ),
                    ]
                    .spacing(6),
                    row![
                        filter_pill(
                            pal,
                            Some(IconKind::Mic),
                            "Голосовые",
                            f.content_type == SearchContentFilter::Voice,
                            Action::SetDraftSearchContent(SearchContentFilter::Voice),
                        ),
                        filter_pill(
                            pal,
                            Some(IconKind::Poll),
                            "Опросы",
                            f.content_type == SearchContentFilter::Polls,
                            Action::SetDraftSearchContent(SearchContentFilter::Polls),
                        ),
                    ]
                    .spacing(6),
                ]
                .spacing(6),
            )
        };
        body = body.push(content_card);
    }

    body = body
        .push(space::vertical().height(Length::Fixed(4.0)))
        .push(
            row![
                button(
                    row![
                        icons::icon(IconKind::Refresh, 13.0, pal.text_secondary),
                        text("Сбросить")
                            .size(12)
                            .font(style::font_medium())
                            .color(pal.text_secondary),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([8, 14])
                .style(move |_, status| style::outline_button(&p_reset, status))
                .on_press(Action::ResetSearchFilters),
                space::horizontal(),
                button(
                    row![
                        icons::icon(IconKind::Check, 13.0, Color::WHITE),
                        text("Применить")
                            .size(12)
                            .font(style::font_semibold())
                            .color(Color::WHITE),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([8, 18])
                .style(move |_, status| style::primary_button(&p_apply, true, status))
                .on_press(Action::ApplySearchFilters),
            ]
            .align_y(Alignment::Center),
        );

    let max_body_h = (ws.window_height - 96.0).max(240.0);
    style::modal_card(
        pal,
        modal_w,
        if compact_modal { 16 } else { 22 },
        container(style::styled_scroll(pal, body).height(Length::Shrink)).max_height(max_body_h),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "Telegram-style calendar modal for jumping to a specific date in chat history"
)]
pub(super) fn render_jump_to_date_modal<'a>(
    ws: &'a Workspace,
    year: i32,
    month: u32,
    pal: &Palette,
) -> Element<'a, Action> {
    use chrono::Datelike as _;
    use std::collections::BTreeSet;

    const MONTHS_NOM: [&str; 12] = [
        "Январь",
        "Февраль",
        "Март",
        "Апрель",
        "Май",
        "Июнь",
        "Июль",
        "Август",
        "Сентябрь",
        "Октябрь",
        "Ноябрь",
        "Декабрь",
    ];
    const WEEKDAYS: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];

    let today = chrono::Local::now().date_naive();
    let loaded_dates: BTreeSet<chrono::NaiveDate> = ws
        .messages
        .iter()
        .map(|m| format::message_local_date(m.created_at))
        .collect();
    let month_idx = usize::try_from(month.saturating_sub(1)).unwrap_or(0);
    let month_label = format!(
        "{} {year} г.",
        MONTHS_NOM.get(month_idx).copied().unwrap_or("")
    );

    let p_prev = *pal;
    let p_next = *pal;
    let p_today = *pal;
    let p_close = *pal;
    let can_next = year < today.year() || (year == today.year() && month < today.month());

    let header = row![
        text(month_label)
            .size(16)
            .font(style::font_bold())
            .color(pal.text_primary),
        space::horizontal(),
        button(icons::icon(IconKind::ChevronLeft, 15.0, pal.text_secondary))
            .padding(6)
            .style(move |_, status| style::ghost_button_style(&p_prev, status))
            .on_press(Action::StepDatePickerMonth(-1)),
        button(icons::icon(
            IconKind::ChevronRight,
            15.0,
            if can_next {
                pal.text_secondary
            } else {
                pal.border_strong
            },
        ))
        .padding(6)
        .style(move |_, status| style::ghost_button_style(&p_next, status))
        .on_press_maybe(can_next.then_some(Action::StepDatePickerMonth(1))),
    ]
    .spacing(4)
    .align_y(Alignment::Center);

    let mut wd_row = row![].spacing(4).width(Length::Fill);
    for wd in WEEKDAYS {
        wd_row = wd_row.push(
            container(
                text(wd)
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_muted),
            )
            .width(Length::Fixed(38.0))
            .align_x(Alignment::Center),
        );
    }

    let first = chrono::NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(today);
    let lead_empty = first.weekday().num_days_from_monday() as usize;
    let (next_y, next_m) = if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    };
    let days_in_month = chrono::NaiveDate::from_ymd_opt(next_y, next_m, 1)
        .and_then(|d| d.pred_opt())
        .map_or(30, |d| d.day());

    let mut cells: Vec<Element<'a, Action>> = Vec::with_capacity(42);
    for _ in 0..lead_empty {
        cells.push(
            container(space::horizontal())
                .width(Length::Fixed(38.0))
                .height(Length::Fixed(38.0))
                .into(),
        );
    }
    for day in 1..=days_in_month {
        let Some(date) = chrono::NaiveDate::from_ymd_opt(year, month, day) else {
            continue;
        };
        let is_future = date > today;
        let is_today = date == today;
        let has_loaded = loaded_dates.contains(&date);
        let bg = if has_loaded {
            pal.brand_soft
        } else {
            Color::TRANSPARENT
        };
        let hover_bg = if has_loaded {
            Color {
                a: 0.34,
                ..pal.brand
            }
        } else {
            pal.surface_hover
        };
        let border_col = if is_today {
            pal.brand
        } else {
            Color::TRANSPARENT
        };
        let fg = if is_future {
            pal.text_muted
        } else if has_loaded || is_today {
            pal.text_primary
        } else {
            pal.text_secondary
        };
        cells.push(
            button(
                container(
                    text(day.to_string())
                        .size(12)
                        .font(if has_loaded || is_today {
                            style::font_semibold()
                        } else {
                            style::APP_FONT
                        })
                        .color(fg),
                )
                .width(Length::Fixed(38.0))
                .height(Length::Fixed(38.0))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
            )
            .padding(0)
            .style(move |_, status| button::Style {
                background: Some(
                    if !is_future
                        && matches!(status, button::Status::Hovered | button::Status::Pressed)
                    {
                        hover_bg
                    } else {
                        bg
                    }
                    .into(),
                ),
                border: Border {
                    radius: border::Radius::from(999.0),
                    width: if is_today { 1.5 } else { 0.0 },
                    color: border_col,
                },
                text_color: fg,
                ..Default::default()
            })
            .on_press_maybe((!is_future).then_some(Action::JumpToDate(date)))
            .into(),
        );
    }

    let mut grid = column![].spacing(4).width(Length::Fill);
    let mut iter = cells.into_iter();
    loop {
        let mut r = row![].spacing(4);
        let mut pushed = 0usize;
        for _ in 0..7 {
            if let Some(c) = iter.next() {
                r = r.push(c);
                pushed += 1;
            }
        }
        if pushed == 0 {
            break;
        }
        grid = grid.push(r);
    }

    let footer = row![
        button(
            text("Сегодня")
                .size(12)
                .font(style::font_medium())
                .color(pal.brand_text),
        )
        .padding([6, 12])
        .style(move |_, status| style::ghost_button_style(&p_today, status))
        .on_press(Action::JumpToDate(today)),
        space::horizontal(),
        button(
            text("Закрыть")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
        )
        .padding([6, 12])
        .style(move |_, status| style::ghost_button_style(&p_close, status))
        .on_press(Action::CloseModal),
    ]
    .align_y(Alignment::Center);

    style::modal_card(
        pal,
        322.0,
        16,
        column![header, wd_row, grid, style::divider_h(pal), footer]
            .spacing(10)
            .width(Length::Fill),
    )
}
