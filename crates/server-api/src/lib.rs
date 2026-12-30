//! `messenger-server-api` library exposing router construction for integration tests.

pub mod auth_extractor;
pub mod config;
pub mod error;
pub mod mapping;
pub mod metrics;
pub mod migrations;
pub mod rate_limit;
pub mod realtime;
pub mod routes;
pub mod state;
pub mod workers;

use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware;
use axum::response::IntoResponse;
use axum::routing::get;
use messenger_protocol::PROTOCOL_VERSION;
use serde::Serialize;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::request_id::{MakeRequestUuid, PropagateRequestIdLayer, SetRequestIdLayer};
use tower_http::set_header::SetResponseHeaderLayer;
use tower_http::trace::TraceLayer;

use crate::state::AppState;

#[derive(Debug, Serialize)]
struct HealthResponse {
    status: &'static str,
}

#[derive(Debug, Serialize)]
struct MetaResponse {
    service: &'static str,
    version: &'static str,
    protocol_version: u16,
}

#[derive(Debug, Serialize)]
struct ReadyResponse {
    status: &'static str,
    postgres: &'static str,
    redis: &'static str,
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    let pg_ok = tokio::time::timeout(
        Duration::from_secs(2),
        sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&state.pool),
    )
    .await
    .is_ok_and(|res| res.is_ok());

    let redis_ok = tokio::time::timeout(Duration::from_secs(2), async {
        let mut conn = state
            .redis_client
            .get_multiplexed_async_connection()
            .await?;
        let pong: String = redis::cmd("PING").query_async(&mut conn).await?;
        Ok::<bool, redis::RedisError>(pong.eq_ignore_ascii_case("PONG"))
    })
    .await
    .is_ok_and(|res| matches!(res, Ok(true)));

    let all_ok = pg_ok && redis_ok;
    let status = if all_ok {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(ReadyResponse {
            status: if all_ok { "ready" } else { "degraded" },
            postgres: if pg_ok { "ok" } else { "unavailable" },
            redis: if redis_ok { "ok" } else { "unavailable" },
        }),
    )
}

async fn metrics_endpoint(State(state): State<AppState>) -> impl IntoResponse {
    let active_calls = tokio::time::timeout(
        Duration::from_secs(1),
        sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM call_history \
             WHERE ended_at IS NULL AND started_at >= now() - INTERVAL '12 hours'",
        )
        .fetch_one(&state.pool),
    )
    .await
    .ok()
    .and_then(Result::ok);

    let (audio_rooms, audio_peers) = state.call_audio.active_rooms_and_peers();
    let body = state
        .metrics
        .render_prometheus(active_calls, audio_rooms, audio_peers);
    (
        StatusCode::OK,
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        body,
    )
}

async fn meta() -> Json<MetaResponse> {
    Json(MetaResponse {
        service: "messenger-server-api",
        version: env!("CARGO_PKG_VERSION"),
        protocol_version: PROTOCOL_VERSION,
    })
}

/// Builds the full HTTP/WebSocket router with explicit security header and CORS ordering.
pub fn build_router(state: AppState, allowed_origins: &[HeaderValue]) -> Router {
    let cors = if allowed_origins.is_empty() {
        CorsLayer::new()
    } else {
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(allowed_origins.iter().cloned()))
            .allow_methods([
                Method::GET,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
            ])
            .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
            .allow_credentials(true)
    };

    let x_request_id = header::HeaderName::from_static("x-request-id");

    let metrics_state = state.clone();

    Router::new()
        .route("/health", get(health))
        .route("/readyz", get(readyz))
        .route("/metrics", get(metrics_endpoint))
        .route("/api/v1/meta", get(meta))
        .nest("/api/v1/auth", routes::auth::router())
        .nest("/api/v1/admin/users", routes::admin::router())
        .nest("/api/v1/admin/audit-logs", routes::admin::audit_router())
        .nest("/api/v1/users", routes::users::router())
        .nest("/api/v1/users", routes::files::user_avatar_router())
        .nest("/api/v1/chats", routes::chats::router())
        .nest("/api/v1/chats", routes::messages::router())
        .nest("/api/v1/chats", routes::files::chat_upload_router())
        .nest("/api/v1/chats", routes::voice::chat_router())
        .nest("/api/v1/chats", routes::calls::chat_router())
        .nest("/api/v1/chats", routes::search::chat_router())
        .nest("/api/v1/chats", routes::polls::chat_router())
        .nest("/api/v1/calls", routes::calls::router())
        .nest("/api/v1/files", routes::files::download_router())
        .nest("/api/v1/voice", routes::voice::router())
        .nest("/api/v1/search", routes::search::global_router())
        .nest("/api/v1/link-preview", routes::link_preview::router())
        .nest("/api/v1/polls", routes::polls::router())
        .nest("/api/v1/departments", routes::departments::router())
        .nest("/api/v1/departments", routes::kanban::router())
        .route("/ws/v1", get(routes::ws::ws_upgrade))
        .route(
            "/ws/v1/calls/{call_id}/audio",
            get(routes::call_audio::ws_upgrade),
        )
        .route(
            "/ws/v1/calls/{call_id}/screen",
            get(routes::call_screen::ws_upgrade),
        )
        .with_state(state)
        .layer(middleware::from_fn_with_state(
            metrics_state,
            metrics::http_metrics_middleware,
        ))
        .layer(cors)
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::X_FRAME_OPTIONS,
            HeaderValue::from_static("DENY"),
        ))
        .layer(SetResponseHeaderLayer::if_not_present(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        ))
        .layer(PropagateRequestIdLayer::new(x_request_id.clone()))
        .layer(TraceLayer::new_for_http())
        .layer(SetRequestIdLayer::new(x_request_id, MakeRequestUuid))
}
