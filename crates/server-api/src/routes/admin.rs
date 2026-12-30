//! Administrator-only user management routes (`/api/v1/admin/users`).

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post, put};
use messenger_domain::error::DomainError;
use messenger_domain::ids::{DepartmentId, UserId};
use messenger_domain::permissions::Actor;
use messenger_protocol::ids::{DepartmentId as ProtoDeptId, UserId as ProtoUserId};
use messenger_protocol::user::{
    AdminCreateUserRequest, AdminResetPasswordRequest, AdminSetRoleRequest, AdminUpdateUserRequest,
    AuditLogEntryDto, AuditLogPageDto, UserSummaryDto,
};
use messenger_server_app::admin::CreateUserInput;
use messenger_server_app::ports::PresenceStore as _;
use serde::Deserialize;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::to_user_summary;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", post(create_user))
        .route("/{user_id}", patch(update_user))
        .route("/{user_id}/ban", post(ban_user))
        .route("/{user_id}/unban", post(unban_user))
        .route("/{user_id}/role", put(set_role))
        .route("/{user_id}/reset-password", post(reset_password))
}

pub fn audit_router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_audit_logs))
        .route("/export", get(export_audit_logs))
}

#[derive(Debug, Deserialize)]
struct AuditLogExportQuery {
    #[serde(default = "default_export_format")]
    format: String,
    target_type: Option<String>,
    action: Option<String>,
    actor_id: Option<i64>,
    department_id: Option<i64>,
    target_id: Option<i64>,
    date_from: Option<chrono::NaiveDate>,
    date_to: Option<chrono::NaiveDate>,
    query: Option<String>,
    limit: Option<i64>,
}

fn default_export_format() -> String {
    "csv".to_owned()
}

fn escape_csv_cell(raw: &str, guard_formula: bool) -> String {
    let needs_prefix = guard_formula
        && raw
            .chars()
            .next()
            .is_some_and(|ch| matches!(ch, '=' | '+' | '-' | '@' | '\t' | '\r'));
    let normalized = if needs_prefix {
        format!("'{raw}")
    } else {
        raw.to_owned()
    };
    if normalized.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", normalized.replace('"', "\"\""))
    } else {
        normalized
    }
}

fn format_audit_logs_csv(items: &[AuditLogEntryDto]) -> Vec<u8> {
    use std::fmt::Write as _;

    // Prefix UTF-8 BOM so Windows Excel opens Cyrillic text cleanly.
    let mut out = String::from(
        "\u{FEFF}id,created_at,actor_id,actor_username,action,target_type,target_id,department_id,summary\r\n",
    );
    for item in items {
        let actor_id = item.actor_id.map_or_else(String::new, |id| id.to_string());
        let actor_name = escape_csv_cell(item.actor_username.as_deref().unwrap_or(""), true);
        let action = escape_csv_cell(&item.action, true);
        let target_type = escape_csv_cell(&item.target_type, true);
        let target_id = item.target_id.map_or_else(String::new, |id| id.to_string());
        let dept_id = item
            .department_id
            .map_or_else(String::new, |id| id.to_string());
        let summary = escape_csv_cell(&item.summary, true);
        let _ = write!(
            out,
            "{},{},{},{},{},{},{},{},{}\r\n",
            item.id,
            item.created_at.to_rfc3339(),
            actor_id,
            actor_name,
            action,
            target_type,
            target_id,
            dept_id,
            summary
        );
    }
    out.into_bytes()
}

