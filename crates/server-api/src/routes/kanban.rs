use std::fmt::Write as _;

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::{delete, get, patch, post};
use messenger_domain::ids::{DepartmentId, KanbanCardId, MessageId, UserId};
use messenger_domain::permissions::Actor;
use messenger_protocol::kanban::{
    ArchiveKanbanCardRequest, CreateChecklistItemRequest, CreateKanbanCardRequest,
    CreateKanbanCommentRequest, KanbanBoardSettingsDto, KanbanCardDetailsDto, KanbanCardDto,
    KanbanChecklistItemDto, KanbanCommentDto, MoveKanbanCardRequest, UpdateChecklistItemRequest,
    UpdateKanbanBoardSettingsRequest, UpdateKanbanCardRequest,
};
use messenger_server_app::ports::{
    KanbanBoardSettingsRecord, NewKanbanCard, UpdateKanbanCardPatch,
};
use serde::Deserialize;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::{
    map_kanban_column_from_proto, map_kanban_priority_from_proto, to_kanban_card_dto,
    to_kanban_checklist_dto, to_kanban_comment_dto, to_kanban_details_dto, to_kanban_settings_dto,
};
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{dept_id}/kanban", get(list_cards).post(create_card))
        .route(
            "/{dept_id}/kanban/settings",
            get(get_settings).put(update_settings),
        )
        .route("/{dept_id}/kanban/export", get(export_board))
        .route(
            "/{dept_id}/kanban/{card_id}",
            patch(update_card).delete(delete_card),
        )
        .route("/{dept_id}/kanban/{card_id}/details", get(get_card_details))
        .route("/{dept_id}/kanban/{card_id}/move", post(move_card))
        .route("/{dept_id}/kanban/{card_id}/archive", post(archive_card))
        .route(
            "/{dept_id}/kanban/{card_id}/checklist",
            post(add_checklist_item),
        )
        .route(
            "/{dept_id}/kanban/{card_id}/checklist/{item_id}",
            patch(update_checklist_item).delete(delete_checklist_item),
        )
        .route("/{dept_id}/kanban/{card_id}/comments", post(add_comment))
        .route(
            "/{dept_id}/kanban/{card_id}/comments/{comment_id}",
            delete(delete_comment),
        )
}

#[derive(Debug, Deserialize)]
struct ListQuery {
    #[serde(default)]
    include_archived: bool,
}

#[derive(Debug, Deserialize)]
struct ExportQuery {
    #[serde(default = "default_csv")]
    format: String,
    #[serde(default)]
    include_archived: bool,
}

fn default_csv() -> String {
    "csv".to_owned()
}

fn csv_escape(raw: &str) -> String {
    let safe = if raw
        .chars()
        .next()
        .is_some_and(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'))
    {
        format!("'{raw}")
    } else {
        raw.to_owned()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

fn actor_from_claims(claims: &messenger_server_app::ports::AccessTokenClaims) -> Actor {
    Actor {
        user_id: claims.user_id,
        is_admin: claims.roles.is_admin,
        headed_department_ids: Vec::new(),
    }
}

async fn list_cards(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(dept_id): Path<i64>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<KanbanCardDto>>, ApiError> {
    let actor = actor_from_claims(&claims);
    let cards = state
        .kanban
        .list_cards(&actor, DepartmentId(dept_id), query.include_archived)
        .await?;
    Ok(Json(cards.into_iter().map(to_kanban_card_dto).collect()))
}

async fn get_card_details(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id)): Path<(i64, i64)>,
) -> Result<Json<KanbanCardDetailsDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let details = state
        .kanban
        .get_card_details(&actor, DepartmentId(dept_id), KanbanCardId(card_id))
        .await?;
    Ok(Json(to_kanban_details_dto(details)))
}

async fn get_settings(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(dept_id): Path<i64>,
) -> Result<Json<KanbanBoardSettingsDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let settings = state
        .kanban
        .get_settings(&actor, DepartmentId(dept_id))
        .await?;
    Ok(Json(to_kanban_settings_dto(&settings)))
}

