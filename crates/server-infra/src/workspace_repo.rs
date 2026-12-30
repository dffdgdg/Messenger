//! PostgreSQL repository for server-synced user chat folders, archive, manual unread, and drafts.

use std::collections::{BTreeMap, HashSet};

use messenger_domain::error::DomainError;
use messenger_domain::ids::{ChatId, UserId};
use sqlx::{PgPool, Row as _};

use crate::db_types::map_db_err;

const MAX_FOLDERS: usize = 20;
const MAX_FOLDER_NAME_CHARS: usize = 40;
const MAX_DRAFT_CHARS: usize = 8_000;

#[derive(Debug, Clone)]
pub struct WorkspaceFolderRecord {
    pub id: i64,
    pub name: String,
    pub chat_ids: Vec<ChatId>,
}

#[derive(Debug, Clone, Default)]
pub struct WorkspaceStateRecord {
    pub folders: Vec<WorkspaceFolderRecord>,
    pub archived_chat_ids: Vec<ChatId>,
    pub manual_unread_chat_ids: Vec<ChatId>,
    pub drafts: BTreeMap<ChatId, String>,
}

#[derive(Debug, Clone)]
pub struct PgWorkspaceStateRepo {
    pool: PgPool,
}

impl PgWorkspaceStateRepo {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Loads folders, archived chats, manual unread marks, and non-empty drafts for a user.
    pub async fn get_state(&self, user_id: UserId) -> Result<WorkspaceStateRecord, DomainError> {
        let folder_rows = sqlx::query(
            "SELECT id, name FROM user_chat_folders \
             WHERE user_id = $1 ORDER BY sort_order ASC, id ASC",
        )
        .bind(user_id.0)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;

        let item_rows = sqlx::query(
            "SELECT i.folder_id, i.chat_id \
             FROM user_chat_folder_items i \
             INNER JOIN user_chat_folders f ON f.id = i.folder_id \
             INNER JOIN chat_members m ON m.chat_id = i.chat_id AND m.user_id = f.user_id \
             WHERE f.user_id = $1 \
             ORDER BY i.chat_id ASC",
        )
        .bind(user_id.0)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;

        let mut items_by_folder: BTreeMap<i64, Vec<ChatId>> = BTreeMap::new();
        for row in item_rows {
            let fid: i64 = row.get("folder_id");
            let cid: i64 = row.get("chat_id");
            items_by_folder.entry(fid).or_default().push(ChatId(cid));
        }

        let folders = folder_rows
            .into_iter()
            .map(|r| {
                let id: i64 = r.get("id");
                WorkspaceFolderRecord {
                    id,
                    name: r.get("name"),
                    chat_ids: items_by_folder.remove(&id).unwrap_or_default(),
                }
            })
            .collect();

        let state_rows = sqlx::query(
            "SELECT s.chat_id, s.is_archived, s.is_manual_unread, s.draft_text \
             FROM user_chat_state s \
             INNER JOIN chat_members m ON m.chat_id = s.chat_id AND m.user_id = s.user_id \
             WHERE s.user_id = $1 \
               AND (s.is_archived OR s.is_manual_unread OR s.draft_text <> '') \
             ORDER BY s.chat_id ASC",
        )
        .bind(user_id.0)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;

        let mut archived_chat_ids = Vec::new();
        let mut manual_unread_chat_ids = Vec::new();
        let mut drafts = BTreeMap::new();
        for row in state_rows {
            let cid = ChatId(row.get::<i64, _>("chat_id"));
            if row.get::<bool, _>("is_archived") {
                archived_chat_ids.push(cid);
            }
            if row.get::<bool, _>("is_manual_unread") {
                manual_unread_chat_ids.push(cid);
            }
            let draft: String = row.get("draft_text");
            if !draft.trim().is_empty() {
                drafts.insert(cid, draft);
            }
        }

        Ok(WorkspaceStateRecord {
            folders,
            archived_chat_ids,
            manual_unread_chat_ids,
            drafts,
        })
    }

