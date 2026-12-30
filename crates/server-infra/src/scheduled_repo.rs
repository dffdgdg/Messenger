//! PostgreSQL repository for private per-sender scheduled messages.

use chrono::{DateTime, Duration, Utc};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, MessageId, UserId};
use messenger_domain::validation::validate_message_content;
use sqlx::{PgPool, Row as _};

use crate::db_types::map_db_err;

const MAX_PENDING_PER_CHAT: i64 = 50;
const MIN_LEAD_SECONDS: i64 = 5;
const MAX_LEAD_DAYS: i64 = 365;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledMessageRecord {
    pub id: i64,
    pub chat_id: ChatId,
    pub sender_id: UserId,
    pub content: String,
    pub reply_to_message_id: Option<MessageId>,
    pub is_silent: bool,
    pub scheduled_for: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct PgScheduledRepo {
    pool: PgPool,
}

impl PgScheduledRepo {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    fn row_to_record(row: &sqlx::postgres::PgRow) -> Result<ScheduledMessageRecord, sqlx::Error> {
        let reply: Option<i64> = row.try_get("reply_to_message_id")?;
        Ok(ScheduledMessageRecord {
            id: row.try_get("id")?,
            chat_id: ChatId(row.try_get("chat_id")?),
            sender_id: UserId(row.try_get("sender_id")?),
            content: row.try_get("content")?,
            reply_to_message_id: reply.map(MessageId),
            is_silent: row.try_get("is_silent")?,
            scheduled_for: row.try_get("scheduled_for")?,
            created_at: row.try_get("created_at")?,
        })
    }

    pub async fn create(
        &self,
        chat_id: ChatId,
        sender_id: UserId,
        content: &str,
        reply_to_message_id: Option<MessageId>,
        is_silent: bool,
        scheduled_for: DateTime<Utc>,
    ) -> DomainResult<ScheduledMessageRecord> {
        let clean = validate_message_content(content)?;
        let now = Utc::now();
        if scheduled_for < now + Duration::seconds(MIN_LEAD_SECONDS) {
            return Err(DomainError::validation(
                "scheduled_for must be at least 5 seconds in the future",
            ));
        }
        if scheduled_for > now + Duration::days(MAX_LEAD_DAYS) {
            return Err(DomainError::validation(
                "scheduled_for cannot be more than 1 year ahead",
            ));
        }

        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let perm_row = sqlx::query(
            r"
            SELECT c.allow_members_send, cm.role::text AS role
            FROM chat_members cm
            JOIN chats c ON c.id = cm.chat_id
            WHERE cm.chat_id = $1 AND cm.user_id = $2
            ",
        )
        .bind(chat_id.get())
        .bind(sender_id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db_err)?;
        let Some(perm_row) = perm_row else {
            return Err(DomainError::forbidden("not a member of this chat"));
        };
        let allow_send: bool = perm_row.try_get("allow_members_send").map_err(map_db_err)?;
        let role: String = perm_row.try_get("role").map_err(map_db_err)?;
        if !allow_send && !matches!(role.as_str(), "admin" | "owner") {
            return Err(DomainError::forbidden(
                "only chat admins or owners may send messages in this chat",
            ));
        }

        let pending_count: i64 = sqlx::query_scalar(
            r"
            SELECT count(*)::bigint
            FROM scheduled_messages
            WHERE sender_id = $1 AND chat_id = $2 AND status = 'pending'
            ",
        )
        .bind(sender_id.get())
        .bind(chat_id.get())
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;
        if pending_count >= MAX_PENDING_PER_CHAT {
            return Err(DomainError::validation(format!(
                "too many scheduled messages in chat (max {MAX_PENDING_PER_CHAT})"
            )));
        }

        let row = sqlx::query(
            r"
            INSERT INTO scheduled_messages (
                chat_id, sender_id, content, reply_to_message_id, is_silent, scheduled_for
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            RETURNING id, chat_id, sender_id, content, reply_to_message_id, is_silent, scheduled_for, created_at
            ",
        )
        .bind(chat_id.get())
        .bind(sender_id.get())
        .bind(clean)
        .bind(reply_to_message_id.map(MessageId::get))
        .bind(is_silent)
        .bind(scheduled_for)
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;

        tx.commit().await.map_err(map_db_err)?;
        Self::row_to_record(&row).map_err(map_db_err)
    }

    pub async fn list_pending(
        &self,
        chat_id: ChatId,
        sender_id: UserId,
    ) -> DomainResult<Vec<ScheduledMessageRecord>> {
        let rows = sqlx::query(
            r"
            SELECT id, chat_id, sender_id, content, reply_to_message_id, is_silent, scheduled_for, created_at
            FROM scheduled_messages
            WHERE chat_id = $1 AND sender_id = $2 AND status = 'pending'
            ORDER BY scheduled_for ASC, id ASC
            ",
        )
        .bind(chat_id.get())
        .bind(sender_id.get())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;
        rows.iter()
            .map(Self::row_to_record)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)
    }

    pub async fn cancel(
        &self,
        chat_id: ChatId,
        scheduled_id: i64,
        sender_id: UserId,
    ) -> DomainResult<()> {
        let affected = sqlx::query(
            r"
            UPDATE scheduled_messages
            SET status = 'cancelled'
            WHERE id = $1 AND chat_id = $2 AND sender_id = $3 AND status = 'pending'
            ",
        )
        .bind(scheduled_id)
        .bind(chat_id.get())
        .bind(sender_id.get())
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        if affected == 0 {
            return Err(DomainError::not_found("scheduled message not found"));
        }
        Ok(())
    }

    pub async fn claim_one_for_send_now(
        &self,
        chat_id: ChatId,
        scheduled_id: i64,
        sender_id: UserId,
    ) -> DomainResult<ScheduledMessageRecord> {
        let row = sqlx::query(
            r"
            UPDATE scheduled_messages
            SET status = 'processing'
            WHERE id = $1 AND chat_id = $2 AND sender_id = $3 AND status = 'pending'
            RETURNING id, chat_id, sender_id, content, reply_to_message_id, is_silent, scheduled_for, created_at
            ",
        )
        .bind(scheduled_id)
        .bind(chat_id.get())
        .bind(sender_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;
        let Some(row) = row else {
            return Err(DomainError::not_found("scheduled message not found"));
        };
        Self::row_to_record(&row).map_err(map_db_err)
    }

    pub async fn claim_due(&self, limit: i64) -> DomainResult<Vec<ScheduledMessageRecord>> {
        let rows = sqlx::query(
            r"
            UPDATE scheduled_messages
            SET status = 'processing'
            WHERE id IN (
                SELECT id FROM scheduled_messages
                WHERE status = 'pending' AND scheduled_for <= NOW()
                ORDER BY scheduled_for ASC, id ASC
                LIMIT $1
                FOR UPDATE SKIP LOCKED
            )
            RETURNING id, chat_id, sender_id, content, reply_to_message_id, is_silent, scheduled_for, created_at
            ",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;
        rows.iter()
            .map(Self::row_to_record)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)
    }

    pub async fn mark_sent(&self, scheduled_id: i64, message_id: MessageId) -> DomainResult<()> {
        sqlx::query(
            "UPDATE scheduled_messages SET status = 'sent', sent_message_id = $2 WHERE id = $1",
        )
        .bind(scheduled_id)
        .bind(message_id.get())
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(())
    }

    pub async fn mark_failed(&self, scheduled_id: i64, error_text: &str) -> DomainResult<()> {
        let short: String = error_text.chars().take(240).collect();
        sqlx::query(
            "UPDATE scheduled_messages SET status = 'failed', error_text = $2 WHERE id = $1",
        )
        .bind(scheduled_id)
        .bind(short)
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(())
    }
}
