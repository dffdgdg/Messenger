//! Local SQLite WAL cache with FTS5 and persistent offline outbox.
//!
//! Fixes legacy .NET `sqlite-net-pcl` issues:
//! - Single composite index `(chat_id, id DESC)` (no duplicate index).
//! - Soft-delete updates replies inside one proper transaction (never concatenates two SQL strings).
//! - Real `outbox` table enabling optimistic UI sends and retry after reconnect.

use std::str::FromStr as _;

use chrono::{DateTime, Utc};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::ids::{ChatId, MessageId};
use messenger_protocol::message::MessageDto;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row as _, SqlitePool};

use crate::error::{ClientError, ClientResult};

const SCHEMA_VERSION: i64 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadedFileRecord {
    pub download_url: String,
    pub local_path: String,
    pub file_name: String,
    pub size_bytes: u64,
    pub downloaded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutboxStatus {
    Pending,
    Failed { error: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxItem {
    pub client_nonce: String,
    pub chat_id: ChatId,
    pub content: String,
    pub reply_to_message_id: Option<MessageId>,
    pub created_at: DateTime<Utc>,
    pub status: OutboxStatus,
}

#[derive(Debug, Clone)]
pub struct LocalCache {
    pool: SqlitePool,
}

impl LocalCache {
    pub async fn open_file(path: &std::path::Path) -> ClientResult<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| ClientError::Storage(format!("failed to create cache dir: {e}")))?;
        }
        let opts = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .pragma("temp_store", "MEMORY")
            .pragma("mmap_size", "33554432")
            .pragma("cache_size", "-4000")
            .pragma("foreign_keys", "ON");

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .map_err(map_sql_err)?;

        let cache = Self { pool };
        cache.migrate().await?;
        Ok(cache)
    }

    pub async fn open_in_memory() -> ClientResult<Self> {
        let opts = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(map_sql_err)?
            .pragma("foreign_keys", "ON");
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .map_err(map_sql_err)?;
        let cache = Self { pool };
        cache.migrate().await?;
        Ok(cache)
    }

    async fn migrate(&self) -> ClientResult<()> {
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&self.pool)
            .await
            .map_err(map_sql_err)?;
        if version >= SCHEMA_VERSION {
            return Ok(());
        }

        let mut tx = self.pool.begin().await.map_err(map_sql_err)?;
        if version < 1 {
            sqlx::query(
                r"
                CREATE TABLE IF NOT EXISTS chats (
                    id            INTEGER PRIMARY KEY,
                    sort_ts       TEXT NOT NULL,
                    json_payload  TEXT NOT NULL
                )
                ",
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

            sqlx::query(
                r"
                CREATE TABLE IF NOT EXISTS messages (
                    id            INTEGER PRIMARY KEY,
                    chat_id       INTEGER NOT NULL,
                    is_deleted    INTEGER NOT NULL DEFAULT 0,
                    json_payload  TEXT NOT NULL
                )
                ",
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

            sqlx::query(
                "CREATE INDEX IF NOT EXISTS idx_messages_chat_id ON messages(chat_id, id DESC)",
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

            sqlx::query(
                r"
                CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                    content,
                    chat_id UNINDEXED,
                    message_id UNINDEXED
                )
                ",
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

            sqlx::query(
                r"
                CREATE TABLE IF NOT EXISTS outbox (
                    client_nonce        TEXT PRIMARY KEY,
                    chat_id             INTEGER NOT NULL,
                    content             TEXT NOT NULL,
                    reply_to_message_id INTEGER,
                    created_at          TEXT NOT NULL,
                    status              TEXT NOT NULL DEFAULT 'pending',
                    last_error          TEXT
                )
                ",
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

            sqlx::query(
                "CREATE INDEX IF NOT EXISTS idx_outbox_chat ON outbox(chat_id, created_at ASC)",
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        }

        if version < 2 {
            sqlx::query(
                r"
                CREATE TABLE IF NOT EXISTS downloaded_files (
                    download_url  TEXT PRIMARY KEY,
                    local_path    TEXT NOT NULL,
                    file_name     TEXT NOT NULL,
                    size_bytes    INTEGER NOT NULL DEFAULT 0,
                    downloaded_at TEXT NOT NULL
                )
                ",
            )
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        }

        sqlx::query(&format!("PRAGMA user_version = {SCHEMA_VERSION}"))
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

        tx.commit().await.map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn upsert_chats(&self, chats: &[ChatDto]) -> ClientResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_sql_err)?;
        for chat in chats {
            let sort_ts = chat
                .last_message
                .as_ref()
                .map_or(chat.created_at, |m| m.created_at)
                .to_rfc3339();
            let json = serde_json::to_string(chat)
                .map_err(|e| ClientError::Serialization(e.to_string()))?;
            sqlx::query(
                r"
                INSERT INTO chats (id, sort_ts, json_payload)
                VALUES (?1, ?2, ?3)
                ON CONFLICT(id) DO UPDATE SET sort_ts = excluded.sort_ts, json_payload = excluded.json_payload
                ",
            )
            .bind(chat.id.get())
            .bind(sort_ts)
            .bind(json)
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        }
        tx.commit().await.map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn load_chats(&self) -> ClientResult<Vec<ChatDto>> {
        let payloads: Vec<String> =
            sqlx::query_scalar("SELECT json_payload FROM chats ORDER BY sort_ts DESC, id DESC")
                .fetch_all(&self.pool)
                .await
                .map_err(map_sql_err)?;
        payloads
            .into_iter()
            .map(|p| {
                serde_json::from_str(&p).map_err(|e| ClientError::Serialization(e.to_string()))
            })
            .collect()
    }

    pub async fn remove_chat(&self, chat_id: ChatId) -> ClientResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_sql_err)?;
        sqlx::query("DELETE FROM chats WHERE id = ?1")
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        sqlx::query("DELETE FROM messages WHERE chat_id = ?1")
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        sqlx::query("DELETE FROM messages_fts WHERE chat_id = ?1")
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        sqlx::query("DELETE FROM outbox WHERE chat_id = ?1")
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        tx.commit().await.map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn upsert_messages(&self, messages: &[MessageDto]) -> ClientResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_sql_err)?;
        for msg in messages {
            let json = serde_json::to_string(msg)
                .map_err(|e| ClientError::Serialization(e.to_string()))?;
            sqlx::query(
                r"
                INSERT INTO messages (id, chat_id, is_deleted, json_payload)
                VALUES (?1, ?2, ?3, ?4)
                ON CONFLICT(id) DO UPDATE SET
                    is_deleted = excluded.is_deleted,
                    json_payload = excluded.json_payload
                ",
            )
            .bind(msg.id.get())
            .bind(msg.chat_id.get())
            .bind(i64::from(msg.is_deleted))
            .bind(json)
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

            sqlx::query("DELETE FROM messages_fts WHERE message_id = ?1")
                .bind(msg.id.get())
                .execute(&mut *tx)
                .await
                .map_err(map_sql_err)?;
            if !msg.is_deleted
                && let Some(content) = &msg.content
            {
                sqlx::query(
                    "INSERT INTO messages_fts (content, chat_id, message_id) VALUES (?1, ?2, ?3)",
                )
                .bind(content)
                .bind(msg.chat_id.get())
                .bind(msg.id.get())
                .execute(&mut *tx)
                .await
                .map_err(map_sql_err)?;
            }
        }
        tx.commit().await.map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn load_latest_messages(
        &self,
        chat_id: ChatId,
        limit: u32,
    ) -> ClientResult<Vec<MessageDto>> {
        let payloads: Vec<String> = sqlx::query_scalar(
            r"
            SELECT json_payload
            FROM messages
            WHERE chat_id = ?1 AND is_deleted = 0
            ORDER BY id DESC
            LIMIT ?2
            ",
        )
        .bind(chat_id.get())
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(map_sql_err)?;

        let mut items: Vec<MessageDto> = payloads
            .into_iter()
            .map(|p| {
                serde_json::from_str(&p).map_err(|e| ClientError::Serialization(e.to_string()))
            })
            .collect::<ClientResult<Vec<_>>>()?;
        items.reverse();
        Ok(items)
    }

    /// Marks a message deleted AND scrubs reply previews referencing it in one transaction.
    pub async fn mark_message_deleted(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
    ) -> ClientResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_sql_err)?;
        sqlx::query("UPDATE messages SET is_deleted = 1 WHERE id = ?1 AND chat_id = ?2")
            .bind(message_id.get())
            .bind(chat_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

        sqlx::query("DELETE FROM messages_fts WHERE message_id = ?1")
            .bind(message_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;

        let rows = sqlx::query("SELECT id, json_payload FROM messages WHERE chat_id = ?1")
            .bind(chat_id.get())
            .fetch_all(&mut *tx)
            .await
            .map_err(map_sql_err)?;

        for row in rows {
            let row_id: i64 = row.try_get("id").map_err(map_sql_err)?;
            let raw: String = row.try_get("json_payload").map_err(map_sql_err)?;
            if let Ok(mut dto) = serde_json::from_str::<MessageDto>(&raw)
                && let Some(reply) = dto.reply_to.as_mut()
                && reply.id == message_id
                && !reply.is_deleted
            {
                reply.is_deleted = true;
                reply.content = None;
                let updated = serde_json::to_string(&dto)
                    .map_err(|e| ClientError::Serialization(e.to_string()))?;
                sqlx::query("UPDATE messages SET json_payload = ?2 WHERE id = ?1")
                    .bind(row_id)
                    .bind(updated)
                    .execute(&mut *tx)
                    .await
                    .map_err(map_sql_err)?;
            }
        }

        tx.commit().await.map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn enqueue_outbox(&self, item: &OutboxItem) -> ClientResult<()> {
        sqlx::query(
            r"
            INSERT INTO outbox (client_nonce, chat_id, content, reply_to_message_id, created_at, status, last_error)
            VALUES (?1, ?2, ?3, ?4, ?5, 'pending', NULL)
            ON CONFLICT(client_nonce) DO UPDATE SET status = 'pending', last_error = NULL
            ",
        )
        .bind(&item.client_nonce)
        .bind(item.chat_id.get())
        .bind(&item.content)
        .bind(item.reply_to_message_id.map(MessageId::get))
        .bind(item.created_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn list_outbox(&self, chat_id: Option<ChatId>) -> ClientResult<Vec<OutboxItem>> {
        let rows = if let Some(cid) = chat_id {
            sqlx::query(
                "SELECT client_nonce, chat_id, content, reply_to_message_id, created_at, status, last_error \
                 FROM outbox WHERE chat_id = ?1 ORDER BY created_at ASC",
            )
            .bind(cid.get())
            .fetch_all(&self.pool)
            .await
            .map_err(map_sql_err)?
        } else {
            sqlx::query(
                "SELECT client_nonce, chat_id, content, reply_to_message_id, created_at, status, last_error \
                 FROM outbox ORDER BY created_at ASC",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(map_sql_err)?
        };

        rows.into_iter()
            .map(|r| {
                let ts_raw: String = r.try_get("created_at").map_err(map_sql_err)?;
                let created_at = DateTime::parse_from_rfc3339(&ts_raw)
                    .map_or_else(|_| Utc::now(), |d| d.with_timezone(&Utc));
                let status_raw: String = r.try_get("status").map_err(map_sql_err)?;
                let last_error: Option<String> = r.try_get("last_error").map_err(map_sql_err)?;
                let status = if status_raw == "failed" {
                    OutboxStatus::Failed {
                        error: last_error.unwrap_or_else(|| "send failed".to_owned()),
                    }
                } else {
                    OutboxStatus::Pending
                };
                let reply_id: Option<i64> =
                    r.try_get("reply_to_message_id").map_err(map_sql_err)?;
                Ok(OutboxItem {
                    client_nonce: r.try_get("client_nonce").map_err(map_sql_err)?,
                    chat_id: ChatId(r.try_get("chat_id").map_err(map_sql_err)?),
                    content: r.try_get("content").map_err(map_sql_err)?,
                    reply_to_message_id: reply_id.map(MessageId),
                    created_at,
                    status,
                })
            })
            .collect()
    }

    pub async fn mark_outbox_failed(&self, client_nonce: &str, error: &str) -> ClientResult<()> {
        sqlx::query("UPDATE outbox SET status = 'failed', last_error = ?2 WHERE client_nonce = ?1")
            .bind(client_nonce)
            .bind(error)
            .execute(&self.pool)
            .await
            .map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn remove_outbox(&self, client_nonce: &str) -> ClientResult<()> {
        sqlx::query("DELETE FROM outbox WHERE client_nonce = ?1")
            .bind(client_nonce)
            .execute(&self.pool)
            .await
            .map_err(map_sql_err)?;
        Ok(())
    }

    /// Clears cached chats, messages, and FTS rows while preserving unsent outbox entries.
    pub async fn clear_cache_tables(&self) -> ClientResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_sql_err)?;
        sqlx::query("DELETE FROM chats")
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        sqlx::query("DELETE FROM messages")
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        sqlx::query("DELETE FROM messages_fts")
            .execute(&mut *tx)
            .await
            .map_err(map_sql_err)?;
        tx.commit().await.map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn record_downloaded_file(&self, rec: &DownloadedFileRecord) -> ClientResult<()> {
        let size_i64 = i64::try_from(rec.size_bytes).unwrap_or(i64::MAX);
        sqlx::query(
            r"
            INSERT INTO downloaded_files (download_url, local_path, file_name, size_bytes, downloaded_at)
            VALUES (?1, ?2, ?3, ?4, ?5)
            ON CONFLICT(download_url) DO UPDATE SET
                local_path = excluded.local_path,
                file_name = excluded.file_name,
                size_bytes = excluded.size_bytes,
                downloaded_at = excluded.downloaded_at
            ",
        )
        .bind(&rec.download_url)
        .bind(&rec.local_path)
        .bind(&rec.file_name)
        .bind(size_i64)
        .bind(rec.downloaded_at.to_rfc3339())
        .execute(&self.pool)
        .await
        .map_err(map_sql_err)?;
        Ok(())
    }

    pub async fn list_downloaded_files(&self) -> ClientResult<Vec<DownloadedFileRecord>> {
        let rows = sqlx::query(
            "SELECT download_url, local_path, file_name, size_bytes, downloaded_at FROM downloaded_files",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(map_sql_err)?;
        rows.into_iter()
            .map(|r| {
                let ts_raw: String = r.try_get("downloaded_at").map_err(map_sql_err)?;
                let downloaded_at = DateTime::parse_from_rfc3339(&ts_raw)
                    .map_or_else(|_| Utc::now(), |d| d.with_timezone(&Utc));
                let size_i64: i64 = r.try_get("size_bytes").map_err(map_sql_err)?;
                Ok(DownloadedFileRecord {
                    download_url: r.try_get("download_url").map_err(map_sql_err)?,
                    local_path: r.try_get("local_path").map_err(map_sql_err)?,
                    file_name: r.try_get("file_name").map_err(map_sql_err)?,
                    size_bytes: u64::try_from(size_i64).unwrap_or(0),
                    downloaded_at,
                })
            })
            .collect()
    }

    pub async fn remove_downloaded_file(&self, download_url: &str) -> ClientResult<()> {
        sqlx::query("DELETE FROM downloaded_files WHERE download_url = ?1")
            .bind(download_url)
            .execute(&self.pool)
            .await
            .map_err(map_sql_err)?;
        Ok(())
    }

    /// Searches cached messages offline using the SQLite FTS5 index (safe quoted phrase query).
    pub async fn search_messages_local(
        &self,
        chat_id: Option<ChatId>,
        raw_query: &str,
        limit: u32,
    ) -> ClientResult<Vec<MessageDto>> {
        let trimmed = raw_query.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        let escaped = format!("\"{}\"", trimmed.replace('"', "\"\""));
        let payloads: Vec<String> = if let Some(cid) = chat_id {
            sqlx::query_scalar(
                r"
                SELECT m.json_payload
                FROM messages_fts f
                JOIN messages m ON m.id = f.message_id
                WHERE f.chat_id = ?1 AND m.is_deleted = 0 AND messages_fts MATCH ?2
                ORDER BY m.id DESC
                LIMIT ?3
                ",
            )
            .bind(cid.get())
            .bind(&escaped)
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(map_sql_err)?
        } else {
            sqlx::query_scalar(
                r"
                SELECT m.json_payload
                FROM messages_fts f
                JOIN messages m ON m.id = f.message_id
                WHERE m.is_deleted = 0 AND messages_fts MATCH ?1
                ORDER BY m.id DESC
                LIMIT ?2
                ",
            )
            .bind(&escaped)
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(map_sql_err)?
        };
        payloads
            .into_iter()
            .map(|p| {
                serde_json::from_str(&p).map_err(|e| ClientError::Serialization(e.to_string()))
            })
            .collect()
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "passed directly to Result::map_err"
)]
fn map_sql_err(err: sqlx::Error) -> ClientError {
    ClientError::Storage(format!("sqlite error: {err}"))
}

#[cfg(test)]
mod tests {
    use messenger_protocol::enums::MessageKind;
    use messenger_protocol::ids::UserId;
    use messenger_protocol::message::{MessagePreviewDto, PreviewAttachment};

    use super::*;

    #[tokio::test]
    async fn outbox_and_delete_reply_scrubbing_work_atomically() -> ClientResult<()> {
        let cache = LocalCache::open_in_memory().await?;
        let now = Utc::now();
        let original = MessageDto {
            id: MessageId(10),
            chat_id: ChatId(1),
            kind: MessageKind::User,
            sender_id: Some(UserId(1)),
            target_user_id: None,
            system_event_type: None,
            content: Some("secret".to_owned()),
            reply_to: None,
            forwarded_from_id: None,
            root_forwarded_from_id: None,
            is_deleted: false,
            created_at: now,
            edited_at: None,
            pinned_at: None,
            pinned_by_user_id: None,
            is_silent: false,
            reply_count: 0,
            files: Vec::new(),
            voice: None,
            poll: None,
            reactions: Vec::new(),
        };
        let reply = MessageDto {
            id: MessageId(11),
            reply_to: Some(MessagePreviewDto {
                id: MessageId(10),
                kind: MessageKind::User,
                sender_id: Some(UserId(1)),
                target_user_id: None,
                system_event_type: None,
                content: Some("secret".to_owned()),
                attachment: PreviewAttachment::None,
                is_deleted: false,
                created_at: now,
            }),
            content: Some("reply".to_owned()),
            ..original.clone()
        };

        cache.upsert_messages(&[original, reply]).await?;
        cache.mark_message_deleted(ChatId(1), MessageId(10)).await?;
        let loaded = cache.load_latest_messages(ChatId(1), 10).await?;
        assert_eq!(loaded.len(), 1);
        assert!(loaded[0].reply_to.as_ref().is_some_and(|r| r.is_deleted));
        assert_eq!(
            loaded[0]
                .reply_to
                .as_ref()
                .and_then(|r| r.content.as_deref()),
            None
        );

        let pending = OutboxItem {
            client_nonce: "n1".to_owned(),
            chat_id: ChatId(1),
            content: "queued offline".to_owned(),
            reply_to_message_id: None,
            created_at: now,
            status: OutboxStatus::Pending,
        };
        cache.enqueue_outbox(&pending).await?;
        assert_eq!(cache.list_outbox(Some(ChatId(1))).await?.len(), 1);
        cache.remove_outbox("n1").await?;
        assert_eq!(cache.list_outbox(None).await?, Vec::<OutboxItem>::new());

        let fts_hits = cache
            .search_messages_local(Some(ChatId(1)), "reply", 10)
            .await?;
        assert_eq!(fts_hits.len(), 1);
        assert_eq!(fts_hits[0].id, MessageId(11));
        assert_eq!(
            cache.search_messages_local(None, "secret", 10).await?,
            Vec::<MessageDto>::new()
        );

        let rec = DownloadedFileRecord {
            download_url: "/api/v1/files/42".to_owned(),
            local_path: "C:/Downloads/test.pdf".to_owned(),
            file_name: "test.pdf".to_owned(),
            size_bytes: 1234,
            downloaded_at: now,
        };
        cache.record_downloaded_file(&rec).await?;
        let dls = cache.list_downloaded_files().await?;
        assert_eq!(dls.len(), 1);
        assert_eq!(dls[0].file_name, "test.pdf");
        cache.remove_downloaded_file(&rec.download_url).await?;
        assert_eq!(
            cache.list_downloaded_files().await?,
            Vec::<DownloadedFileRecord>::new()
        );
        Ok(())
    }
}
