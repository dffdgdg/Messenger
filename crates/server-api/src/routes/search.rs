use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::routing::post;
use messenger_domain::ids::{ChatId, MessageId, UserId};
use messenger_domain::validation::clamp_page_size;
use messenger_protocol::features::{SearchContentFilter, SearchMessagesRequest, SearchResultsDto};
use messenger_server_app::ports::{SearchContentKind, SearchFilterParams};

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::to_search_results_dto;
use crate::state::AppState;

pub fn chat_router() -> Router<AppState> {
    Router::new().route("/{chat_id}/search", post(search_in_chat))
}

pub fn global_router() -> Router<AppState> {
    Router::new().route("/", post(search_global))
}

fn to_filter_params(req: &SearchMessagesRequest) -> SearchFilterParams {
    let content_type = match req.content_type.unwrap_or(SearchContentFilter::Any) {
        SearchContentFilter::Any => SearchContentKind::Any,
        SearchContentFilter::Text => SearchContentKind::Text,
        SearchContentFilter::Files => SearchContentKind::Files,
        SearchContentFilter::Voice => SearchContentKind::Voice,
        SearchContentFilter::Polls => SearchContentKind::Polls,
    };
    SearchFilterParams {
        sender_id: req.sender_id.map(|id| UserId(id.get())),
        chat_id: req.chat_id.map(|id| ChatId(id.get())),
        group_only: req.group_only.unwrap_or(false),
        date_from: req.date_from,
        date_to: req.date_to,
        content_type,
        sort_asc: req.sort_asc.unwrap_or(false),
    }
}

async fn search_in_chat(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Json(req): Json<SearchMessagesRequest>,
) -> Result<Json<SearchResultsDto>, ApiError> {
    let limit = clamp_page_size(req.limit, 20);
    let filters = to_filter_params(&req);
    let page = state
        .search
        .search_in_chat(
            ChatId(chat_id),
            claims.user_id,
            &req.query,
            &filters,
            req.before_id.map(|id| MessageId(id.get())),
            limit,
        )
        .await?;
    Ok(Json(to_search_results_dto(page)))
}

async fn search_global(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Json(req): Json<SearchMessagesRequest>,
) -> Result<Json<SearchResultsDto>, ApiError> {
    let limit = clamp_page_size(req.limit, 20);
    let filters = to_filter_params(&req);
    let page = state
        .search
        .search_global(
            claims.user_id,
            &req.query,
            &filters,
            req.before_id.map(|id| MessageId(id.get())),
            limit,
        )
        .await?;
    Ok(Json(to_search_results_dto(page)))
}
