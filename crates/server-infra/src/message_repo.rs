//! PostgreSQL (`sqlx`) message repository: keyset pagination, single-query forward resolution,
//! cross-chat ACL checks, atomic `GREATEST` read receipts, and `COUNT(*) FILTER` stats.

use chrono::{DateTime, Utc};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, MessageId, UserId};
use messenger_domain::permissions::ensure_can_forward_from_source;
use messenger_server_app::ports::{
    ChatCountsRecord, HistoryQuery, MessageFileRecord, MessagePageRecord, MessageReactionRecord,
    MessageRecord, MessageRepository, NewUserMessage, ReadReceiptRecord,
};
use sqlx::{PgPool, Postgres, Row as _, Transaction};

use crate::db_types::{DbMessageKind, DbSystemEventType, map_db_err, try_decode_preview};
use crate::file_repo::load_files_for_messages;
use crate::poll_repo::load_polls_for_messages;
use crate::voice_repo::load_voices_for_messages;

#[derive(Debug, Clone)]
pub struct PgMessageRepository {
    pool: PgPool,
}

impl PgMessageRepository {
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

    async fn fetch_message_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        message_id: MessageId,
    ) -> DomainResult<Option<MessageRecord>> {
        let sql = format!("{MESSAGE_SELECT} WHERE m.id = $1");
        let row = sqlx::query(&sql)
            .bind(message_id.get())
            .fetch_optional(&mut **tx)
            .await
            .map_err(map_db_err)?;
        let Some(mut msg) = row
            .as_ref()
            .map(Self::row_to_message)
            .transpose()
            .map_err(map_db_err)?
        else {
            return Ok(None);
        };
        let mut files_map = load_files_for_messages(&mut **tx, &[msg.id.get()]).await?;
        msg.files = files_map.remove(&msg.id.get()).unwrap_or_default();
        Ok(Some(msg))
    }

    async fn fetch_message_pool(
        &self,
        message_id: MessageId,
    ) -> DomainResult<Option<MessageRecord>> {
        let sql = format!("{MESSAGE_SELECT} WHERE m.id = $1");
        let row = sqlx::query(&sql)
            .bind(message_id.get())
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_err)?;
        let Some(mut msg) = row
            .as_ref()
            .map(Self::row_to_message)
            .transpose()
            .map_err(map_db_err)?
        else {
            return Ok(None);
        };
        let mut files_map = load_files_for_messages(&self.pool, &[msg.id.get()]).await?;
        msg.files = files_map.remove(&msg.id.get()).unwrap_or_default();
        Ok(Some(msg))
    }

    async fn attach_enrichments_batch(
        &self,
        items: &mut [MessageRecord],
        viewer_id: UserId,
    ) -> DomainResult<()> {
        if items.is_empty() {
            return Ok(());
        }
        let ids: Vec<i64> = items.iter().map(|m| m.id.get()).collect();
        let (mut files_map, mut voices_map, mut polls_map, mut reactions_map, mut reply_counts_map) =
            tokio::try_join!(
                load_files_for_messages(&self.pool, &ids),
                load_voices_for_messages(&self.pool, &ids),
                load_polls_for_messages(&self.pool, &ids, viewer_id),
                load_reactions_for_messages(&self.pool, &ids),
                load_reply_counts_for_messages(&self.pool, &ids),
            )?;
        for msg in items {
            if let Some(files) = files_map.remove(&msg.id.get()) {
                msg.files = files;
            }
            msg.voice = voices_map.remove(&msg.id.get());
            if let Some(poll) = polls_map.remove(&msg.id.get()) {
                msg.poll = Some(poll);
            }
            if let Some(reactions) = reactions_map.remove(&msg.id.get()) {
                msg.reactions = reactions;
            }
            msg.reply_count = reply_counts_map.remove(&msg.id.get()).unwrap_or(0);
        }
        Ok(())
    }

    async fn consume_upload_tokens_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        msg: &NewUserMessage,
        message_id: MessageId,
    ) -> DomainResult<()> {
        if msg.upload_token_hashes.is_empty() {
            return Ok(());
        }
        let hash_slices: Vec<&[u8]> = msg.upload_token_hashes.iter().map(AsRef::as_ref).collect();
        let consumed = sqlx::query(
            r"
            DELETE FROM pending_uploads
            WHERE token_hash = ANY($1)
              AND user_id = $2
              AND chat_id = $3
              AND expires_at > now()
            RETURNING storage_key, file_name, content_type, size_bytes, sha256, width, height
            ",
        )
        .bind(&hash_slices)
        .bind(msg.sender_id.get())
        .bind(msg.chat_id.get())
        .fetch_all(&mut **tx)
        .await
        .map_err(map_db_err)?;

        if consumed.len() != msg.upload_token_hashes.len() {
            return Err(DomainError::validation(
                "one or more upload tokens are invalid, expired, or belong to another user/chat",
            ));
        }

        for row in consumed {
            let storage_key: String = row.try_get("storage_key").map_err(map_db_err)?;
            let file_name: String = row.try_get("file_name").map_err(map_db_err)?;
            let content_type: String = row.try_get("content_type").map_err(map_db_err)?;
            let size_bytes: i64 = row.try_get("size_bytes").map_err(map_db_err)?;
            let sha256: Option<Vec<u8>> = row.try_get("sha256").map_err(map_db_err)?;
            let width: Option<i32> = row.try_get("width").map_err(map_db_err)?;
            let height: Option<i32> = row.try_get("height").map_err(map_db_err)?;

            sqlx::query(
                r"
                INSERT INTO message_files (
                    message_id, storage_key, file_name, content_type,
                    size_bytes, sha256, width, height
                )
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                ",
            )
            .bind(message_id.get())
            .bind(storage_key)
            .bind(file_name)
            .bind(content_type)
            .bind(size_bytes)
            .bind(sha256)
            .bind(width)
            .bind(height)
            .execute(&mut **tx)
            .await
            .map_err(map_db_err)?;
        }
        Ok(())
    }

    fn decode_page(
        rows: &[sqlx::postgres::PgRow],
        take: usize,
        reverse: bool,
    ) -> DomainResult<(Vec<MessageRecord>, bool)> {
        let has_more = rows.len() > take;
        let mut items = rows
            .iter()
            .take(take)
            .map(Self::row_to_message)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        if reverse {
            items.reverse();
        }
        Ok((items, has_more))
    }

    async fn list_latest_or_before(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<MessagePageRecord> {
        let take_usize = usize::try_from(limit).unwrap_or(30);
        let take_sql = i64::from(limit);
        let rows = if let Some(before) = before_id {
            let sql = format!(
                "{MESSAGE_SELECT}
                 WHERE m.chat_id = $1 AND m.is_deleted = false AND m.id < $2
                   AND ($3::timestamptz IS NULL OR m.created_at >= $3)
                 ORDER BY m.id DESC
                 LIMIT $4"
            );
            sqlx::query(&sql)
                .bind(chat_id.get())
                .bind(before.get())
                .bind(cutoff)
                .bind(take_sql + 1)
                .fetch_all(&self.pool)
                .await
                .map_err(map_db_err)?
        } else {
            let sql = format!(
                "{MESSAGE_SELECT}
                 WHERE m.chat_id = $1 AND m.is_deleted = false
                   AND ($2::timestamptz IS NULL OR m.created_at >= $2)
                 ORDER BY m.id DESC
                 LIMIT $3"
            );
            sqlx::query(&sql)
                .bind(chat_id.get())
                .bind(cutoff)
                .bind(take_sql + 1)
                .fetch_all(&self.pool)
                .await
                .map_err(map_db_err)?
        };

        let (mut items, has_older) = Self::decode_page(&rows, take_usize, true)?;
        let has_newer = if let Some(before) = before_id {
            sqlx::query_scalar::<_, bool>(
                r"
                SELECT EXISTS (
                    SELECT 1 FROM messages
                    WHERE chat_id = $1 AND is_deleted = false AND id >= $2
                      AND ($3::timestamptz IS NULL OR created_at >= $3)
                )
                ",
            )
            .bind(chat_id.get())
            .bind(before.get())
            .bind(cutoff)
            .fetch_one(&self.pool)
            .await
            .map_err(map_db_err)?
        } else {
            false
        };
        self.attach_enrichments_batch(&mut items, viewer_id).await?;
        Ok(MessagePageRecord {
            items,
            has_older,
            has_newer,
        })
    }

    async fn list_after(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        after_id: MessageId,
        limit: u32,
    ) -> DomainResult<MessagePageRecord> {
        let take_usize = usize::try_from(limit).unwrap_or(30);
        let take_sql = i64::from(limit);
        let sql = format!(
            "{MESSAGE_SELECT}
             WHERE m.chat_id = $1 AND m.is_deleted = false AND m.id > $2
               AND ($3::timestamptz IS NULL OR m.created_at >= $3)
             ORDER BY m.id ASC
             LIMIT $4"
        );
        let (rows, has_older) = tokio::try_join!(
            sqlx::query(&sql)
                .bind(chat_id.get())
                .bind(after_id.get())
                .bind(cutoff)
                .bind(take_sql + 1)
                .fetch_all(&self.pool),
            sqlx::query_scalar::<_, bool>(
                r"
                SELECT EXISTS (
                    SELECT 1 FROM messages
                    WHERE chat_id = $1 AND is_deleted = false AND id <= $2
                      AND ($3::timestamptz IS NULL OR created_at >= $3)
                )
                ",
            )
            .bind(chat_id.get())
            .bind(after_id.get())
            .bind(cutoff)
            .fetch_one(&self.pool),
        )
        .map_err(map_db_err)?;

        let (mut items, has_newer) = Self::decode_page(&rows, take_usize, false)?;
        self.attach_enrichments_batch(&mut items, viewer_id).await?;
        Ok(MessagePageRecord {
            items,
            has_older,
            has_newer,
        })
    }

    async fn list_around(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        anchor_id: MessageId,
        limit: u32,
    ) -> DomainResult<MessagePageRecord> {
        let anchor_ok: bool = sqlx::query_scalar(
            r"
            SELECT EXISTS (
                SELECT 1 FROM messages
                WHERE id = $1 AND chat_id = $2 AND is_deleted = false
                  AND ($3::timestamptz IS NULL OR created_at >= $3)
            )
            ",
        )
        .bind(anchor_id.get())
        .bind(chat_id.get())
        .bind(cutoff)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_err)?;
        if !anchor_ok {
            return Err(DomainError::not_found("anchor message not found in chat"));
        }

        let half = (limit / 2).max(1);
        let half_take = usize::try_from(half).unwrap_or(15);
        let half_sql = i64::from(half);
        let before_sql = format!(
            "{MESSAGE_SELECT}
             WHERE m.chat_id = $1 AND m.is_deleted = false AND m.id < $2
               AND ($3::timestamptz IS NULL OR m.created_at >= $3)
             ORDER BY m.id DESC
             LIMIT $4"
        );
        let after_sql = format!(
            "{MESSAGE_SELECT}
             WHERE m.chat_id = $1 AND m.is_deleted = false AND m.id >= $2
               AND ($3::timestamptz IS NULL OR m.created_at >= $3)
             ORDER BY m.id ASC
             LIMIT $4"
        );

        let (before_rows, after_rows) = tokio::try_join!(
            sqlx::query(&before_sql)
                .bind(chat_id.get())
                .bind(anchor_id.get())
                .bind(cutoff)
                .bind(half_sql + 1)
                .fetch_all(&self.pool),
            sqlx::query(&after_sql)
                .bind(chat_id.get())
                .bind(anchor_id.get())
                .bind(cutoff)
                .bind(half_sql + 2)
                .fetch_all(&self.pool),
        )
        .map_err(map_db_err)?;

        let (mut items, has_older) = Self::decode_page(&before_rows, half_take, true)?;
        let (mut after_items, has_newer) = Self::decode_page(&after_rows, half_take + 1, false)?;
        items.append(&mut after_items);
        self.attach_enrichments_batch(&mut items, viewer_id).await?;

        Ok(MessagePageRecord {
            items,
            has_older,
            has_newer,
        })
    }
}

