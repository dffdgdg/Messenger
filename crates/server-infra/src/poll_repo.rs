//! PostgreSQL (`sqlx`) poll repository with atomic voting and strict anonymity enforcement.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Utc};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, MessageId, PollId, PollOptionId, UserId};
use messenger_domain::permissions::validate_poll_vote;
use messenger_server_app::ports::{PollOptionRecord, PollRecord, PollRepository, PollVoterRecord};
use sqlx::{PgPool, Postgres, Row as _, Transaction};

use crate::db_types::map_db_err;

/// Batch-loads polls for a slice of message IDs strictly scoped to `viewer_id`
/// (zero N+1, hides `voter_ids` for anonymous polls, computes `my_option_ids` per viewer).
#[expect(
    clippy::too_many_lines,
    reason = "batched 4-query loader avoids N+1 while enforcing anonymity and per-viewer votes"
)]
pub(crate) async fn load_polls_for_messages(
    pool: &PgPool,
    message_ids: &[i64],
    viewer_id: UserId,
) -> DomainResult<BTreeMap<i64, PollRecord>> {
    if message_ids.is_empty() {
        return Ok(BTreeMap::new());
    }

    let poll_rows = sqlx::query(
        r"
        SELECT id, message_id, is_anonymous, allows_multiple_answers, closes_at
        FROM polls
        WHERE message_id = ANY($1)
        ",
    )
    .bind(message_ids)
    .fetch_all(pool)
    .await
    .map_err(map_db_err)?;

    if poll_rows.is_empty() {
        return Ok(BTreeMap::new());
    }

    let mut poll_ids = Vec::with_capacity(poll_rows.len());
    let mut public_poll_ids = Vec::new();
    let mut msg_by_poll = BTreeMap::new();
    let mut records = BTreeMap::new();

    for row in poll_rows {
        let pid: i64 = row.try_get("id").map_err(map_db_err)?;
        let mid: i64 = row.try_get("message_id").map_err(map_db_err)?;
        let is_anonymous: bool = row.try_get("is_anonymous").map_err(map_db_err)?;
        let allows_multiple_answers: bool =
            row.try_get("allows_multiple_answers").map_err(map_db_err)?;
        let closes_at: Option<DateTime<Utc>> = row.try_get("closes_at").map_err(map_db_err)?;
        poll_ids.push(pid);
        if !is_anonymous {
            public_poll_ids.push(pid);
        }
        msg_by_poll.insert(pid, mid);
        records.insert(
            pid,
            PollRecord {
                id: PollId(pid),
                is_anonymous,
                allows_multiple_answers,
                closes_at,
                total_votes: 0,
                options: Vec::new(),
                my_option_ids: Vec::new(),
            },
        );
    }

    let opt_rows = sqlx::query(
        r"
        SELECT
            po.id, po.poll_id, po.option_text, po.position,
            count(pv.user_id)::bigint AS votes_count
        FROM poll_options po
        LEFT JOIN poll_votes pv ON pv.option_id = po.id
        WHERE po.poll_id = ANY($1)
        GROUP BY po.id
        ORDER BY po.poll_id ASC, po.position ASC, po.id ASC
        ",
    )
    .bind(&poll_ids)
    .fetch_all(pool)
    .await
    .map_err(map_db_err)?;

    let my_rows = sqlx::query(
        "SELECT poll_id, option_id FROM poll_votes WHERE poll_id = ANY($1) AND user_id = $2",
    )
    .bind(&poll_ids)
    .bind(viewer_id.get())
    .fetch_all(pool)
    .await
    .map_err(map_db_err)?;
    for row in my_rows {
        let pid: i64 = row.try_get("poll_id").map_err(map_db_err)?;
        let oid: i64 = row.try_get("option_id").map_err(map_db_err)?;
        if let Some(rec) = records.get_mut(&pid) {
            rec.my_option_ids.push(PollOptionId(oid));
        }
    }

    let mut voters_by_option: BTreeMap<i64, Vec<UserId>> = BTreeMap::new();
    let mut vote_records_by_option: BTreeMap<i64, Vec<PollVoterRecord>> = BTreeMap::new();
    if !public_poll_ids.is_empty() {
        let vote_rows = sqlx::query(
            "SELECT option_id, user_id, voted_at FROM poll_votes WHERE poll_id = ANY($1) ORDER BY voted_at ASC",
        )
        .bind(&public_poll_ids)
        .fetch_all(pool)
        .await
        .map_err(map_db_err)?;
        for row in vote_rows {
            let oid: i64 = row.try_get("option_id").map_err(map_db_err)?;
            let uid = UserId(row.try_get("user_id").map_err(map_db_err)?);
            let voted_at: DateTime<Utc> = row.try_get("voted_at").map_err(map_db_err)?;
            voters_by_option.entry(oid).or_default().push(uid);
            vote_records_by_option
                .entry(oid)
                .or_default()
                .push(PollVoterRecord {
                    user_id: uid,
                    voted_at,
                });
        }
    }

    for row in opt_rows {
        let oid: i64 = row.try_get("id").map_err(map_db_err)?;
        let pid: i64 = row.try_get("poll_id").map_err(map_db_err)?;
        let count =
            u64::try_from(row.try_get::<i64, _>("votes_count").map_err(map_db_err)?).unwrap_or(0);
        if let Some(rec) = records.get_mut(&pid) {
            rec.total_votes = rec.total_votes.saturating_add(count);
            rec.options.push(PollOptionRecord {
                id: PollOptionId(oid),
                text: row.try_get("option_text").map_err(map_db_err)?,
                position: u32::try_from(row.try_get::<i32, _>("position").map_err(map_db_err)?)
                    .unwrap_or(0),
                votes_count: count,
                voter_ids: voters_by_option.remove(&oid).unwrap_or_default(),
                votes: vote_records_by_option.remove(&oid).unwrap_or_default(),
            });
        }
    }

    let mut by_message = BTreeMap::new();
    for (pid, rec) in records {
        if let Some(mid) = msg_by_poll.get(&pid) {
            by_message.insert(*mid, rec);
        }
    }
    Ok(by_message)
}

