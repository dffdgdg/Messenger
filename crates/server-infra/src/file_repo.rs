//! PostgreSQL (`sqlx`) file repository: pending upload quotas, atomic ACL downloads,
//! safe avatar replacement, and `SKIP LOCKED` leased deletion outbox.

use std::collections::BTreeMap;

use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{FileId, MessageId, UserId};
use messenger_server_app::ports::{
    DeletionOutboxItem, FileDownloadRecord, FileRepository, MessageFileRecord, PendingUploadRecord,
    PendingUsage,
};
use sqlx::{Executor, PgPool, Postgres, Row as _};

use crate::db_types::map_db_err;

/// Batch-loads attachments for a slice of message IDs in a single query (zero N+1).
pub(crate) async fn load_files_for_messages<'e, E>(
    executor: E,
    message_ids: &[i64],
) -> DomainResult<BTreeMap<i64, Vec<MessageFileRecord>>>
where
    E: Executor<'e, Database = Postgres>,
{
    if message_ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let rows = sqlx::query(
        r"
        SELECT id, message_id, file_name, content_type, size_bytes, width, height
        FROM message_files
        WHERE message_id = ANY($1)
        ORDER BY id ASC
        ",
    )
    .bind(message_ids)
    .fetch_all(executor)
    .await
    .map_err(map_db_err)?;

    let mut by_msg: BTreeMap<i64, Vec<MessageFileRecord>> = BTreeMap::new();
    for row in rows {
        let mid: i64 = row.try_get("message_id").map_err(map_db_err)?;
        let size_i64: i64 = row.try_get("size_bytes").map_err(map_db_err)?;
        let width_i32: Option<i32> = row.try_get("width").map_err(map_db_err)?;
        let height_i32: Option<i32> = row.try_get("height").map_err(map_db_err)?;
        by_msg.entry(mid).or_default().push(MessageFileRecord {
            id: FileId(row.try_get("id").map_err(map_db_err)?),
            message_id: MessageId(mid),
            file_name: row.try_get("file_name").map_err(map_db_err)?,
            content_type: row.try_get("content_type").map_err(map_db_err)?,
            size_bytes: u64::try_from(size_i64).unwrap_or(0),
            width: width_i32.and_then(|w| u32::try_from(w).ok()),
            height: height_i32.and_then(|h| u32::try_from(h).ok()),
            created_at: None,
        });
    }
    Ok(by_msg)
}

#[derive(Debug, Clone)]
pub struct PgFileRepository {
    pool: PgPool,
}

impl PgFileRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl FileRepository for PgFileRepository {
    async fn get_pending_usage(&self, user_id: UserId) -> DomainResult<PendingUsage> {
        let row = sqlx::query(
            r"
            SELECT
                COALESCE(SUM(size_bytes) FILTER (WHERE user_id = $1), 0)::bigint AS user_bytes,
                COALESCE(SUM(size_bytes), 0)::bigint AS global_bytes
            FROM pending_uploads
            WHERE expires_at > now()
            ",
        )
        .bind(user_id.get())
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_err)?;

