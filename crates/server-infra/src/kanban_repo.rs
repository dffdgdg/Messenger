//! PostgreSQL (`sqlx`) repository for per-department Kanban boards v2:
//! settings & WIP limits, archival, checklists, comments, and atomic column ordering.

use chrono::{DateTime, NaiveDate, Utc};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{DepartmentId, KanbanCardId, MessageId, UserId};
use messenger_server_app::ports::{
    KanbanBoardSettingsRecord, KanbanCardRecord, KanbanChecklistItemRecord, KanbanColumnKind,
    KanbanCommentRecord, KanbanPriorityKind, KanbanRepository, NewKanbanCard,
    UpdateKanbanCardPatch,
};
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Postgres, Row as _, Transaction};

use crate::db_types::map_db_err;

const CARD_SELECT_COLS: &str = "c.id, c.department_id, c.title, c.description, c.column_key, \
     c.priority, c.position, c.assignee_id, c.created_by_id, c.due_date, c.labels, \
     c.is_archived, c.archived_at, c.source_message_id, c.created_at, c.updated_at, \
     (SELECT COUNT(*) FROM kanban_checklist_items ci WHERE ci.card_id = c.id AND ci.is_done = true) AS checklist_done, \
     (SELECT COUNT(*) FROM kanban_checklist_items ci WHERE ci.card_id = c.id) AS checklist_total, \
     (SELECT COUNT(*) FROM kanban_comments cm WHERE cm.card_id = c.id) AS comments_count";

#[derive(Debug, Clone)]
pub struct PgKanbanRepository {
    pool: PgPool,
}

impl PgKanbanRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn decode_card(row: &PgRow) -> Result<KanbanCardRecord, sqlx::Error> {
        let col_str: String = row.try_get("column_key")?;
        let prio_str: String = row.try_get("priority")?;
        let column = KanbanColumnKind::from_db_str(&col_str)
            .ok_or_else(|| sqlx::Error::Protocol(format!("invalid kanban column: {col_str}")))?;
        let priority = KanbanPriorityKind::from_db_str(&prio_str)
            .ok_or_else(|| sqlx::Error::Protocol(format!("invalid kanban priority: {prio_str}")))?;
        let assignee: Option<i64> = row.try_get("assignee_id")?;
        let creator: Option<i64> = row.try_get("created_by_id")?;
        let due_date: Option<NaiveDate> = row.try_get("due_date")?;
        let archived_at: Option<DateTime<Utc>> = row.try_get("archived_at")?;
        let source_msg: Option<i64> = row.try_get("source_message_id")?;
        let done_i64: i64 = row.try_get("checklist_done")?;
        let total_i64: i64 = row.try_get("checklist_total")?;
        let comments_i64: i64 = row.try_get("comments_count")?;
        Ok(KanbanCardRecord {
            id: KanbanCardId(row.try_get("id")?),
            department_id: DepartmentId(row.try_get("department_id")?),
            title: row.try_get("title")?,
            description: row.try_get("description")?,
            column,
            priority,
            position: row.try_get("position")?,
            assignee_id: assignee.map(UserId),
            created_by_id: creator.map(UserId),
            due_date,
            labels: row.try_get("labels")?,
            is_archived: row.try_get("is_archived")?,
            archived_at,
            source_message_id: source_msg.map(MessageId),
            checklist_done: u32::try_from(done_i64.max(0)).unwrap_or(u32::MAX),
            checklist_total: u32::try_from(total_i64.max(0)).unwrap_or(u32::MAX),
            comments_count: u32::try_from(comments_i64.max(0)).unwrap_or(u32::MAX),
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }

    fn decode_settings(row: &PgRow) -> Result<KanbanBoardSettingsRecord, sqlx::Error> {
        Ok(KanbanBoardSettingsRecord {
            department_id: DepartmentId(row.try_get("department_id")?),
            wip_todo: row.try_get("wip_todo")?,
            wip_in_progress: row.try_get("wip_in_progress")?,
            wip_review: row.try_get("wip_review")?,
            wip_done: row.try_get("wip_done")?,
            allow_members_create: row.try_get("allow_members_create")?,
            allow_members_edit_others: row.try_get("allow_members_edit_others")?,
            allow_members_move_to_done: row.try_get("allow_members_move_to_done")?,
            allow_members_delete_own: row.try_get("allow_members_delete_own")?,
            require_due_date: row.try_get("require_due_date")?,
        })
    }

    fn decode_checklist(row: &PgRow) -> Result<KanbanChecklistItemRecord, sqlx::Error> {
        Ok(KanbanChecklistItemRecord {
            id: row.try_get("id")?,
            card_id: KanbanCardId(row.try_get("card_id")?),
            text: row.try_get("text")?,
            is_done: row.try_get("is_done")?,
            position: row.try_get("position")?,
        })
    }

    fn decode_comment(row: &PgRow) -> Result<KanbanCommentRecord, sqlx::Error> {
        let author: Option<i64> = row.try_get("author_id")?;
        Ok(KanbanCommentRecord {
            id: row.try_get("id")?,
            card_id: KanbanCardId(row.try_get("card_id")?),
            author_id: author.map(UserId),
            body: row.try_get("body")?,
            created_at: row.try_get("created_at")?,
        })
    }

    async fn fetch_card_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        dept_id: DepartmentId,
        card_id: KanbanCardId,
    ) -> DomainResult<KanbanCardRecord> {
        let sql = format!(
            "SELECT {CARD_SELECT_COLS} FROM kanban_cards c WHERE c.department_id = $1 AND c.id = $2"
        );
        let row = sqlx::query(&sql)
            .bind(dept_id.get())
            .bind(card_id.get())
            .fetch_one(&mut **tx)
            .await
            .map_err(map_db_err)?;
        Self::decode_card(&row).map_err(map_db_err)
    }

