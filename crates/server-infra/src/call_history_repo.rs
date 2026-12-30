//! PostgreSQL-backed persistent call history with per-user direction and ACL checks.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use messenger_domain::enums::CallEndReason;
use messenger_domain::error::DomainResult;
use messenger_domain::ids::{ChatId, UserId};
use messenger_server_app::ports::{
    CallHistoryDirectionRecord, CallHistoryFilterRecord, CallHistoryItemRecord,
    CallHistoryRepository,
};
use sqlx::{PgPool, Row};
use uuid::Uuid;

use crate::db_types::map_db_err;

const fn reason_to_str(reason: CallEndReason) -> &'static str {
    match reason {
        CallEndReason::Ended => "ended",
        CallEndReason::Cancelled => "cancelled",
        CallEndReason::Timeout => "timeout",
        CallEndReason::Declined => "declined",
    }
}

#[derive(Debug, Clone)]
pub struct PgCallHistoryRepo {
    pool: PgPool,
}

impl PgCallHistoryRepo {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn decode_history_row(row: &sqlx::postgres::PgRow) -> DomainResult<CallHistoryItemRecord> {
    let call_id: Uuid = row.try_get("id").map_err(map_db_err)?;
    let chat_id: i64 = row.try_get("chat_id").map_err(map_db_err)?;
    let initiator_id: Option<i64> = row.try_get("initiator_id").map_err(map_db_err)?;
    let started_at: DateTime<Utc> = row.try_get("started_at").map_err(map_db_err)?;
    let answered_at: Option<DateTime<Utc>> = row.try_get("answered_at").map_err(map_db_err)?;
    let ended_at: Option<DateTime<Utc>> = row.try_get("ended_at").map_err(map_db_err)?;
    let duration_i32: i32 = row.try_get("duration_seconds").map_err(map_db_err)?;
    let is_active: bool = row.try_get("is_active").map_err(map_db_err)?;
    let direction_raw: String = row.try_get("direction").map_err(map_db_err)?;
    let direction = match direction_raw.as_str() {
        "outgoing" => CallHistoryDirectionRecord::Outgoing,
        "incoming" => CallHistoryDirectionRecord::Incoming,
        _ => CallHistoryDirectionRecord::Missed,
    };

    Ok(CallHistoryItemRecord {
        call_id,
        chat_id: ChatId(chat_id),
        initiator_id: initiator_id.map(UserId),
        started_at,
        answered_at,
        ended_at,
        duration_seconds: u32::try_from(duration_i32).unwrap_or(0),
        direction,
        is_active,
        joined_user_ids: Vec::new(),
    })
}

impl CallHistoryRepository for PgCallHistoryRepo {
    async fn record_started(
        &self,
        call_id: Uuid,
        chat_id: ChatId,
        initiator_id: UserId,
        started_at: DateTime<Utc>,
    ) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        sqlx::query(
            r"
            INSERT INTO call_history (id, chat_id, initiator_id, started_at)
            VALUES ($1, $2, $3, $4)
            ON CONFLICT (id) DO NOTHING
            ",
        )
        .bind(call_id)
        .bind(chat_id.get())
        .bind(initiator_id.get())
        .bind(started_at)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        sqlx::query(
            r"
            INSERT INTO call_history_participants (call_id, user_id, joined_at)
            VALUES ($1, $2, $3)
            ON CONFLICT (call_id, user_id) DO NOTHING
            ",
        )
        .bind(call_id)
        .bind(initiator_id.get())
        .bind(started_at)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        tx.commit().await.map_err(map_db_err)?;
        Ok(())
    }

    async fn record_joined(
        &self,
        call_id: Uuid,
        user_id: UserId,
        joined_at: DateTime<Utc>,
        is_initiator: bool,
    ) -> DomainResult<()> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        sqlx::query(
            r"
            INSERT INTO call_history_participants (call_id, user_id, joined_at)
            SELECT $1, $2, $3
            WHERE EXISTS (SELECT 1 FROM call_history WHERE id = $1)
            ON CONFLICT (call_id, user_id) DO NOTHING
            ",
        )
        .bind(call_id)
        .bind(user_id.get())
        .bind(joined_at)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        if !is_initiator {
            sqlx::query(
                r"
                UPDATE call_history
                SET answered_at = COALESCE(answered_at, $2)
                WHERE id = $1 AND ended_at IS NULL
                ",
            )
            .bind(call_id)
            .bind(joined_at)
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
        }