async fn update_settings(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(dept_id): Path<i64>,
    Json(req): Json<UpdateKanbanBoardSettingsRequest>,
) -> Result<Json<KanbanBoardSettingsDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let saved = state
        .kanban
        .update_settings(
            &actor,
            DepartmentId(dept_id),
            &KanbanBoardSettingsRecord {
                department_id: DepartmentId(dept_id),
                wip_todo: req.wip_todo,
                wip_in_progress: req.wip_in_progress,
                wip_review: req.wip_review,
                wip_done: req.wip_done,
                allow_members_create: req.allow_members_create,
                allow_members_edit_others: req.allow_members_edit_others,
                allow_members_move_to_done: req.allow_members_move_to_done,
                allow_members_delete_own: req.allow_members_delete_own,
                require_due_date: req.require_due_date,
            },
        )
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "kanban.settings",
            "department",
            Some(dept_id),
            Some(dept_id),
            &format!("Обновлены правила и WIP-лимиты канбан-доски отдела #{dept_id}"),
        )
        .await;
    Ok(Json(to_kanban_settings_dto(&saved)))
}

async fn export_board(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(dept_id): Path<i64>,
    Query(query): Query<ExportQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let actor = actor_from_claims(&claims);
    let cards = state
        .kanban
        .list_cards(&actor, DepartmentId(dept_id), query.include_archived)
        .await?;
    let dtos: Vec<KanbanCardDto> = cards.into_iter().map(to_kanban_card_dto).collect();
    let fmt = query.format.trim().to_ascii_lowercase();
    match fmt.as_str() {
        "json" => {
            let body = serde_json::to_vec_pretty(&dtos).map_err(|e| {
                ApiError::from(messenger_domain::error::DomainError::internal(
                    e.to_string(),
                ))
            })?;
            Ok((
                StatusCode::OK,
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("application/json; charset=utf-8"),
                    ),
                    (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
                ],
                body,
            ))
        }
        "csv" => {
            let mut csv = String::from(
                "\u{FEFF}id,title,column,priority,assignee_id,due_date,labels,is_archived,checklist_done,checklist_total,comments_count,description\r\n",
            );
            for c in &dtos {
                let due = c.due_date.map_or_else(String::new, |d| d.to_string());
                let assignee = c.assignee_id.map_or_else(String::new, |u| u.to_string());
                let labels = c.labels.join("; ");
                let _ = writeln!(
                    csv,
                    "{},{},{},{},{},{},{},{},{},{},{},{}\r",
                    c.id.get(),
                    csv_escape(&c.title),
                    c.column.as_str(),
                    c.priority.as_str(),
                    assignee,
                    due,
                    csv_escape(&labels),
                    c.is_archived,
                    c.checklist_done,
                    c.checklist_total,
                    c.comments_count,
                    csv_escape(&c.description)
                );
            }
            Ok((
                StatusCode::OK,
                [
                    (
                        header::CONTENT_TYPE,
                        HeaderValue::from_static("text/csv; charset=utf-8"),
                    ),
                    (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
                ],
                csv.into_bytes(),
            ))
        }
        _ => Err(ApiError::from(
            messenger_domain::error::DomainError::validation("format must be 'csv' or 'json'"),
        )),
    }
}

async fn create_card(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(dept_id): Path<i64>,
    Json(req): Json<CreateKanbanCardRequest>,
) -> Result<(StatusCode, Json<KanbanCardDto>), ApiError> {
    let actor = actor_from_claims(&claims);
    let card = state
        .kanban
        .create_card(
            &actor,
            DepartmentId(dept_id),
            NewKanbanCard {
                department_id: DepartmentId(dept_id),
                title: req.title,
                description: req.description,
                column: map_kanban_column_from_proto(req.column),
                priority: map_kanban_priority_from_proto(req.priority),
                assignee_id: req.assignee_id.map(|u| UserId(u.get())),
                created_by_id: claims.user_id,
                due_date: req.due_date,
                labels: req.labels,
                source_message_id: req.source_message_id.map(|m| MessageId(m.get())),
            },
        )
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "kanban.create",
            "kanban_card",
            Some(card.id.get()),
            Some(dept_id),
            &format!("Создана задача «{}» в отделе #{dept_id}", card.title),
        )
        .await;
    Ok((StatusCode::CREATED, Json(to_kanban_card_dto(card))))
}

