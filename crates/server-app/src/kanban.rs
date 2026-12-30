//! Per-department Kanban board v2 use-cases: ACL policies, WIP limits, archival,
//! checklists (subtasks), comments, and live WS broadcast.

use std::sync::Arc;

use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{DepartmentId, KanbanCardId, UserId};
use messenger_domain::permissions::Actor;

use crate::ports::{
    DepartmentRecord, DepartmentRepository, KanbanBoardSettingsRecord, KanbanCardDetailsRecord,
    KanbanCardRecord, KanbanChecklistItemRecord, KanbanColumnKind, KanbanCommentRecord,
    KanbanRepository, NewKanbanCard, RealtimeEvent, RealtimePublisher, UpdateKanbanCardPatch,
};

const MAX_TITLE_CHARS: usize = 120;
const MAX_DESC_CHARS: usize = 4_000;
const MAX_LABELS: usize = 6;
const MAX_LABEL_CHARS: usize = 24;
const MAX_CHECKLIST_CHARS: usize = 200;
const MAX_COMMENT_CHARS: usize = 2_000;
const MAX_WIP_LIMIT: i32 = 100;

#[derive(Debug, Clone)]
pub struct KanbanService<D, K, P> {
    depts: Arc<D>,
    kanban: Arc<K>,
    realtime: Arc<P>,
}

fn is_dept_manager(actor: &Actor, dept: &DepartmentRecord) -> bool {
    actor.is_admin || dept.head_id == Some(actor.user_id)
}

