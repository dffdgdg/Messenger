use chrono::{Datelike as _, Local, NaiveDate};
use iced::widget::{
    button, checkbox, column, container, mouse_area, row, scrollable, space, stack, text,
    text_editor, text_input,
};
use iced::{Alignment, Border, Color, Element, Length, border, mouse};
use messenger_protocol::department::DepartmentDto;
use messenger_protocol::kanban::{
    KanbanBoardSettingsDto, KanbanCardDto, KanbanColumn, KanbanPriority,
};

use crate::format;
use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::types::{
    KanbanCardDraft, KanbanFilterMode, KanbanPolicyField, KanbanSettingsDraft, PickerTarget,
};
use crate::{Action, Workspace, view_chat};

pub const fn column_label(col: KanbanColumn) -> &'static str {
    match col {
        KanbanColumn::Todo => "К выполнению",
        KanbanColumn::InProgress => "В работе",
        KanbanColumn::Review => "На проверке",
        KanbanColumn::Done => "Готово",
    }
}

pub const fn priority_label(priority: KanbanPriority) -> &'static str {
    match priority {
        KanbanPriority::Low => "Низкий",
        KanbanPriority::Medium => "Средний",
        KanbanPriority::High => "Высокий",
        KanbanPriority::Urgent => "Срочный",
    }
}

pub fn format_due_date_ru(date: NaiveDate) -> String {
    format!("{:02}.{:02}.{:04}", date.day(), date.month(), date.year())
}

pub fn parse_due_date_input(raw: &str) -> Result<Option<NaiveDate>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%d.%m.%Y") {
        return Ok(Some(d));
    }
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Ok(Some(d));
    }
    Err("Укажите дату в формате ДД.ММ.ГГГГ".to_owned())
}

pub fn parse_wip_input(raw: &str, label: &str) -> Result<Option<i32>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let parsed: i32 = trimmed
        .parse()
        .map_err(|_| format!("WIP-лимит для «{label}» должен быть числом от 1 до 100"))?;
    if !(1..=100).contains(&parsed) {
        return Err(format!("WIP-лимит для «{label}» должен быть от 1 до 100"));
    }
    Ok(Some(parsed))
}

pub fn parse_labels_input(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let clipped: String = trimmed.chars().take(24).collect();
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(&clipped))
        {
            out.push(clipped);
        }
        if out.len() >= 6 {
            break;
        }
    }
    out
}

fn is_dept_manager(ws: &Workspace, dept: &DepartmentDto) -> bool {
    ws.user.roles.is_admin || dept.head_id == Some(ws.user.id)
}

fn is_dept_id_manager(ws: &Workspace, dept_id: messenger_protocol::ids::DepartmentId) -> bool {
    ws.user.roles.is_admin
        || ws
            .departments
            .iter()
            .find(|d| d.id == dept_id)
            .is_some_and(|d| d.head_id == Some(ws.user.id))
}

fn board_settings_for(
    ws: &Workspace,
    dept_id: messenger_protocol::ids::DepartmentId,
) -> KanbanBoardSettingsDto {
    ws.kanban_settings
        .get(&dept_id)
        .cloned()
        .unwrap_or_else(|| KanbanBoardSettingsDto::default_for(dept_id))
}

fn column_accent(pal: &Palette, col: KanbanColumn) -> Color {
    match col {
        KanbanColumn::Todo => pal.text_muted,
        KanbanColumn::InProgress => pal.brand,
        KanbanColumn::Review => pal.warn,
        KanbanColumn::Done => pal.ok,
    }
}

fn priority_colors(pal: &Palette, priority: KanbanPriority) -> (Color, Color) {
    let base = match priority {
        KanbanPriority::Low => pal.text_muted,
        KanbanPriority::Medium => pal.brand,
        KanbanPriority::High => pal.warn,
        KanbanPriority::Urgent => pal.danger,
    };
    let bg = Color {
        a: if pal.is_light { 0.12 } else { 0.22 },
        ..base
    };
    (bg, base)
}

