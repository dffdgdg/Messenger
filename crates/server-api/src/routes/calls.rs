//! SFU call signaling routes backed by Redis call state and `LiveKit` tokens/Twirp API.

use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use chrono::{DateTime, Utc};
use messenger_domain::ids::{ChatId, UserId};
use messenger_domain::permissions::Actor;
use messenger_protocol::call::{
    BoardElementDto, BoardOpDto, CallActivityAction, CallChatMessageDto, CallHistoryFilter,
    CallHistoryItemDto, CallJoinCredentialsDto, CallPresentationDto, CallStateDto,
    SendCallChatMessageRequest, SetCallPresentationRequest,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::{
    board_op_from_dto, map_call_activity_action_from_proto, map_call_history_filter,
    map_call_presentation_kind_from_proto, to_board_element_dto, to_call_chat_message_dto,
    to_call_credentials_dto, to_call_history_item_dto, to_call_presentation_dto, to_call_state_dto,
};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
struct CallHistoryQuery {
    #[serde(default)]
    filter: CallHistoryFilter,
    #[serde(default = "default_history_limit")]
    limit: u32,
    before: Option<DateTime<Utc>>,
}

const fn default_history_limit() -> u32 {
    50
}

pub fn chat_router() -> Router<AppState> {
    Router::new()
        .route("/{chat_id}/calls", post(start_call))
        .route("/{chat_id}/calls/active", get(get_active_call))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/history", get(list_call_history))
        .route("/{call_id}/join", post(join_call))
        .route("/{call_id}/leave", post(leave_call))
        .route("/{call_id}/end", post(end_call))
        .route("/{call_id}/kick/{user_id}", post(kick_participant))
        .route(
            "/{call_id}/chat",
            get(list_call_chat_messages).post(send_call_chat_message),
        )
        .route("/{call_id}/board", get(list_call_board))
        .route("/{call_id}/board/op", post(apply_call_board_op))
        .route(
            "/{call_id}/presentation",
            get(get_call_presentation)
                .put(set_call_presentation)
                .delete(stop_call_presentation),
        )
        .route(
            "/{call_id}/presentation/action",
            post(apply_call_activity_action),
        )
}

fn actor_from_claims(claims: &messenger_server_app::ports::AccessTokenClaims) -> Actor {
    Actor {
        user_id: claims.user_id,
        is_admin: claims.roles.is_admin,
        headed_department_ids: Vec::new(),
    }
}

async fn start_call(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<(StatusCode, Json<CallJoinCredentialsDto>), ApiError> {
    let display = format!("user_{}", claims.user_id);
    let (call, creds) = state
        .calls
        .start_or_join_call(ChatId(chat_id), claims.user_id, &display)
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(to_call_credentials_dto(call.call_id, creds)),
    ))
}

async fn get_active_call(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<Json<Option<CallStateDto>>, ApiError> {
    let call = state
        .calls
        .get_active_call(ChatId(chat_id), claims.user_id)
        .await?;
    Ok(Json(call.as_ref().map(to_call_state_dto)))
}

async fn list_call_history(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Query(query): Query<CallHistoryQuery>,
) -> Result<Json<Vec<CallHistoryItemDto>>, ApiError> {
    let items = state
        .calls
        .list_history(
            claims.user_id,
            map_call_history_filter(query.filter),
            query.limit.clamp(1, 200),
            query.before,
        )
        .await?;
    Ok(Json(
        items.into_iter().map(to_call_history_item_dto).collect(),
    ))
}

async fn join_call(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
) -> Result<Json<CallJoinCredentialsDto>, ApiError> {
    let display = format!("user_{}", claims.user_id);
    let (call, creds) = state
        .calls
        .join_call(call_id, claims.user_id, &display)
        .await?;
    Ok(Json(to_call_credentials_dto(call.call_id, creds)))
}

async fn leave_call(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    state.calls.leave_call(call_id, claims.user_id).await?;
    let still_screen = matches!(
        state.calls.get_presentation(call_id, claims.user_id).await,
        Ok(Some(p))
            if p.kind
                == messenger_server_app::ports::CallPresentationKindRecord::Screen
    );
    if !still_screen {
        state.call_screen.clear_frame(call_id);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn end_call(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state.calls.end_call(&actor, call_id).await?;
    state.call_screen.clear_frame(call_id);
    Ok(StatusCode::NO_CONTENT)
}

async fn kick_participant(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((call_id, target_user_id)): Path<(Uuid, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .calls
        .kick_participant(&actor, call_id, UserId(target_user_id))
        .await?;
    let still_screen = matches!(
        state.calls.get_presentation(call_id, claims.user_id).await,
        Ok(Some(p))
            if p.kind
                == messenger_server_app::ports::CallPresentationKindRecord::Screen
    );
    if !still_screen {
        state.call_screen.clear_frame(call_id);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn list_call_chat_messages(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
) -> Result<Json<Vec<CallChatMessageDto>>, ApiError> {
    let items = state
        .calls
        .list_chat_messages(call_id, claims.user_id)
        .await?;
    Ok(Json(items.iter().map(to_call_chat_message_dto).collect()))
}

async fn send_call_chat_message(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
    Json(req): Json<SendCallChatMessageRequest>,
) -> Result<(StatusCode, Json<CallChatMessageDto>), ApiError> {
    let msg = state
        .calls
        .send_chat_message(call_id, claims.user_id, &req.content)
        .await?;
    Ok((StatusCode::CREATED, Json(to_call_chat_message_dto(&msg))))
}

async fn list_call_board(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
) -> Result<Json<Vec<BoardElementDto>>, ApiError> {
    let items = state
        .calls
        .list_board_elements(call_id, claims.user_id)
        .await?;
    Ok(Json(items.iter().map(to_board_element_dto).collect()))
}

async fn apply_call_board_op(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
    Json(op): Json<BoardOpDto>,
) -> Result<StatusCode, ApiError> {
    state
        .calls
        .apply_board_op(call_id, claims.user_id, board_op_from_dto(op))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_call_presentation(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
) -> Result<Json<Option<CallPresentationDto>>, ApiError> {
    let pres = state
        .calls
        .get_presentation(call_id, claims.user_id)
        .await?;
    Ok(Json(pres.as_ref().map(to_call_presentation_dto)))
}

async fn set_call_presentation(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
    Json(req): Json<SetCallPresentationRequest>,
) -> Result<Json<CallPresentationDto>, ApiError> {
    let pres = state
        .calls
        .set_presentation(
            call_id,
            claims.user_id,
            map_call_presentation_kind_from_proto(&req.kind),
            req.force,
            req.max_duration_secs,
        )
        .await?;
    state.call_screen.clear_frame(call_id);
    Ok(Json(to_call_presentation_dto(&pres)))
}

async fn apply_call_activity_action(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
    Json(req): Json<CallActivityAction>,
) -> Result<Json<CallPresentationDto>, ApiError> {
    let pres = state
        .calls
        .apply_activity_action(
            call_id,
            claims.user_id,
            map_call_activity_action_from_proto(req),
        )
        .await?;
    Ok(Json(to_call_presentation_dto(&pres)))
}

async fn stop_call_presentation(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(call_id): Path<Uuid>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state.calls.stop_presentation(&actor, call_id).await?;
    state.call_screen.clear_frame(call_id);
    Ok(StatusCode::NO_CONTENT)
}
