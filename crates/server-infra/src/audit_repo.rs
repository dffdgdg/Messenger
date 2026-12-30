//! PostgreSQL repository for administrative audit logs (`admin_audit_logs`) with
//! multi-facet filtering by category, action (exact or prefix), actor, department,
//! target ID, date range, and escaped text search.

use chrono::{DateTime, NaiveDate, Utc};
use messenger_domain::error::DomainError;
use messenger_domain::ids::{DepartmentId, UserId};
use sqlx::postgres::PgRow;
use sqlx::{PgPool, Row as _};

use crate::db_types::map_db_err;

#[derive(Debug, Clone)]
pub struct AuditLogRecord {
    pub id: i64,
    pub actor_id: Option<UserId>,
    pub actor_username: Option<String>,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<i64>,
    pub department_id: Option<DepartmentId>,
    pub summary: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default)]
pub struct AuditLogFilterParams<'a> {
    pub target_type: Option<&'a str>,
    pub action: Option<&'a str>,
    pub actor_id: Option<i64>,
    pub department_id: Option<i64>,
    pub target_id: Option<i64>,
    pub date_from: Option<NaiveDate>,
    pub date_to: Option<NaiveDate>,
    pub query: Option<&'a str>,
}

fn escape_like_pattern(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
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

fn decode_row(r: &PgRow) -> AuditLogRecord {
    AuditLogRecord {
        id: r.get("id"),
        actor_id: r.get::<Option<i64>, _>("actor_id").map(UserId),
        actor_username: r.get("actor_username"),
        action: r.get("action"),
        target_type: r.get("target_type"),
        target_id: r.get("target_id"),
        department_id: r.get::<Option<i64>, _>("department_id").map(DepartmentId),
        summary: r.get("summary"),
        created_at: r.get("created_at"),
    }
}

const FILTERED_WHERE_SQL: &str = "\
    WHERE ($1::text IS NULL OR l.target_type = $1) \
      AND ($2::text IS NULL OR l.action = $2 OR (right($2, 1) = '.' AND l.action LIKE ($2 || '%'))) \
      AND ($3::bigint IS NULL OR l.actor_id = $3) \
      AND ($4::bigint IS NULL OR ( \
            l.department_id = $4 \
            OR (l.target_type = 'department' AND l.target_id = $4) \
            OR (l.target_type = 'user' AND EXISTS ( \
                SELECT 1 FROM users tu WHERE tu.id = l.target_id AND tu.department_id = $4 \
            )) \
            OR (l.target_type = 'kanban_card' AND EXISTS ( \
                SELECT 1 FROM kanban_cards kc WHERE kc.id = l.target_id AND kc.department_id = $4 \
            )) \
            OR u.department_id = $4 \
      )) \
      AND ($5::bigint IS NULL OR l.target_id = $5) \
      AND ($6::date IS NULL OR l.created_at >= ($6::date)::timestamptz) \
      AND ($7::date IS NULL OR l.created_at < (($7::date + 1))::timestamptz) \
      AND ($8::text IS NULL OR ( \
            l.summary ILIKE $8 ESCAPE '\\' \
            OR l.action ILIKE $8 ESCAPE '\\' \
            OR COALESCE(u.username, '') ILIKE $8 ESCAPE '\\' \
      ))";

#[derive(Debug, Clone)]
pub struct PgAuditLogRepo {
    pool: PgPool,
}

impl PgAuditLogRepo {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Inserts an audit entry, logging a warning instead of failing the already-committed mutation.
    pub async fn record_best_effort(
        &self,
        actor_id: UserId,
        action: &str,
        target_type: &str,
        target_id: Option<i64>,
        summary: &str,
    ) {
        self.record_in_department_best_effort(
            actor_id,
            action,
            target_type,
            target_id,
            None,
            summary,
        )
        .await;
    }

    /// Inserts an audit entry tagged with an explicit `department_id` for accurate department filtering.
    pub async fn record_in_department_best_effort(
        &self,
        actor_id: UserId,
        action: &str,
        target_type: &str,
        target_id: Option<i64>,
        department_id: Option<i64>,
        summary: &str,
    ) {
        let res = sqlx::query(
            "INSERT INTO admin_audit_logs (actor_id, action, target_type, target_id, department_id, summary) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(actor_id.0)
        .bind(action)
        .bind(target_type)
        .bind(target_id)
        .bind(department_id)
        .bind(summary)
        .execute(&self.pool)
        .await;
        if let Err(err) = res {
            tracing::warn!(
                error = %err,
                action,
                target_type,
                target_id,
                department_id,
                "failed to record audit log"
            );
        }
    }

    /// Lists newest-first audit entries matching all active filters with keyset cursor.
    pub async fn list_filtered(
        &self,
        filter: &AuditLogFilterParams<'_>,
        before_id: Option<i64>,
        limit: i64,
    ) -> Result<(Vec<AuditLogRecord>, bool), DomainError> {
        let clamped = limit.clamp(1, 100);
        let fetch_limit = clamped + 1;
        let like_pattern = filter
            .query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(escape_like_pattern);

        let sql = format!(
            "SELECT l.id, l.actor_id, u.username AS actor_username, l.action, \
                    l.target_type, l.target_id, l.department_id, l.summary, l.created_at \
             FROM admin_audit_logs l \
             LEFT JOIN users u ON u.id = l.actor_id \
             {FILTERED_WHERE_SQL} \
               AND ($9::bigint IS NULL OR l.id < $9) \
             ORDER BY l.id DESC \
             LIMIT $10"
        );
        let rows = sqlx::query(&sql)
            .bind(filter.target_type)
            .bind(filter.action)
            .bind(filter.actor_id)
            .bind(filter.department_id)
            .bind(filter.target_id)
            .bind(filter.date_from)
            .bind(filter.date_to)
            .bind(like_pattern.as_deref())
            .bind(before_id)
            .bind(fetch_limit)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;

        let has_more = i64::try_from(rows.len()).unwrap_or(i64::MAX) > clamped;
        let take_n = usize::try_from(clamped).unwrap_or(50);
        let items = rows.iter().take(take_n).map(decode_row).collect();
        Ok((items, has_more))
    }

    /// Exports newest-first filtered audit entries up to `limit` (clamped to `1..=10_000`).
    pub async fn list_for_export_filtered(
        &self,
        filter: &AuditLogFilterParams<'_>,
        limit: i64,
    ) -> Result<Vec<AuditLogRecord>, DomainError> {
        let clamped = limit.clamp(1, 10_000);
        let like_pattern = filter
            .query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(escape_like_pattern);

        let sql = format!(
            "SELECT l.id, l.actor_id, u.username AS actor_username, l.action, \
                    l.target_type, l.target_id, l.department_id, l.summary, l.created_at \
             FROM admin_audit_logs l \
             LEFT JOIN users u ON u.id = l.actor_id \
             {FILTERED_WHERE_SQL} \
             ORDER BY l.id DESC \
             LIMIT $9"
        );
        let rows = sqlx::query(&sql)
            .bind(filter.target_type)
            .bind(filter.action)
            .bind(filter.actor_id)
            .bind(filter.department_id)
            .bind(filter.target_id)
            .bind(filter.date_from)
            .bind(filter.date_to)
            .bind(like_pattern.as_deref())
            .bind(clamped)
            .fetch_all(&self.pool)
            .await
            .map_err(map_db_err)?;

        Ok(rows.iter().map(decode_row).collect())
    }
}