async fn export_audit_logs(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Query(query): Query<AuditLogExportQuery>,
) -> Result<axum::response::Response, ApiError> {
    use axum::http::header;
    use axum::response::IntoResponse as _;

    if !claims.roles.is_admin {
        return Err(ApiError::from(DomainError::Forbidden(
            "admin access required".to_owned(),
        )));
    }
    let fmt = query.format.trim().to_ascii_lowercase();
    if fmt != "csv" && fmt != "json" {
        return Err(ApiError::from(DomainError::validation(
            "export format must be 'csv' or 'json'",
        )));
    }
    let target_type = query
        .target_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let action_filter = query
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let text_query = query
        .query
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let filter_params = messenger_server_infra::audit_repo::AuditLogFilterParams {
        target_type,
        action: action_filter,
        actor_id: query.actor_id,
        department_id: query.department_id,
        target_id: query.target_id,
        date_from: query.date_from,
        date_to: query.date_to,
        query: text_query,
    };
    let records = state
        .audit_repo
        .list_for_export_filtered(&filter_params, query.limit.unwrap_or(5_000))
        .await?;
    let items: Vec<AuditLogEntryDto> = records
        .into_iter()
        .map(|r| AuditLogEntryDto {
            id: r.id,
            actor_id: r.actor_id.map(|u| ProtoUserId(u.0)),
            actor_username: r.actor_username,
            action: r.action,
            target_type: r.target_type,
            target_id: r.target_id,
            department_id: r.department_id.map(|d| ProtoDeptId(d.0)),
            summary: r.summary,
            created_at: r.created_at,
        })
        .collect();

    tracing::info!(
        actor_id = %claims.user_id,
        format = %fmt,
        target_type = ?target_type,
        action = ?action_filter,
        department_id = ?query.department_id,
        row_count = items.len(),
        "exported admin audit logs"
    );

    let stamp = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let (content_type, body, ext) = if fmt == "json" {
        let json = serde_json::to_vec_pretty(&items)
            .map_err(|_| ApiError::from(DomainError::internal("failed to serialize audit logs")))?;
        ("application/json; charset=utf-8", json, "json")
    } else {
        (
            "text/csv; charset=utf-8",
            format_audit_logs_csv(&items),
            "csv",
        )
    };
    let disposition = format!("attachment; filename=\"audit-logs-{stamp}.{ext}\"");
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, content_type.to_owned()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "no-store".to_owned()),
        ],
        body,
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
struct AuditLogQuery {
    target_type: Option<String>,
    action: Option<String>,
    actor_id: Option<i64>,
    department_id: Option<i64>,
    target_id: Option<i64>,
    date_from: Option<chrono::NaiveDate>,
    date_to: Option<chrono::NaiveDate>,
    query: Option<String>,
    before_id: Option<i64>,
    limit: Option<i64>,
}

async fn list_audit_logs(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Query(query): Query<AuditLogQuery>,
) -> Result<Json<AuditLogPageDto>, ApiError> {
    if !claims.roles.is_admin {
        return Err(ApiError::from(DomainError::Forbidden(
            "admin access required".to_owned(),
        )));
    }
    let target_type = query
        .target_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let action_filter = query
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let text_query = query
        .query
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let filter_params = messenger_server_infra::audit_repo::AuditLogFilterParams {
        target_type,
        action: action_filter,
        actor_id: query.actor_id,
        department_id: query.department_id,
        target_id: query.target_id,
        date_from: query.date_from,
        date_to: query.date_to,
        query: text_query,
    };
    let (records, has_more) = state
        .audit_repo
        .list_filtered(&filter_params, query.before_id, query.limit.unwrap_or(50))
        .await?;
    let next_before_id = if has_more {
        records.last().map(|r| r.id)
    } else {
        None
    };
    let items = records
        .into_iter()
        .map(|r| AuditLogEntryDto {
            id: r.id,
            actor_id: r.actor_id.map(|u| ProtoUserId(u.0)),
            actor_username: r.actor_username,
            action: r.action,
            target_type: r.target_type,
            target_id: r.target_id,
            department_id: r.department_id.map(|d| ProtoDeptId(d.0)),
            summary: r.summary,
            created_at: r.created_at,
        })
        .collect();
    Ok(Json(AuditLogPageDto {
        items,
        next_before_id,
        has_more,
    }))
}

fn actor_from_claims(claims: &messenger_server_app::ports::AccessTokenClaims) -> Actor {
    Actor {
        user_id: claims.user_id,
        is_admin: claims.roles.is_admin,
        headed_department_ids: Vec::new(),
    }
}

