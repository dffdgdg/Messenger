//! PostgreSQL (`sqlx`) voice-message repository with batched loading and cutoff ACLs.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, MessageId, UserId};
use messenger_server_app::ports::{
    MessageRecord, NewVoiceMessage, VoiceDownloadRecord, VoiceMessageRecord, VoiceRepository,
};
use sqlx::{Executor, PgPool, Postgres, Row as _};

use crate::db_types::{DbMessageKind, DbSystemEventType, map_db_err, try_decode_preview};

/// Batch-loads voice metadata for a slice of message IDs in one query (zero N+1).
pub(crate) async fn load_voices_for_messages<'e, E>(
    executor: E,
    message_ids: &[i64],
) -> DomainResult<BTreeMap<i64, VoiceMessageRecord>>
where
    E: Executor<'e, Database = Postgres>,
{
    if message_ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let rows = sqlx::query(
        r"
        SELECT message_id, mime_type, duration_ms, size_bytes, waveform
        FROM voice_messages
        WHERE message_id = ANY($1)
        ",
    )
    .bind(message_ids)
    .fetch_all(executor)
    .await
    .map_err(map_db_err)?;

    let mut out = BTreeMap::new();
    for row in rows {
        let mid: i64 = row.try_get("message_id").map_err(map_db_err)?;
        let duration_i32: i32 = row.try_get("duration_ms").map_err(map_db_err)?;
        let size_i64: i64 = row.try_get("size_bytes").map_err(map_db_err)?;
        let waveform: Option<Vec<u8>> = row.try_get("waveform").map_err(map_db_err)?;
        out.insert(
            mid,
            VoiceMessageRecord {
                message_id: MessageId(mid),
                mime_type: row.try_get("mime_type").map_err(map_db_err)?,
                duration_ms: u32::try_from(duration_i32).unwrap_or(0),
                size_bytes: u64::try_from(size_i64).unwrap_or(0),
                waveform: waveform.unwrap_or_default(),
            },
        );
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct PgVoiceRepository {
    pool: PgPool,
}

impl PgVoiceRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_message(row: &sqlx::postgres::PgRow) -> Result<MessageRecord, sqlx::Error> {
        let kind: DbMessageKind = row.try_get("kind")?;
        let event_type: Option<DbSystemEventType> = row.try_get("system_event_type")?;
        let sender_id: Option<i64> = row.try_get("sender_id")?;
        let target_user_id: Option<i64> = row.try_get("target_user_id")?;
        let forwarded_from_id: Option<i64> = row.try_get("forwarded_from_id")?;
        let root_forwarded_from_id: Option<i64> = row.try_get("root_forwarded_from_id")?;
        let pinned_by_user_id: Option<i64> = row.try_get("pinned_by_user_id")?;

        Ok(MessageRecord {
            id: MessageId(row.try_get("id")?),
            chat_id: ChatId(row.try_get("chat_id")?),
            kind: kind.into(),
            sender_id: sender_id.map(UserId),
            target_user_id: target_user_id.map(UserId),
            system_event_type: event_type.map(Into::into),
            content: row.try_get("content")?,
            reply_to: try_decode_preview(row, "rt_")?,
            forwarded_from_id: forwarded_from_id.map(MessageId),
            root_forwarded_from_id: root_forwarded_from_id.map(MessageId),
            is_deleted: row.try_get("is_deleted")?,
            created_at: row.try_get("created_at")?,
            edited_at: row.try_get("edited_at")?,
            pinned_at: row.try_get("pinned_at")?,
            pinned_by_user_id: pinned_by_user_id.map(UserId),
            is_silent: row.try_get("is_silent")?,
            reply_count: 0,
            files: Vec::new(),
            voice: None,
            poll: None,
            reactions: Vec::new(),
        })
    }
}

const VOICE_MSG_SELECT: &str = r"
SELECT
    m.id, m.chat_id, m.kind, m.sender_id, m.target_user_id, m.system_event_type,
    m.content, m.forwarded_from_id, m.root_forwarded_from_id, m.is_deleted,
    m.created_at, m.edited_at, m.pinned_at, m.pinned_by_user_id, m.is_silent,
    rt.id AS rt_id, rt.kind AS rt_kind, rt.sender_id AS rt_sender_id,
    rt.target_user_id AS rt_target_user_id, rt.system_event_type AS rt_event_type,
    rt.content AS rt_content, rt.is_deleted AS rt_is_deleted, rt.created_at AS rt_created_at,
    COALESCE((SELECT count(*)::int4 FROM message_files mf WHERE mf.message_id = rt.id), 0) AS rt_file_count,
    COALESCE(EXISTS (SELECT 1 FROM voice_messages vm WHERE vm.message_id = rt.id), false) AS rt_has_voice,
    COALESCE(EXISTS (SELECT 1 FROM polls p WHERE p.message_id = rt.id), false) AS rt_has_poll
FROM messages m
LEFT JOIN messages rt ON rt.id = m.reply_to_message_id
";

impl VoiceRepository for PgVoiceRepository {
    async fn create_voice_message(&self, voice: &NewVoiceMessage) -> DomainResult<MessageRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        if let Some(reply_id) = voice.reply_to_message_id {
            let reply_ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM messages WHERE id = $1 AND chat_id = $2 AND is_deleted = false)",
            )
            .bind(reply_id.get())
            .bind(voice.chat_id.get())
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?;
            if !reply_ok {
                return Err(DomainError::validation(
                    "reply target does not exist in this chat",
                ));
            }
        }

        let row = sqlx::query(
            "INSERT INTO messages (chat_id, kind, sender_id, reply_to_message_id) \
             VALUES ($1, 'user', $2, $3) RETURNING id, created_at",
        )
        .bind(voice.chat_id.get())
        .bind(voice.sender_id.get())
        .bind(voice.reply_to_message_id.map(MessageId::get))
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;
        let message_id = MessageId(row.try_get("id").map_err(map_db_err)?);
        let created_at: DateTime<Utc> = row.try_get("created_at").map_err(map_db_err)?;

        let duration_i32 = i32::try_from(voice.duration_ms)
            .map_err(|_| DomainError::validation("duration_ms out of range"))?;
        let size_i64 = i64::try_from(voice.size_bytes)
            .map_err(|_| DomainError::validation("size_bytes out of range"))?;

        sqlx::query(
            r"
            INSERT INTO voice_messages (message_id, storage_key, mime_type, duration_ms, size_bytes, waveform)
            VALUES ($1, $2, $3, $4, $5, $6)
            ",
        )
        .bind(message_id.get())
        .bind(&voice.storage_key)
        .bind(&voice.mime_type)
        .bind(duration_i32)
        .bind(size_i64)
        .bind(voice.waveform.as_slice())
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        sqlx::query(
            r"
            UPDATE chats
            SET last_message_id = CASE
                    WHEN last_message_id IS NULL OR $2 >= last_message_id THEN $2
                    ELSE last_message_id
                END,
                last_message_at = GREATEST(COALESCE(last_message_at, $3), $3)
            WHERE id = $1
            ",
        )
        .bind(voice.chat_id.get())
        .bind(message_id.get())
        .bind(created_at)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let sql = format!("{VOICE_MSG_SELECT} WHERE m.id = $1");
        let full_row = sqlx::query(&sql)
            .bind(message_id.get())
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?;
        let mut record = Self::row_to_message(&full_row).map_err(map_db_err)?;
        record.voice = Some(VoiceMessageRecord {
            message_id,
            mime_type: voice.mime_type.clone(),
            duration_ms: voice.duration_ms,
            size_bytes: voice.size_bytes,
            waveform: voice.waveform.clone(),
        });
        tx.commit().await.map_err(map_db_err)?;
        Ok(record)
    }

    async fn get_voice_for_viewer(
        &self,
        message_id: MessageId,
        viewer_id: UserId,
    ) -> DomainResult<Option<VoiceDownloadRecord>> {
        let row = sqlx::query(
            r"
            SELECT vm.message_id, vm.storage_key, vm.mime_type, vm.size_bytes
            FROM voice_messages vm
            JOIN messages m ON m.id = vm.message_id
            JOIN chats c ON c.id = m.chat_id
            JOIN chat_members cm ON cm.chat_id = m.chat_id AND cm.user_id = $2
            WHERE vm.message_id = $1
              AND m.is_deleted = false
              AND (c.show_history_for_new_members OR m.created_at >= cm.joined_at)
            ",
        )
        .bind(message_id.get())
        .bind(viewer_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;

        let Some(row) = row else {
            return Ok(None);
        };
        let size_i64: i64 = row.try_get("size_bytes").map_err(map_db_err)?;
        Ok(Some(VoiceDownloadRecord {
            message_id: MessageId(row.try_get("message_id").map_err(map_db_err)?),
            storage_key: row.try_get("storage_key").map_err(map_db_err)?,
            mime_type: row.try_get("mime_type").map_err(map_db_err)?,
            size_bytes: u64::try_from(size_i64).unwrap_or(0),
        }))
    }

    async fn list_chat_voices(
        &self,
        chat_id: ChatId,
        cutoff: Option<DateTime<Utc>>,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<Vec<MessageRecord>> {
        let sql = format!(
            "{VOICE_MSG_SELECT}
             WHERE m.chat_id = $1
               AND m.is_deleted = false
               AND EXISTS (SELECT 1 FROM voice_messages vm WHERE vm.message_id = m.id)
               AND ($2::timestamptz IS NULL OR m.created_at >= $2)
               AND ($3::bigint IS NULL OR m.id < $3)
             ORDER BY m.id DESC
             LIMIT $4"
        );
        let rows = sqlx::query(&sql)
            .bind(chat_id.get())
            .bind(cutoff)
            .bind(before_id.map(MessageId::get))
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;

        let mut items = rows
            .iter()
            .map(Self::row_to_message)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        if !items.is_empty() {
            let ids: Vec<i64> = items.iter().map(|m| m.id.get()).collect();
            let mut voices = load_voices_for_messages(&self.pool, &ids).await?;
            for m in &mut items {
                m.voice = voices.remove(&m.id.get());
            }
        }
        Ok(items)
    }
}
