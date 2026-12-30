use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use messenger_domain::ids::{ChatId, PollId, PollOptionId};
use messenger_domain::permissions::Actor;
use messenger_protocol::features::{CreatePollRequest, CreatedPollResponse, VotePollRequest};
use messenger_protocol::ids::MessageId as ProtoMessageId;
use messenger_protocol::message::PollDto;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::to_poll_dto;
use crate::state::AppState;

pub fn chat_router() -> Router<AppState> {
    Router::new().route("/{chat_id}/polls", post(create_poll))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{poll_id}", get(get_poll))
        .route("/{poll_id}/vote", post(vote_poll).delete(retract_poll_vote))
        .route("/{poll_id}/close", post(close_poll))
}

async fn create_poll(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<CreatePollRequest>,
) -> Result<(StatusCode, Json<CreatedPollResponse>), ApiError> {
    let (message_id, poll) = state
        .polls
        .create_poll(
            ChatId(chat_id),
            claims.user_id,
            &req.question,
            &req.options,
            req.is_anonymous,
            req.allows_multiple_answers,
            req.closes_at,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedPollResponse {
            message_id: ProtoMessageId(message_id.get()),
            poll: to_poll_dto(poll),
        }),
    ))
}

async fn get_poll(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(poll_id): Path<i64>,
) -> Result<Json<PollDto>, ApiError> {
    let poll = state
        .polls
        .get_poll(PollId(poll_id), claims.user_id)
        .await?;
    Ok(Json(to_poll_dto(poll)))
}

async fn vote_poll(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(poll_id): Path<i64>,
    Json(req): Json<VotePollRequest>,
) -> Result<Json<PollDto>, ApiError> {
    let option_ids: Vec<PollOptionId> = req
        .option_ids
        .into_iter()
        .map(|id| PollOptionId(id.get()))
        .collect();
    let poll = state
        .polls
        .vote(PollId(poll_id), claims.user_id, &option_ids)
        .await?;
    Ok(Json(to_poll_dto(poll)))
}

async fn retract_poll_vote(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(poll_id): Path<i64>,
) -> Result<Json<PollDto>, ApiError> {
    let poll = state
        .polls
        .retract_vote(PollId(poll_id), claims.user_id)
        .await?;
    Ok(Json(to_poll_dto(poll)))
}

async fn close_poll(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(poll_id): Path<i64>,
) -> Result<Json<PollDto>, ApiError> {
    let actor = Actor {
        user_id: claims.user_id,
        is_admin: claims.roles.is_admin,
        headed_department_ids: Vec::new(),
    };
    let poll = state.polls.close_poll(PollId(poll_id), &actor).await?;
    Ok(Json(to_poll_dto(poll)))
}