fn filter_cards<'a>(
    ws: &'a Workspace,
    cards: &'a [KanbanCardDto],
    col: KanbanColumn,
    today: NaiveDate,
) -> Vec<&'a KanbanCardDto> {
    let query_lc = ws.kanban_search_query.trim().to_lowercase();
    let mut out: Vec<&KanbanCardDto> = cards
        .iter()
        .filter(|c| c.column == col)
        .filter(|c| ws.kanban_show_archived || !c.is_archived)
        .filter(|c| match ws.kanban_filter {
            KanbanFilterMode::All => true,
            KanbanFilterMode::Mine => c.assignee_id == Some(ws.user.id),
            KanbanFilterMode::Urgent => {
                matches!(c.priority, KanbanPriority::High | KanbanPriority::Urgent)
            }
            KanbanFilterMode::Overdue => {
                c.column != KanbanColumn::Done && c.due_date.is_some_and(|d| d < today)
            }
        })
        .filter(|c| {
            if query_lc.is_empty() {
                return true;
            }
            let assignee_match = c
                .assignee_id
                .and_then(|uid| ws.users.get(&uid))
                .is_some_and(|u| {
                    format::format_display_name(u)
                        .to_lowercase()
                        .contains(&query_lc)
                        || u.username.to_lowercase().contains(&query_lc)
                });
            c.title.to_lowercase().contains(&query_lc)
                || c.description.to_lowercase().contains(&query_lc)
                || c.labels
                    .iter()
                    .any(|lbl| lbl.to_lowercase().contains(&query_lc))
                || assignee_match
        })
        .collect();
    out.sort_by_key(|c| (c.is_archived, c.position, c.id.get()));
    out
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for Kanban v2 toolbar, policy chips, export, and columns"
)]
pub(super) fn render_kanban_board<'a>(
    ws: &'a Workspace,
    dept: &'a DepartmentDto,
    pal: &Palette,
    compact: bool,
) -> Element<'a, Action> {
    let settings = board_settings_for(ws, dept.id);
    let manager = is_dept_manager(ws, dept);
    let can_create = manager || settings.allow_members_create;
    let p_in = *pal;
    let p_add = *pal;
    let p_arch = *pal;
    let p_csv = *pal;
    let p_json = *pal;
    let p_set = *pal;

    let search_box = stack![
        text_input("Поиск задач, меток…", &ws.kanban_search_query)
            .on_input(Action::KanbanSearchChanged)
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
        Length::Fixed(200.0)
    });

    let chip = |label: &'static str, mode: KanbanFilterMode| -> Element<'a, Action> {
        let active = ws.kanban_filter == mode;
        let p_c = *pal;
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
        .padding([5, 10])
        .style(move |_, status| {
            if active {
                style::primary_button(&p_c, true, status)
            } else {
                style::outline_button(&p_c, status)
            }
        })
        .on_press(Action::SetKanbanFilter(mode))
        .into()
    };

    let filters = row![
        chip("Все", KanbanFilterMode::All),
        chip("Мои", KanbanFilterMode::Mine),
        chip("Важные", KanbanFilterMode::Urgent),
        chip("Просроч.", KanbanFilterMode::Overdue),
    ]
    .spacing(5)
    .align_y(Alignment::Center);

    let archive_btn = button(
        text(if ws.kanban_show_archived {
            "Скрыть архив"
        } else {
            "Архив"
        })
        .size(11)
        .font(style::font_medium())
        .color(if ws.kanban_show_archived {
            Color::WHITE
        } else {
            pal.text_secondary
        }),
    )
    .padding([6, 10])
    .style(move |_, status| {
        if ws.kanban_show_archived {
            style::primary_button(&p_arch, true, status)
        } else {
            style::outline_button(&p_arch, status)
        }
    })
    .on_press(Action::KanbanToggleArchived);

    let export_csv = button(
        text("CSV")
            .size(11)
            .font(style::font_medium())
            .color(pal.text_secondary),
    )
    .padding([6, 9])
    .style(move |_, status| style::outline_button(&p_csv, status))
    .on_press(Action::KanbanExport {
        dept_id: dept.id,
        format: "csv",
    });

    let export_json = button(
        text("JSON")
            .size(11)
            .font(style::font_medium())
            .color(pal.text_secondary),
    )
    .padding([6, 9])
    .style(move |_, status| style::outline_button(&p_json, status))
    .on_press(Action::KanbanExport {
        dept_id: dept.id,
        format: "json",
    });

    let settings_btn = button(
        row![
            icons::icon(IconKind::Settings, 13.0, pal.text_secondary),
            text(if manager {
                "Лимиты"
            } else {
                "Правила"
            })
            .size(11)
            .font(style::font_medium())
            .color(pal.text_secondary),
        ]
        .spacing(5)
        .align_y(Alignment::Center),
    )
    .padding([6, 10])
    .style(move |_, status| style::outline_button(&p_set, status))
    .on_press(Action::OpenKanbanSettingsModal(dept.id));

    let add_btn = button(
        row![
            icons::icon(
                IconKind::Plus,
                14.0,
                if can_create {
                    Color::WHITE
                } else {
                    pal.text_muted
                }
            ),
            text("Новая задача")
                .size(12)
                .font(style::font_semibold())
                .color(if can_create {
                    Color::WHITE
                } else {
                    pal.text_muted
                }),
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding([7, 13])
    .style(move |_, status| style::primary_button(&p_add, can_create, status))
    .on_press_maybe(can_create.then_some(Action::OpenCreateKanbanCardModal {
        dept_id: dept.id,
        column: KanbanColumn::Todo,
    }));

    let actions_row = row![archive_btn, export_csv, export_json, settings_btn, add_btn]
        .spacing(6)
        .align_y(Alignment::Center);

    let toolbar: Element<'a, Action> = if compact {
        column![
            search_box,
            scrollable(filters).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )),
            scrollable(actions_row).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::hidden(),
            )),
        ]
        .spacing(8)
        .width(Length::Fill)
        .into()
    } else {
        row![search_box, filters, space::horizontal(), actions_row]
            .spacing(8)
            .width(Length::Fill)
            .align_y(Alignment::Center)
            .into()
    };

    let mut content = column![toolbar].spacing(12).width(Length::Fill);

    if let Some(err) = &ws.kanban_error {
        let danger = pal.danger;
        content = content.push(
            container(
                row![
                    icons::icon(IconKind::Warn, 14.0, danger),
                    text(err.as_str()).size(12).color(danger),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([8, 12])
            .style(move |_| container::Style {
                background: Some(Color::from_rgba(0.86, 0.15, 0.15, 0.09).into()),
                border: Border {
                    radius: border::Radius::from(10.0),
                    width: 1.0,
                    color: danger,
                },
                ..Default::default()
            }),
        );
    }

    let empty_slice: &[KanbanCardDto] = &[];
    let all_cards = ws
        .kanban_cards
        .get(&dept.id)
        .map_or(empty_slice, Vec::as_slice);
    let today = Local::now().date_naive();

    let rail_w = if ws.window_width >= 520.0 { 72.0 } else { 0.0 };
    let pad_w = if compact { 28.0 } else { 56.0 };
    let avail_w = (ws.window_width - rail_w - pad_w - 24.0).max(280.0);
    let col_w = ((avail_w - 36.0) / 4.0).clamp(268.0, 380.0);

    let mut cols_row = row![].spacing(12).align_y(Alignment::Start);
    for col in KanbanColumn::ALL {
        let active_in_col = all_cards
            .iter()
            .filter(|c| c.column == col && !c.is_archived)
            .count();
        let col_cards = filter_cards(ws, all_cards, col, today);
        cols_row = cols_row.push(render_column(
            ws,
            dept.id,
            col,
            &col_cards,
            active_in_col,
            &settings,
            manager,
            today,
            pal,
            col_w,
        ));
    }

    let board_scroll = scrollable(container(cols_row).padding([2, 2]))
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::default().width(6).scroller_width(6),
        ))
        .width(Length::Fill);

    if ws.kanban_loading && all_cards.is_empty() {
        content = content.push(
            container(text("Загрузка доски…").size(13).color(pal.text_muted))
                .width(Length::Fill)
                .padding([28, 0])
                .align_x(Alignment::Center),
        );
    } else {
        content = content.push(board_scroll);
    }

    content.into()
}

