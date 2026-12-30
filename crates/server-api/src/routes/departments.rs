use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use messenger_domain::ids::{DepartmentId, UserId};
use messenger_domain::permissions::Actor;
use messenger_protocol::department::{
    AssignDepartmentMemberRequest, CreateDepartmentRequest, DepartmentDto, UpdateDepartmentRequest,
};

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::to_department_dto;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_departments).post(create_department))
        .route(
            "/{dept_id}",
            get(get_department)
                .patch(update_department)
                .delete(delete_department),
        )
        .route("/{dept_id}/members", post(assign_member))
        .route("/{dept_id}/members/{user_id}", delete(remove_member))
}

fn actor_from_claims(claims: &messenger_server_app::ports::AccessTokenClaims) -> Actor {
    Actor {
        user_id: claims.user_id,
        is_admin: claims.roles.is_admin,
        headed_department_ids: Vec::new(),
    }
}

async fn list_departments(
    State(state): State<AppState>,
    CurrentUser(_claims): CurrentUser,
) -> Result<Json<Vec<DepartmentDto>>, ApiError> {
    let all = state.departments.list_departments().await?;
    Ok(Json(all.into_iter().map(to_department_dto).collect()))
}

async fn get_department(
    State(state): State<AppState>,
    CurrentUser(_claims): CurrentUser,
    Path(dept_id): Path<i64>,
) -> Result<Json<DepartmentDto>, ApiError> {
    let dept = state
        .departments
        .get_department(DepartmentId(dept_id))
        .await?;
    Ok(Json(to_department_dto(dept)))
}

async fn create_department(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Json(req): Json<CreateDepartmentRequest>,
) -> Result<(StatusCode, Json<DepartmentDto>), ApiError> {
    let actor = actor_from_claims(&claims);
    let dept = state
        .departments
        .create_department(
            &actor,
            &req.name,
            req.parent_department_id.map(|d| DepartmentId(d.get())),
            req.head_id.map(|u| UserId(u.get())),
        )
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "department.create",
            "department",
            Some(dept.id.0),
            Some(dept.id.0),
            &format!("Создан отдел «{}»", dept.name),
        )
        .await;
    Ok((StatusCode::CREATED, Json(to_department_dto(dept))))
}

async fn update_department(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(dept_id): Path<i64>,
    Json(req): Json<UpdateDepartmentRequest>,
) -> Result<Json<DepartmentDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let dept = state
        .departments
        .update_department(
            &actor,
            DepartmentId(dept_id),
            req.name.as_deref(),
            req.parent_department_id
                .map(|opt| opt.map(|d| DepartmentId(d.get()))),
            req.head_id.map(|opt| opt.map(|u| UserId(u.get()))),
        )
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "department.update",
            "department",
            Some(dept.id.0),
            Some(dept.id.0),
            &format!("Обновлён отдел «{}»", dept.name),
        )
        .await;
    Ok(Json(to_department_dto(dept)))
}

async fn delete_department(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(dept_id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .departments
        .delete_department(&actor, DepartmentId(dept_id))
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "department.delete",
            "department",
            Some(dept_id),
            Some(dept_id),
            &format!("Удалён отдел #{dept_id}"),
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn assign_member(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(dept_id): Path<i64>,
    Json(req): Json<AssignDepartmentMemberRequest>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .departments
        .assign_member(&actor, DepartmentId(dept_id), UserId(req.user_id.get()))
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "department.member_add",
            "department",
            Some(dept_id),
            Some(dept_id),
            &format!(
                "Добавлен участник #{} в отдел #{dept_id}",
                req.user_id.get()
            ),
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_member(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, user_id)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .departments
        .remove_member(&actor, DepartmentId(dept_id), UserId(user_id))
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "department.member_remove",
            "department",
            Some(dept_id),
            Some(dept_id),
            &format!("Удалён участник #{user_id} из отдела #{dept_id}"),
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}
