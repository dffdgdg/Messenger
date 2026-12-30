//! Kanban board state transitions extracted from `app_update`.

use iced::Task;

use crate::MessengerApp;
use crate::actions::Action;
use crate::types::{ActiveModal, KanbanCardDraft, KanbanDragState, KanbanSettingsDraft, Screen};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "domain action dispatcher for Kanban board"
    )]
    pub(super) fn try_update_kanban(&mut self, action: Action) -> super::Dispatch {
        let task = match action {
            Action::SetKanbanFilter(mode) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.kanban_filter = mode;
                }
                Task::none()
            }
            Action::RefreshKanban(did) => self.load_kanban_cards_task(did),
            Action::KanbanCardsLoaded { dept_id, result } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.kanban_loading = false;
                    match result {
                        Ok(cards) => {
                            ws.kanban_cards.insert(dept_id, cards);
                            ws.kanban_loaded_depts.insert(dept_id);
                            ws.kanban_error = None;
                        }
                        Err(err) => {
                            ws.kanban_error = Some(err);
                        }
                    }
                }
                Task::none()
            }
            Action::OpenCreateKanbanCardModal { dept_id, column } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.kanban_desc_editor = iced::widget::text_editor::Content::new();
                    ws.modal = ActiveModal::KanbanCard(KanbanCardDraft {
                        card_id: None,
                        dept_id,
                        title: String::new(),
                        description: String::new(),
                        column,
                        priority: messenger_protocol::kanban::KanbanPriority::Medium,
                        assignee_id: Some(ws.user.id),
                        created_by_id: Some(ws.user.id),
                        due_date_input: String::new(),
                        labels_input: String::new(),
                        source_message_id: None,
                        is_archived: false,
                        checklist: Vec::new(),
                        comments: Vec::new(),
                        details_loading: false,
                        new_checklist_text: String::new(),
                        new_comment_text: String::new(),
                        error: None,
                        submitting: false,
                    });
                }
                Task::none()
            }
            Action::OpenEditKanbanCardModal(card_id) => {
                let fetch_dept = if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(card) = ws
                        .kanban_cards
                        .values()
                        .flatten()
                        .find(|c| c.id == card_id)
                        .cloned()
                {
                    let dept_id = card.department_id;
                    let due_date_input = card
                        .due_date
                        .map_or_else(String::new, crate::view_pages::kanban::format_due_date_ru);
                    let labels_input = card.labels.join(", ");
                    ws.kanban_desc_editor =
                        iced::widget::text_editor::Content::with_text(&card.description);
                    ws.modal = ActiveModal::KanbanCard(KanbanCardDraft {
                        card_id: Some(card.id),
                        dept_id,
                        title: card.title,
                        description: card.description,
                        column: card.column,
                        priority: card.priority,
                        assignee_id: card.assignee_id,
                        created_by_id: card.created_by_id,
                        due_date_input,
                        labels_input,
                        source_message_id: card.source_message_id,
                        is_archived: card.is_archived,
                        checklist: Vec::new(),
                        comments: Vec::new(),
                        details_loading: true,
                        new_checklist_text: String::new(),
                        new_comment_text: String::new(),
                        error: None,
                        submitting: false,
                    });
                    Some(dept_id)
                } else {
                    None
                };
                fetch_dept.map_or_else(Task::none, |did| {
                    self.load_kanban_card_details_task(did, card_id)
                })
            }
            Action::KanbanDraftTitleChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                {
                    draft.title = v;
                    draft.error = None;
                }
                Task::none()
            }
            Action::KanbanDraftColumnChanged(col) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                {
                    draft.column = col;
                }
                Task::none()
            }
            Action::KanbanDraftPriorityChanged(p) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                {
                    draft.priority = p;
                }
                Task::none()
            }
            Action::KanbanDraftDueDateChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                {
                    draft.due_date_input = v;
                    draft.error = None;
                }
                Task::none()
            }
            Action::KanbanDraftLabelsChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                {
                    draft.labels_input = v;
                }
                Task::none()
            }
            Action::SubmitKanbanCard => self.submit_kanban_card_task(),
            Action::KanbanCardSaved { dept_id, result } => match result {
                Ok(_) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.modal = ActiveModal::None;
                    }
                    self.load_kanban_cards_task(dept_id)
                }
                Err(err) => {
                    if let Screen::Workspace(ws) = &mut self.screen
                        && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                    {
                        draft.submitting = false;
                        draft.error = Some(err);
                    }
                    Task::none()
                }
            },
            Action::KanbanCardMoved { dept_id, result } => match result {
                Ok(_) => self.load_kanban_cards_task(dept_id),
                Err(err) => self.show_toast(err),
            },
            Action::DeleteKanbanCard { dept_id, card_id } => {
                self.delete_kanban_card_task(dept_id, card_id)
            }
            Action::KanbanCardDeleted {
                dept_id,
                card_id,
                result,
            } => match result {
                Ok(()) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        if let Some(list) = ws.kanban_cards.get_mut(&dept_id) {
                            list.retain(|c| c.id != card_id);
                        }
                        if matches!(&ws.modal, ActiveModal::KanbanCard(d) if d.card_id == Some(card_id))
                        {
                            ws.modal = ActiveModal::None;
                        }
                    }
                    self.load_kanban_cards_task(dept_id)
                }
                Err(err) => self.show_toast(err),
            },
            Action::KanbanToggleArchived => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.kanban_show_archived = !ws.kanban_show_archived;
                }
                self.active_dept_id()
                    .map_or_else(Task::none, |did| self.load_kanban_cards_task(did))
            }
            Action::KanbanExport { dept_id, format } => self.export_kanban_task(dept_id, format),
            Action::KanbanExported(res) => match res {
                Ok(Some(path)) => self.show_toast(format!("Сохранено: {}", path.display())),
                Ok(None) => Task::none(),
                Err(err) => self.show_toast(err),
            },
            Action::KanbanSettingsLoaded { dept_id, result } => {
                if let (Screen::Workspace(ws), Ok(settings)) = (&mut self.screen, result) {
                    ws.kanban_settings.insert(dept_id, settings);
                }
                Task::none()
            }
            Action::OpenKanbanSettingsModal(dept_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let cur = ws
                        .kanban_settings
                        .get(&dept_id)
                        .cloned()
                        .unwrap_or_else(|| {
                            messenger_protocol::kanban::KanbanBoardSettingsDto::default_for(dept_id)
                        });
                    let fmt_wip = |v: Option<i32>| v.map_or_else(String::new, |n| n.to_string());
                    ws.modal = ActiveModal::KanbanSettings(KanbanSettingsDraft {
                        dept_id,
                        wip_todo: fmt_wip(cur.wip_todo),
                        wip_in_progress: fmt_wip(cur.wip_in_progress),
                        wip_review: fmt_wip(cur.wip_review),
                        wip_done: fmt_wip(cur.wip_done),
                        allow_members_create: cur.allow_members_create,
                        allow_members_edit_others: cur.allow_members_edit_others,
                        allow_members_move_to_done: cur.allow_members_move_to_done,
                        allow_members_delete_own: cur.allow_members_delete_own,
                        require_due_date: cur.require_due_date,
                        error: None,
                        submitting: false,
                    });
                }
                Task::none()
            }
            Action::KanbanSettingsWipChanged(col, v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanSettings(draft) = &mut ws.modal
                {
                    let cleaned: String = v.chars().filter(char::is_ascii_digit).take(3).collect();
                    match col {
                        messenger_protocol::kanban::KanbanColumn::Todo => draft.wip_todo = cleaned,
                        messenger_protocol::kanban::KanbanColumn::InProgress => {
                            draft.wip_in_progress = cleaned;
                        }
                        messenger_protocol::kanban::KanbanColumn::Review => {
                            draft.wip_review = cleaned;
                        }
                        messenger_protocol::kanban::KanbanColumn::Done => draft.wip_done = cleaned,
                    }
                    draft.error = None;
                }
                Task::none()
            }
            Action::KanbanSettingsToggle { field, value } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanSettings(draft) = &mut ws.modal
                {
                    match field {
                        crate::types::KanbanPolicyField::AllowCreate => {
                            draft.allow_members_create = value;
                        }
                        crate::types::KanbanPolicyField::AllowEditOthers => {
                            draft.allow_members_edit_others = value;
                        }
                        crate::types::KanbanPolicyField::AllowMoveToDone => {
                            draft.allow_members_move_to_done = value;
                        }
                        crate::types::KanbanPolicyField::AllowDeleteOwn => {
                            draft.allow_members_delete_own = value;
                        }
                        crate::types::KanbanPolicyField::RequireDueDate => {
                            draft.require_due_date = value;
                        }
                    }
                }
                Task::none()
            }
            Action::SubmitKanbanSettings => self.submit_kanban_settings_task(),
            Action::KanbanSettingsSaved { dept_id, result } => match result {
                Ok(saved) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.kanban_settings.insert(dept_id, saved);
                        ws.modal = ActiveModal::None;
                    }
                    self.show_toast("Правила и лимиты доски сохранены".to_owned())
                }
                Err(err) => {
                    if let Screen::Workspace(ws) = &mut self.screen
                        && let ActiveModal::KanbanSettings(draft) = &mut ws.modal
                    {
                        draft.submitting = false;
                        draft.error = Some(err);
                    }
                    Task::none()
                }
            },
            Action::KanbanCardDetailsLoaded { card_id, result } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                    && draft.card_id == Some(card_id)
                {
                    draft.details_loading = false;
                    match result {
                        Ok(details) => {
                            draft.checklist = details.checklist;
                            draft.comments = details.comments;
                            draft.is_archived = details.card.is_archived;
                        }
                        Err(err) => {
                            draft.error = Some(err);
                        }
                    }
                }
                Task::none()
            }
            Action::KanbanDraftDescEdit(act) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.kanban_desc_editor.perform(act);
                }
                Task::none()
            }
            Action::KanbanNewChecklistChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                {
                    draft.new_checklist_text = v;
                }
                Task::none()
            }
            Action::AddKanbanChecklistItem => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                let (dept_id, card_id, item_text) = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        if let ActiveModal::KanbanCard(draft) = &mut ws.modal
                            && let Some(cid) = draft.card_id
                        {
                            let t = draft.new_checklist_text.trim().to_owned();
                            if t.is_empty() {
                                return super::Dispatch::Handled(Task::none());
                            }
                            draft.new_checklist_text.clear();
                            (draft.dept_id, cid, t)
                        } else {
                            return super::Dispatch::Handled(Task::none());
                        }
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                Task::perform(
                    async move {
                        auth.add_kanban_checklist_item(dept_id, card_id, item_text)
                            .await
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    },
                    move |result| Action::KanbanDetailsRefreshNeeded {
                        dept_id,
                        card_id,
                        result,
                    },
                )
            }
            Action::ToggleKanbanChecklistItem {
                dept_id,
                card_id,
                item_id,
                is_done,
            } => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        auth.update_kanban_checklist_item(
                            dept_id,
                            card_id,
                            item_id,
                            &messenger_protocol::kanban::UpdateChecklistItemRequest {
                                text: None,
                                is_done: Some(is_done),
                            },
                        )
                        .await
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                    },
                    move |result| Action::KanbanDetailsRefreshNeeded {
                        dept_id,
                        card_id,
                        result,
                    },
                )
            }
            Action::DeleteKanbanChecklistItem {
                dept_id,
                card_id,
                item_id,
            } => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        auth.delete_kanban_checklist_item(dept_id, card_id, item_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |result| Action::KanbanDetailsRefreshNeeded {
                        dept_id,
                        card_id,
                        result,
                    },
                )
            }
            Action::KanbanNewCommentChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                {
                    draft.new_comment_text = v;
                }
                Task::none()
            }
            Action::AddKanbanComment => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                let (dept_id, card_id, body) = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        if let ActiveModal::KanbanCard(draft) = &mut ws.modal
                            && let Some(cid) = draft.card_id
                        {
                            let t = draft.new_comment_text.trim().to_owned();
                            if t.is_empty() {
                                return super::Dispatch::Handled(Task::none());
                            }
                            draft.new_comment_text.clear();
                            (draft.dept_id, cid, t)
                        } else {
                            return super::Dispatch::Handled(Task::none());
                        }
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                Task::perform(
                    async move {
                        auth.add_kanban_comment(dept_id, card_id, body)
                            .await
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                    },
                    move |result| Action::KanbanDetailsRefreshNeeded {
                        dept_id,
                        card_id,
                        result,
                    },
                )
            }
            Action::DeleteKanbanComment {
                dept_id,
                card_id,
                comment_id,
            } => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        auth.delete_kanban_comment(dept_id, card_id, comment_id)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |result| Action::KanbanDetailsRefreshNeeded {
                        dept_id,
                        card_id,
                        result,
                    },
                )
            }
            Action::KanbanDetailsRefreshNeeded {
                dept_id,
                card_id,
                result,
            } => match result {
                Ok(()) => Task::batch([
                    self.load_kanban_card_details_task(dept_id, card_id),
                    self.load_kanban_cards_task(dept_id),
                ]),
                Err(err) => self.show_toast(err),
            },
            Action::ArchiveKanbanCard {
                dept_id,
                card_id,
                archived,
            } => self.archive_kanban_card_task(dept_id, card_id, archived),
            Action::KanbanCardArchived { dept_id, result } => match result {
                Ok(_) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.modal = ActiveModal::None;
                    }
                    self.load_kanban_cards_task(dept_id)
                }
                Err(err) => self.show_toast(err),
            },
            Action::KanbanDragStart(card_id) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(card) = ws
                        .kanban_cards
                        .values()
                        .flatten()
                        .find(|c| c.id == card_id)
                        .cloned()
                {
                    ws.kanban_drag = Some(KanbanDragState {
                        card_id: card.id,
                        dept_id: card.department_id,
                        source_col: card.column,
                        title: card.title,
                        target_col: card.column,
                        target_pos: card.position,
                        origin: None,
                        started: false,
                        cursor_x: ws.window_width * 0.5,
                        cursor_y: ws.window_height * 0.5,
                    });
                }
                Task::none()
            }
            Action::KanbanDragMove(pt) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(drag) = &mut ws.kanban_drag
                {
                    let (ox, oy) = *drag.origin.get_or_insert((pt.x, pt.y));
                    drag.cursor_x = pt.x;
                    drag.cursor_y = pt.y;
                    if !drag.started && (pt.x - ox).hypot(pt.y - oy) >= 6.0 {
                        drag.started = true;
                    }
                }
                Task::none()
            }
            Action::KanbanDragHoverColumn(col) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(drag) = &mut ws.kanban_drag
                    && drag.started
                    && drag.target_col != col
                {
                    drag.target_col = col;
                    let cnt = ws.kanban_cards.get(&drag.dept_id).map_or(0, |list| {
                        list.iter()
                            .filter(|c| c.column == col && !c.is_archived)
                            .count()
                    });
                    drag.target_pos = i32::try_from(cnt).unwrap_or(0);
                }
                Task::none()
            }
            Action::KanbanDragHoverSlot { column, position } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(drag) = &mut ws.kanban_drag
                    && drag.started
                {
                    drag.target_col = column;
                    drag.target_pos = position;
                }
                Task::none()
            }
            Action::KanbanDragCancel => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.kanban_drag = None;
                }
                Task::none()
            }
            Action::KanbanDragEnd => {
                let drop = match &mut self.screen {
                    Screen::Workspace(ws) => ws.kanban_drag.take(),
                    _ => None,
                };
                if let Some(d) = drop {
                    if d.started {
                        self.move_kanban_card_task(d.dept_id, d.card_id, d.target_col, d.target_pos)
                    } else {
                        self.update(Action::OpenEditKanbanCardModal(d.card_id))
                    }
                } else {
                    Task::none()
                }
            }
            Action::CreateKanbanFromMessage {
                chat_id,
                message_id,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                    let Some(dept) = ws
                        .departments
                        .iter()
                        .find(|d| d.chat_id == Some(chat_id))
                        .cloned()
                    else {
                        return super::Dispatch::Handled(Task::none());
                    };
                    let msg_opt = ws.messages.iter().find(|m| m.id == message_id).cloned();
                    let body_text = msg_opt
                        .as_ref()
                        .and_then(|m| m.content.as_deref())
                        .unwrap_or("")
                        .trim();
                    let first_line: String = body_text
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(80)
                        .collect();
                    let title = if first_line.is_empty() {
                        "Задача из чата".to_owned()
                    } else {
                        first_line
                    };
                    ws.kanban_desc_editor =
                        iced::widget::text_editor::Content::with_text(body_text);
                    ws.modal = ActiveModal::KanbanCard(KanbanCardDraft {
                        card_id: None,
                        dept_id: dept.id,
                        title,
                        description: body_text.to_owned(),
                        column: messenger_protocol::kanban::KanbanColumn::Todo,
                        priority: messenger_protocol::kanban::KanbanPriority::Medium,
                        assignee_id: Some(ws.user.id),
                        created_by_id: Some(ws.user.id),
                        due_date_input: String::new(),
                        labels_input: String::new(),
                        source_message_id: Some(message_id),
                        is_archived: false,
                        checklist: Vec::new(),
                        comments: Vec::new(),
                        details_loading: false,
                        new_checklist_text: String::new(),
                        new_comment_text: String::new(),
                        error: None,
                        submitting: false,
                    });
                }
                Task::none()
            }
            Action::DeptSearchChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.dept_search_query = v;
                }
                Task::none()
            }
            Action::AdminDeptSearchChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.admin_dept_search_query = v;
                }
                Task::none()
            }
            other => return super::Dispatch::Pass(other),
        };
        super::Dispatch::Handled(task)
    }
}
