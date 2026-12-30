//! Real PostgreSQL 17 + Redis integration tests for Slice 1 auth and presence.
//!
//! Requires `TEST_DATABASE_URL` and `TEST_REDIS_URL` pointing to running PostgreSQL 17 and Redis
//! instances (loaded automatically from `deploy/.env` in local scripts).

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use messenger_domain::ids::UserId;
use messenger_protocol::auth::{
    AuthTokenResponse, ChangePasswordRequest, LoginRequest, WsTicketResponse,
};
use messenger_protocol::error::ApiErrorCode;
use messenger_protocol::error::ProblemDetails;
use messenger_server_api::build_router;
use messenger_server_api::routes::auth::REFRESH_COOKIE_NAME;
use messenger_server_api::state::AppState;
use messenger_server_app::ports::{PasswordHasher as _, PresenceStore as _, WsTicketStore as _};
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
use messenger_server_infra::redis_store::{RedisPresenceStore, RedisWsTicketStore};
use serde_json::Value;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tower::ServiceExt as _;
use uuid::Uuid;

struct TestHarness {
    app: axum::Router,
    pool: PgPool,
    hasher: Arc<Argon2PasswordHasher>,
    ws_tickets: Arc<RedisWsTicketStore>,
    presence: Arc<RedisPresenceStore>,
}

async fn setup() -> Option<TestHarness> {
    let Ok(db_url) = std::env::var("TEST_DATABASE_URL") else {
        return None;
    };
    let Ok(redis_url) = std::env::var("TEST_REDIS_URL") else {
        return None;
    };

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&db_url)
        .await
        .ok()?;
    let redis_client = redis::Client::open(redis_url.as_str()).ok()?;
    let redis_conn = redis::aio::ConnectionManager::new(redis_client.clone())
        .await
        .ok()?;

    let hasher = Arc::new(Argon2PasswordHasher::new().ok()?);
    let tokens = Arc::new(
        JwtTokenIssuer::new(
            "integration-test-jwt-secret-key-at-least-32-bytes-long",
            900,
        )
        .ok()?,
    );
    let state = AppState::wire(
        pool.clone(),
        redis_client,
        redis_conn,
        Arc::clone(&hasher),
        tokens,
        true,
    );
    let ws_tickets = Arc::clone(&state.ws_tickets);
    let presence = Arc::clone(&state.presence);

    Some(TestHarness {
        app: build_router(state, &[]),
        pool,
        hasher,
        ws_tickets,
        presence,
    })
}

async fn insert_user(
    pool: &PgPool,
    hasher: &Argon2PasswordHasher,
    password: &str,
) -> Result<(i64, String), Box<dyn std::error::Error>> {
    let username = format!("u_{}", Uuid::new_v4().simple());
    let short_username: String = username.chars().take(24).collect();
    let hash = hasher.hash_password(password.to_owned()).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash) VALUES ($1, $2) RETURNING id",
    )
    .bind(&short_username)
    .bind(&hash)
    .fetch_one(pool)
    .await?;
    Ok((id, short_username))
}

async fn read_body_bytes(
    res: axum::response::Response,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let bytes = axum::body::to_bytes(res.into_body(), 1024 * 1024).await?;
    Ok(bytes.to_vec())
}

fn extract_refresh_cookie(headers: &axum::http::HeaderMap) -> Option<String> {
    let set_cookie = headers.get(header::SET_COOKIE)?.to_str().ok()?;
    assert!(set_cookie.contains("HttpOnly"));
    assert!(set_cookie.contains("SameSite=Strict"));
    assert!(set_cookie.contains("Path=/api/v1/auth"));
    let prefix = format!("{REFRESH_COOKIE_NAME}=");
    set_cookie
        .split(';')
        .next()?
        .strip_prefix(&prefix)
        .map(str::to_owned)
}

async fn login_request(
    app: &axum::Router,
    username: &str,
    password: &str,
) -> Result<axum::response::Response, Box<dyn std::error::Error>> {
    let body = serde_json::to_vec(&LoginRequest {
        username: username.to_owned(),
        password: password.to_owned(),
    })?;
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))?;
    Ok(app.clone().oneshot(req).await?)
}

async fn refresh_request(
    app: &axum::Router,
    cookie_val: &str,
) -> Result<axum::response::Response, Box<dyn std::error::Error>> {
    let req = Request::builder()
        .method("POST")
        .uri("/api/v1/auth/refresh")
        .header(
            header::COOKIE,
            format!("{REFRESH_COOKIE_NAME}={cookie_val}"),
        )
        .body(Body::empty())?;
    Ok(app.clone().oneshot(req).await?)
}