fn validate_title(raw: &str) -> DomainResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::validation("title must not be empty"));
    }
    if trimmed.chars().count() > MAX_TITLE_CHARS {
        return Err(DomainError::validation(format!(
            "title must be at most {MAX_TITLE_CHARS} characters"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_description(raw: &str) -> DomainResult<String> {
    let trimmed = raw.trim();
    if trimmed.chars().count() > MAX_DESC_CHARS {
        return Err(DomainError::validation(format!(
            "description must be at most {MAX_DESC_CHARS} characters"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_non_empty_bounded(raw: &str, max_chars: usize, field: &str) -> DomainResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::validation(format!(
            "{field} must not be empty"
        )));
    }
    if trimmed.chars().count() > max_chars {
        return Err(DomainError::validation(format!(
            "{field} must be at most {max_chars} characters"
        )));
    }
    Ok(trimmed.to_owned())
}

fn validate_wip_value(val: Option<i32>, label: &str) -> DomainResult<()> {
    if let Some(n) = val
        && !(1..=MAX_WIP_LIMIT).contains(&n)
    {
        return Err(DomainError::validation(format!(
            "WIP limit for {label} must be between 1 and {MAX_WIP_LIMIT}"
        )));
    }
    Ok(())
}

fn column_label_ru(col: KanbanColumnKind) -> &'static str {
    match col {
        KanbanColumnKind::Todo => "К выполнению",
        KanbanColumnKind::InProgress => "В работе",
        KanbanColumnKind::Review => "На проверке",
        KanbanColumnKind::Done => "Готово",
    }
}

fn sanitize_labels(raw: &[String]) -> DomainResult<Vec<String>> {
    let mut out = Vec::new();
    for item in raw {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.chars().count() > MAX_LABEL_CHARS {
            return Err(DomainError::validation(format!(
                "label must be at most {MAX_LABEL_CHARS} characters"
            )));
        }
        if !out
            .iter()
            .any(|existing: &String| existing.eq_ignore_ascii_case(trimmed))
        {
            out.push(trimmed.to_owned());
        }
        if out.len() > MAX_LABELS {
            return Err(DomainError::validation(format!(
                "at most {MAX_LABELS} labels allowed per card"
            )));
        }
    }
    Ok(out)
}

impl<D, K, P> KanbanService<D, K, P>
where
    D: DepartmentRepository,
    K: KanbanRepository,
    P: RealtimePublisher,
{
    pub fn new(depts: Arc<D>, kanban: Arc<K>, realtime: Arc<P>) -> Self {
        Self {
            depts,
            kanban,
            realtime,
        }
    }

    async fn require_dept_access(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
    ) -> DomainResult<DepartmentRecord> {
        let dept = self
            .depts
            .get(dept_id)
            .await?
            .ok_or_else(|| DomainError::not_found("department not found"))?;
        if is_dept_manager(actor, &dept) {
            return Ok(dept);
        }
        let my_dept = self.kanban.user_department_id(actor.user_id).await?;
        if my_dept == Some(dept_id) {
            return Ok(dept);
        }
        Err(DomainError::forbidden(
            "no access to this department kanban board",
        ))
    }

    async fn validate_assignee(
        &self,
        dept: &DepartmentRecord,
        assignee_id: Option<UserId>,
    ) -> DomainResult<()> {
        let Some(uid) = assignee_id else {
            return Ok(());
        };
        if dept.head_id == Some(uid) {
            return Ok(());
        }
        let assigned_dept = self.kanban.user_department_id(uid).await?;
        if assigned_dept == Some(dept.id) {
            return Ok(());
        }
        Err(DomainError::validation(
            "assignee must belong to the department",
        ))
    }

    async fn enforce_wip_limit(
        &self,
        settings: &KanbanBoardSettingsRecord,
        dept_id: DepartmentId,
        target_col: KanbanColumnKind,
    ) -> DomainResult<()> {
        if let Some(limit) = settings.wip_limit(target_col) {
            let current = self
                .kanban
                .count_active_in_column(dept_id, target_col)
                .await?;
            if current >= i64::from(limit) {
                return Err(DomainError::validation(format!(
                    "WIP-лимит колонки «{}» исчерпан ({current}/{limit})",
                    column_label_ru(target_col)
                )));
            }
        }
        Ok(())
    }

    async fn broadcast_updated(&self, dept_id: DepartmentId) {
        if let Ok(recipients) = self.kanban.list_watcher_ids(dept_id).await
            && !recipients.is_empty()
        {
            let _ = self
                .realtime
                .publish_to_users(
                    &recipients,
                    &RealtimeEvent::KanbanUpdated {
                        department_id: dept_id,
                    },
                )
                .await;
        }
    }

    pub async fn list_cards(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        include_archived: bool,
    ) -> DomainResult<Vec<KanbanCardRecord>> {
        self.require_dept_access(actor, dept_id).await?;
        self.kanban
            .list_by_department(dept_id, include_archived)
            .await
    }

    pub async fn get_card_details(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
    ) -> DomainResult<KanbanCardDetailsRecord> {
        self.require_dept_access(actor, dept_id).await?;
        let card = self
            .kanban
            .get(dept_id, card_id)
            .await?
            .ok_or_else(|| DomainError::not_found("kanban card not found"))?;
        let checklist = self.kanban.list_checklist(card_id).await?;
        let comments = self.kanban.list_comments(card_id).await?;
        Ok(KanbanCardDetailsRecord {
            card,
            checklist,
            comments,
        })
    }

    pub async fn get_settings(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
    ) -> DomainResult<KanbanBoardSettingsRecord> {
        self.require_dept_access(actor, dept_id).await?;
        self.kanban.get_settings(dept_id).await
    }

    pub async fn update_settings(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        settings: &KanbanBoardSettingsRecord,
    ) -> DomainResult<KanbanBoardSettingsRecord> {
        let dept = self.require_dept_access(actor, dept_id).await?;
        if !is_dept_manager(actor, &dept) {
            return Err(DomainError::forbidden(
                "only the department head or admin may update board settings",
            ));
        }
        validate_wip_value(settings.wip_todo, "todo")?;
        validate_wip_value(settings.wip_in_progress, "in_progress")?;
        validate_wip_value(settings.wip_review, "review")?;
        validate_wip_value(settings.wip_done, "done")?;
        let saved = self
            .kanban
            .upsert_settings(&KanbanBoardSettingsRecord {
                department_id: dept_id,
                ..settings.clone()
            })
            .await?;
        self.broadcast_updated(dept_id).await;
        Ok(saved)
    }

    pub async fn create_card(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        input: NewKanbanCard,
    ) -> DomainResult<KanbanCardRecord> {
        let dept = self.require_dept_access(actor, dept_id).await?;
        let manager = is_dept_manager(actor, &dept);
        let settings = self.kanban.get_settings(dept_id).await?;
        if !manager && !settings.allow_members_create {
            return Err(DomainError::forbidden(
                "руководитель ограничил создание новых задач",
            ));
        }
        if !manager
            && input.column == KanbanColumnKind::Done
            && !settings.allow_members_move_to_done
        {
            return Err(DomainError::forbidden(
                "перевод задач в «Готово» доступен только руководителю",
            ));
        }
        if settings.require_due_date && input.due_date.is_none() {
            return Err(DomainError::validation(
                "на доске этого отдела обязательно указывать срок задачи",
            ));
        }
        let title = validate_title(&input.title)?;
        let description = validate_description(&input.description)?;
        let labels = sanitize_labels(&input.labels)?;
        self.validate_assignee(&dept, input.assignee_id).await?;
        self.enforce_wip_limit(&settings, dept_id, input.column)
            .await?;

        let card = self
            .kanban
            .create(&NewKanbanCard {
                department_id: dept_id,
                title,
                description,
                column: input.column,
                priority: input.priority,
                assignee_id: input.assignee_id,
                created_by_id: actor.user_id,
                due_date: input.due_date,
                labels,
                source_message_id: input.source_message_id,
            })
            .await?;
        self.broadcast_updated(dept_id).await;
        Ok(card)
    }

    pub async fn update_card(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
        patch: UpdateKanbanCardPatch,
    ) -> DomainResult<KanbanCardRecord> {
        let dept = self.require_dept_access(actor, dept_id).await?;
        let existing = self
            .kanban
            .get(dept_id, card_id)
            .await?
            .ok_or_else(|| DomainError::not_found("kanban card not found"))?;
        let manager = is_dept_manager(actor, &dept);
        let settings = self.kanban.get_settings(dept_id).await?;
        let is_own = existing.created_by_id == Some(actor.user_id)
            || existing.assignee_id == Some(actor.user_id);
        if !manager && !settings.allow_members_edit_others && !is_own {
            return Err(DomainError::forbidden(
                "редактирование чужих задач ограничено руководителем",
            ));
        }
        if settings.require_due_date && matches!(patch.due_date, Some(None)) {
            return Err(DomainError::validation(
                "на доске этого отдела нельзя очищать срок задачи",
            ));
        }
        let title = patch.title.as_deref().map(validate_title).transpose()?;
        let description = patch
            .description
            .as_deref()
            .map(validate_description)
            .transpose()?;
        let labels = patch.labels.as_deref().map(sanitize_labels).transpose()?;
        if let Some(assignee_opt) = patch.assignee_id {
            self.validate_assignee(&dept, assignee_opt).await?;
        }
        let updated = self
            .kanban
            .update(
                dept_id,
                card_id,
                &UpdateKanbanCardPatch {
                    title,
                    description,
                    priority: patch.priority,
                    assignee_id: patch.assignee_id,
                    due_date: patch.due_date,
                    labels,
                },
            )
            .await?;
        self.broadcast_updated(dept_id).await;
        Ok(updated)
    }

    pub async fn move_card(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
        column: KanbanColumnKind,
        position: i32,
    ) -> DomainResult<KanbanCardRecord> {
        let dept = self.require_dept_access(actor, dept_id).await?;
        if position < 0 {
            return Err(DomainError::validation("position must be non-negative"));
        }
        let existing = self
            .kanban
            .get(dept_id, card_id)
            .await?
            .ok_or_else(|| DomainError::not_found("kanban card not found"))?;
        let manager = is_dept_manager(actor, &dept);
        let settings = self.kanban.get_settings(dept_id).await?;
        let is_own = existing.created_by_id == Some(actor.user_id)
            || existing.assignee_id == Some(actor.user_id);
        if !manager && !settings.allow_members_edit_others && !is_own {
            return Err(DomainError::forbidden(
                "перемещение чужих задач ограничено руководителем",
            ));
        }
        if !manager
            && existing.column != column
            && (column == KanbanColumnKind::Done || existing.column == KanbanColumnKind::Done)
            && !settings.allow_members_move_to_done
        {
            return Err(DomainError::forbidden(
                "перевод задач в «Готово» и обратно доступен только руководителю",
            ));
        }
        if existing.column != column && !existing.is_archived {
            self.enforce_wip_limit(&settings, dept_id, column).await?;
        }
        let moved = self
            .kanban
            .move_card(dept_id, card_id, column, position)
            .await?;
        self.broadcast_updated(dept_id).await;
        Ok(moved)
    }

    pub async fn set_archived(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
        archived: bool,
    ) -> DomainResult<KanbanCardRecord> {
        let dept = self.require_dept_access(actor, dept_id).await?;
        let existing = self
            .kanban
            .get(dept_id, card_id)
            .await?
            .ok_or_else(|| DomainError::not_found("kanban card not found"))?;
        let manager = is_dept_manager(actor, &dept);
        let settings = self.kanban.get_settings(dept_id).await?;
        if !manager && existing.created_by_id != Some(actor.user_id) {
            return Err(DomainError::forbidden(
                "архивировать задачу может её автор, руководитель отдела или администратор",
            ));
        }
        if !archived && existing.is_archived {
            self.enforce_wip_limit(&settings, dept_id, existing.column)
                .await?;
        }
        let updated = self.kanban.set_archived(dept_id, card_id, archived).await?;
        self.broadcast_updated(dept_id).await;
        Ok(updated)
    }

    pub async fn delete_card(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
    ) -> DomainResult<()> {
        let dept = self.require_dept_access(actor, dept_id).await?;
        let existing = self
            .kanban
            .get(dept_id, card_id)
            .await?
            .ok_or_else(|| DomainError::not_found("kanban card not found"))?;
        let manager = is_dept_manager(actor, &dept);
        let settings = self.kanban.get_settings(dept_id).await?;
        let can_delete = manager
            || (settings.allow_members_delete_own && existing.created_by_id == Some(actor.user_id));
        if !can_delete {
            return Err(DomainError::forbidden(
                "удаление задачи недоступно согласно политикам доски",
            ));
        }
        self.kanban.delete(dept_id, card_id).await?;
        self.broadcast_updated(dept_id).await;
        Ok(())
    }

    pub async fn add_checklist_item(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
        text: &str,
    ) -> DomainResult<KanbanChecklistItemRecord> {
        self.require_dept_access(actor, dept_id).await?;
        if self.kanban.get(dept_id, card_id).await?.is_none() {
            return Err(DomainError::not_found("kanban card not found"));
        }
        let clean = validate_non_empty_bounded(text, MAX_CHECKLIST_CHARS, "checklist item")?;
        let item = self.kanban.add_checklist_item(card_id, &clean).await?;
        self.broadcast_updated(dept_id).await;
        Ok(item)
    }

    pub async fn update_checklist_item(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
        item_id: i64,
        text: Option<&str>,
        is_done: Option<bool>,
    ) -> DomainResult<KanbanChecklistItemRecord> {
        self.require_dept_access(actor, dept_id).await?;
        if self.kanban.get(dept_id, card_id).await?.is_none() {
            return Err(DomainError::not_found("kanban card not found"));
        }
        let clean = text
            .map(|t| validate_non_empty_bounded(t, MAX_CHECKLIST_CHARS, "checklist item"))
            .transpose()?;
        let updated = self
            .kanban
            .update_checklist_item(card_id, item_id, clean.as_deref(), is_done)
            .await?;
        self.broadcast_updated(dept_id).await;
        Ok(updated)
    }

    pub async fn delete_checklist_item(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
        item_id: i64,
    ) -> DomainResult<()> {
        self.require_dept_access(actor, dept_id).await?;
        if self.kanban.get(dept_id, card_id).await?.is_none() {
            return Err(DomainError::not_found("kanban card not found"));
        }
        self.kanban.delete_checklist_item(card_id, item_id).await?;
        self.broadcast_updated(dept_id).await;
        Ok(())
    }

    pub async fn add_comment(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
        body: &str,
    ) -> DomainResult<KanbanCommentRecord> {
        self.require_dept_access(actor, dept_id).await?;
        if self.kanban.get(dept_id, card_id).await?.is_none() {
            return Err(DomainError::not_found("kanban card not found"));
        }
        let clean = validate_non_empty_bounded(body, MAX_COMMENT_CHARS, "comment")?;
        let comment = self
            .kanban
            .add_comment(card_id, actor.user_id, &clean)
            .await?;
        self.broadcast_updated(dept_id).await;
        Ok(comment)
    }

    pub async fn delete_comment(
        &self,
        actor: &Actor,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
        comment_id: i64,
    ) -> DomainResult<()> {
        let dept = self.require_dept_access(actor, dept_id).await?;
        if self.kanban.get(dept_id, card_id).await?.is_none() {
            return Err(DomainError::not_found("kanban card not found"));
        }
        let existing = self
            .kanban
            .get_comment(card_id, comment_id)
            .await?
            .ok_or_else(|| DomainError::not_found("comment not found"))?;
        if !is_dept_manager(actor, &dept) && existing.author_id != Some(actor.user_id) {
            return Err(DomainError::forbidden(
                "only the author, department head, or admin may delete this comment",
            ));
        }
        self.kanban.delete_comment(card_id, comment_id).await?;
        self.broadcast_updated(dept_id).await;
        Ok(())
    }
}