    /// Updates archive, manual-unread, and/or draft fields for one chat after checking membership.
    pub async fn update_chat_state(
        &self,
        user_id: UserId,
        chat_id: ChatId,
        is_archived: Option<bool>,
        is_manual_unread: Option<bool>,
        draft_text: Option<&str>,
    ) -> Result<(), DomainError> {
        let is_member: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM chat_members WHERE chat_id = $1 AND user_id = $2)",
        )
        .bind(chat_id.0)
        .bind(user_id.0)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_err)?;
        if !is_member {
            return Err(DomainError::Forbidden(
                "not a member of this chat".to_owned(),
            ));
        }

        let clean_draft: Option<String> = draft_text.map(|raw| {
            let trimmed_empty = raw.trim().is_empty();
            if trimmed_empty {
                String::new()
            } else {
                raw.chars().take(MAX_DRAFT_CHARS).collect()
            }
        });

        let row = sqlx::query(
            "INSERT INTO user_chat_state (user_id, chat_id, is_archived, is_manual_unread, draft_text, updated_at) \
             VALUES ($1, $2, COALESCE($3, FALSE), COALESCE($4, FALSE), COALESCE($5, ''), NOW()) \
             ON CONFLICT (user_id, chat_id) DO UPDATE SET \
               is_archived = COALESCE($3, user_chat_state.is_archived), \
               is_manual_unread = COALESCE($4, user_chat_state.is_manual_unread), \
               draft_text = COALESCE($5, user_chat_state.draft_text), \
               updated_at = NOW() \
             RETURNING is_archived, is_manual_unread, draft_text",
        )
        .bind(user_id.0)
        .bind(chat_id.0)
        .bind(is_archived)
        .bind(is_manual_unread)
        .bind(clean_draft.as_deref())
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_err)?;

        let arch: bool = row.get("is_archived");
        let unr: bool = row.get("is_manual_unread");
        let dr: String = row.get("draft_text");
        if !arch && !unr && dr.trim().is_empty() {
            let _ = sqlx::query("DELETE FROM user_chat_state WHERE user_id = $1 AND chat_id = $2")
                .bind(user_id.0)
                .bind(chat_id.0)
                .execute(&self.pool)
                .await
                .map_err(map_db_err)?;
        }
        Ok(())
    }

    /// Atomically replaces the user's custom chat folders, dropping non-member chat IDs.
    pub async fn replace_folders(
        &self,
        user_id: UserId,
        folders: &[WorkspaceFolderRecord],
    ) -> Result<Vec<WorkspaceFolderRecord>, DomainError> {
        if folders.len() > MAX_FOLDERS {
            return Err(DomainError::Validation(format!(
                "too many folders (max {MAX_FOLDERS})"
            )));
        }
        let mut cleaned: Vec<(String, Vec<i64>)> = Vec::with_capacity(folders.len());
        for f in folders {
            let name = f.name.trim();
            if name.is_empty() || name.chars().count() > MAX_FOLDER_NAME_CHARS {
                return Err(DomainError::Validation(format!(
                    "folder name must be 1..={MAX_FOLDER_NAME_CHARS} chars"
                )));
            }
            let mut seen = HashSet::new();
            let ids: Vec<i64> = f
                .chat_ids
                .iter()
                .map(|c| c.0)
                .filter(|id| seen.insert(*id))
                .collect();
            cleaned.push((name.to_owned(), ids));
        }

        let member_rows =
            sqlx::query_scalar::<_, i64>("SELECT chat_id FROM chat_members WHERE user_id = $1")
                .bind(user_id.0)
                .fetch_all(&self.pool)
                .await
                .map_err(map_db_err)?;
        let allowed_chats: HashSet<i64> = member_rows.into_iter().collect();

        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        sqlx::query("DELETE FROM user_chat_folders WHERE user_id = $1")
            .bind(user_id.0)
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        let mut saved = Vec::with_capacity(cleaned.len());
        for (idx, (name, raw_ids)) in cleaned.into_iter().enumerate() {
            let order = i32::try_from(idx).unwrap_or(i32::MAX);
            let folder_id: i64 = sqlx::query_scalar(
                "INSERT INTO user_chat_folders (user_id, name, sort_order) \
                 VALUES ($1, $2, $3) RETURNING id",
            )
            .bind(user_id.0)
            .bind(&name)
            .bind(order)
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?;

            let mut kept_ids = Vec::new();
            for cid in raw_ids {
                if allowed_chats.contains(&cid) {
                    sqlx::query(
                        "INSERT INTO user_chat_folder_items (folder_id, chat_id) \
                         VALUES ($1, $2) ON CONFLICT DO NOTHING",
                    )
                    .bind(folder_id)
                    .bind(cid)
                    .execute(&mut *tx)
                    .await
                    .map_err(map_db_err)?;
                    kept_ids.push(ChatId(cid));
                }
            }
            saved.push(WorkspaceFolderRecord {
                id: folder_id,
                name,
                chat_ids: kept_ids,
            });
        }

        tx.commit().await.map_err(map_db_err)?;
        Ok(saved)
    }
}
