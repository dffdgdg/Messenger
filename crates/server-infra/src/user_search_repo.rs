//! PostgreSQL (`sqlx`) user directory, status, settings, and FTS/`pg_trgm` search repositories.

use chrono::{DateTime, Utc};
use messenger_domain::enums::UserStatusType;
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, DepartmentId, MessageId, UserId};
use messenger_server_app::ports::{
    MessageRecord, SearchContentKind, SearchFilterParams, SearchPageRecord, SearchRepository,
    UserDirectoryRepository, UserProfile, UserRoles, UserSettingsRecord,
};
use sqlx::{PgPool, Row as _};

use crate::db_types::{
    DbMessageKind, DbSystemEventType, DbUserStatusType, map_db_err, try_decode_preview,
};
use crate::file_repo::load_files_for_messages;
use crate::poll_repo::load_polls_for_messages;
use crate::voice_repo::load_voices_for_messages;

fn status_to_db(status: UserStatusType) -> DbUserStatusType {
    match status {
        UserStatusType::Online => DbUserStatusType::Online,
        UserStatusType::Away => DbUserStatusType::Away,
        UserStatusType::Busy => DbUserStatusType::Busy,
        UserStatusType::DoNotDisturb => DbUserStatusType::DoNotDisturb,
    }
}

fn escape_like_pattern(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    out.push('%');
    for ch in raw.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

fn row_to_profile(row: &sqlx::postgres::PgRow) -> Result<UserProfile, sqlx::Error> {
    let status: DbUserStatusType = row.try_get("status_type")?;
    let dept_id: Option<i64> = row.try_get("department_id")?;
    Ok(UserProfile {
        id: UserId(row.try_get("id")?),
        username: row.try_get("username")?,
        surname: row.try_get("surname")?,
        name: row.try_get("name")?,
        midname: row.try_get("midname")?,
        department_id: dept_id.map(DepartmentId),
        avatar_key: row.try_get("avatar_key")?,
        status_type: status.into(),
        status_expires_at: row.try_get("status_expires_at")?,
        last_online_at: row.try_get("last_online_at")?,
        is_banned: row.try_get("is_banned")?,
        role_version: row.try_get("role_version")?,
        roles: UserRoles {
            is_admin: row.try_get("is_admin")?,
            is_department_head: row.try_get("is_department_head")?,
        },
    })
}

const USER_SELECT: &str = r"
SELECT
    u.id, u.username, u.surname, u.name, u.midname, u.department_id,
    u.avatar_key,
    CASE
        WHEN EXISTS (SELECT 1 FROM departments ad WHERE ad.is_admin_department = true)
        THEN COALESCE(
            (SELECT ad.is_admin_department FROM departments ad WHERE ad.id = u.department_id),
            false
        )
        ELSE u.is_admin
    END AS is_admin,
    u.is_banned, u.role_version,
    u.status_type, u.status_expires_at, u.last_online_at,
    EXISTS (SELECT 1 FROM departments d WHERE d.head_id = u.id) AS is_department_head
FROM users u
";

#[derive(Debug, Clone)]
pub struct PgUserDirectoryRepository {
    pool: PgPool,
}

impl PgUserDirectoryRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl UserDirectoryRepository for PgUserDirectoryRepository {
    async fn list_users(
        &self,
        limit: u32,
        after_id: Option<UserId>,
    ) -> DomainResult<Vec<UserProfile>> {
        let sql = format!(
            "{USER_SELECT}
             WHERE ($1::bigint IS NULL OR u.id > $1)
             ORDER BY u.id ASC
             LIMIT $2"
        );
        let rows = sqlx::query(&sql)
            .bind(after_id.map(UserId::get))
            .bind(i64::from(limit))
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;

        rows.iter()
            .map(row_to_profile)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)
    }

    async fn get_user(&self, user_id: UserId) -> DomainResult<Option<UserProfile>> {
        let sql = format!("{USER_SELECT} WHERE u.id = $1");
        let row = sqlx::query(&sql)
            .bind(user_id.get())
            .fetch_optional(&self.pool)
            .await
            .map_err(map_db_err)?;
        row.as_ref()
            .map(row_to_profile)
            .transpose()
            .map_err(map_db_err)
    }

    async fn update_profile(
        &self,
        user_id: UserId,
        surname: Option<&str>,
        name: Option<&str>,
        midname: Option<&str>,
    ) -> DomainResult<UserProfile> {
        let affected = sqlx::query(
            r"
            UPDATE users
            SET surname = $2, name = $3, midname = $4
            WHERE id = $1
            ",
        )
        .bind(user_id.get())
        .bind(surname)
        .bind(name)
        .bind(midname)
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        if affected == 0 {
            return Err(DomainError::not_found("user not found"));
        }
        self.get_user(user_id)
            .await?
            .ok_or_else(|| DomainError::not_found("user not found"))
    }

    async fn update_status(
        &self,
        user_id: UserId,
        status_type: UserStatusType,
        expires_at: Option<DateTime<Utc>>,
    ) -> DomainResult<UserProfile> {
        let affected = sqlx::query(
            r"
            UPDATE users
            SET status_type = $2, status_expires_at = $3
            WHERE id = $1
            ",
        )
        .bind(user_id.get())
        .bind(status_to_db(status_type))
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?
        .rows_affected();
        if affected == 0 {
            return Err(DomainError::not_found("user not found"));
        }
        self.get_user(user_id)
            .await?
            .ok_or_else(|| DomainError::not_found("user not found"))
    }

    async fn get_settings(&self, user_id: UserId) -> DomainResult<UserSettingsRecord> {
        let row = sqlx::query(
            "SELECT theme::text AS theme, notifications_enabled FROM user_settings WHERE user_id = $1",
        )
        .bind(user_id.get())
        .fetch_optional(&self.pool)
        .await
        .map_err(map_db_err)?;

        let Some(row) = row else {
            return Ok(UserSettingsRecord {
                theme: "system".to_owned(),
                notifications_enabled: true,
            });
        };
        Ok(UserSettingsRecord {
            theme: row.try_get("theme").map_err(map_db_err)?,
            notifications_enabled: row.try_get("notifications_enabled").map_err(map_db_err)?,
        })
    }

    async fn upsert_settings(
        &self,
        user_id: UserId,
        settings: &UserSettingsRecord,
    ) -> DomainResult<UserSettingsRecord> {
        let valid_theme = match settings.theme.as_str() {
            "light" | "dark" | "system" | "colored" => settings.theme.as_str(),
            _ => return Err(DomainError::validation("invalid theme value")),
        };
        sqlx::query(
            r"
            INSERT INTO user_settings (user_id, theme, notifications_enabled)
            VALUES ($1, $2::ui_theme, $3)
            ON CONFLICT (user_id) DO UPDATE SET
                theme = EXCLUDED.theme,
                notifications_enabled = EXCLUDED.notifications_enabled
            ",
        )
        .bind(user_id.get())
        .bind(valid_theme)
        .bind(settings.notifications_enabled)
        .execute(&self.pool)
        .await
        .map_err(map_db_err)?;

        Ok(settings.clone())
    }

    async fn list_shared_chat_peer_ids(&self, user_id: UserId) -> DomainResult<Vec<UserId>> {
        let ids: Vec<i64> = sqlx::query_scalar(
            r"
            SELECT DISTINCT cm2.user_id
            FROM chat_members cm1
            JOIN chat_members cm2 ON cm1.chat_id = cm2.chat_id
            WHERE cm1.user_id = $1 AND cm2.user_id <> $1
            ",
        )
        .bind(user_id.get())
        .fetch_all(&self.pool)
        .await
        .map_err(map_db_err)?;
        Ok(ids.into_iter().map(UserId).collect())
    }

    async fn expire_statuses(&self) -> DomainResult<Vec<UserId>> {
        // Non-blocking advisory lock prevents duplicate expiry broadcasts across replicas.
        let mut tx = self.pool.begin().await.map_err(map_db_err)?;
        let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(7249103)")
            .fetch_one(&mut *tx)
            .await
            .map_err(map_db_err)?;
        if !acquired {
            return Ok(Vec::new());
        }
        let reset_ids: Vec<i64> = sqlx::query_scalar(
            r"
            UPDATE users
            SET status_type = 'online', status_expires_at = NULL
            WHERE status_expires_at IS NOT NULL AND status_expires_at <= now()
            RETURNING id
            ",
        )
        .fetch_all(&mut *tx)
        .await
        .map_err(map_db_err)?;
        tx.commit().await.map_err(map_db_err)?;
        Ok(reset_ids.into_iter().map(UserId).collect())
    }
}

