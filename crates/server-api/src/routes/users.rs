use axum::Json;
use axum::Router;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use messenger_domain::ids::{ChatId, UserId};
use messenger_domain::validation::clamp_page_size;
use messenger_protocol::ids::ChatId as ProtoChatId;
use messenger_protocol::user::{
    ChatFolderDto, ReplaceFoldersRequest, SetStatusRequest, UpdateProfileRequest,
    UpdateUserChatStateRequest, UserSettingsDto, UserSummaryDto, WorkspaceStateDto,
};
use messenger_server_app::ports::{PresenceStore as _, UserSettingsRecord};
use messenger_server_infra::workspace_repo::WorkspaceFolderRecord;
use serde::Deserialize;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::{map_status_from_proto, theme_to_str, to_settings_dto, to_user_summary};
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct ListUsersQuery {
    pub after_id: Option<i64>,
    pub limit: Option<u32>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(list_users))
        .route("/me/profile", axum::routing::put(update_profile))
        .route("/me/settings", get(get_settings).put(update_settings))
        .route("/me/workspace-state", get(get_workspace_state))
        .route("/me/folders", axum::routing::put(replace_folders))
        .route(
            "/me/chats/{chat_id}/state",
            axum::routing::put(update_chat_state),
        )
        .route("/me/status", post(set_status))
        .route("/{user_id}", get(get_user))
}

async fn list_users(
    State(state): State<AppState>,
    CurrentUser(_claims): CurrentUser,
    Query(q): Query<ListUsersQuery>,
) -> Result<Json<Vec<UserSummaryDto>>, ApiError> {
    let limit = clamp_page_size(q.limit, 50);
    let profiles = state
        .users
        .list_users(limit, q.after_id.map(UserId))
        .await?;
    let mut out = Vec::with_capacity(profiles.len());
    for profile in profiles {
        let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
        out.push(to_user_summary(profile, is_online));
    }
    Ok(Json(out))
}

async fn get_user(
    State(state): State<AppState>,
    CurrentUser(_claims): CurrentUser,
    Path(user_id): Path<i64>,
) -> Result<Json<UserSummaryDto>, ApiError> {
    let profile = state.users.get_user(UserId(user_id)).await?;
    let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
    Ok(Json(to_user_summary(profile, is_online)))
}

async fn update_profile(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Json(req): Json<UpdateProfileRequest>,
) -> Result<Json<UserSummaryDto>, ApiError> {
    let profile = state
        .users
        .update_profile(
            claims.user_id,
            req.surname.as_deref(),
            req.name.as_deref(),
            req.midname.as_deref(),
        )
        .await?;
    let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
    Ok(Json(to_user_summary(profile, is_online)))
}

async fn set_status(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Json(req): Json<SetStatusRequest>,
) -> Result<Json<UserSummaryDto>, ApiError> {
    let profile = state
        .users
        .set_status(
            claims.user_id,
            map_status_from_proto(req.status_type),
            req.expires_at,
        )
        .await?;
    let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
    Ok(Json(to_user_summary(profile, is_online)))
}

async fn get_settings(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
) -> Result<Json<UserSettingsDto>, ApiError> {
    let rec = state.users.get_settings(claims.user_id).await?;
    Ok(Json(to_settings_dto(&rec)))
}

async fn update_settings(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Json(req): Json<UserSettingsDto>,
) -> Result<Json<UserSettingsDto>, ApiError> {
    let rec = state
        .users
        .update_settings(
            claims.user_id,
            &UserSettingsRecord {
                theme: theme_to_str(req.theme).to_owned(),
                notifications_enabled: req.notifications_enabled,
            },
        )
        .await?;
    Ok(Json(to_settings_dto(&rec)))
}

async fn get_workspace_state(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
) -> Result<Json<WorkspaceStateDto>, ApiError> {
    let rec = state.workspace_repo.get_state(claims.user_id).await?;
    Ok(Json(WorkspaceStateDto {
        folders: rec
            .folders
            .into_iter()
            .map(|f| ChatFolderDto {
                id: f.id,
                name: f.name,
                chat_ids: f.chat_ids.into_iter().map(|c| ProtoChatId(c.0)).collect(),
            })
            .collect(),
        archived_chat_ids: rec
            .archived_chat_ids
            .into_iter()
            .map(|c| ProtoChatId(c.0))
            .collect(),
        manual_unread_chat_ids: rec
            .manual_unread_chat_ids
            .into_iter()
            .map(|c| ProtoChatId(c.0))
            .collect(),
        drafts: rec
            .drafts
            .into_iter()
            .map(|(c, d)| (ProtoChatId(c.0), d))
            .collect(),
    }))
}

async fn replace_folders(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Json(req): Json<ReplaceFoldersRequest>,
) -> Result<Json<Vec<ChatFolderDto>>, ApiError> {
    let inputs: Vec<WorkspaceFolderRecord> = req
        .folders
        .into_iter()
        .map(|f| WorkspaceFolderRecord {
            id: f.id,
            name: f.name,
            chat_ids: f.chat_ids.into_iter().map(|c| ChatId(c.get())).collect(),
        })
        .collect();
    let saved = state
        .workspace_repo
        .replace_folders(claims.user_id, &inputs)
        .await?;
    {
        use messenger_server_app::ports::{RealtimeEvent, RealtimePublisher as _};
        let _ = state
            .realtime
            .publish_to_users(&[claims.user_id], &RealtimeEvent::WorkspaceStateUpdated)
            .await;
    }
    Ok(Json(
        saved
            .into_iter()
            .map(|f| ChatFolderDto {
                id: f.id,
                name: f.name,
                chat_ids: f.chat_ids.into_iter().map(|c| ProtoChatId(c.0)).collect(),
            })
            .collect(),
    ))
}

async fn update_chat_state(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<UpdateUserChatStateRequest>,
) -> Result<axum::http::StatusCode, ApiError> {
    state
        .workspace_repo
        .update_chat_state(
            claims.user_id,
            ChatId(chat_id),
            req.is_archived,
            req.is_manual_unread,
            req.draft_text.as_deref(),
        )
        .await?;
    {
        use messenger_server_app::ports::{RealtimeEvent, RealtimePublisher as _};
        let _ = state
            .realtime
            .publish_to_users(&[claims.user_id], &RealtimeEvent::WorkspaceStateUpdated)
            .await;
    }
    Ok(axum::http::StatusCode::NO_CONTENT)
}