        let user_bytes: i64 = row.try_get("user_bytes").map_err(map_db_err)?;
        let global_bytes: i64 = row.try_get("global_bytes").map_err(map_db_err)?;
        Ok(PendingUsage {
            user_bytes: u64::try_from(user_bytes).unwrap_or(0),
            global_bytes: u64::try_from(global_bytes).unwrap_or(0),
        })
    }

    async fn insert_pending_upload(&self, upload: &PendingUploadRecord) -> DomainResult<()> {
        let size_i64 = i64::try_from(upload.size_bytes)
            .map_err(|_| DomainError::validation("file size exceeds database range"))?;
        let width_i32 = upload.width.and_then(|w| i32::try_from(w).ok());
        let height_i32 = upload.height.and_then(|h| i32::try_from(h).ok());

        sqlx::query(
            r"
            INSERT INTO pending_uploads (
                token_hash, user_id, chat_id, storage_key, file_name,
                content_type, size_bytes, sha256, width, height, expires_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            ",
        )
        .bind(upload.token_hash.as_slice())
        .bind(upload.user_id.get())
        .bind(upload.chat_id.get())
        .bind(&upload.storage_key)
        .bind(&upload.file_name)
        .bind(&upload.content_type)
        .bind(size_i64)
        .bind(upload.sha256.as_slice())
        .bind(width_i32)
        .bind(height_i32)
        .bind(upload.expires_at)
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(())
    }

    async fn get_file_for_viewer(
        &self,
        file_id: FileId,
        viewer_id: UserId,
    ) -> DomainResult<Option<FileDownloadRecord>> {
        let row = sqlx::query(
            r"
            SELECT mf.id, mf.storage_key, mf.file_name, mf.content_type, mf.size_bytes
            FROM message_files mf
            JOIN messages m ON m.id = mf.message_id
            JOIN chats c ON c.id = m.chat_id
            JOIN chat_members cm ON cm.chat_id = m.chat_id AND cm.user_id = $2
            WHERE mf.id = $1
              AND m.is_deleted = false
              AND (c.show_history_for_new_members OR m.created_at >= cm.joined_at)
            ",
        )
        .bind(file_id.get())
        .bind(viewer_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;

        let Some(row) = row else {
            return Ok(None);
        };
        let size_i64: i64 = row.try_get("size_bytes").map_err(map_db_err)?;
        Ok(Some(FileDownloadRecord {
            id: FileId(row.try_get("id").map_err(map_db_err)?),
            storage_key: row.try_get("storage_key").map_err(map_db_err)?,
            file_name: row.try_get("file_name").map_err(map_db_err)?,
            content_type: row.try_get("content_type").map_err(map_db_err)?,
            size_bytes: u64::try_from(size_i64).unwrap_or(0),
        }))
    }

    async fn swap_user_avatar(&self, user_id: UserId, new_key: Option<&str>) -> DomainResult<bool> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let existing = sqlx::query("SELECT avatar_key FROM users WHERE id = $1 FOR UPDATE")
            .bind(user_id.get())
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_db_err)?;
        let Some(existing) = existing else {
            return Ok(false);
        };
        let old_key: Option<String> = existing.try_get("avatar_key").map_err(map_db_err)?;

        sqlx::query("UPDATE users SET avatar_key = $2 WHERE id = $1")
            .bind(user_id.get())
            .bind(new_key)
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        // Never unlink old avatar before DB commit; enqueue into transactional outbox instead.
        if let Some(prev) = old_key
            && new_key != Some(prev.as_str())
        {
            sqlx::query("INSERT INTO file_deletion_outbox (storage_key) VALUES ($1)")
                .bind(prev)
                .execute(&mut *tx)
                .await
                .map_err(map_db_err)?;
        }

        tx.commit().await.map_err(map_db_err)?;
        Ok(true)
    }

    async fn get_user_avatar_key(&self, user_id: UserId) -> DomainResult<Option<String>> {
        let key: Option<Option<String>> =
            sqlx::query_scalar("SELECT avatar_key FROM users WHERE id = $1")
                .bind(user_id.get())
                .fetch_optional(&self.pool)
                .await
                .map_err(map_db_err)?;
        Ok(key.flatten())
    }

    async fn reap_expired_pending_uploads(&self) -> DomainResult<u64> {
        let moved = sqlx::query(
            r"
            WITH expired AS (
                DELETE FROM pending_uploads
                WHERE expires_at <= now()
                RETURNING storage_key
            )
            INSERT INTO file_deletion_outbox (storage_key)
            SELECT storage_key FROM expired
            ",
        )
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        Ok(moved)
    }

    async fn claim_due_deletions(&self, limit: u32) -> DomainResult<Vec<DeletionOutboxItem>> {
        // Lease rows for 30s with SKIP LOCKED so disk I/O runs outside any DB transaction.
        let rows = sqlx::query(
            r"
            UPDATE file_deletion_outbox
            SET next_run_at = now() + interval '30 seconds'
            WHERE id IN (
                SELECT id FROM file_deletion_outbox
                WHERE next_run_at <= now()
                ORDER BY next_run_at ASC, id ASC
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            RETURNING id, storage_key, attempts
            ",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            out.push(DeletionOutboxItem {
                id: row.try_get("id").map_err(map_db_err)?,
                storage_key: row.try_get("storage_key").map_err(map_db_err)?,
                attempts: row.try_get("attempts").map_err(map_db_err)?,
            });
        }
        Ok(out)
    }

    async fn complete_deletion(&self, id: i64) -> DomainResult<()> {
        sqlx::query("DELETE FROM file_deletion_outbox WHERE id = $1")
            .bind(id)
            .execute(&self.pool)
            .await
            .map_err(map_db_err)?;
        Ok(())
    }

    async fn retry_deletion(&self, id: i64, attempts: i32) -> DomainResult<()> {
        let next_attempts = attempts.saturating_add(1);
        let shift = u32::try_from(next_attempts.clamp(1, 10)).unwrap_or(1);
        let backoff_secs = i64::from(1_i32.checked_shl(shift).unwrap_or(1024).min(3600));
        sqlx::query(
            r"
            UPDATE file_deletion_outbox
            SET attempts = $2,
                next_run_at = now() + make_interval(secs => $3::double precision)
            WHERE id = $1
            ",
        )
        .bind(id)
        .bind(next_attempts)
        .bind(f64::from(i32::try_from(backoff_secs).unwrap_or(60)))
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(())
    }
}