#[derive(Debug, Clone)]
pub struct PgSearchRepository {
    pool: PgPool,
}

impl PgSearchRepository {
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    async fn decode_search_rows(
        &self,
        rows: &[sqlx::postgres::PgRow],
        take: usize,
        viewer_id: UserId,
    ) -> DomainResult<SearchPageRecord> {
        let has_older = rows.len() > take;
        let mut items = rows
            .iter()
            .take(take)
            .map(row_to_message)
            .collect::<Result<Vec<_>, _>>()
            .map_err(map_db_err)?;
        if !items.is_empty() {
            let ids: Vec<i64> = items.iter().map(|m| m.id.get()).collect();
            let (mut files_map, mut voices_map, mut polls_map) = tokio::try_join!(
                load_files_for_messages(&self.pool, &ids),
                load_voices_for_messages(&self.pool, &ids),
                load_polls_for_messages(&self.pool, &ids, viewer_id),
            )?;
            for msg in &mut items {
                if let Some(files) = files_map.remove(&msg.id.get()) {
                    msg.files = files;
                }
                if let Some(voice) = voices_map.remove(&msg.id.get()) {
                    msg.voice = Some(voice);
                }
                if let Some(poll) = polls_map.remove(&msg.id.get()) {
                    msg.poll = Some(poll);
                }
            }
        }
        let next_before_id = if has_older {
            items.last().map(|m| m.id)
        } else {
            None
        };
        Ok(SearchPageRecord {
            items,
            has_older,
            next_before_id,
        })
    }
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

const SEARCH_SELECT: &str = r"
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

const fn content_kind_sql(kind: SearchContentKind) -> &'static str {
    match kind {
        SearchContentKind::Any => "true",
        SearchContentKind::Text => "(m.content IS NOT NULL AND length(btrim(m.content)) > 0)",
        SearchContentKind::Files => {
            "EXISTS (SELECT 1 FROM message_files mf WHERE mf.message_id = m.id)"
        }
        SearchContentKind::Voice => {
            "EXISTS (SELECT 1 FROM voice_messages vm WHERE vm.message_id = m.id)"
        }
        SearchContentKind::Polls => "EXISTS (SELECT 1 FROM polls p WHERE p.message_id = m.id)",
    }
}