#[tokio::test]
async fn login_refresh_reuse_detection_and_multi_dept_head_role()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(h) = setup().await else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (user_id, username) = insert_user(&h.pool, &h.hasher, "StrongPass!123").await?;
    // Verify a single user can head multiple departments (no UNIQUE on head_id).
    let d1: i64 =
        sqlx::query_scalar("INSERT INTO departments (name, head_id) VALUES ($1, $2) RETURNING id")
            .bind(format!("DeptA_{}", Uuid::new_v4().simple()))
            .bind(user_id)
            .fetch_one(&h.pool)
            .await?;
    let d2: i64 =
        sqlx::query_scalar("INSERT INTO departments (name, head_id) VALUES ($1, $2) RETURNING id")
            .bind(format!("DeptB_{}", Uuid::new_v4().simple()))
            .bind(user_id)
            .fetch_one(&h.pool)
            .await?;

    // Wrong password returns 401 ProblemDetails (no ApiResponse wrapper).
    let bad = login_request(&h.app, &username, "wrong-password").await?;
    assert_eq!(bad.status(), StatusCode::UNAUTHORIZED);
    let err: ProblemDetails = serde_json::from_slice(&read_body_bytes(bad).await?)?;
    assert_eq!(err.code, ApiErrorCode::Unauthorized);

    // Valid login succeeds and exposes live `is_department_head = true`.
    let ok = login_request(&h.app, &username, "StrongPass!123").await?;
    assert_eq!(ok.status(), StatusCode::OK);
    let cookie_a = extract_refresh_cookie(ok.headers()).ok_or("missing refresh cookie on login")?;
    let raw_ok = read_body_bytes(ok).await?;
    let json_val: Value = serde_json::from_slice(&raw_ok)?;
    assert!(json_val.get("success").is_none());
    let login_res: AuthTokenResponse = serde_json::from_slice(&raw_ok)?;
    assert!(login_res.user.roles.is_department_head);

    // GET /api/v1/auth/me requires Bearer token.
    let unauth_me = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(unauth_me.status(), StatusCode::UNAUTHORIZED);

    let auth_me = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/me")
                .header(
                    header::AUTHORIZATION,
                    format!("Bearer {}", login_res.access_token),
                )
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(auth_me.status(), StatusCode::OK);

    // Rotate A -> B.
    let rot = refresh_request(&h.app, &cookie_a).await?;
    assert_eq!(rot.status(), StatusCode::OK);
    let cookie_b =
        extract_refresh_cookie(rot.headers()).ok_or("missing refresh cookie on rotation")?;
    assert_ne!(cookie_a, cookie_b);

    // Replaying old token A triggers reuse detection and revokes family (including B).
    let replay = refresh_request(&h.app, &cookie_a).await?;
    assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);
    let after_reuse = refresh_request(&h.app, &cookie_b).await?;
    assert_eq!(after_reuse.status(), StatusCode::UNAUTHORIZED);

    // Cleanup.
    sqlx::query("DELETE FROM departments WHERE id = ANY($1)")
        .bind(vec![d1, d2])
        .execute(&h.pool)
        .await?;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&h.pool)
        .await?;
    Ok(())
}

#[tokio::test]
async fn session_limit_password_change_ban_and_ws_ticket() -> Result<(), Box<dyn std::error::Error>>
{
    let Some(h) = setup().await else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (user_id, username) = insert_user(&h.pool, &h.hasher, "InitialPass!1").await?;

    // Log in 6 times; max_active_sessions = 5 so the 1st token must be revoked.
    let mut cookies = Vec::new();
    let mut last_access = String::new();
    for _ in 0..6 {
        let res = login_request(&h.app, &username, "InitialPass!1").await?;
        assert_eq!(res.status(), StatusCode::OK);
        let cookie = extract_refresh_cookie(res.headers()).ok_or("missing cookie")?;
        let auth: AuthTokenResponse = serde_json::from_slice(&read_body_bytes(res).await?)?;
        last_access = auth.access_token;
        cookies.push(cookie);
    }

    let oldest = refresh_request(&h.app, &cookies[0]).await?;
    assert_eq!(oldest.status(), StatusCode::UNAUTHORIZED);

    // Issue single-use WS ticket over HTTP, verify atomic single consumption.
    let ticket_res = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/ws-ticket")
                .header(header::AUTHORIZATION, format!("Bearer {last_access}"))
                .body(Body::empty())?,
        )
        .await?;
    assert_eq!(ticket_res.status(), StatusCode::OK);
    let ticket: WsTicketResponse = serde_json::from_slice(&read_body_bytes(ticket_res).await?)?;
    assert_eq!(
        h.ws_tickets.consume_ticket(&ticket.ticket).await?,
        Some(UserId(user_id))
    );
    assert_eq!(h.ws_tickets.consume_ticket(&ticket.ticket).await?, None);

    // Multi-tab presence transitions.
    let uid = UserId(user_id);
    assert!(h.presence.mark_connected(uid, "tab-1").await?);
    assert!(!h.presence.mark_connected(uid, "tab-2").await?);
    assert!(!h.presence.mark_disconnected(uid, "tab-1").await?);
    assert!(h.presence.is_online(uid).await?);
    assert!(h.presence.mark_disconnected(uid, "tab-2").await?);
    assert!(!h.presence.is_online(uid).await?);

    // Change password revokes all active refresh tokens immediately.
    let cp_body = serde_json::to_vec(&ChangePasswordRequest {
        current_password: "InitialPass!1".to_owned(),
        new_password: "UpdatedPass!2".to_owned(),
    })?;
    let cp = h
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/auth/password")
                .header(header::AUTHORIZATION, format!("Bearer {last_access}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(cp_body))?,
        )
        .await?;
    assert_eq!(cp.status(), StatusCode::NO_CONTENT);

    let revoked = refresh_request(&h.app, &cookies[5]).await?;
    assert_eq!(revoked.status(), StatusCode::UNAUTHORIZED);

    // Ban revokes freshly issued session on refresh.
    let fresh = login_request(&h.app, &username, "UpdatedPass!2").await?;
    assert_eq!(fresh.status(), StatusCode::OK);
    let fresh_cookie = extract_refresh_cookie(fresh.headers()).ok_or("missing fresh cookie")?;

    sqlx::query("UPDATE users SET is_banned = true WHERE id = $1")
        .bind(user_id)
        .execute(&h.pool)
        .await?;
    let banned = refresh_request(&h.app, &fresh_cookie).await?;
    assert_eq!(banned.status(), StatusCode::FORBIDDEN);

    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&h.pool)
        .await?;
    Ok(())
}
