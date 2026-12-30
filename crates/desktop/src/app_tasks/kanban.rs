//! Domain async task builders extracted from `app_tasks`.

use iced::Task;
use messenger_protocol::ids::DepartmentId;

use crate::MessengerApp;
use crate::actions::Action;
use crate::types::{ActiveModal, Screen};

impl MessengerApp {
    pub(crate) fn active_dept_id(&self) -> Option<DepartmentId> {
        let Screen::Workspace(ws) = &self.screen else {
            return None;
        };
        let available: Vec<_> = ws
            .departments
            .iter()
            .filter(|d| {
                ws.user.roles.is_admin
                    || d.head_id == Some(ws.user.id)
                    || ws.user.department_id == Some(d.id)
            })
            .collect();
        ws.selected_dept_id
            .and_then(|id| available.iter().find(|d| d.id == id).map(|d| d.id))
            .or_else(|| {
                ws.user
                    .department_id
                    .and_then(|did| available.iter().find(|d| d.id == did).map(|d| d.id))
            })
            .or_else(|| available.first().map(|d| d.id))
    }

    pub(crate) fn load_kanban_cards_task(&mut self, dept_id: DepartmentId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let include_archived = match &mut self.screen {
            Screen::Workspace(ws) => {
                ws.kanban_loading = true;
                ws.kanban_error = None;
                ws.kanban_show_archived
            }
            _ => false,
        };
        let auth_s = std::sync::Arc::clone(&auth);
        Task::batch([
            Task::perform(
                async move {
                    auth.list_kanban_cards_filtered(dept_id, include_archived)
                        .await
                        .map_err(|e| e.to_string())
                },
                move |result| Action::KanbanCardsLoaded { dept_id, result },
            ),
            Task::perform(
                async move {
                    auth_s
                        .get_kanban_settings(dept_id)
                        .await
                        .map_err(|e| e.to_string())
                },
                move |result| Action::KanbanSettingsLoaded { dept_id, result },
            ),
        ])
    }