const MESSAGE_SELECT: &str = r"
SELECT
    m.id,
    m.chat_id,
    m.kind,
    m.sender_id,
    m.target_user_id,
    m.system_event_type,
    m.content,
    m.forwarded_from_id,
    m.root_forwarded_from_id,
    m.is_deleted,
    m.created_at,
    m.edited_at,
    m.pinned_at,
    m.pinned_by_user_id,
    m.is_silent,
    rt.id AS rt_id,
    rt.kind AS rt_kind,
    rt.sender_id AS rt_sender_id,
    rt.target_user_id AS rt_target_user_id,
    rt.system_event_type AS rt_event_type,
    rt.content AS rt_content,
    rt.is_deleted AS rt_is_deleted,
    rt.created_at AS rt_created_at,
    COALESCE((SELECT count(*)::int4 FROM message_files mf WHERE mf.message_id = rt.id), 0) AS rt_file_count,
    COALESCE(EXISTS (SELECT 1 FROM voice_messages vm WHERE vm.message_id = rt.id), false) AS rt_has_voice,
    COALESCE(EXISTS (SELECT 1 FROM polls p WHERE p.message_id = rt.id), false) AS rt_has_poll
FROM messages m
LEFT JOIN messages rt ON rt.id = m.reply_to_message_id
";

