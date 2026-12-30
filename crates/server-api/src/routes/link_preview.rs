use axum::Json;
use axum::Router;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use messenger_protocol::features::LinkPreviewDto;
use serde::Deserialize;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct LinkPreviewQuery {
    pub url: String,
}

pub fn router() -> Router<AppState> {
    Router::new().route("/", get(get_link_preview))
}

async fn get_link_preview(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Query(query): Query<LinkPreviewQuery>,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    let preview = state.link_preview.fetch(&query.url).await?;
    match preview {
        Some(p) => Ok((
            StatusCode::OK,
            Json(LinkPreviewDto {
                url: p.url,
                site_name: p.site_name,
                title: p.title,
                description: p.description,
            }),
        )
            .into_response()),
        None => Ok(StatusCode::NO_CONTENT.into_response()),
    }
}
