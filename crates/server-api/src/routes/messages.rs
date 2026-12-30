use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use messenger_domain::ids::{ChatId, MessageId};
use messenger_domain::permissions::Actor;
use messenger_domain::validation::clamp_page_size;
use messenger_protocol::ids::{ChatId as ProtoChatId, MessageId as ProtoMessageId};
use messenger_protocol::message::{
    CreateScheduledMessageRequest, EditMessageRequest, MarkReadRequest, MessageDto, MessagePageDto,
    MessageReactionDto, ReadReceiptResponse, ScheduledMessageDto, SendMessageRequest, ThreadDto,
    ToggleReactionRequest,
};
use messenger_server_app::ports::HistoryQuery;
use serde::Deserialize;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::{to_message_dto, to_message_page_dto};
use crate::state::AppState;

const DEFAULT_PAGE_SIZE: u32 = 30;

#[derive(Debug, Deserialize)]
pub struct HistoryParams {
    pub before: Option<i64>,
    pub after: Option<i64>,
    pub around: Option<i64>,
    pub limit: Option<u32>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{chat_id}/messages", get(list_messages).post(send_message))
        .route(
            "/{chat_id}/messages/{message_id}",
            put(edit_message).delete(delete_message),
        )
        .route(
            "/{chat_id}/messages/{message_id}/pin",
            post(pin_message).delete(unpin_message),
        )
        .route(
            "/{chat_id}/messages/{message_id}/reactions",
            post(toggle_reaction),
        )
        .route("/{chat_id}/messages/{message_id}/thread", get(get_thread))
        .route(
            "/{chat_id}/scheduled",
            get(list_scheduled).post(create_scheduled),
        )
        .route(
            "/{chat_id}/scheduled/{scheduled_id}",
            axum::routing::delete(cancel_scheduled),
        )
        .route(
            "/{chat_id}/scheduled/{scheduled_id}/send-now",
            post(send_scheduled_now),
        )
        .route("/{chat_id}/read", post(mark_read))
}

fn actor_from_claims(claims: &messenger_server_app::ports::AccessTokenClaims) -> Actor {
    Actor {
        user_id: claims.user_id,
        is_admin: claims.roles.is_admin,
        headed_department_ids: Vec::new(),
    }
}

async fn list_messages(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Query(params): Query<HistoryParams>,
) -> Result<Json<MessagePageDto>, ApiError> {
    let limit = clamp_page_size(params.limit, DEFAULT_PAGE_SIZE);
    let query = if let Some(anchor) = params.around {
        HistoryQuery::Around {
            anchor_id: MessageId(anchor),
            limit,
        }
    } else if let Some(before) = params.before {
        HistoryQuery::Before {
            before_id: MessageId(before),
            limit,
        }
    } else if let Some(after) = params.after {
        HistoryQuery::After {
            after_id: MessageId(after),
            limit,
        }
    } else {
        HistoryQuery::Latest { limit }
    };

    let page = state
        .messaging
        .list_messages(ChatId(chat_id), claims.user_id, query)
        .await?;
    Ok(Json(to_message_page_dto(page)))
}

async fn get_thread(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, message_id)): Path<(i64, i64)>,
) -> Result<Json<ThreadDto>, ApiError> {
    let (root, replies) = state
        .messaging
        .get_thread(ChatId(chat_id), claims.user_id, MessageId(message_id), 200)
        .await?;
    Ok(Json(ThreadDto {
        root: to_message_dto(root),
        replies: replies.into_iter().map(to_message_dto).collect(),
    }))
}

async fn send_message(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<SendMessageRequest>,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    let mut token_hashes = Vec::with_capacity(req.upload_tokens.len());
    for raw in &req.upload_tokens {
        token_hashes.push(crate::routes::files::hash_upload_token(raw)?);
    }
    let msg = state
        .messaging
        .send_message_with_silent(
            ChatId(chat_id),
            claims.user_id,
            req.client_nonce,
            req.content.as_deref(),
            req.reply_to_message_id.map(|id| MessageId(id.get())),
            req.forwarded_from_id.map(|id| MessageId(id.get())),
            req.is_silent,
            token_hashes,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(to_message_dto(msg))).into_response())
}