impl MessageRepository for PgMessageRepository {
    async fn send_user_message(&self, msg: &NewUserMessage) -> DomainResult<MessageRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        // Ensure reply target exists in the SAME chat (prevents cross-chat reply leaks).
        if let Some(reply_id) = msg.reply_to_message_id {
            let reply_ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM messages WHERE id = $1 AND chat_id = $2 AND is_deleted = false)",
            )
            .bind(reply_id.get())
            .bind(msg.chat_id.get())
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?;
            if !reply_ok {
                return Err(DomainError::validation(
                    "reply target does not exist in this chat",
                ));
            }
        }

        // Verify source chat membership AND resolve root forward ID in ONE query (no IDOR / no N+1).
        let root_forwarded_from_id: Option<i64> = if let Some(fwd_id) = msg.forwarded_from_id {
            let src = sqlx::query(
                r"
                SELECT
                    m.id,
                    m.root_forwarded_from_id,
                    EXISTS (
                        SELECT 1 FROM chat_members cm
                        WHERE cm.chat_id = m.chat_id AND cm.user_id = $2
                    ) AS is_member
                FROM messages m
                WHERE m.id = $1 AND m.is_deleted = false AND m.kind = 'user'
                ",
            )
            .bind(fwd_id.get())
            .bind(msg.sender_id.get())
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_db_err)?;

            let Some(src) = src else {
                return Err(DomainError::not_found("forwarded source message not found"));
            };
            let is_member: bool = src.try_get("is_member").map_err(map_db_err)?;
            ensure_can_forward_from_source(is_member)?;

            let existing_root: Option<i64> =
                src.try_get("root_forwarded_from_id").map_err(map_db_err)?;
            let src_id: i64 = src.try_get("id").map_err(map_db_err)?;
            Some(existing_root.unwrap_or(src_id))
        } else {
            None
        };

        let inserted_row = sqlx::query(
            r"
            INSERT INTO messages (
                chat_id, kind, sender_id, content,
                reply_to_message_id, forwarded_from_id, root_forwarded_from_id, is_silent
            )
            VALUES ($1, 'user', $2, $3, $4, $5, $6, $7)
            RETURNING id, created_at
            ",
        )
        .bind(msg.chat_id.get())
        .bind(msg.sender_id.get())
        .bind(msg.content.as_deref())
        .bind(msg.reply_to_message_id.map(MessageId::get))
        .bind(msg.forwarded_from_id.map(MessageId::get))
        .bind(root_forwarded_from_id)
        .bind(msg.is_silent)
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let new_id = MessageId(inserted_row.try_get("id").map_err(map_db_err)?);
        let created_at: DateTime<Utc> = inserted_row.try_get("created_at").map_err(map_db_err)?;

        Self::consume_upload_tokens_in_tx(&mut tx, msg, new_id).await?;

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
        .bind(msg.chat_id.get())
        .bind(new_id.get())
        .bind(created_at)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let record = Self::fetch_message_in_tx(&mut tx, new_id)
            .await?
            .ok_or_else(|| DomainError::internal("inserted message disappeared"))?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(record)
    }

    async fn find_message_chat_and_sender(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
    ) -> DomainResult<Option<(Option<UserId>, bool)>> {
        let row = sqlx::query(
            "SELECT sender_id, is_deleted FROM messages WHERE id = $1 AND chat_id = $2",
        )
        .bind(message_id.get())
        .bind(chat_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;

        let Some(row) = row else {
            return Ok(None);
        };
        let sender_id: Option<i64> = row.try_get("sender_id").map_err(map_db_err)?;
        let is_deleted: bool = row.try_get("is_deleted").map_err(map_db_err)?;
        Ok(Some((sender_id.map(UserId), is_deleted)))
    }

    async fn list_messages(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        query: HistoryQuery,
    ) -> DomainResult<MessagePageRecord> {
        match query {
            HistoryQuery::Latest { limit } => {
                self.list_latest_or_before(chat_id, viewer_id, cutoff, None, limit)
                    .await
            }
            HistoryQuery::Before { before_id, limit } => {
                self.list_latest_or_before(chat_id, viewer_id, cutoff, Some(before_id), limit)
                    .await
            }
            HistoryQuery::After { after_id, limit } => {
                self.list_after(chat_id, viewer_id, cutoff, after_id, limit)
                    .await
            }
            HistoryQuery::Around { anchor_id, limit } => {
                self.list_around(chat_id, viewer_id, cutoff, anchor_id, limit)
                    .await
            }
        }
    }

    async fn edit_message(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        content: &str,
    ) -> DomainResult<Option<MessageRecord>> {
        let updated = sqlx::query(
            r"
            UPDATE messages
            SET content = $3, edited_at = now()
            WHERE id = $1 AND chat_id = $2 AND kind = 'user' AND is_deleted = false
            ",
        )
        .bind(message_id.get())
        .bind(chat_id.get())
        .bind(content)
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?
        .rows_affected();

        if updated == 0 {
            return Ok(None);
        }
        self.fetch_message_pool(message_id).await
    }

    async fn soft_delete_message(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
    ) -> DomainResult<bool> {
        let affected = sqlx::query(
            r"
            UPDATE messages
            SET is_deleted = true, pinned_at = NULL, pinned_by_user_id = NULL
            WHERE id = $1 AND chat_id = $2 AND is_deleted = false
            ",
        )
        .bind(message_id.get())
        .bind(chat_id.get())
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        Ok(affected > 0)
    }

    async fn set_pinned(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        actor_id: UserId,
        pinned: bool,
    ) -> DomainResult<Option<DateTime<Utc>>> {
        if pinned {
            let pinned_at: Option<DateTime<Utc>> = sqlx::query_scalar(
                r"
                UPDATE messages
                SET pinned_at = now(), pinned_by_user_id = $3
                WHERE id = $1 AND chat_id = $2 AND is_deleted = false
                RETURNING pinned_at
                ",
            )
            .bind(message_id.get())
            .bind(chat_id.get())
            .bind(actor_id.get())
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_err)?;
            pinned_at
                .ok_or_else(|| DomainError::not_found("message not found"))
                .map(Some)
        } else {
            let affected = sqlx::query(
                r"
                UPDATE messages
                SET pinned_at = NULL, pinned_by_user_id = NULL
                WHERE id = $1 AND chat_id = $2 AND is_deleted = false
                ",
            )
            .bind(message_id.get())
            .bind(chat_id.get())
            .execute(&self.pool)
            .await
            .map_err(map_db_err)?
            .rows_affected();
            if affected == 0 {
                return Err(DomainError::not_found("message not found"));
            }
            Ok(None)
        }
    }

    async fn mark_read(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        last_read_message_id: MessageId,
        cutoff: Option<DateTime<Utc>>,
    ) -> DomainResult<Option<ReadReceiptRecord>> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        let exists: bool = sqlx::query_scalar(
            r"
            SELECT EXISTS (
                SELECT 1 FROM messages
                WHERE id = $1 AND chat_id = $2
                  AND ($3::timestamptz IS NULL OR created_at >= $3)
            )
            ",
        )
        .bind(last_read_message_id.get())
        .bind(chat_id.get())
        .bind(cutoff)
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;
        if !exists {
            return Ok(None);
        }

        // Atomic GREATEST guarantees concurrent read marks can never regress the pointer.
        let row = sqlx::query(
            r"
            UPDATE chat_members
            SET last_read_message_id = GREATEST(COALESCE(last_read_message_id, 0), $3),
                last_read_at = now()
            WHERE chat_id = $1 AND user_id = $2
            RETURNING last_read_message_id, last_read_at
            ",
        )
        .bind(chat_id.get())
        .bind(user_id.get())
        .bind(last_read_message_id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let Some(row) = row else {
            return Ok(None);
        };
        let effective_id: i64 = row.try_get("last_read_message_id").map_err(map_db_err)?;
        let last_read_at: DateTime<Utc> = row.try_get("last_read_at").map_err(map_db_err)?;

        let unread: i64 = sqlx::query_scalar(
            r"
            SELECT count(*)::bigint
            FROM messages m
            WHERE m.chat_id = $1
              AND m.is_deleted = false
              AND m.id > $2
              AND m.sender_id IS DISTINCT FROM $3
              AND ($4::timestamptz IS NULL OR m.created_at >= $4)
            ",
        )
        .bind(chat_id.get())
        .bind(effective_id)
        .bind(user_id.get())
        .bind(cutoff)
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;

        tx.commit().await.map_err(map_db_err)?;
        Ok(Some(ReadReceiptRecord {
            chat_id,
            user_id,
            last_read_message_id: MessageId(effective_id),
            last_read_at,
            unread_count: u64::try_from(unread).unwrap_or(0),
        }))
    }

    async fn get_chat_counts(
        &self,
        chat_id: ChatId,
        cutoff: Option<DateTime<Utc>>,
    ) -> DomainResult<ChatCountsRecord> {
        let row = sqlx::query(
            r"
            SELECT
                count(*) FILTER (WHERE m.kind = 'user')::bigint AS messages,
                count(*) FILTER (WHERE m.pinned_at IS NOT NULL)::bigint AS pinned,
                (SELECT count(*)::bigint
                 FROM message_files mf
                 JOIN messages fm ON fm.id = mf.message_id
                 WHERE fm.chat_id = $1 AND fm.is_deleted = false
                   AND ($2::timestamptz IS NULL OR fm.created_at >= $2)) AS files,
                (SELECT count(*)::bigint
                 FROM message_files mf
                 JOIN messages fm ON fm.id = mf.message_id
                 WHERE fm.chat_id = $1 AND fm.is_deleted = false
                   AND mf.content_type LIKE 'image/%'
                   AND ($2::timestamptz IS NULL OR fm.created_at >= $2)) AS photos,
                (SELECT count(*)::bigint
                 FROM polls p
                 JOIN messages pm ON pm.id = p.message_id
                 WHERE pm.chat_id = $1 AND pm.is_deleted = false
                   AND ($2::timestamptz IS NULL OR pm.created_at >= $2)) AS polls
            FROM messages m
            WHERE m.chat_id = $1 AND m.is_deleted = false
              AND ($2::timestamptz IS NULL OR m.created_at >= $2)
            ",
        )
        .bind(chat_id.get())
        .bind(cutoff)
        .fetch_one(&self.pool)
        .await
        .map_err(map_db_err)?;

        Ok(ChatCountsRecord {
            messages: u64::try_from(row.try_get::<i64, _>("messages").map_err(map_db_err)?)
                .unwrap_or(0),
            files: u64::try_from(row.try_get::<i64, _>("files").map_err(map_db_err)?).unwrap_or(0),
            photos: u64::try_from(row.try_get::<i64, _>("photos").map_err(map_db_err)?)
                .unwrap_or(0),
            polls: u64::try_from(row.try_get::<i64, _>("polls").map_err(map_db_err)?).unwrap_or(0),
            pinned: u64::try_from(row.try_get::<i64, _>("pinned").map_err(map_db_err)?)
                .unwrap_or(0),
        })
    }

    async fn list_pinned_messages(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
    ) -> DomainResult<Vec<MessageRecord>> {
        let sql = format!(
            "{MESSAGE_SELECT}
             WHERE m.chat_id = $1 AND m.is_deleted = false AND m.pinned_at IS NOT NULL
               AND ($2::timestamptz IS NULL OR m.created_at >= $2)
             ORDER BY m.pinned_at DESC, m.id DESC
             LIMIT 100"
        );
        let rows = sqlx::query(&sql)
            .bind(chat_id.get())
            .bind(cutoff)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;
        let mut items = rows
            .iter()
            .map(Self::row_to_message)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        self.attach_enrichments_batch(&mut items, viewer_id).await?;
        Ok(items)
    }

    async fn list_chat_files(
        &self,
        chat_id: ChatId,
        cutoff: Option<DateTime<Utc>>,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<Vec<MessageFileRecord>> {
        let rows = sqlx::query(
            r"
            SELECT mf.id, mf.message_id, mf.file_name, mf.content_type,
                   mf.size_bytes, mf.width, mf.height, m.created_at
            FROM message_files mf
            JOIN messages m ON m.id = mf.message_id
            WHERE m.chat_id = $1
              AND m.is_deleted = false
              AND ($2::timestamptz IS NULL OR m.created_at >= $2)
              AND ($3::bigint IS NULL OR mf.message_id < $3)
            ORDER BY mf.message_id DESC, mf.id DESC
            LIMIT $4
            ",
        )
        .bind(chat_id.get())
        .bind(cutoff)
        .bind(before_id.map(MessageId::get))
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let size_i64: i64 = row.try_get("size_bytes").map_err(map_db_err)?;
            let width_i32: Option<i32> = row.try_get("width").map_err(map_db_err)?;
            let height_i32: Option<i32> = row.try_get("height").map_err(map_db_err)?;
            let created_at: DateTime<Utc> = row.try_get("created_at").map_err(map_db_err)?;
            out.push(MessageFileRecord {
                id: messenger_domain::ids::FileId(row.try_get("id").map_err(map_db_err)?),
                message_id: MessageId(row.try_get("message_id").map_err(map_db_err)?),
                file_name: row.try_get("file_name").map_err(map_db_err)?,
                content_type: row.try_get("content_type").map_err(map_db_err)?,
                size_bytes: u64::try_from(size_i64).unwrap_or(0),
                width: width_i32.and_then(|w| u32::try_from(w).ok()),
                height: height_i32.and_then(|h| u32::try_from(h).ok()),
                created_at: Some(created_at),
            });
        }
        Ok(out)
    }

    async fn list_chat_polls(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<Vec<MessageRecord>> {
        let sql = format!(
            "{MESSAGE_SELECT}
             WHERE m.chat_id = $1 AND m.is_deleted = false
               AND EXISTS (SELECT 1 FROM polls p WHERE p.message_id = m.id)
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
        self.attach_enrichments_batch(&mut items, viewer_id).await?;
        Ok(items)
    }

    async fn toggle_reaction(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        user_id: UserId,
        emoji: &str,
    ) -> DomainResult<Option<Vec<MessageReactionRecord>>> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let exists = sqlx::query_scalar::<_, i64>(
            "SELECT id FROM messages WHERE id = $1 AND chat_id = $2 AND is_deleted = false",
        )
        .bind(message_id.get())
        .bind(chat_id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db_err)?;
        if exists.is_none() {
            return Ok(None);
        }

        let deleted = sqlx::query(
            "DELETE FROM message_reactions WHERE message_id = $1 AND user_id = $2 AND emoji = $3",
        )
        .bind(message_id.get())
        .bind(user_id.get())
        .bind(emoji)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        if deleted.rows_affected() == 0 {
            sqlx::query(
                "INSERT INTO message_reactions (message_id, user_id, emoji) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
            )
            .bind(message_id.get())
            .bind(user_id.get())
            .bind(emoji)
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
        }

        let rows = sqlx::query(
            r"
            SELECT emoji, array_agg(user_id ORDER BY created_at ASC) AS user_ids
            FROM message_reactions
            WHERE message_id = $1
            GROUP BY emoji
            ORDER BY MIN(created_at) ASC, emoji ASC
            ",
        )
        .bind(message_id.get())
        .fetch_all(&mut *tx)
        .await
        .map_err(map_db_err)?;
        tx.commit().await.map_err(map_db_err)?;

        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let emoji_str: String = row.try_get("emoji").map_err(map_db_err)?;
            let ids: Vec<i64> = row.try_get("user_ids").map_err(map_db_err)?;
            out.push(MessageReactionRecord {
                emoji: emoji_str,
                count: u64::try_from(ids.len()).unwrap_or(0),
                user_ids: ids.into_iter().map(UserId).collect(),
            });
        }
        Ok(Some(out))
    }

    async fn list_thread(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        root_id: MessageId,
        limit: u32,
    ) -> DomainResult<Option<(MessageRecord, Vec<MessageRecord>)>> {
        let root_sql = format!(
            "{MESSAGE_SELECT}
             WHERE m.id = $1 AND m.chat_id = $2 AND m.is_deleted = false
               AND ($3::timestamptz IS NULL OR m.created_at >= $3)"
        );
        let root_row = sqlx::query(&root_sql)
            .bind(root_id.get())
            .bind(chat_id.get())
            .bind(cutoff)
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_err)?;
        let Some(root_row) = root_row else {
            return Ok(None);
        };
        let mut root = Self::row_to_message(&root_row).map_err(map_db_err)?;

        let replies_sql = format!(
            "{MESSAGE_SELECT}
             WHERE m.chat_id = $1 AND m.reply_to_message_id = $2 AND m.is_deleted = false
               AND ($3::timestamptz IS NULL OR m.created_at >= $3)
             ORDER BY m.id ASC
             LIMIT $4"
        );
        let take_sql = i64::from(limit.clamp(1, 200));
        let reply_rows = sqlx::query(&replies_sql)
            .bind(chat_id.get())
            .bind(root_id.get())
            .bind(cutoff)
            .bind(take_sql)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;
        let mut replies = Vec::with_capacity(reply_rows.len());
        for row in &reply_rows {
            replies.push(Self::row_to_message(row).map_err(map_db_err)?);
        }

        let mut all = Vec::with_capacity(1 + replies.len());
        all.push(root);
        all.append(&mut replies);
        self.attach_enrichments_batch(&mut all, viewer_id).await?;
        root = all.remove(0);
        Ok(Some((root, all)))
    }
}

