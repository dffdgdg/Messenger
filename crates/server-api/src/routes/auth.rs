use std::net::{IpAddr, SocketAddr};

use axum::Json;
use axum::Router;
use axum::extract::{ConnectInfo, FromRequestParts, Path, State};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::response::{IntoResponse as _, Response};
use axum::routing::{delete, get, post};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use messenger_protocol::auth::{
    ActiveSessionDto, AuthTokenResponse, ChangePasswordRequest, LoginRequest,
    RevokeOtherSessionsResponse, WsTicketResponse,
};
use messenger_protocol::user::UserSummaryDto;
use messenger_server_app::ports::PresenceStore as _;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::to_user_summary;
use crate::state::AppState;

pub const REFRESH_COOKIE_NAME: &str = "messenger_refresh";
const REFRESH_COOKIE_PATH: &str = "/api/v1/auth";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/login", post(login))
        .route("/refresh", post(refresh))
        .route("/logout", post(logout))
        .route("/me", get(me))
        .route("/password", post(change_password))
        .route("/ws-ticket", post(issue_ws_ticket))
        .route("/sessions", get(list_sessions))
        .route("/sessions/revoke-others", post(revoke_other_sessions))
        .route("/sessions/{family_id}", delete(revoke_session))
}

fn build_refresh_cookie(value: String, max_age_secs: i64, secure: bool) -> Cookie<'static> {
    Cookie::build((REFRESH_COOKIE_NAME, value))
        .http_only(true)
        .same_site(SameSite::Strict)
        .secure(secure)
        .path(REFRESH_COOKIE_PATH)
        .max_age(time::Duration::seconds(max_age_secs))
        .build()
}

fn clear_refresh_cookie(secure: bool) -> Cookie<'static> {
    Cookie::build((REFRESH_COOKIE_NAME, ""))
        .http_only(true)
        .same_site(SameSite::Strict)
        .secure(secure)
        .path(REFRESH_COOKIE_PATH)
        .max_age(time::Duration::seconds(0))
        .build()
}

/// Extracts client IP strictly trusting `X-Forwarded-For` ONLY when the direct TCP peer
/// is listed in `TRUSTED_PROXIES` (prevents spoofing by direct clients).
struct OptionalPeerIp(Option<IpAddr>);

impl FromRequestParts<AppState> for OptionalPeerIp {
    type Rejection = std::convert::Infallible;

    fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> impl std::future::Future<Output = Result<Self, Self::Rejection>> + Send {
        let direct_ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|ci| ci.0.ip());
        let resolved = direct_ip.map(|peer| {
            if !state.trusted_proxies.contains(&peer) {
                return peer;
            }
            parts
                .headers
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .and_then(|raw| {
                    raw.split(',')
                        .rev()
                        .map(str::trim)
                        .filter_map(|s| s.parse::<IpAddr>().ok())
                        .find(|ip| !state.trusted_proxies.contains(ip))
                })
                .unwrap_or(peer)
        });
        std::future::ready(Ok(Self(resolved)))
    }
}

async fn login(
    State(state): State<AppState>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    jar: CookieJar,
    Json(req): Json<LoginRequest>,
) -> Response {
    if let Some(ip) = peer_ip
        && let Err(resp) = state.rate_limiter.check_ip(ip)
    {
        return resp;
    }
    let session = match state.auth.login(&req.username, &req.password).await {
        Ok(s) => s,
        Err(err) => return ApiError(err).into_response(),
    };
    let max_age = (session.refresh_expires_at - chrono::Utc::now())
        .num_seconds()
        .max(0);
    let cookie = build_refresh_cookie(session.refresh_token, max_age, state.cookie_secure);
    let is_online = state
        .presence
        .is_online(session.user.id)
        .await
        .unwrap_or(false);

    (
        jar.add(cookie),
        Json(AuthTokenResponse {
            access_token: session.access_token,
            expires_at: session.access_expires_at,
            user: to_user_summary(session.user, is_online),
        }),
    )
        .into_response()
}