    pub(crate) fn load_kanban_card_details_task(
        &self,
        dept_id: DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.get_kanban_card_details(dept_id, card_id)
                    .await
                    .map_err(|e| e.to_string())
            },
            move |result| Action::KanbanCardDetailsLoaded { card_id, result },
        )
    }

    pub(crate) fn export_kanban_task(
        &self,
        dept_id: DepartmentId,
        format: &'static str,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let include_archived = matches!(
            &self.screen,
            Screen::Workspace(ws) if ws.kanban_show_archived
        );
        Task::perform(
            async move {
                let default_name = format!("kanban-dept-{dept_id}.{format}");
                let Some(handle) = rfd::AsyncFileDialog::new()
                    .set_file_name(&default_name)
                    .add_filter(format.to_uppercase(), &[format])
                    .save_file()
                    .await
                else {
                    return Ok(None);
                };
                let bytes = auth
                    .export_kanban_board(dept_id, format, include_archived)
                    .await
                    .map_err(|e| e.to_string())?;
                let path = handle.path().to_path_buf();
                tokio::fs::write(&path, bytes)
                    .await
                    .map_err(|e| format!("Ошибка записи файла: {e}"))?;
                Ok(Some(path))
            },
            Action::KanbanExported,
        )
    }

    pub(crate) fn submit_kanban_settings_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        let ActiveModal::KanbanSettings(draft) = &mut ws.modal else {
            return Task::none();
        };
        if draft.submitting {
            return Task::none();
        }
        let wip_todo =
            match crate::view_pages::kanban::parse_wip_input(&draft.wip_todo, "К выполнению")
            {
                Ok(v) => v,
                Err(e) => {
                    draft.error = Some(e);
                    return Task::none();
                }
            };
        let wip_in_progress =
            match crate::view_pages::kanban::parse_wip_input(&draft.wip_in_progress, "В работе")
            {
                Ok(v) => v,
                Err(e) => {
                    draft.error = Some(e);
                    return Task::none();
                }
            };
        let wip_review =
            match crate::view_pages::kanban::parse_wip_input(&draft.wip_review, "На проверке")
            {
                Ok(v) => v,
                Err(e) => {
                    draft.error = Some(e);
                    return Task::none();
                }
            };
        let wip_done = match crate::view_pages::kanban::parse_wip_input(&draft.wip_done, "Готово")
        {
            Ok(v) => v,
            Err(e) => {
                draft.error = Some(e);
                return Task::none();
            }
        };
        draft.error = None;
        draft.submitting = true;
        let dept_id = draft.dept_id;
        let req = messenger_protocol::kanban::UpdateKanbanBoardSettingsRequest {
            wip_todo,
            wip_in_progress,
            wip_review,
            wip_done,
            allow_members_create: draft.allow_members_create,
            allow_members_edit_others: draft.allow_members_edit_others,
            allow_members_move_to_done: draft.allow_members_move_to_done,
            allow_members_delete_own: draft.allow_members_delete_own,
            require_due_date: draft.require_due_date,
        };
        Task::perform(
            async move {
                auth.update_kanban_settings(dept_id, &req)
                    .await
                    .map_err(|e| e.to_string())
            },
            move |result| Action::KanbanSettingsSaved { dept_id, result },
        )
    }

    pub(crate) fn submit_kanban_card_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        let editor_text = ws.kanban_desc_editor.text();
        let ActiveModal::KanbanCard(draft) = &mut ws.modal else {
            return Task::none();
        };
        if draft.submitting {
            return Task::none();
        }
        let title = draft.title.trim().to_owned();
        if title.is_empty() {
            draft.error = Some("Введите заголовок задачи".to_owned());
            return Task::none();
        }
        let due_date = match crate::view_pages::kanban::parse_due_date_input(&draft.due_date_input)
        {
            Ok(d) => d,
            Err(msg) => {
                draft.error = Some(msg);
                return Task::none();
            }
        };
        let labels = crate::view_pages::kanban::parse_labels_input(&draft.labels_input);
        draft.error = None;
        draft.submitting = true;

        let dept_id = draft.dept_id;
        let card_id = draft.card_id;
        let description = editor_text.trim().to_owned();
        draft.description.clone_from(&description);
        let column = draft.column;
        let priority = draft.priority;
        let assignee_id = draft.assignee_id;
        let source_message_id = draft.source_message_id;
        let original_column = card_id.and_then(|cid| {
            ws.kanban_cards
                .get(&dept_id)
                .and_then(|list| list.iter().find(|c| c.id == cid))
                .map(|c| c.column)
        });

        Task::perform(
            async move {
                if let Some(cid) = card_id {
                    let mut card = auth
                        .update_kanban_card(
                            dept_id,
                            cid,
                            &messenger_protocol::kanban::UpdateKanbanCardRequest {
                                title: Some(title),
                                description: Some(description),
                                priority: Some(priority),
                                assignee_id: Some(assignee_id),
                                due_date: Some(due_date),
                                labels: Some(labels),
                            },
                        )
                        .await
                        .map_err(|e| e.to_string())?;
                    if original_column.is_some_and(|orig| orig != column) {
                        card = auth
                            .move_kanban_card(
                                dept_id,
                                cid,
                                &messenger_protocol::kanban::MoveKanbanCardRequest {
                                    column,
                                    position: 999,
                                },
                            )
                            .await
                            .map_err(|e| e.to_string())?;
                    }
                    Ok(card)
                } else {
                    auth.create_kanban_card(
                        dept_id,
                        &messenger_protocol::kanban::CreateKanbanCardRequest {
                            title,
                            description,
                            column,
                            priority,
                            assignee_id,
                            due_date,
                            labels,
                            source_message_id,
                        },
                    )
                    .await
                    .map_err(|e| e.to_string())
                }
            },
            move |result| Action::KanbanCardSaved { dept_id, result },
        )
    }

    pub(crate) fn archive_kanban_card_task(
        &self,
        dept_id: DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        archived: bool,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.archive_kanban_card(dept_id, card_id, archived)
                    .await
                    .map_err(|e| e.to_string())
            },
            move |result| Action::KanbanCardArchived { dept_id, result },
        )
    }

    pub(crate) fn move_kanban_card_task(
        &self,
        dept_id: DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
        column: messenger_protocol::kanban::KanbanColumn,
        position: i32,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.move_kanban_card(
                    dept_id,
                    card_id,
                    &messenger_protocol::kanban::MoveKanbanCardRequest { column, position },
                )
                .await
                .map_err(|e| e.to_string())
            },
            move |result| Action::KanbanCardMoved { dept_id, result },
        )
    }

    pub(crate) fn delete_kanban_card_task(
        &self,
        dept_id: DepartmentId,
        card_id: messenger_protocol::ids::KanbanCardId,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.delete_kanban_card(dept_id, card_id)
                    .await
                    .map_err(|e| e.to_string())
            },
            move |result| Action::KanbanCardDeleted {
                dept_id,
                card_id,
                result,
            },
        )
    }
}