fn to_scheduled_dto(
    r: messenger_server_infra::scheduled_repo::ScheduledMessageRecord,
) -> ScheduledMessageDto {
    ScheduledMessageDto {
        id: r.id,
        chat_id: ProtoChatId(r.chat_id.get()),
        content: r.content,
        reply_to_message_id: r.reply_to_message_id.map(|id| ProtoMessageId(id.get())),
        is_silent: r.is_silent,
        scheduled_for: r.scheduled_for,
        created_at: r.created_at,
    }
}

async fn list_scheduled(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<Json<Vec<ScheduledMessageDto>>, ApiError> {
    let items = state
        .scheduled_repo
        .list_pending(ChatId(chat_id), claims.user_id)
        .await?;
    Ok(Json(items.into_iter().map(to_scheduled_dto).collect()))
}

async fn create_scheduled(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<CreateScheduledMessageRequest>,
) -> Result<(StatusCode, Json<ScheduledMessageDto>), ApiError> {
    let rec = state
        .scheduled_repo
        .create(
            ChatId(chat_id),
            claims.user_id,
            &req.content,
            req.reply_to_message_id.map(|id| MessageId(id.get())),
            req.is_silent,
            req.scheduled_for,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(to_scheduled_dto(rec))))
}

async fn cancel_scheduled(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, scheduled_id)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    state
        .scheduled_repo
        .cancel(ChatId(chat_id), scheduled_id, claims.user_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn send_scheduled_now(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, scheduled_id)): Path<(i64, i64)>,
) -> Result<Json<MessageDto>, ApiError> {
    let rec = state
        .scheduled_repo
        .claim_one_for_send_now(ChatId(chat_id), scheduled_id, claims.user_id)
        .await?;
    match state
        .messaging
        .send_message_with_silent(
            rec.chat_id,
            rec.sender_id,
            format!("sched-{}", rec.id),
            Some(&rec.content),
            rec.reply_to_message_id,
            None,
            rec.is_silent,
            Vec::new(),
        )
        .await
    {
        Ok(msg) => {
            let _ = state.scheduled_repo.mark_sent(rec.id, msg.id).await;
            Ok(Json(to_message_dto(msg)))
        }
        Err(err) => {
            let _ = state
                .scheduled_repo
                .mark_failed(rec.id, &err.to_string())
                .await;
            Err(err.into())
        }
    }
}

async fn edit_message(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, message_id)): Path<(i64, i64)>,
    Json(req): Json<EditMessageRequest>,
) -> Result<Json<MessageDto>, ApiError> {
    let updated = state
        .messaging
        .edit_message(
            ChatId(chat_id),
            MessageId(message_id),
            claims.user_id,
            &req.content,
        )
        .await?;
    Ok(Json(to_message_dto(updated)))
}

async fn delete_message(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, message_id)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .messaging
        .delete_message(&actor, ChatId(chat_id), MessageId(message_id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn pin_message(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, message_id)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .messaging
        .set_pinned(&actor, ChatId(chat_id), MessageId(message_id), true)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn unpin_message(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, message_id)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .messaging
        .set_pinned(&actor, ChatId(chat_id), MessageId(message_id), false)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn toggle_reaction(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, message_id)): Path<(i64, i64)>,
    Json(req): Json<ToggleReactionRequest>,
) -> Result<Json<Vec<MessageReactionDto>>, ApiError> {
    let reactions = state
        .messaging
        .toggle_reaction(
            ChatId(chat_id),
            MessageId(message_id),
            claims.user_id,
            &req.emoji,
        )
        .await?;
    Ok(Json(
        reactions
            .into_iter()
            .map(|r| MessageReactionDto {
                emoji: r.emoji,
                count: r.count,
                user_ids: r
                    .user_ids
                    .into_iter()
                    .map(|u| messenger_protocol::ids::UserId(u.get()))
                    .collect(),
            })
            .collect(),
    ))
}

async fn mark_read(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<MarkReadRequest>,
) -> Result<Json<ReadReceiptResponse>, ApiError> {
    let receipt = state
        .messaging
        .mark_read(
            ChatId(chat_id),
            claims.user_id,
            MessageId(req.last_read_message_id.get()),
        )
        .await?;
    Ok(Json(ReadReceiptResponse {
        chat_id: ProtoChatId(receipt.chat_id.get()),
        last_read_message_id: ProtoMessageId(receipt.last_read_message_id.get()),
        last_read_at: receipt.last_read_at,
        unread_count: receipt.unread_count,
    }))
}