        tx.commit().await.map_err(map_db_err)?;
        Ok(())
    }

    async fn record_ended(
        &self,
        call_id: Uuid,
        ended_at: DateTime<Utc>,
        reason: CallEndReason,
    ) -> DomainResult<()> {
        sqlx::query(
            r"
            UPDATE call_history
            SET ended_at = $2,
                end_reason = $3,
                duration_seconds = CASE
                    WHEN answered_at IS NOT NULL THEN GREATEST(0, FLOOR(EXTRACT(EPOCH FROM ($2 - answered_at)))::INT)
                    ELSE 0
                END
            WHERE id = $1 AND ended_at IS NULL
            ",
        )
        .bind(call_id)
        .bind(ended_at)
        .bind(reason_to_str(reason))
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(())
    }

    async fn list_for_user(
        &self,
        user_id: UserId,
        filter: CallHistoryFilterRecord,
        limit: u32,
        before: Option<DateTime<Utc>>,
    ) -> DomainResult<Vec<CallHistoryItemRecord>> {
        let clamped_limit = i64::from(limit.clamp(1, 200));
        let filter_clause = match filter {
            CallHistoryFilterRecord::All => "",
            CallHistoryFilterRecord::Outgoing => "AND ch.initiator_id = $1",
            CallHistoryFilterRecord::Incoming => {
                "AND ch.initiator_id IS DISTINCT FROM $1 \
                 AND EXISTS (SELECT 1 FROM call_history_participants p \
                             WHERE p.call_id = ch.id AND p.user_id = $1)"
            }
            CallHistoryFilterRecord::Missed => {
                "AND ch.initiator_id IS DISTINCT FROM $1 \
                 AND NOT EXISTS (SELECT 1 FROM call_history_participants p \
                                 WHERE p.call_id = ch.id AND p.user_id = $1) \
                 AND (ch.ended_at IS NOT NULL OR ch.started_at < now() - INTERVAL '12 hours')"
            }
        };

        let sql = format!(
            r"
            SELECT
                ch.id,
                ch.chat_id,
                ch.initiator_id,
                ch.started_at,
                ch.answered_at,
                ch.ended_at,
                ch.duration_seconds,
                (ch.ended_at IS NULL AND ch.started_at >= now() - INTERVAL '12 hours') AS is_active,
                CASE
                    WHEN ch.initiator_id = $1 THEN 'outgoing'
                    WHEN EXISTS (
                        SELECT 1 FROM call_history_participants p
                        WHERE p.call_id = ch.id AND p.user_id = $1
                    ) THEN 'incoming'
                    ELSE 'missed'
                END AS direction
            FROM call_history ch
            JOIN chat_members cm ON cm.chat_id = ch.chat_id AND cm.user_id = $1
            JOIN chats c ON c.id = ch.chat_id
            WHERE (c.show_history_for_new_members OR ch.started_at >= cm.joined_at)
              AND ($2::timestamptz IS NULL OR ch.started_at < $2)
              {filter_clause}
            ORDER BY ch.started_at DESC, ch.id DESC
            LIMIT $3
            "
        );

        let rows = sqlx::query(&sql)
            .bind(user_id.get())
            .bind(before)
            .bind(clamped_limit)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;

        if rows.is_empty() {
            return Ok(Vec::new());
        }

        let mut call_ids = Vec::with_capacity(rows.len());
        let mut out = Vec::with_capacity(rows.len());
        for row in &rows {
            let item = decode_history_row(row)?;
            call_ids.push(item.call_id);
            out.push(item);
        }

        let participant_rows = sqlx::query(
            r"
            SELECT call_id, user_id
            FROM call_history_participants
            WHERE call_id = ANY($1)
            ORDER BY joined_at ASC, user_id ASC
            ",
        )
        .bind(&call_ids)
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;

        let mut by_call: HashMap<Uuid, Vec<UserId>> = HashMap::new();
        for prow in participant_rows {
            let cid: Uuid = prow.try_get("call_id").map_err(map_db_err)?;
            let uid: i64 = prow.try_get("user_id").map_err(map_db_err)?;
            by_call.entry(cid).or_default().push(UserId(uid));
        }

        for item in &mut out {
            if let Some(users) = by_call.remove(&item.call_id) {
                item.joined_user_ids = users;
            }
        }
        Ok(out)
    }
}