async fn refresh(
    State(state): State<AppState>,
    OptionalPeerIp(peer_ip): OptionalPeerIp,
    jar: CookieJar,
) -> Response {
    if let Some(ip) = peer_ip
        && let Err(resp) = state.rate_limiter.check_ip(ip)
    {
        return resp;
    }
    let raw = jar
        .get(REFRESH_COOKIE_NAME)
        .map_or_default(|c| c.value().to_owned());

    let session = match state.auth.refresh(&raw).await {
        Ok(session) => session,
        Err(err) => {
            let cleared = jar.add(clear_refresh_cookie(state.cookie_secure));
            return (cleared, ApiError(err)).into_response();
        }
    };

    let max_age = (session.refresh_expires_at - chrono::Utc::now())
        .num_seconds()
        .max(0);
    let cookie = build_refresh_cookie(session.refresh_token, max_age, state.cookie_secure);
    let is_online = state
        .presence
        .is_online(session.user.id)
        .await
        .unwrap_or(false);

    (
        jar.add(cookie),
        Json(AuthTokenResponse {
            access_token: session.access_token,
            expires_at: session.access_expires_at,
            user: to_user_summary(session.user, is_online),
        }),
    )
        .into_response()
}

async fn logout(
    State(state): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, StatusCode), ApiError> {
    let raw = jar.get(REFRESH_COOKIE_NAME).map(|c| c.value().to_owned());
    state.auth.logout(raw.as_deref()).await?;
    Ok((
        jar.add(clear_refresh_cookie(state.cookie_secure)),
        StatusCode::NO_CONTENT,
    ))
}

async fn me(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
) -> Result<Json<UserSummaryDto>, ApiError> {
    let profile = state.auth.get_me(claims.user_id).await?;
    let is_online = state.presence.is_online(profile.id).await.unwrap_or(false);
    Ok(Json(to_user_summary(profile, is_online)))
}

async fn change_password(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    jar: CookieJar,
    Json(req): Json<ChangePasswordRequest>,
) -> Result<(CookieJar, StatusCode), ApiError> {
    state
        .auth
        .change_password(claims.user_id, &req.current_password, &req.new_password)
        .await?;
    Ok((
        jar.add(clear_refresh_cookie(state.cookie_secure)),
        StatusCode::NO_CONTENT,
    ))
}

async fn issue_ws_ticket(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
) -> Result<Json<WsTicketResponse>, ApiError> {
    let ticket = state.auth.issue_ws_ticket(claims.user_id).await?;
    Ok(Json(WsTicketResponse {
        ticket: ticket.ticket,
        expires_at: ticket.expires_at,
    }))
}

async fn list_sessions(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    jar: CookieJar,
) -> Result<Json<Vec<ActiveSessionDto>>, ApiError> {
    let raw = jar.get(REFRESH_COOKIE_NAME).map(|c| c.value().to_owned());
    let (sessions, current_family) = state
        .auth
        .list_active_sessions(claims.user_id, raw.as_deref())
        .await?;
    Ok(Json(
        sessions
            .into_iter()
            .map(|s| ActiveSessionDto {
                is_current: current_family == Some(s.family_id),
                family_id: s.family_id,
                created_at: s.created_at,
                last_active_at: s.last_active_at,
                expires_at: s.expires_at,
            })
            .collect(),
    ))
}

async fn revoke_other_sessions(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    jar: CookieJar,
) -> Result<Json<RevokeOtherSessionsResponse>, ApiError> {
    let raw = jar.get(REFRESH_COOKIE_NAME).map(|c| c.value().to_owned());
    let revoked_count = state
        .auth
        .revoke_other_sessions(claims.user_id, raw.as_deref())
        .await?;
    Ok(Json(RevokeOtherSessionsResponse { revoked_count }))
}

async fn revoke_session(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(family_id): Path<uuid::Uuid>,
) -> Result<StatusCode, ApiError> {
    state.auth.revoke_session(claims.user_id, family_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