async fn load_reply_counts_for_messages(
    pool: &PgPool,
    message_ids: &[i64],
) -> DomainResult<std::collections::HashMap<i64, u32>> {
    let mut map: std::collections::HashMap<i64, u32> = std::collections::HashMap::new();
    if message_ids.is_empty() {
        return Ok(map);
    }
    let rows = sqlx::query(
        r"
        SELECT reply_to_message_id, count(*)::bigint AS cnt
        FROM messages
        WHERE reply_to_message_id = ANY($1) AND is_deleted = false
        GROUP BY reply_to_message_id
        ",
    )
    .bind(message_ids)
    .fetch_all(pool)
    .await
    .map_err(map_db_err)?;
    for row in rows {
        let root_id: i64 = row.try_get("reply_to_message_id").map_err(map_db_err)?;
        let cnt: i64 = row.try_get("cnt").map_err(map_db_err)?;
        map.insert(root_id, u32::try_from(cnt).unwrap_or(u32::MAX));
    }
    Ok(map)
}

async fn load_reactions_for_messages(
    pool: &PgPool,
    message_ids: &[i64],
) -> DomainResult<std::collections::HashMap<i64, Vec<MessageReactionRecord>>> {
    let mut map: std::collections::HashMap<i64, Vec<MessageReactionRecord>> =
        std::collections::HashMap::new();
    if message_ids.is_empty() {
        return Ok(map);
    }
    let rows = sqlx::query(
        r"
        SELECT message_id, emoji, array_agg(user_id ORDER BY created_at ASC) AS user_ids
        FROM message_reactions
        WHERE message_id = ANY($1)
        GROUP BY message_id, emoji
        ORDER BY message_id ASC, MIN(created_at) ASC, emoji ASC
        ",
    )
    .bind(message_ids)
    .fetch_all(pool)
    .await
    .map_err(map_db_err)?;

    for row in rows {
        let mid: i64 = row.try_get("message_id").map_err(map_db_err)?;
        let emoji: String = row.try_get("emoji").map_err(map_db_err)?;
        let ids: Vec<i64> = row.try_get("user_ids").map_err(map_db_err)?;
        map.entry(mid).or_default().push(MessageReactionRecord {
            emoji,
            count: u64::try_from(ids.len()).unwrap_or(0),
            user_ids: ids.into_iter().map(UserId).collect(),
        });
    }
    Ok(map)
}