async fn create_user(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Json(req): Json<AdminCreateUserRequest>,
) -> Result<(StatusCode, Json<UserSummaryDto>), ApiError> {
    let actor = actor_from_claims(&claims);
    let profile = state
        .admin_users
        .create_user(
            &actor,
            CreateUserInput {
                username: &req.username,
                password: &req.password,
                surname: req.surname.as_deref(),
                name: req.name.as_deref(),
                midname: req.midname.as_deref(),
                department_id: req.department_id.map(|d| DepartmentId(d.get())),
                is_admin: req.is_admin,
            },
        )
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "user.create",
            "user",
            Some(profile.id.0),
            profile.department_id.map(|d| d.0),
            &format!("Создан пользователь @{}", profile.username),
        )
        .await;
    Ok((StatusCode::CREATED, Json(to_user_summary(profile, false))))
}

async fn ban_user(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(user_id): Path<i64>,
) -> Result<Json<UserSummaryDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let profile = state
        .admin_users
        .set_banned(&actor, UserId(user_id), true)
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "user.ban",
            "user",
            Some(profile.id.0),
            profile.department_id.map(|d| d.0),
            &format!("Заблокирован пользователь @{}", profile.username),
        )
        .await;
    let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
    Ok(Json(to_user_summary(profile, is_online)))
}

async fn unban_user(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(user_id): Path<i64>,
) -> Result<Json<UserSummaryDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let profile = state
        .admin_users
        .set_banned(&actor, UserId(user_id), false)
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "user.unban",
            "user",
            Some(profile.id.0),
            profile.department_id.map(|d| d.0),
            &format!("Разблокирован пользователь @{}", profile.username),
        )
        .await;
    let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
    Ok(Json(to_user_summary(profile, is_online)))
}

async fn set_role(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(user_id): Path<i64>,
    Json(req): Json<AdminSetRoleRequest>,
) -> Result<Json<UserSummaryDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let profile = state
        .admin_users
        .set_admin(&actor, UserId(user_id), req.is_admin)
        .await?;
    let role_text = if req.is_admin {
        "назначен администратором"
    } else {
        "сняты права администратора"
    };
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "user.role",
            "user",
            Some(profile.id.0),
            profile.department_id.map(|d| d.0),
            &format!("Пользователь @{}: {role_text}", profile.username),
        )
        .await;
    let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
    Ok(Json(to_user_summary(profile, is_online)))
}

async fn reset_password(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(user_id): Path<i64>,
    Json(req): Json<AdminResetPasswordRequest>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .admin_users
        .reset_password(&actor, UserId(user_id), &req.new_password)
        .await?;
    let target_dept_id = state
        .users
        .get_user(UserId(user_id))
        .await
        .ok()
        .and_then(|u| u.department_id.map(|d| d.0));
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "user.reset_password",
            "user",
            Some(user_id),
            target_dept_id,
            &format!("Сброшен пароль пользователя #{user_id}"),
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn update_user(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(user_id): Path<i64>,
    Json(req): Json<AdminUpdateUserRequest>,
) -> Result<Json<UserSummaryDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let prev_dept_id = state
        .users
        .get_user(UserId(user_id))
        .await
        .ok()
        .and_then(|u| u.department_id);
    let profile = state
        .admin_users
        .update_user(
            &actor,
            UserId(user_id),
            req.surname.as_deref(),
            req.name.as_deref(),
            req.midname.as_deref(),
            req.department_id
                .map(|opt| opt.map(|d| DepartmentId(d.get()))),
        )
        .await?;
    // Preserve previous department if user was unassigned so historical queries still match.
    let audit_dept_id = profile.department_id.or(prev_dept_id).map(|d| d.0);
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "user.update",
            "user",
            Some(profile.id.0),
            audit_dept_id,
            &format!("Обновлены данные пользователя @{}", profile.username),
        )
        .await;
    let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
    Ok(Json(to_user_summary(profile, is_online)))
}