impl SearchRepository for PgSearchRepository {
    async fn search_in_chat(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        query: &str,
        filters: &SearchFilterParams,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<SearchPageRecord> {
        let take = usize::try_from(limit).unwrap_or(20);
        let like_pattern = escape_like_pattern(query);
        let has_query = !query.is_empty();
        let order = if filters.sort_asc { "ASC" } else { "DESC" };
        let content_sql = content_kind_sql(filters.content_type);
        let sql = format!(
            "{SEARCH_SELECT}
             LEFT JOIN users u ON u.id = m.sender_id
             WHERE m.chat_id = $1
               AND m.is_deleted = false
               AND m.kind = 'user'
               AND ($2::timestamptz IS NULL OR m.created_at >= $2)
               AND ($3::bigint IS NULL OR m.id < $3)
               AND ($4::bigint IS NULL OR m.sender_id = $4)
               AND ($5::timestamptz IS NULL OR m.created_at >= $5)
               AND ($6::timestamptz IS NULL OR m.created_at <= $6)
               AND {content_sql}
               AND (
                   NOT $7::bool
                   OR m.search_vector @@ websearch_to_tsquery('russian', $8)
                   OR m.search_vector @@ websearch_to_tsquery('simple', $8)
                   OR m.content ILIKE $9 ESCAPE '\\'
                   OR u.username ILIKE $9 ESCAPE '\\'
                   OR concat_ws(' ', u.surname, u.name, u.midname) ILIKE $9 ESCAPE '\\'
                   OR EXISTS (
                       SELECT 1 FROM message_files mf
                       WHERE mf.message_id = m.id AND mf.file_name ILIKE $9 ESCAPE '\\'
                   )
               )
             ORDER BY m.id {order}
             LIMIT $10"
        );
        let rows = sqlx::query(&sql)
            .bind(chat_id.get())
            .bind(cutoff)
            .bind(before_id.map(MessageId::get))
            .bind(filters.sender_id.map(UserId::get))
            .bind(filters.date_from)
            .bind(filters.date_to)
            .bind(has_query)
            .bind(query)
            .bind(&like_pattern)
            .bind(i64::from(limit) + 1)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;

        self.decode_search_rows(&rows, take, viewer_id).await
    }

    async fn search_global(
        &self,
        user_id: UserId,
        query: &str,
        filters: &SearchFilterParams,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> DomainResult<SearchPageRecord> {
        let take = usize::try_from(limit).unwrap_or(20);
        let like_pattern = escape_like_pattern(query);
        let has_query = !query.is_empty();
        let order = if filters.sort_asc { "ASC" } else { "DESC" };
        let content_sql = content_kind_sql(filters.content_type);
        let sql = format!(
            "{SEARCH_SELECT}
             JOIN chat_members cm ON cm.chat_id = m.chat_id AND cm.user_id = $1
             JOIN chats c ON c.id = m.chat_id
             LEFT JOIN users u ON u.id = m.sender_id
             WHERE m.is_deleted = false
               AND m.kind = 'user'
               AND (c.show_history_for_new_members OR m.created_at >= cm.joined_at)
               AND ($2::bigint IS NULL OR m.id < $2)
               AND ($3::bigint IS NULL OR m.sender_id = $3)
               AND ($4::bigint IS NULL OR m.chat_id = $4)
               AND (NOT $5::bool OR c.type <> 'direct')
               AND ($6::timestamptz IS NULL OR m.created_at >= $6)
               AND ($7::timestamptz IS NULL OR m.created_at <= $7)
               AND {content_sql}
               AND (
                   NOT $8::bool
                   OR m.search_vector @@ websearch_to_tsquery('russian', $9)
                   OR m.search_vector @@ websearch_to_tsquery('simple', $9)
                   OR m.content ILIKE $10 ESCAPE '\\'
                   OR u.username ILIKE $10 ESCAPE '\\'
                   OR concat_ws(' ', u.surname, u.name, u.midname) ILIKE $10 ESCAPE '\\'
                   OR EXISTS (
                       SELECT 1 FROM message_files mf
                       WHERE mf.message_id = m.id AND mf.file_name ILIKE $10 ESCAPE '\\'
                   )
               )
             ORDER BY m.id {order}
             LIMIT $11"
        );
        let rows = sqlx::query(&sql)
            .bind(user_id.get())
            .bind(before_id.map(MessageId::get))
            .bind(filters.sender_id.map(UserId::get))
            .bind(filters.chat_id.map(ChatId::get))
            .bind(filters.group_only)
            .bind(filters.date_from)
            .bind(filters.date_to)
            .bind(has_query)
            .bind(query)
            .bind(&like_pattern)
            .bind(i64::from(limit) + 1)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;

        self.decode_search_rows(&rows, take, user_id).await
    }
}