#[derive(Debug, Clone)]
pub struct PgPollRepository {
    pool: PgPool,
}

impl PgPollRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn load_poll_in_tx(
        tx: &mut Transaction<'_, Postgres>,
        poll_id: PollId,
        viewer_id: UserId,
    ) -> DomainResult<Option<PollRecord>> {
        let poll_row = sqlx::query(
            "SELECT id, is_anonymous, allows_multiple_answers, closes_at FROM polls WHERE id = $1",
        )
        .bind(poll_id.get())
        .fetch_optional(&mut **tx)
        .await
        .map_err(map_db_err)?;

        let Some(poll_row) = poll_row else {
            return Ok(None);
        };
        let is_anonymous: bool = poll_row.try_get("is_anonymous").map_err(map_db_err)?;
        let allows_multiple_answers: bool = poll_row
            .try_get("allows_multiple_answers")
            .map_err(map_db_err)?;
        let closes_at: Option<DateTime<Utc>> = poll_row.try_get("closes_at").map_err(map_db_err)?;

        let opt_rows = sqlx::query(
            r"
            SELECT
                po.id,
                po.option_text,
                po.position,
                count(pv.user_id)::bigint AS votes_count
            FROM poll_options po
            LEFT JOIN poll_votes pv ON pv.option_id = po.id
            WHERE po.poll_id = $1
            GROUP BY po.id
            ORDER BY po.position ASC, po.id ASC
            ",
        )
        .bind(poll_id.get())
        .fetch_all(&mut **tx)
        .await
        .map_err(map_db_err)?;

        let my_ids: Vec<i64> = sqlx::query_scalar(
            "SELECT option_id FROM poll_votes WHERE poll_id = $1 AND user_id = $2",
        )
        .bind(poll_id.get())
        .bind(viewer_id.get())
        .fetch_all(&mut **tx)
        .await
        .map_err(map_db_err)?;
        let my_option_ids = my_ids.into_iter().map(PollOptionId).collect();

        // Only query individual voters when the poll is explicitly non-anonymous.
        let mut voters_by_option: BTreeMap<i64, Vec<UserId>> = BTreeMap::new();
        let mut vote_records_by_option: BTreeMap<i64, Vec<PollVoterRecord>> = BTreeMap::new();
        if !is_anonymous {
            let vote_rows = sqlx::query(
                "SELECT option_id, user_id, voted_at FROM poll_votes WHERE poll_id = $1 ORDER BY voted_at ASC",
            )
            .bind(poll_id.get())
            .fetch_all(&mut **tx)
            .await
            .map_err(map_db_err)?;
            for row in vote_rows {
                let opt_id: i64 = row.try_get("option_id").map_err(map_db_err)?;
                let uid = UserId(row.try_get("user_id").map_err(map_db_err)?);
                let voted_at: DateTime<Utc> = row.try_get("voted_at").map_err(map_db_err)?;
                voters_by_option.entry(opt_id).or_default().push(uid);
                vote_records_by_option
                    .entry(opt_id)
                    .or_default()
                    .push(PollVoterRecord {
                        user_id: uid,
                        voted_at,
                    });
            }
        }

        let mut total_votes = 0_u64;
        let mut options = Vec::with_capacity(opt_rows.len());
        for row in opt_rows {
            let raw_id: i64 = row.try_get("id").map_err(map_db_err)?;
            let count = u64::try_from(row.try_get::<i64, _>("votes_count").map_err(map_db_err)?)
                .unwrap_or(0);
            total_votes = total_votes.saturating_add(count);
            options.push(PollOptionRecord {
                id: PollOptionId(raw_id),
                text: row.try_get("option_text").map_err(map_db_err)?,
                position: u32::try_from(row.try_get::<i32, _>("position").map_err(map_db_err)?)
                    .unwrap_or(0),
                votes_count: count,
                voter_ids: voters_by_option.remove(&raw_id).unwrap_or_default(),
                votes: vote_records_by_option.remove(&raw_id).unwrap_or_default(),
            });
        }

        Ok(Some(PollRecord {
            id: poll_id,
            is_anonymous,
            allows_multiple_answers,
            closes_at,
            total_votes,
            options,
            my_option_ids,
        }))
    }
}