async fn update_card(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id)): Path<(i64, i64)>,
    Json(req): Json<UpdateKanbanCardRequest>,
) -> Result<Json<KanbanCardDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let card = state
        .kanban
        .update_card(
            &actor,
            DepartmentId(dept_id),
            KanbanCardId(card_id),
            UpdateKanbanCardPatch {
                title: req.title,
                description: req.description,
                priority: req.priority.map(map_kanban_priority_from_proto),
                assignee_id: req.assignee_id.map(|opt| opt.map(|u| UserId(u.get()))),
                due_date: req.due_date,
                labels: req.labels,
            },
        )
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "kanban.update",
            "kanban_card",
            Some(card.id.get()),
            Some(dept_id),
            &format!("Обновлена задача «{}» (отдел #{dept_id})", card.title),
        )
        .await;
    Ok(Json(to_kanban_card_dto(card)))
}

async fn move_card(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id)): Path<(i64, i64)>,
    Json(req): Json<MoveKanbanCardRequest>,
) -> Result<Json<KanbanCardDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let card = state
        .kanban
        .move_card(
            &actor,
            DepartmentId(dept_id),
            KanbanCardId(card_id),
            map_kanban_column_from_proto(req.column),
            req.position,
        )
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "kanban.move",
            "kanban_card",
            Some(card.id.get()),
            Some(dept_id),
            &format!(
                "Перемещена задача «{}» → {} (поз. {})",
                card.title,
                card.column.as_str(),
                card.position
            ),
        )
        .await;
    Ok(Json(to_kanban_card_dto(card)))
}

async fn archive_card(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id)): Path<(i64, i64)>,
    Json(req): Json<ArchiveKanbanCardRequest>,
) -> Result<Json<KanbanCardDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let card = state
        .kanban
        .set_archived(
            &actor,
            DepartmentId(dept_id),
            KanbanCardId(card_id),
            req.archived,
        )
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            if req.archived {
                "kanban.archive"
            } else {
                "kanban.unarchive"
            },
            "kanban_card",
            Some(card.id.get()),
            Some(dept_id),
            &format!(
                "{} задача «{}» (отдел #{dept_id})",
                if req.archived {
                    "Архивирована"
                } else {
                    "Восстановлена"
                },
                card.title
            ),
        )
        .await;
    Ok(Json(to_kanban_card_dto(card)))
}

async fn delete_card(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .kanban
        .delete_card(&actor, DepartmentId(dept_id), KanbanCardId(card_id))
        .await?;
    state
        .audit_repo
        .record_in_department_best_effort(
            claims.user_id,
            "kanban.delete",
            "kanban_card",
            Some(card_id),
            Some(dept_id),
            &format!("Удалена задача #{card_id} из отдела #{dept_id}"),
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_checklist_item(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id)): Path<(i64, i64)>,
    Json(req): Json<CreateChecklistItemRequest>,
) -> Result<(StatusCode, Json<KanbanChecklistItemDto>), ApiError> {
    let actor = actor_from_claims(&claims);
    let item = state
        .kanban
        .add_checklist_item(
            &actor,
            DepartmentId(dept_id),
            KanbanCardId(card_id),
            &req.text,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(to_kanban_checklist_dto(item))))
}

async fn update_checklist_item(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id, item_id)): Path<(i64, i64, i64)>,
    Json(req): Json<UpdateChecklistItemRequest>,
) -> Result<Json<KanbanChecklistItemDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let item = state
        .kanban
        .update_checklist_item(
            &actor,
            DepartmentId(dept_id),
            KanbanCardId(card_id),
            item_id,
            req.text.as_deref(),
            req.is_done,
        )
        .await?;
    Ok(Json(to_kanban_checklist_dto(item)))
}

async fn delete_checklist_item(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id, item_id)): Path<(i64, i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .kanban
        .delete_checklist_item(
            &actor,
            DepartmentId(dept_id),
            KanbanCardId(card_id),
            item_id,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_comment(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id)): Path<(i64, i64)>,
    Json(req): Json<CreateKanbanCommentRequest>,
) -> Result<(StatusCode, Json<KanbanCommentDto>), ApiError> {
    let actor = actor_from_claims(&claims);
    let comment = state
        .kanban
        .add_comment(
            &actor,
            DepartmentId(dept_id),
            KanbanCardId(card_id),
            &req.body,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(to_kanban_comment_dto(comment))))
}

async fn delete_comment(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((dept_id, card_id, comment_id)): Path<(i64, i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .kanban
        .delete_comment(
            &actor,
            DepartmentId(dept_id),
            KanbanCardId(card_id),
            comment_id,
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