fn can_drop_in_col(
    drag: &crate::types::KanbanDragState,
    col: KanbanColumn,
    active_count: usize,
    settings: &KanbanBoardSettingsDto,
    manager: bool,
) -> bool {
    if drag.source_col == col {
        return true;
    }
    if !manager
        && !settings.allow_members_move_to_done
        && (col == KanbanColumn::Done || drag.source_col == KanbanColumn::Done)
    {
        return false;
    }
    if let Some(limit) = settings.wip_limit(col)
        && active_count >= usize::try_from(limit).unwrap_or(usize::MAX)
    {
        return false;
    }
    true
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "renders Kanban column with WIP indicator, drag-drop target highlight, and drop slots"
)]
fn render_column<'a>(
    ws: &'a Workspace,
    dept_id: messenger_protocol::ids::DepartmentId,
    col: KanbanColumn,
    cards: &[&'a KanbanCardDto],
    active_in_col: usize,
    settings: &KanbanBoardSettingsDto,
    manager: bool,
    today: NaiveDate,
    pal: &Palette,
    col_w: f32,
) -> Element<'a, Action> {
    let accent = column_accent(pal, col);
    let p_add = *pal;
    let col_bg = pal.surface_alt;
    let wip = settings.wip_limit(col);
    let wip_full = wip.is_some_and(|l| active_in_col >= usize::try_from(l).unwrap_or(usize::MAX));
    let wip_warn = wip.is_some_and(|l| {
        let lim = usize::try_from(l).unwrap_or(usize::MAX);
        lim > 1 && active_in_col + 1 == lim
    });
    let badge_label = wip.map_or_else(
        || active_in_col.to_string(),
        |l| format!("{active_in_col}/{l}"),
    );
    let badge_color = if wip_full {
        pal.danger
    } else if wip_warn {
        pal.warn
    } else {
        accent
    };

    let drag_state = ws.kanban_drag.as_ref().filter(|d| d.started);
    let is_drop_target = drag_state.is_some_and(|d| d.target_col == col);
    let drop_allowed =
        drag_state.is_none_or(|d| can_drop_in_col(d, col, active_in_col, settings, manager));
    let col_border = if is_drop_target {
        if drop_allowed { pal.brand } else { pal.danger }
    } else if wip_full {
        Color {
            a: 0.55,
            ..pal.danger
        }
    } else {
        pal.border
    };
    let border_w = if is_drop_target { 2.0 } else { 1.0 };

    let can_add_here = (manager || settings.allow_members_create)
        && !wip_full
        && (manager || col != KanbanColumn::Done || settings.allow_members_move_to_done);

    let head = row![
        style::status_dot(accent, 9.0),
        text(column_label(col))
            .size(13)
            .font(style::font_bold())
            .color(pal.text_primary),
        style::pill_badge(
            badge_label,
            Color {
                a: 0.16,
                ..badge_color
            },
            badge_color,
        ),
        space::horizontal(),
        button(icons::icon(
            IconKind::Plus,
            14.0,
            if can_add_here {
                pal.text_secondary
            } else {
                pal.border_strong
            }
        ))
        .padding(5)
        .style(move |_, status| style::ghost_button_style(&p_add, status))
        .on_press_maybe(can_add_here.then_some(Action::OpenCreateKanbanCardModal {
            dept_id,
            column: col,
        })),
    ]
    .spacing(6)
    .width(Length::Fill)
    .align_y(Alignment::Center);

    let mut body = column![].spacing(6).width(Length::Fill);
    if cards.is_empty() {
        let hint = if is_drop_target && !drop_allowed {
            "Перенос запрещён"
        } else if is_drop_target {
            "Отпустите здесь"
        } else {
            "Пока нет задач"
        };
        body = body.push(
            container(text(hint).size(12).color(if is_drop_target {
                col_border
            } else {
                pal.text_muted
            }))
            .width(Length::Fill)
            .padding([20, 8])
            .align_x(Alignment::Center),
        );
    } else {
        for (idx, card) in cards.iter().enumerate() {
            let idx_i32 = i32::try_from(idx).unwrap_or(0);
            if let Some(d) = drag_state
                && d.target_col == col
                && d.target_pos == idx_i32
                && drop_allowed
            {
                let bar_col = pal.brand;
                body = body.push(
                    container(space::horizontal())
                        .width(Length::Fill)
                        .height(Length::Fixed(3.0))
                        .style(move |_| container::Style {
                            background: Some(bar_col.into()),
                            border: Border {
                                radius: border::Radius::from(2.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                );
            }
            let card_el = render_card(ws, card, settings, manager, today, pal);
            if drag_state.is_some() {
                body = body.push(mouse_area(card_el).on_enter(Action::KanbanDragHoverSlot {
                    column: col,
                    position: idx_i32,
                }));
            } else {
                body = body.push(card_el);
            }
        }
        if let Some(d) = drag_state {
            let end_pos = i32::try_from(cards.len()).unwrap_or(0);
            if d.target_col == col && d.target_pos >= end_pos && drop_allowed {
                let bar_col = pal.brand;
                body = body.push(
                    container(space::horizontal())
                        .width(Length::Fill)
                        .height(Length::Fixed(3.0))
                        .style(move |_| container::Style {
                            background: Some(bar_col.into()),
                            border: Border {
                                radius: border::Radius::from(2.0),
                                ..Default::default()
                            },
                            ..Default::default()
                        }),
                );
            }
            body = body.push(
                mouse_area(
                    container(space::horizontal())
                        .width(Length::Fill)
                        .height(Length::Fixed(22.0)),
                )
                .on_enter(Action::KanbanDragHoverSlot {
                    column: col,
                    position: end_pos,
                }),
            );
        }
    }

    let box_el = container(
        column![container(head).width(Length::Fill).padding([2, 2]), body]
            .spacing(10)
            .width(Length::Fill),
    )
    .width(Length::Fixed(col_w))
    .padding(12)
    .style(move |_| container::Style {
        background: Some(col_bg.into()),
        border: Border {
            radius: border::Radius::from(14.0),
            width: border_w,
            color: col_border,
        },
        ..Default::default()
    });

    if drag_state.is_some() {
        mouse_area(box_el)
            .on_enter(Action::KanbanDragHoverColumn(col))
            .into()
    } else {
        box_el.into()
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "renders sleek full-card draggable Kanban v2 card without footer arrows"
)]
fn render_card<'a>(
    ws: &'a Workspace,
    card: &'a KanbanCardDto,
    settings: &KanbanBoardSettingsDto,
    manager: bool,
    today: NaiveDate,
    pal: &Palette,
) -> Element<'a, Action> {
    let is_dragging_this = ws
        .kanban_drag
        .as_ref()
        .is_some_and(|d| d.started && d.card_id == card.id);
    let is_own = card.created_by_id == Some(ws.user.id) || card.assignee_id == Some(ws.user.id);
    let can_move = !card.is_archived && (manager || settings.allow_members_edit_others || is_own);

    let (prio_fill, prio_ink) = priority_colors(pal, card.priority);
    let mut top_badges = row![style::pill_badge(
        priority_label(card.priority).to_owned(),
        prio_fill,
        prio_ink,
    )]
    .spacing(4)
    .align_y(Alignment::Center);

    if card.is_archived {
        top_badges = top_badges.push(style::pill_badge(
            "Архив".to_owned(),
            pal.surface_hover,
            pal.text_muted,
        ));
    } else if card.source_message_id.is_some() {
        top_badges = top_badges.push(style::pill_badge(
            "Из чата".to_owned(),
            pal.brand_soft,
            pal.brand_text,
        ));
    }
    for lbl in card.labels.iter().take(2) {
        top_badges = top_badges.push(style::pill_badge(
            lbl.clone(),
            pal.surface_hover,
            pal.text_secondary,
        ));
    }
    if !can_move && !card.is_archived {
        top_badges = top_badges.push(space::horizontal()).push(icons::icon(
            IconKind::Lock,
            11.0,
            pal.text_muted,
        ));
    }

    let mut body_col = column![
        top_badges,
        text(card.title.as_str())
            .size(13)
            .font(style::font_semibold())
            .color(if card.is_archived {
                pal.text_muted
            } else {
                pal.text_primary
            }),
    ]
    .spacing(6)
    .width(Length::Fill);

    if !card.description.trim().is_empty() {
        let preview =
            format::truncate_for_px(&card.description.trim().replace('\n', " "), 220.0, 5.8);
        body_col = body_col.push(
            text(preview)
                .size(11)
                .color(pal.text_muted)
                .wrapping(text::Wrapping::None),
        );
    }

    let mut meta_row = row![].spacing(6).align_y(Alignment::Center);
    if let Some(uid) = card.assignee_id {
        meta_row = meta_row.push(view_chat::render_user_avatar_plain(ws, uid, 20.0));
        let name = ws
            .users
            .get(&uid)
            .map_or_else(|| format!("#{uid}"), format::format_display_name);
        meta_row = meta_row.push(
            container(
                text(name)
                    .size(11)
                    .wrapping(text::Wrapping::None)
                    .color(pal.text_secondary),
            )
            .width(Length::Fill)
            .clip(true),
        );
    } else {
        meta_row = meta_row.push(
            text("Без исполнителя")
                .size(11)
                .color(pal.text_muted)
                .width(Length::Fill),
        );
    }

    if let Some(due) = card.due_date {
        let overdue = due < today && card.column != KanbanColumn::Done && !card.is_archived;
        let due_today = due == today && card.column != KanbanColumn::Done && !card.is_archived;
        let due_ink = if overdue {
            pal.danger
        } else if due_today {
            pal.warn
        } else {
            pal.text_muted
        };
        let due_fill = if overdue || due_today {
            Color { a: 0.14, ..due_ink }
        } else {
            pal.surface_hover
        };
        meta_row = meta_row.push(style::pill_badge(
            format_due_date_ru(due),
            due_fill,
            due_ink,
        ));
    }
    body_col = body_col.push(meta_row);

    if card.checklist_total > 0 || card.comments_count > 0 {
        let mut stats = row![].spacing(8).align_y(Alignment::Center);
        if card.checklist_total > 0 {
            let all_done = card.checklist_done >= card.checklist_total;
            let ck_col = if all_done { pal.ok } else { pal.text_muted };
            stats = stats.push(
                row![
                    icons::icon(IconKind::CheckSquare, 12.0, ck_col),
                    text(format!("{}/{}", card.checklist_done, card.checklist_total))
                        .size(11)
                        .color(ck_col),
                ]
                .spacing(3)
                .align_y(Alignment::Center),
            );
        }
        if card.comments_count > 0 {
            stats = stats.push(
                row![
                    icons::icon(IconKind::Chat, 12.0, pal.text_muted),
                    text(card.comments_count.to_string())
                        .size(11)
                        .color(pal.text_muted),
                ]
                .spacing(3)
                .align_y(Alignment::Center),
            );
        }
        body_col = body_col.push(stats);
    }

    let card_bg = if is_dragging_this {
        Color {
            a: 0.45,
            ..pal.surface
        }
    } else {
        pal.surface
    };
    let card_border = if is_dragging_this {
        pal.brand
    } else {
        pal.border
    };
    let card_box = container(body_col)
        .width(Length::Fill)
        .padding([10, 11])
        .style(move |_| container::Style {
            background: Some(card_bg.into()),
            border: Border {
                radius: border::Radius::from(12.0),
                width: 1.0,
                color: card_border,
            },
            ..Default::default()
        });

    if can_move {
        let cursor = if is_dragging_this {
            mouse::Interaction::Grabbing
        } else {
            mouse::Interaction::Grab
        };
        mouse_area(card_box)
            .interaction(cursor)
            .on_press(Action::KanbanDragStart(card.id))
            .into()
    } else {
        mouse_area(card_box)
            .interaction(mouse::Interaction::Pointer)
            .on_press(Action::OpenEditKanbanCardModal(card.id))
            .into()
    }
}

pub fn render_drag_ghost<'a>(
    drag: &'a crate::types::KanbanDragState,
    pal: &Palette,
) -> Element<'a, Action> {
    let bg = pal.surface;
    let bcol = pal.brand;
    let pill = container(
        row![
            icons::icon(IconKind::CheckSquare, 13.0, pal.brand),
            text(format::truncate_for_px(&drag.title, 200.0, 6.4))
                .size(12)
                .font(style::font_semibold())
                .wrapping(text::Wrapping::None)
                .color(pal.text_primary),
            text(format!("→ {}", column_label(drag.target_col)))
                .size(11)
                .color(pal.brand_text),
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    )
    .padding([7, 12])
    .style(move |_| container::Style {
        background: Some(bg.into()),
        border: Border {
            radius: border::Radius::from(10.0),
            width: 1.5,
            color: bcol,
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.32),
            offset: iced::Vector::new(0.0, 6.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    });

    container(pill)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding {
            top: (drag.cursor_y + 12.0).max(8.0),
            right: 0.0,
            bottom: 0.0,
            left: (drag.cursor_x + 12.0).max(8.0),
        })
        .align_x(Alignment::Start)
        .align_y(Alignment::Start)
        .into()
}