impl PollRepository for PgPollRepository {
    async fn create_poll(
        &self,
        chat_id: ChatId,
        sender_id: UserId,
        question: &str,
        options: &[String],
        is_anonymous: bool,
        allows_multiple_answers: bool,
        closes_at: Option<DateTime<Utc>>,
    ) -> DomainResult<(MessageId, PollRecord)> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        let msg_row = sqlx::query(
            "INSERT INTO messages (chat_id, kind, sender_id, content) \
             VALUES ($1, 'user', $2, $3) RETURNING id, created_at",
        )
        .bind(chat_id.get())
        .bind(sender_id.get())
        .bind(question)
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;
        let message_id = MessageId(msg_row.try_get("id").map_err(map_db_err)?);
        let created_at: DateTime<Utc> = msg_row.try_get("created_at").map_err(map_db_err)?;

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
        .bind(chat_id.get())
        .bind(message_id.get())
        .bind(created_at)
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?;

        let poll_id = PollId(
            sqlx::query_scalar(
                "INSERT INTO polls (message_id, is_anonymous, allows_multiple_answers, closes_at) \
                 VALUES ($1, $2, $3, $4) RETURNING id",
            )
            .bind(message_id.get())
            .bind(is_anonymous)
            .bind(allows_multiple_answers)
            .bind(closes_at)
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?,
        );

        for (pos, text) in options.iter().enumerate() {
            let pos_i32 = i32::try_from(pos).unwrap_or(0);
            sqlx::query(
                "INSERT INTO poll_options (poll_id, option_text, position) VALUES ($1, $2, $3)",
            )
            .bind(poll_id.get())
            .bind(text)
            .bind(pos_i32)
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;
        }