    async fn reindex_column(
        tx: &mut Transaction<'_, Postgres>,
        dept_id: DepartmentId,
        ordered_ids: &[i64],
        column: KanbanColumnKind,
    ) -> DomainResult<()> {
        for (idx, card_id) in ordered_ids.iter().enumerate() {
            let pos = i32::try_from(idx).unwrap_or(i32::MAX);
            sqlx::query(
                "UPDATE kanban_cards SET column_key = $1, position = $2, updated_at = now() \
                 WHERE department_id = $3 AND id = $4",
            )
            .bind(column.as_str())
            .bind(pos)
            .bind(dept_id.get())
            .bind(*card_id)
            .execute(&mut **tx)
            .await
            .map_err(map_db_err)?;
        }
        Ok(())
    }
}

impl KanbanRepository for PgKanbanRepository {
    async fn list_by_department(
        &self,
        department_id: DepartmentId,
        include_archived: bool,
    ) -> DomainResult<Vec<KanbanCardRecord>> {
        let sql = if include_archived {
            format!(
                "SELECT {CARD_SELECT_COLS} FROM kanban_cards c \
                 WHERE c.department_id = $1 \
                 ORDER BY c.is_archived ASC, c.column_key ASC, c.position ASC, c.id ASC"
            )
        } else {
            format!(
                "SELECT {CARD_SELECT_COLS} FROM kanban_cards c \
                 WHERE c.department_id = $1 AND c.is_archived = false \
                 ORDER BY c.column_key ASC, c.position ASC, c.id ASC"
            )
        };
        let rows = sqlx::query(&sql)
            .bind(department_id.get())
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;
        rows.iter()
            .map(Self::decode_card)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)
    }

    async fn get(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
    ) -> DomainResult<Option<KanbanCardRecord>> {
        let sql = format!(
            "SELECT {CARD_SELECT_COLS} FROM kanban_cards c WHERE c.department_id = $1 AND c.id = $2"
        );
        let row = sqlx::query(&sql)
            .bind(department_id.get())
            .bind(card_id.get())
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_err)?;
        row.as_ref()
            .map(Self::decode_card)
            .transpose()
            .map_err(map_db_err)
    }

    async fn count_active_in_column(
        &self,
        department_id: DepartmentId,
        column: KanbanColumnKind,
    ) -> DomainResult<i64> {
        let cnt: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM kanban_cards \
             WHERE department_id = $1 AND column_key = $2 AND is_archived = false",
        )
        .bind(department_id.get())
        .bind(column.as_str())
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(cnt)
    }

    async fn create(&self, card: &NewKanbanCard) -> DomainResult<KanbanCardRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let next_pos: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM kanban_cards \
             WHERE department_id = $1 AND column_key = $2 AND is_archived = false",
        )
        .bind(card.department_id.get())
        .bind(card.column.as_str())
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let new_id: i64 = sqlx::query_scalar(
            "INSERT INTO kanban_cards \
             (department_id, title, description, column_key, priority, position, \
              assignee_id, created_by_id, due_date, labels, source_message_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
             RETURNING id",
        )
        .bind(card.department_id.get())
        .bind(&card.title)
        .bind(&card.description)
        .bind(card.column.as_str())
        .bind(card.priority.as_str())
        .bind(next_pos)
        .bind(card.assignee_id.map(UserId::get))
        .bind(card.created_by_id.get())
        .bind(card.due_date)
        .bind(&card.labels)
        .bind(card.source_message_id.map(MessageId::get))
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let rec = Self::fetch_card_in_tx(&mut tx, card.department_id, KanbanCardId(new_id)).await?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(rec)
    }

    async fn update(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
        patch: &UpdateKanbanCardPatch,
    ) -> DomainResult<KanbanCardRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let existing_sql = format!(
            "SELECT {CARD_SELECT_COLS} FROM kanban_cards c \
             WHERE c.department_id = $1 AND c.id = $2 FOR UPDATE"
        );
        let existing_row = sqlx::query(&existing_sql)
            .bind(department_id.get())
            .bind(card_id.get())
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_db_err)?
            .ok_or_else(|| DomainError::not_found("kanban card not found"))?;
        let existing = Self::decode_card(&existing_row).map_err(map_db_err)?;

        let title = patch.title.as_deref().unwrap_or(&existing.title);
        let description = patch
            .description
            .as_deref()
            .unwrap_or(&existing.description);
        let priority = patch.priority.unwrap_or(existing.priority);
        let assignee_id = patch.assignee_id.unwrap_or(existing.assignee_id);
        let due_date = patch.due_date.unwrap_or(existing.due_date);
        let labels = patch.labels.as_deref().unwrap_or(&existing.labels);

        sqlx::query(
            "UPDATE kanban_cards SET title = $1, description = $2, priority = $3, \
             assignee_id = $4, due_date = $5, labels = $6, updated_at = now() \
             WHERE department_id = $7 AND id = $8",
        )
        .bind(title)
        .bind(description)
        .bind(priority.as_str())
        .bind(assignee_id.map(UserId::get))
        .bind(due_date)
        .bind(labels)
        .bind(department_id.get())
        .bind(card_id.get())
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let rec = Self::fetch_card_in_tx(&mut tx, department_id, card_id).await?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(rec)
    }

    async fn move_card(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
        column: KanbanColumnKind,
        position: i32,
    ) -> DomainResult<KanbanCardRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let rows = sqlx::query(
            "SELECT id, column_key FROM kanban_cards \
             WHERE department_id = $1 AND is_archived = false \
             ORDER BY position ASC, id ASC \
             FOR UPDATE",
        )
        .bind(department_id.get())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let mut source_col: Option<KanbanColumnKind> = None;
        let mut target_ids: Vec<i64> = Vec::new();
        let mut source_ids: Vec<i64> = Vec::new();

        for row in &rows {
            let id: i64 = row.try_get("id").map_err(map_db_err)?;
            let col_s: String = row.try_get("column_key").map_err(map_db_err)?;
            let col = KanbanColumnKind::from_db_str(&col_s)
                .ok_or_else(|| DomainError::internal(format!("invalid kanban column: {col_s}")))?;
            if id == card_id.get() {
                source_col = Some(col);
            } else if col == column {
                target_ids.push(id);
            }
        }
        let old_col = source_col.ok_or_else(|| DomainError::not_found("kanban card not found"))?;
        if old_col != column {
            for row in &rows {
                let id: i64 = row.try_get("id").map_err(map_db_err)?;
                let col_s: String = row.try_get("column_key").map_err(map_db_err)?;
                if id != card_id.get() && col_s == old_col.as_str() {
                    source_ids.push(id);
                }
            }
            Self::reindex_column(&mut tx, department_id, &source_ids, old_col).await?;
        }

        let insert_at = usize::try_from(position)
            .unwrap_or(usize::MAX)
            .min(target_ids.len());
        target_ids.insert(insert_at, card_id.get());
        Self::reindex_column(&mut tx, department_id, &target_ids, column).await?;

        let rec = Self::fetch_card_in_tx(&mut tx, department_id, card_id).await?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(rec)
    }

    async fn set_archived(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
        archived: bool,
    ) -> DomainResult<KanbanCardRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let res = if archived {
            sqlx::query(
                "UPDATE kanban_cards SET is_archived = true, archived_at = now(), updated_at = now() \
                 WHERE department_id = $1 AND id = $2",
            )
            .bind(department_id.get())
            .bind(card_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?
        } else {
            sqlx::query(
                "UPDATE kanban_cards SET is_archived = false, archived_at = NULL, updated_at = now() \
                 WHERE department_id = $1 AND id = $2",
            )
            .bind(department_id.get())
            .bind(card_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?
        };
        if res.rows_affected() == 0 {
            return Err(DomainError::not_found("kanban card not found"));
        }
        let rec = Self::fetch_card_in_tx(&mut tx, department_id, card_id).await?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(rec)
    }

    async fn delete(&self, department_id: DepartmentId, card_id: KanbanCardId) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let col_str: Option<String> = sqlx::query_scalar(
            "DELETE FROM kanban_cards WHERE department_id = $1 AND id = $2 RETURNING column_key",
        )
        .bind(department_id.get())
        .bind(card_id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db_err)?;
        let Some(col_s) = col_str else {
            return Err(DomainError::not_found("kanban card not found"));
        };
        if let Some(col) = KanbanColumnKind::from_db_str(&col_s) {
            let remaining: Vec<i64> = sqlx::query_scalar(
                "SELECT id FROM kanban_cards \
                 WHERE department_id = $1 AND column_key = $2 AND is_archived = false \
                 ORDER BY position ASC, id ASC",
            )
            .bind(department_id.get())
            .bind(col.as_str())
            .fetch_all(&mut *tx)
            .await
            .map_err(map_db_err)?;
            Self::reindex_column(&mut tx, department_id, &remaining, col).await?;
        }
        tx.commit().await.map_err(map_db_err)?;
        Ok(())
    }

    async fn get_settings(
        &self,
        department_id: DepartmentId,
    ) -> DomainResult<KanbanBoardSettingsRecord> {
        let row = sqlx::query(
            "SELECT department_id, wip_todo, wip_in_progress, wip_review, wip_done, \
             allow_members_create, allow_members_edit_others, allow_members_move_to_done, \
             allow_members_delete_own, require_due_date \
             FROM kanban_board_settings WHERE department_id = $1",
        )
        .bind(department_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;
        row.as_ref()
            .map(Self::decode_settings)
            .transpose()
            .map_err(map_db_err)
            .map(|opt| opt.unwrap_or_else(|| KanbanBoardSettingsRecord::default_for(department_id)))
    }

    async fn upsert_settings(
        &self,
        s: &KanbanBoardSettingsRecord,
    ) -> DomainResult<KanbanBoardSettingsRecord> {
        let row = sqlx::query(
            "INSERT INTO kanban_board_settings \
             (department_id, wip_todo, wip_in_progress, wip_review, wip_done, \
              allow_members_create, allow_members_edit_others, allow_members_move_to_done, \
              allow_members_delete_own, require_due_date, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, now()) \
             ON CONFLICT (department_id) DO UPDATE SET \
              wip_todo = EXCLUDED.wip_todo, \
              wip_in_progress = EXCLUDED.wip_in_progress, \
              wip_review = EXCLUDED.wip_review, \
              wip_done = EXCLUDED.wip_done, \
              allow_members_create = EXCLUDED.allow_members_create, \
              allow_members_edit_others = EXCLUDED.allow_members_edit_others, \
              allow_members_move_to_done = EXCLUDED.allow_members_move_to_done, \
              allow_members_delete_own = EXCLUDED.allow_members_delete_own, \
              require_due_date = EXCLUDED.require_due_date, \
              updated_at = now() \
             RETURNING department_id, wip_todo, wip_in_progress, wip_review, wip_done, \
              allow_members_create, allow_members_edit_others, allow_members_move_to_done, \
              allow_members_delete_own, require_due_date",
        )
        .bind(s.department_id.get())
        .bind(s.wip_todo)
        .bind(s.wip_in_progress)
        .bind(s.wip_review)
        .bind(s.wip_done)
        .bind(s.allow_members_create)
        .bind(s.allow_members_edit_others)
        .bind(s.allow_members_move_to_done)
        .bind(s.allow_members_delete_own)
        .bind(s.require_due_date)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_err)?;
        Self::decode_settings(&row).map_err(map_db_err)
    }

    async fn list_checklist(
        &self,
        card_id: KanbanCardId,
    ) -> DomainResult<Vec<KanbanChecklistItemRecord>> {
        let rows = sqlx::query(
            "SELECT id, card_id, text, is_done, position FROM kanban_checklist_items \
             WHERE card_id = $1 ORDER BY position ASC, id ASC",
        )
        .bind(card_id.get())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;
        rows.iter()
            .map(Self::decode_checklist)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)
    }

    async fn add_checklist_item(
        &self,
        card_id: KanbanCardId,
        text: &str,
    ) -> DomainResult<KanbanChecklistItemRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let next_pos: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(position) + 1, 0) FROM kanban_checklist_items WHERE card_id = $1",
        )
        .bind(card_id.get())
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;
        let row = sqlx::query(
            "INSERT INTO kanban_checklist_items (card_id, text, is_done, position) \
             VALUES ($1, $2, false, $3) RETURNING id, card_id, text, is_done, position",
        )
        .bind(card_id.get())
        .bind(text)
        .bind(next_pos)
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;
        let item = Self::decode_checklist(&row).map_err(map_db_err)?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(item)
    }

    async fn update_checklist_item(
        &self,
        card_id: KanbanCardId,
        item_id: i64,
        text: Option<&str>,
        is_done: Option<bool>,
    ) -> DomainResult<KanbanChecklistItemRecord> {
        let row = sqlx::query(
            "UPDATE kanban_checklist_items \
             SET text = COALESCE($1, text), is_done = COALESCE($2, is_done) \
             WHERE card_id = $3 AND id = $4 \
             RETURNING id, card_id, text, is_done, position",
        )
        .bind(text)
        .bind(is_done)
        .bind(card_id.get())
        .bind(item_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?
        .ok_or_else(|| DomainError::not_found("checklist item not found"))?;
        Self::decode_checklist(&row).map_err(map_db_err)
    }

    async fn delete_checklist_item(&self, card_id: KanbanCardId, item_id: i64) -> DomainResult<()> {
        let res = sqlx::query("DELETE FROM kanban_checklist_items WHERE card_id = $1 AND id = $2")
            .bind(card_id.get())
            .bind(item_id)
            .execute(&self.pool)
            .await
            .map_err(map_db_err)?;
        if res.rows_affected() == 0 {
            return Err(DomainError::not_found("checklist item not found"));
        }
        Ok(())
    }

    async fn list_comments(&self, card_id: KanbanCardId) -> DomainResult<Vec<KanbanCommentRecord>> {
        let rows = sqlx::query(
            "SELECT id, card_id, author_id, body, created_at FROM kanban_comments \
             WHERE card_id = $1 ORDER BY created_at ASC, id ASC",
        )
        .bind(card_id.get())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;
        rows.iter()
            .map(Self::decode_comment)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)
    }

    async fn add_comment(
        &self,
        card_id: KanbanCardId,
        author_id: UserId,
        body: &str,
    ) -> DomainResult<KanbanCommentRecord> {
        let row = sqlx::query(
            "INSERT INTO kanban_comments (card_id, author_id, body) \
             VALUES ($1, $2, $3) RETURNING id, card_id, author_id, body, created_at",
        )
        .bind(card_id.get())
        .bind(author_id.get())
        .bind(body)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_err)?;
        Self::decode_comment(&row).map_err(map_db_err)
    }

    async fn get_comment(
        &self,
        card_id: KanbanCardId,
        comment_id: i64,
    ) -> DomainResult<Option<KanbanCommentRecord>> {
        let row = sqlx::query(
            "SELECT id, card_id, author_id, body, created_at FROM kanban_comments \
             WHERE card_id = $1 AND id = $2",
        )
        .bind(card_id.get())
        .bind(comment_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;
        row.as_ref()
            .map(Self::decode_comment)
            .transpose()
            .map_err(map_db_err)
    }

    async fn delete_comment(&self, card_id: KanbanCardId, comment_id: i64) -> DomainResult<()> {
        let res = sqlx::query("DELETE FROM kanban_comments WHERE card_id = $1 AND id = $2")
            .bind(card_id.get())
            .bind(comment_id)
            .execute(&self.pool)
            .await
            .map_err(map_db_err)?;
        if res.rows_affected() == 0 {
            return Err(DomainError::not_found("comment not found"));
        }
        Ok(())
    }

    async fn user_department_id(&self, user_id: UserId) -> DomainResult<Option<DepartmentId>> {
        let dept: Option<Option<i64>> =
            sqlx::query_scalar("SELECT department_id FROM users WHERE id = $1")
                .bind(user_id.get())
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_err)?;
        Ok(dept.flatten().map(DepartmentId))
    }

    async fn list_watcher_ids(&self, department_id: DepartmentId) -> DomainResult<Vec<UserId>> {
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT DISTINCT u.id FROM users u \
             WHERE u.is_banned = false \
               AND (u.department_id = $1 \
                 OR u.is_admin = true \
                 OR u.id = (SELECT head_id FROM departments WHERE id = $1))",
        )
        .bind(department_id.get())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(ids.into_iter().map(UserId).collect())
    }
}