#[expect(
    clippy::too_many_lines,
    reason = "renders full Kanban v2 card modal with multi-line description, checklist, comments, and archival"
)]
pub(super) fn render_kanban_card_modal<'a>(
    ws: &'a Workspace,
    draft: &'a KanbanCardDraft,
    pal: &Palette,
) -> Element<'a, Action> {
    let settings = board_settings_for(ws, draft.dept_id);
    let manager = is_dept_id_manager(ws, draft.dept_id);
    let is_edit = draft.card_id.is_some();
    let is_own = draft.created_by_id == Some(ws.user.id) || draft.assignee_id == Some(ws.user.id);
    let can_edit = !is_edit || manager || settings.allow_members_edit_others || is_own;
    let can_delete = is_edit
        && (manager
            || (settings.allow_members_delete_own && draft.created_by_id == Some(ws.user.id)));
    let can_archive = is_edit && (manager || draft.created_by_id == Some(ws.user.id));

    let p_close = *pal;
    let p_in1 = *pal;
    let p_in3 = *pal;
    let p_in4 = *pal;
    let p_check = *pal;
    let p_comment = *pal;
    let p_sel = *pal;
    let p_clr = *pal;
    let p_remove = *pal;
    let p_arch = *pal;
    let p_cancel = *pal;
    let p_save = *pal;
    let p_add_check = *pal;
    let p_add_comment = *pal;

    let heading = if is_edit {
        "Карточка задачи"
    } else {
        "Новая задача"
    };

    let mut col_pills = row![].spacing(6).align_y(Alignment::Center);
    for col in KanbanColumn::ALL {
        let active = draft.column == col;
        let allowed = can_edit
            && (manager
                || col != KanbanColumn::Done
                || settings.allow_members_move_to_done
                || active);
        let p_c = *pal;
        col_pills = col_pills.push(
            button(
                text(column_label(col))
                    .size(11)
                    .font(style::font_medium())
                    .color(if active {
                        Color::WHITE
                    } else if allowed {
                        pal.text_secondary
                    } else {
                        pal.text_muted
                    }),
            )
            .padding([5, 9])
            .style(move |_, status| {
                if active {
                    style::primary_button(&p_c, true, status)
                } else {
                    style::outline_button(&p_c, status)
                }
            })
            .on_press_maybe(allowed.then_some(Action::KanbanDraftColumnChanged(col))),
        );
    }

    let mut prio_pills = row![].spacing(6).align_y(Alignment::Center);
    for prio in KanbanPriority::ALL {
        let active = draft.priority == prio;
        let (bg, fg) = priority_colors(pal, prio);
        let p_p = *pal;
        prio_pills = prio_pills.push(
            button(
                text(priority_label(prio))
                    .size(11)
                    .font(style::font_medium())
                    .color(if active { fg } else { pal.text_secondary }),
            )
            .padding([5, 10])
            .style(move |_, status| {
                if active {
                    button::Style {
                        background: Some(bg.into()),
                        border: Border {
                            radius: border::Radius::from(10.0),
                            width: 1.0,
                            color: fg,
                        },
                        ..Default::default()
                    }
                } else {
                    style::outline_button(&p_p, status)
                }
            })
            .on_press_maybe(can_edit.then_some(Action::KanbanDraftPriorityChanged(prio))),
        );
    }

    let assignee_label = draft
        .assignee_id
        .and_then(|uid| ws.users.get(&uid))
        .map_or_else(|| "Не назначен".to_owned(), format::format_display_name);
    let assignee_row: Element<'a, Action> = button(
        row![
            draft.assignee_id.map_or_else(
                || icons::icon(IconKind::Contacts, 16.0, pal.text_muted),
                |uid| view_chat::render_user_avatar_plain(ws, uid, 22.0),
            ),
            text(assignee_label)
                .size(13)
                .color(if draft.assignee_id.is_some() {
                    pal.text_primary
                } else {
                    pal.text_muted
                })
                .width(Length::Fill),
            icons::icon(IconKind::ChevronDown, 14.0, pal.text_muted),
        ]
        .spacing(8)
        .width(Length::Fill)
        .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([7, 11])
    .style(move |_, status| style::selector_field_style(&p_sel, status))
    .on_press_maybe(
        can_edit.then_some(Action::OpenPicker(PickerTarget::KanbanAssignee {
            dept_id: draft.dept_id,
        })),
    )
    .into();

    let desc_box = text_editor(&ws.kanban_desc_editor)
        .placeholder("Подробности задачи (многострочное описание)…")
        .on_action(Action::KanbanDraftDescEdit)
        .height(Length::Fixed(86.0))
        .size(12)
        .padding(8);

    let due_label = if settings.require_due_date {
        "Срок (обязательно *)"
    } else {
        "Срок (ДД.ММ.ГГГГ)"
    };

    let mut form = column![
        column![
            text("Заголовок")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            text_input("Например: Подготовить релиз 1.4", &draft.title)
                .on_input(Action::KanbanDraftTitleChanged)
                .on_submit(Action::SubmitKanbanCard)
                .padding([8, 11])
                .size(13)
                .style(move |_, status| style::login_input_style(&p_in1, status)),
        ]
        .spacing(4),
        column![
            text("Описание")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            desc_box,
        ]
        .spacing(4),
        column![
            text("Колонка")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            col_pills,
        ]
        .spacing(4),
        column![
            text("Приоритет")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            prio_pills,
        ]
        .spacing(4),
        column![
            text("Исполнитель")
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            assignee_row,
        ]
        .spacing(4),
        row![
            column![
                text(due_label)
                    .size(12)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                row![
                    text_input("ДД.ММ.ГГГГ", &draft.due_date_input)
                        .on_input(Action::KanbanDraftDueDateChanged)
                        .padding([8, 10])
                        .size(12)
                        .style(move |_, status| style::login_input_style(&p_in3, status)),
                    if draft.due_date_input.is_empty() {
                        Element::from(space::horizontal().width(Length::Fixed(0.0)))
                    } else {
                        button(icons::icon(IconKind::Close, 13.0, pal.text_muted))
                            .padding(6)
                            .style(move |_, status| style::ghost_button_style(&p_clr, status))
                            .on_press(Action::KanbanDraftDueDateChanged(String::new()))
                            .into()
                    },
                ]
                .spacing(4)
                .align_y(Alignment::Center),
            ]
            .spacing(4)
            .width(Length::FillPortion(2)),
            column![
                text("Метки (через запятую)")
                    .size(12)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                text_input("релиз, баг, api", &draft.labels_input)
                    .on_input(Action::KanbanDraftLabelsChanged)
                    .padding([8, 10])
                    .size(12)
                    .style(move |_, status| style::login_input_style(&p_in4, status)),
            ]
            .spacing(4)
            .width(Length::FillPortion(3)),
        ]
        .spacing(10)
        .width(Length::Fill),
    ]
    .spacing(10)
    .width(Length::Fill);

    if !draft.labels_input.trim().is_empty() {
        let mut labels_preview = row![].spacing(4).align_y(Alignment::Center);
        for lbl in parse_labels_input(&draft.labels_input) {
            labels_preview =
                labels_preview.push(style::pill_badge(lbl, pal.brand_soft, pal.brand_text));
        }
        form = form.push(labels_preview);
    }

    if let Some(cid) = draft.card_id {
        form = form.push(style::divider_h(pal));
        let done_cnt = draft.checklist.iter().filter(|i| i.is_done).count();
        let mut checklist_col = column![
            row![
                icons::icon(IconKind::CheckSquare, 14.0, pal.brand),
                text("Чек-лист")
                    .size(13)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                style::pill_badge(
                    format!("{done_cnt}/{}", draft.checklist.len()),
                    pal.brand_soft,
                    pal.brand_text,
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(6)
        .width(Length::Fill);

        if draft.details_loading && draft.checklist.is_empty() {
            checklist_col = checklist_col.push(text("Загрузка…").size(11).color(pal.text_muted));
        }
        for item in &draft.checklist {
            let p_rm_i = *pal;
            let item_id = item.id;
            let is_done = item.is_done;
            checklist_col = checklist_col.push(
                row![
                    checkbox(is_done)
                        .label(item.text.as_str())
                        .on_toggle(move |val| Action::ToggleKanbanChecklistItem {
                            dept_id: draft.dept_id,
                            card_id: cid,
                            item_id,
                            is_done: val,
                        })
                        .size(15)
                        .text_size(12)
                        .width(Length::Fill),
                    button(icons::icon(IconKind::Close, 12.0, pal.text_muted))
                        .padding(4)
                        .style(move |_, status| style::ghost_button_style(&p_rm_i, status))
                        .on_press(Action::DeleteKanbanChecklistItem {
                            dept_id: draft.dept_id,
                            card_id: cid,
                            item_id,
                        }),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        checklist_col = checklist_col.push(
            row![
                text_input("Новый пункт чек-листа…", &draft.new_checklist_text)
                    .on_input(Action::KanbanNewChecklistChanged)
                    .on_submit(Action::AddKanbanChecklistItem)
                    .padding([7, 10])
                    .size(12)
                    .style(move |_, status| style::login_input_style(&p_check, status)),
                button(icons::icon(IconKind::Plus, 14.0, Color::WHITE))
                    .padding([7, 10])
                    .style(move |_, status| {
                        style::primary_button(
                            &p_add_check,
                            !draft.new_checklist_text.trim().is_empty(),
                            status,
                        )
                    })
                    .on_press_maybe(
                        (!draft.new_checklist_text.trim().is_empty())
                            .then_some(Action::AddKanbanChecklistItem),
                    ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        form = form.push(checklist_col);

        form = form.push(style::divider_h(pal));
        let mut comments_col = column![
            row![
                icons::icon(IconKind::Chat, 14.0, pal.brand),
                text("Комментарии")
                    .size(13)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                style::pill_badge(
                    draft.comments.len().to_string(),
                    pal.surface_hover,
                    pal.text_secondary,
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(6)
        .width(Length::Fill);

        for cm in &draft.comments {
            let author_name = cm
                .author_id
                .and_then(|uid| ws.users.get(&uid))
                .map_or_else(|| "Сотрудник".to_owned(), format::format_display_name);
            let can_rm_cm = manager || cm.author_id == Some(ws.user.id);
            let p_rm_c = *pal;
            let comment_id = cm.id;
            let bg = pal.surface_alt;
            let bcol = pal.border;
            let mut head = row![
                text(author_name)
                    .size(11)
                    .font(style::font_semibold())
                    .color(pal.text_primary),
                text(format::format_date_time_ru(cm.created_at))
                    .size(10)
                    .color(pal.text_muted),
                space::horizontal(),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if can_rm_cm {
                head = head.push(
                    button(icons::icon(IconKind::Close, 11.0, pal.text_muted))
                        .padding(3)
                        .style(move |_, status| style::ghost_button_style(&p_rm_c, status))
                        .on_press(Action::DeleteKanbanComment {
                            dept_id: draft.dept_id,
                            card_id: cid,
                            comment_id,
                        }),
                );
            }
            comments_col = comments_col.push(
                container(
                    column![
                        head,
                        text(cm.body.as_str()).size(12).color(pal.text_primary)
                    ]
                    .spacing(3),
                )
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_| container::Style {
                    background: Some(bg.into()),
                    border: Border {
                        radius: border::Radius::from(8.0),
                        width: 1.0,
                        color: bcol,
                    },
                    ..Default::default()
                }),
            );
        }
        comments_col = comments_col.push(
            row![
                text_input("Написать комментарий…", &draft.new_comment_text)
                    .on_input(Action::KanbanNewCommentChanged)
                    .on_submit(Action::AddKanbanComment)
                    .padding([7, 10])
                    .size(12)
                    .style(move |_, status| style::login_input_style(&p_comment, status)),
                button(icons::icon(IconKind::Send, 13.0, Color::WHITE))
                    .padding([7, 11])
                    .style(move |_, status| {
                        style::primary_button(
                            &p_add_comment,
                            !draft.new_comment_text.trim().is_empty(),
                            status,
                        )
                    })
                    .on_press_maybe(
                        (!draft.new_comment_text.trim().is_empty())
                            .then_some(Action::AddKanbanComment),
                    ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        form = form.push(comments_col);
    }

    if let Some(err) = &draft.error {
        let danger = pal.danger;
        form = form.push(
            container(text(err.as_str()).size(12).color(danger))
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_| container::Style {
                    background: Some(Color::from_rgba(0.86, 0.15, 0.15, 0.09).into()),
                    border: Border {
                        radius: border::Radius::from(8.0),
                        width: 1.0,
                        color: danger,
                    },
                    ..Default::default()
                }),
        );
    }

    let mut footer = row![].spacing(8).align_y(Alignment::Center);
    if can_delete && let Some(cid) = draft.card_id {
        let danger = pal.danger;
        footer = footer.push(
            button(
                text("Удалить")
                    .size(12)
                    .font(style::font_medium())
                    .color(danger),
            )
            .padding([7, 12])
            .style(move |_, status| button::Style {
                background: Some(
                    if matches!(status, button::Status::Hovered) {
                        Color::from_rgba(0.86, 0.15, 0.15, 0.16)
                    } else {
                        Color::from_rgba(0.86, 0.15, 0.15, 0.09)
                    }
                    .into(),
                ),
                border: Border {
                    radius: border::Radius::from(10.0),
                    width: 1.0,
                    color: p_remove.danger,
                },
                ..Default::default()
            })
            .on_press(Action::DeleteKanbanCard {
                dept_id: draft.dept_id,
                card_id: cid,
            }),
        );
    }
    if can_archive && let Some(cid) = draft.card_id {
        footer = footer.push(
            button(
                text(if draft.is_archived {
                    "Восстановить"
                } else {
                    "В архив"
                })
                .size(12)
                .font(style::font_medium())
                .color(pal.text_secondary),
            )
            .padding([7, 12])
            .style(move |_, status| style::outline_button(&p_arch, status))
            .on_press(Action::ArchiveKanbanCard {
                dept_id: draft.dept_id,
                card_id: cid,
                archived: !draft.is_archived,
            }),
        );
    }
    footer = footer.push(space::horizontal());
    footer = footer.push(
        button(
            text("Отмена")
                .size(13)
                .font(style::font_medium())
                .color(pal.text_secondary),
        )
        .padding([7, 14])
        .style(move |_, status| style::outline_button(&p_cancel, status))
        .on_press(Action::CloseModal),
    );
    let can_submit = can_edit && !draft.submitting && !draft.title.trim().is_empty();
    let save_label = if draft.submitting {
        "Сохранение…"
    } else if is_edit {
        "Сохранить"
    } else {
        "Создать"
    };
    footer = footer.push(
        button(
            text(save_label)
                .size(13)
                .font(style::font_semibold())
                .color(Color::WHITE),
        )
        .padding([7, 16])
        .style(move |_, status| style::primary_button(&p_save, can_submit, status))
        .on_press_maybe(can_submit.then_some(Action::SubmitKanbanCard)),
    );

    let max_body_h = (ws.window_height - 210.0).clamp(240.0, 560.0);
    let header_row = row![
        text(heading)
            .size(17)
            .font(style::font_bold())
            .color(pal.text_primary),
        space::horizontal(),
        button(icons::icon(IconKind::Close, 16.0, pal.text_muted))
            .padding(4)
            .style(move |_, status| style::ghost_button_style(&p_close, status))
            .on_press(Action::CloseModal),
    ]
    .align_y(Alignment::Center);

    style::modal_card(
        pal,
        560.0,
        20,
        column![
            header_row,
            style::styled_scroll(pal, container(form).padding([0, 4]))
                .height(Length::Fixed(max_body_h))
                .width(Length::Fill),
            style::divider_h(pal),
            footer,
        ]
        .spacing(10)
        .width(Length::Fill),
    )
}

#[expect(
    clippy::too_many_lines,
    reason = "renders department WIP limits and permission policy settings modal"
)]
pub(super) fn render_kanban_settings_modal<'a>(
    ws: &'a Workspace,
    draft: &'a KanbanSettingsDraft,
    pal: &Palette,
) -> Element<'a, Action> {
    let manager = is_dept_id_manager(ws, draft.dept_id);
    let p_close = *pal;
    let p_cancel = *pal;
    let p_save = *pal;

    let wip_field =
        |label: &'static str, col: KanbanColumn, value: &'a str| -> Element<'a, Action> {
            let p_in = *pal;
            column![
                text(label)
                    .size(11)
                    .font(style::font_medium())
                    .color(pal.text_secondary),
                text_input("∞", value)
                    .on_input_maybe(
                        manager.then_some(move |v| Action::KanbanSettingsWipChanged(col, v)),
                    )
                    .padding([7, 10])
                    .size(12)
                    .style(move |_, status| style::login_input_style(&p_in, status)),
            ]
            .spacing(4)
            .width(Length::Fill)
            .into()
        };

    let policy_row = |title: &'static str,
                      hint: &'static str,
                      checked: bool,
                      field: KanbanPolicyField|
     -> Element<'a, Action> {
        let bg = pal.surface_alt;
        let bcol = pal.border;
        let cb = if manager {
            checkbox(checked)
                .on_toggle(move |val| Action::KanbanSettingsToggle { field, value: val })
                .size(17)
        } else {
            checkbox(checked).size(17)
        };
        container(
            row![
                column![
                    text(title)
                        .size(13)
                        .font(style::font_medium())
                        .color(pal.text_primary),
                    text(hint).size(11).color(pal.text_muted),
                ]
                .spacing(2)
                .width(Length::Fill),
                cb,
            ]
            .spacing(12)
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([9, 12])
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(10.0),
                width: 1.0,
                color: bcol,
            },
            ..Default::default()
        })
        .into()
    };

    let mut body = column![
        row![
            text(if manager {
                "Лимиты и правила доски"
            } else {
                "Правила доски отдела"
            })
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
        text(if manager {
            "Задайте лимиты задач (WIP) от 1 до 100 или оставьте пустым для безлимита."
        } else {
            "Изменять лимиты и ограничения может только руководитель отдела или администратор."
        })
        .size(12)
        .color(pal.text_muted),
        row![
            wip_field("К выполнению", KanbanColumn::Todo, &draft.wip_todo),
            wip_field("В работе", KanbanColumn::InProgress, &draft.wip_in_progress),
            wip_field("На проверке", KanbanColumn::Review, &draft.wip_review),
            wip_field("Готово", KanbanColumn::Done, &draft.wip_done),
        ]
        .spacing(8)
        .width(Length::Fill),
        policy_row(
            "Создание задач участниками",
            "Если выключено, создавать карточки может только руководитель.",
            draft.allow_members_create,
            KanbanPolicyField::AllowCreate,
        ),
        policy_row(
            "Правка и перенос чужих задач",
            "Если выключено, сотрудник управляет только своими и назначенными ему задачами.",
            draft.allow_members_edit_others,
            KanbanPolicyField::AllowEditOthers,
        ),
        policy_row(
            "Перенос в «Готово» без проверки",
            "Если выключено, закрывать задачи из «На проверке» в «Готово» может только руководитель.",
            draft.allow_members_move_to_done,
            KanbanPolicyField::AllowMoveToDone,
        ),
        policy_row(
            "Удаление своих задач",
            "Если выключено, удалять карточки может только руководитель отдела.",
            draft.allow_members_delete_own,
            KanbanPolicyField::AllowDeleteOwn,
        ),
        policy_row(
            "Обязательный срок выполнения",
            "Не позволяет создавать карточки без даты дедлайна или очищать срок.",
            draft.require_due_date,
            KanbanPolicyField::RequireDueDate,
        ),
    ]
    .spacing(10)
    .width(Length::Fill);

    if let Some(err) = &draft.error {
        let danger = pal.danger;
        body = body.push(
            container(text(err.as_str()).size(12).color(danger))
                .width(Length::Fill)
                .padding([7, 10])
                .style(move |_| container::Style {
                    background: Some(Color::from_rgba(0.86, 0.15, 0.15, 0.09).into()),
                    border: Border {
                        radius: border::Radius::from(8.0),
                        width: 1.0,
                        color: danger,
                    },
                    ..Default::default()
                }),
        );
    }

    let mut footer = row![space::horizontal()]
        .spacing(10)
        .align_y(Alignment::Center);
    footer = footer.push(
        button(
            text(if manager {
                "Отмена"
            } else {
                "Закрыть"
            })
            .size(13)
            .font(style::font_medium())
            .color(pal.text_secondary),
        )
        .padding([8, 16])
        .style(move |_, status| style::outline_button(&p_cancel, status))
        .on_press(Action::CloseModal),
    );
    if manager {
        let can_save = !draft.submitting;
        footer = footer.push(
            button(
                text(if draft.submitting {
                    "Сохранение…"
                } else {
                    "Сохранить"
                })
                .size(13)
                .font(style::font_semibold())
                .color(Color::WHITE),
            )
            .padding([8, 18])
            .style(move |_, status| style::primary_button(&p_save, can_save, status))
            .on_press_maybe(can_save.then_some(Action::SubmitKanbanSettings)),
        );
    }
    body = body.push(footer);

    style::modal_card(pal, 540.0, 22, body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_due_dates_in_ru_and_iso_formats() {
        assert_eq!(parse_due_date_input(""), Ok(None));
        assert_eq!(parse_due_date_input("   "), Ok(None));
        assert_eq!(
            parse_due_date_input("31.12.2026"),
            Ok(NaiveDate::from_ymd_opt(2026, 12, 31))
        );
        assert_eq!(
            parse_due_date_input("2026-12-31"),
            Ok(NaiveDate::from_ymd_opt(2026, 12, 31))
        );
        assert!(parse_due_date_input("32.12.2026").is_err());
        assert!(parse_due_date_input("завтра").is_err());
    }

    #[test]
    fn parses_and_dedups_labels_with_cap() {
        let parsed = parse_labels_input(" bug , API, api , , 1, 2, 3, 4, 5, 6 ");
        assert_eq!(parsed, vec!["bug", "API", "1", "2", "3", "4"]);
    }

    #[test]
    fn parses_wip_limits_bounds() {
        assert_eq!(parse_wip_input("", "В работе"), Ok(None));
        assert_eq!(parse_wip_input("5", "В работе"), Ok(Some(5)));
        assert!(parse_wip_input("0", "В работе").is_err());
        assert!(parse_wip_input("101", "В работе").is_err());
        assert!(parse_wip_input("abc", "В работе").is_err());
    }
}
