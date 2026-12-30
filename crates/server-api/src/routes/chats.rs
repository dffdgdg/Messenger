use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{delete, get, post, put};
use messenger_domain::enums::ChatRole;
use messenger_domain::error::DomainError;
use messenger_domain::ids::{ChatId, MessageId, UserId};
use messenger_domain::permissions::Actor;
use messenger_domain::validation::clamp_page_size;
use messenger_protocol::chat::{
    AddChatMemberRequest, ChatCountsDto, ChatDto, ChatMemberDto, CreateChatRequest,
    SetChatMemberRoleRequest, SetChatNotificationsRequest, UpdateChatRequest,
};
use messenger_protocol::enums::ChatRole as ProtoChatRole;
use messenger_protocol::file::AvatarUpdatedResponse;
use messenger_protocol::ids::FileId as ProtoFileId;
use messenger_protocol::message::{MessageDto, MessageFileDto};
use messenger_server_app::ports::ImageProcessor as _;
use messenger_server_infra::security::resolve_under_root;
use serde::Deserialize;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::{
    map_chat_type_from_proto, to_chat_counts_dto, to_chat_dto, to_chat_member_dto, to_message_dto,
};
use crate::state::AppState;

const MAX_CHAT_AVATAR_BODY_LIMIT: usize = 12 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct BeforeQuery {
    pub before_id: Option<i64>,
    pub limit: Option<u32>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_chats).post(create_chat))
        .route("/saved", post(open_saved_chat))
        .route(
            "/{chat_id}",
            get(get_chat).patch(update_chat).delete(delete_chat),
        )
        .route("/{chat_id}/notifications", put(set_notifications))
        .route("/{chat_id}/members", get(list_members).post(add_member))
        .route("/{chat_id}/members/{user_id}", delete(remove_member))
        .route("/{chat_id}/members/{user_id}/role", put(set_member_role))
        .route("/{chat_id}/counts", get(get_counts))
        .route("/{chat_id}/pinned", get(list_pinned))
        .route("/{chat_id}/files", get(list_files))
        .route("/{chat_id}/polls", get(list_polls))
        .route(
            "/{chat_id}/avatar",
            get(get_chat_avatar)
                .put(upload_chat_avatar)
                .delete(delete_chat_avatar)
                .layer(DefaultBodyLimit::max(MAX_CHAT_AVATAR_BODY_LIMIT)),
        )
}

fn actor_from_claims(claims: &messenger_server_app::ports::AccessTokenClaims) -> Actor {
    Actor {
        user_id: claims.user_id,
        is_admin: claims.roles.is_admin,
        headed_department_ids: Vec::new(),
    }
}

const fn role_from_proto(role: ProtoChatRole) -> ChatRole {
    match role {
        ProtoChatRole::Member => ChatRole::Member,
        ProtoChatRole::Admin => ChatRole::Admin,
        ProtoChatRole::Owner => ChatRole::Owner,
    }
}

async fn list_chats(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
) -> Result<Json<Vec<ChatDto>>, ApiError> {
    let chats = state.messaging.list_user_chats(claims.user_id).await?;
    Ok(Json(chats.into_iter().map(to_chat_dto).collect()))
}

async fn create_chat(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Json(req): Json<CreateChatRequest>,
) -> Result<(StatusCode, Json<ChatDto>), ApiError> {
    let member_ids: Vec<UserId> = req
        .member_ids
        .into_iter()
        .map(|id| UserId(id.get()))
        .collect();
    let chat = state
        .messaging
        .create_chat(
            claims.user_id,
            map_chat_type_from_proto(req.chat_type),
            req.name.as_deref(),
            &member_ids,
            req.show_history_for_new_members,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(to_chat_dto(chat))))
}

async fn open_saved_chat(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
) -> Result<Json<ChatDto>, ApiError> {
    let chat = state.messaging.open_saved_chat(claims.user_id).await?;
    Ok(Json(to_chat_dto(chat)))
}