        let record = Self::load_poll_in_tx(&mut tx, poll_id, sender_id)
            .await?
            .ok_or_else(|| DomainError::internal("created poll disappeared"))?;
        tx.commit().await.map_err(map_db_err)?;
        Ok((message_id, record))
    }

    async fn get_poll_location(
        &self,
        poll_id: PollId,
    ) -> DomainResult<Option<(ChatId, MessageId)>> {
        let row = sqlx::query(
            r"
            SELECT m.chat_id, m.id AS message_id
            FROM polls p
            JOIN messages m ON m.id = p.message_id
            WHERE p.id = $1 AND m.is_deleted = false
            ",
        )
        .bind(poll_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;

        let Some(row) = row else {
            return Ok(None);
        };
        Ok(Some((
            ChatId(row.try_get("chat_id").map_err(map_db_err)?),
            MessageId(row.try_get("message_id").map_err(map_db_err)?),
        )))
    }

    async fn get_poll(
        &self,
        poll_id: PollId,
        viewer_id: UserId,
    ) -> DomainResult<Option<PollRecord>> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let record = Self::load_poll_in_tx(&mut tx, poll_id, viewer_id).await?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(record)
    }

    async fn vote_atomic(
        &self,
        poll_id: PollId,
        voter_id: UserId,
        option_ids: &[PollOptionId],
    ) -> DomainResult<PollRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;

        let poll_row = sqlx::query(
            "SELECT allows_multiple_answers, closes_at FROM polls WHERE id = $1 FOR UPDATE",
        )
        .bind(poll_id.get())
        .fetch_optional(&mut *tx)
        .await
        .map_err(map_db_err)?
        .ok_or_else(|| DomainError::not_found("poll not found"))?;

        let allows_multiple: bool = poll_row
            .try_get("allows_multiple_answers")
            .map_err(map_db_err)?;
        let closes_at: Option<DateTime<Utc>> = poll_row.try_get("closes_at").map_err(map_db_err)?;
        let is_closed = closes_at.is_some_and(|ts| ts <= Utc::now());

        let valid_raw: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM poll_options WHERE poll_id = $1")
                .bind(poll_id.get())
                .fetch_all(&mut *tx)
                .await
                .map_err(map_db_err)?;
        let valid_set: BTreeSet<PollOptionId> = valid_raw.into_iter().map(PollOptionId).collect();

        let validated = validate_poll_vote(is_closed, allows_multiple, &valid_set, option_ids)?;

        let existing_count: i64 = sqlx::query_scalar(
            "SELECT count(*)::bigint FROM poll_votes WHERE poll_id = $1 AND user_id = $2",
        )
        .bind(poll_id.get())
        .bind(voter_id.get())
        .fetch_one(&mut *tx)
        .await
        .map_err(map_db_err)?;
        if existing_count > 0 {
            return Err(DomainError::conflict(
                "already voted; retract your vote first",
            ));
        }

        for opt_id in validated {
            sqlx::query("INSERT INTO poll_votes (poll_id, option_id, user_id) VALUES ($1, $2, $3)")
                .bind(poll_id.get())
                .bind(opt_id.get())
                .bind(voter_id.get())
                .execute(&mut *tx)
                .await
                .map_err(map_db_err)?;
        }

        let updated = Self::load_poll_in_tx(&mut tx, poll_id, voter_id)
            .await?
            .ok_or_else(|| DomainError::internal("poll disappeared after vote"))?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(updated)
    }

    async fn retract_vote_atomic(
        &self,
        poll_id: PollId,
        voter_id: UserId,
    ) -> DomainResult<PollRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let poll_row = sqlx::query("SELECT closes_at FROM polls WHERE id = $1 FOR UPDATE")
            .bind(poll_id.get())
            .fetch_optional(&mut *tx)
            .await
            .map_err(map_db_err)?
            .ok_or_else(|| DomainError::not_found("poll not found"))?;
        let closes_at: Option<DateTime<Utc>> = poll_row.try_get("closes_at").map_err(map_db_err)?;
        if closes_at.is_some_and(|ts| ts <= Utc::now()) {
            return Err(DomainError::conflict("poll is already closed"));
        }

        sqlx::query("DELETE FROM poll_votes WHERE poll_id = $1 AND user_id = $2")
            .bind(poll_id.get())
            .bind(voter_id.get())
            .execute(&mut *tx)
            .await
            .map_err(map_db_err)?;

        let updated = Self::load_poll_in_tx(&mut tx, poll_id, voter_id)
            .await?
            .ok_or_else(|| DomainError::internal("poll disappeared after retract"))?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(updated)
    }

    async fn close_poll(&self, poll_id: PollId, actor_id: UserId) -> DomainResult<PollRecord> {
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let affected = sqlx::query(
            "UPDATE polls SET closes_at = COALESCE(LEAST(closes_at, now()), now()) WHERE id = $1",
        )
        .bind(poll_id.get())
        .execute(&mut *tx)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        if affected == 0 {
            return Err(DomainError::not_found("poll not found"));
        }

        let updated = Self::load_poll_in_tx(&mut tx, poll_id, actor_id)
            .await?
            .ok_or_else(|| DomainError::internal("poll disappeared after close"))?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(updated)
    }
}