async fn get_chat(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<Json<ChatDto>, ApiError> {
    let chat = state
        .messaging
        .get_chat_for_user(ChatId(chat_id), claims.user_id)
        .await?;
    Ok(Json(to_chat_dto(chat)))
}

async fn update_chat(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<UpdateChatRequest>,
) -> Result<Json<ChatDto>, ApiError> {
    let actor = actor_from_claims(&claims);
    let perms = req.permissions.map_or_else(
        messenger_server_app::ports::ChatPermissionsPatch::default,
        |p| messenger_server_app::ports::ChatPermissionsPatch {
            allow_members_send: p.allow_members_send,
            allow_members_poll: p.allow_members_poll,
            allow_members_pin: p.allow_members_pin,
            allow_members_add: p.allow_members_add,
        },
    );
    let chat = state
        .messaging
        .update_chat(
            &actor,
            ChatId(chat_id),
            req.name.as_deref(),
            req.show_history_for_new_members,
            perms,
        )
        .await?;
    Ok(Json(to_chat_dto(chat)))
}

async fn delete_chat(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .messaging
        .delete_group_chat(&actor, ChatId(chat_id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_notifications(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<SetChatNotificationsRequest>,
) -> Result<StatusCode, ApiError> {
    state
        .messaging
        .set_chat_notifications(ChatId(chat_id), claims.user_id, req.enabled)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_members(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<Json<Vec<ChatMemberDto>>, ApiError> {
    let members = state
        .messaging
        .list_members(ChatId(chat_id), claims.user_id)
        .await?;
    Ok(Json(members.iter().map(to_chat_member_dto).collect()))
}

async fn add_member(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<AddChatMemberRequest>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .messaging
        .add_member(&actor, ChatId(chat_id), UserId(req.user_id.get()))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_member(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, target_user_id)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .messaging
        .remove_member(&actor, ChatId(chat_id), UserId(target_user_id))
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn set_member_role(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path((chat_id, target_user_id)): Path<(i64, i64)>,
    Json(req): Json<SetChatMemberRoleRequest>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .messaging
        .set_member_role(
            &actor,
            ChatId(chat_id),
            UserId(target_user_id),
            role_from_proto(req.role),
        )
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_counts(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<Json<ChatCountsDto>, ApiError> {
    let counts = state
        .messaging
        .get_chat_counts(ChatId(chat_id), claims.user_id)
        .await?;
    Ok(Json(to_chat_counts_dto(counts)))
}

async fn list_pinned(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<Json<Vec<MessageDto>>, ApiError> {
    let items = state
        .messaging
        .list_pinned_messages(ChatId(chat_id), claims.user_id)
        .await?;
    Ok(Json(items.into_iter().map(to_message_dto).collect()))
}

async fn list_files(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Query(q): Query<BeforeQuery>,
) -> Result<Json<Vec<MessageFileDto>>, ApiError> {
    let limit = clamp_page_size(q.limit, 30);
    let files = state
        .messaging
        .list_chat_files(
            ChatId(chat_id),
            claims.user_id,
            q.before_id.map(MessageId),
            limit,
        )
        .await?;
    Ok(Json(
        files
            .into_iter()
            .map(|f| MessageFileDto {
                id: ProtoFileId(f.id.get()),
                file_name: f.file_name,
                content_type: f.content_type,
                size_bytes: f.size_bytes,
                width: f.width,
                height: f.height,
                download_url: format!("/api/v1/files/{}", f.id),
                message_id: Some(messenger_protocol::ids::MessageId(f.message_id.get())),
                created_at: f.created_at,
            })
            .collect(),
    ))
}

async fn list_polls(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Query(q): Query<BeforeQuery>,
) -> Result<Json<Vec<MessageDto>>, ApiError> {
    let limit = clamp_page_size(q.limit, 20);
    let polls = state
        .messaging
        .list_chat_polls(
            ChatId(chat_id),
            claims.user_id,
            q.before_id.map(MessageId),
            limit,
        )
        .await?;
    Ok(Json(polls.into_iter().map(to_message_dto).collect()))
}

async fn upload_chat_avatar(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    mut multipart: Multipart,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    let actor = actor_from_claims(&claims);
    let chat = ChatId(chat_id);
    state
        .messaging
        .ensure_can_manage_chat_avatar(&actor, chat)
        .await?;

    let max_bytes =
        usize::try_from(state.files.limits().max_avatar_bytes).unwrap_or(10 * 1024 * 1024);
    let mut raw_bytes = None;
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| DomainError::validation("invalid multipart avatar payload"))?
    {
        if field.name() == Some("file") {
            let mut buf = Vec::new();
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|_| DomainError::validation("failed reading avatar stream"))?
            {
                if buf.len().saturating_add(chunk.len()) > max_bytes {
                    return Err(DomainError::validation("avatar exceeds size limit").into());
                }
                buf.extend_from_slice(&chunk);
            }
            raw_bytes = Some(buf);
            break;
        }
    }

    let bytes =
        raw_bytes.ok_or_else(|| DomainError::validation("missing 'file' multipart field"))?;
    if bytes.is_empty() {
        return Err(DomainError::validation("avatar file is empty").into());
    }
    let webp = state.images.process_avatar_to_webp(bytes).await?;
    let storage_key = format!("avatars/chat_{}.webp", Uuid::new_v4());
    let dest = resolve_under_root(&state.uploads_dir, &storage_key)?;
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|_| DomainError::internal("failed to prepare avatars directory"))?;
    }
    tokio::fs::write(&dest, &webp)
        .await
        .map_err(|_| DomainError::internal("failed to write chat avatar file"))?;

    if let Err(err) = state
        .messaging
        .swap_chat_avatar(&actor, chat, Some(&storage_key))
        .await
    {
        let _ = tokio::fs::remove_file(&dest).await;
        return Err(err.into());
    }

    Ok((
        StatusCode::OK,
        Json(AvatarUpdatedResponse {
            avatar_url: Some(format!("/api/v1/chats/{chat}/avatar")),
        }),
    )
        .into_response())
}

async fn delete_chat_avatar(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    let actor = actor_from_claims(&claims);
    state
        .messaging
        .swap_chat_avatar(&actor, ChatId(chat_id), None)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_chat_avatar(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    let key = state
        .messaging
        .get_chat_avatar_key(ChatId(chat_id), claims.user_id)
        .await?
        .ok_or_else(|| DomainError::not_found("chat avatar not found"))?;
    let path = resolve_under_root(&state.uploads_dir, &key)?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| DomainError::not_found("chat avatar file not found"))?;
    let len = file
        .metadata()
        .await
        .map_err(|_| DomainError::internal("failed to stat chat avatar file"))?
        .len();
    let stream = ReaderStream::new(file);

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/webp")
        .header(header::CONTENT_LENGTH, len.to_string())
        .header(header::CACHE_CONTROL, "private, max-age=3600")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from_stream(stream))
        .map_err(|_| DomainError::internal("failed to build chat avatar response").into())
}
