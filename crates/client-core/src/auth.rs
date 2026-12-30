//! Auth session manager with double-checked single-flight refresh coalescing.

use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use messenger_protocol::auth::{
    AuthTokenResponse, ChangePasswordRequest, LoginRequest, WsTicketResponse,
};
use messenger_protocol::error::{ApiErrorCode, ProblemDetails};
use messenger_protocol::user::UserSummaryDto;
use reqwest::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use reqwest::{Method, Response, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::{Mutex, RwLock};

use crate::ClientConfig;
use crate::error::{ClientError, ClientResult};
use crate::http::HttpClients;
use crate::storage::TokenStorage;

const REFRESH_COOKIE_NAME: &str = "messenger_refresh";

#[derive(Debug, Clone)]
pub struct AccessSession {
    pub access_token: String,
    pub expires_at: DateTime<Utc>,
    pub user: UserSummaryDto,
}

pub struct AuthSessionManager {
    clients: HttpClients,
    storage: Arc<dyn TokenStorage>,
    session: RwLock<Option<AccessSession>>,
    refresh_lock: Mutex<()>,
}

impl std::fmt::Debug for AuthSessionManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthSessionManager")
            .field("base_url", &self.clients.base_url)
            .finish_non_exhaustive()
    }
}

impl AuthSessionManager {
    pub fn new(config: &ClientConfig, storage: Arc<dyn TokenStorage>) -> ClientResult<Self> {
        let clients = HttpClients::build(config)?;
        Ok(Self {
            clients,
            storage,
            session: RwLock::new(None),
            refresh_lock: Mutex::new(()),
        })
    }

    pub const fn clients(&self) -> &HttpClients {
        &self.clients
    }

    pub async fn current_session(&self) -> Option<AccessSession> {
        self.session.read().await.clone()
    }

    pub async fn login(&self, username: &str, password: &str) -> ClientResult<UserSummaryDto> {
        let url = self.clients.endpoint("/api/v1/auth/login")?;
        let resp = self
            .clients
            .api
            .post(url)
            .json(&LoginRequest {
                username: username.trim().to_owned(),
                password: password.to_owned(),
            })
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;

        let (auth, user) = self.consume_auth_response(resp).await?;
        let _ = auth;
        Ok(user)
    }

    /// Restores session on startup from OS keyring via `/api/v1/auth/refresh`.
    pub async fn restore_session(&self) -> ClientResult<Option<UserSummaryDto>> {
        let Some(saved) = self.storage.load_refresh_token(&self.clients.server_key)? else {
            return Ok(None);
        };

        let _guard = self.refresh_lock.lock().await;
        match self.execute_refresh(&saved).await {
            Ok(user) => Ok(Some(user)),
            Err(ClientError::Unauthorized(_) | ClientError::Forbidden(_)) => {
                let _ = self.storage.clear_refresh_token(&self.clients.server_key);
                *self.session.write().await = None;
                Ok(None)
            }
            Err(err) => Err(err),
        }
    }

    /// Single-flight refresh: if another concurrent caller already rotated `failed_token`,
    /// skips the network call and returns immediately.
    pub async fn refresh_if_needed(&self, failed_token: &str) -> ClientResult<String> {
        let _guard = self.refresh_lock.lock().await;

        if let Some(current) = self.session.read().await.as_ref()
            && current.access_token != failed_token
        {
            return Ok(current.access_token.clone());
        }

        let saved = self
            .storage
            .load_refresh_token(&self.clients.server_key)?
            .ok_or_else(|| ClientError::Unauthorized("no stored refresh token".to_owned()))?;

        self.execute_refresh(&saved).await?;
        self.session
            .read()
            .await
            .as_ref()
            .map(|s| s.access_token.clone())
            .ok_or_else(|| ClientError::Unauthorized("session cleared during refresh".to_owned()))
    }

    pub async fn logout(&self) -> ClientResult<()> {
        let _guard = self.refresh_lock.lock().await;
        let saved = self.storage.load_refresh_token(&self.clients.server_key)?;
        if let Some(refresh) = saved {
            let url = self.clients.endpoint("/api/v1/auth/logout")?;
            let _ = self
                .clients
                .api
                .post(url)
                .header(COOKIE, format!("{REFRESH_COOKIE_NAME}={refresh}"))
                .send()
                .await;
        }
        *self.session.write().await = None;
        self.storage.clear_refresh_token(&self.clients.server_key)
    }

    /// Changes the signed-in user's password via `POST /api/v1/auth/password`.
    /// The server revokes all refresh tokens on success, so the local session is cleared.
    pub async fn change_password(
        &self,
        current_password: &str,
        new_password: &str,
    ) -> ClientResult<()> {
        let payload = ChangePasswordRequest {
            current_password: current_password.to_owned(),
            new_password: new_password.to_owned(),
        };
        let token = self.bearer_token().await?;
        let resp = self
            .send_authorized(
                Method::POST,
                "/api/v1/auth/password",
                &token,
                Some(&payload),
            )
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            let err = map_error_response(resp).await;
            if is_wrong_current_password(&err) {
                return Err(ClientError::Unauthorized(
                    "Неверный текущий пароль".to_owned(),
                ));
            }
            let refreshed = self.refresh_if_needed(&token).await?;
            let retry = self
                .send_authorized(
                    Method::POST,
                    "/api/v1/auth/password",
                    &refreshed,
                    Some(&payload),
                )
                .await?;
            if retry.status() == StatusCode::UNAUTHORIZED {
                let retry_err = map_error_response(retry).await;
                if is_wrong_current_password(&retry_err) {
                    return Err(ClientError::Unauthorized(
                        "Неверный текущий пароль".to_owned(),
                    ));
                }
                return Err(retry_err);
            }
            if !retry.status().is_success() {
                return Err(map_error_response(retry).await);
            }
        } else if !resp.status().is_success() {
            return Err(map_error_response(resp).await);
        }

        *self.session.write().await = None;
        let _ = self.storage.clear_refresh_token(&self.clients.server_key);
        Ok(())
    }

    pub async fn fetch_me(&self) -> ClientResult<UserSummaryDto> {
        let user: UserSummaryDto = self
            .request_json(Method::GET, "/api/v1/auth/me", Option::<&()>::None)
            .await?;
        if let Some(s) = self.session.write().await.as_mut() {
            s.user = user.clone();
        }
        Ok(user)
    }

    pub async fn issue_ws_ticket(&self) -> ClientResult<WsTicketResponse> {
        self.request_json(Method::POST, "/api/v1/auth/ws-ticket", Option::<&()>::None)
            .await
    }

    pub async fn list_active_sessions(
        &self,
    ) -> ClientResult<Vec<messenger_protocol::auth::ActiveSessionDto>> {
        let token = self.bearer_token().await?;
        let saved = self.storage.load_refresh_token(&self.clients.server_key)?;
        let url = self.clients.endpoint("/api/v1/auth/sessions")?;
        let mut req = self.clients.api.get(url).bearer_auth(token);
        if let Some(refresh) = saved {
            req = req.header(COOKIE, format!("{REFRESH_COOKIE_NAME}={refresh}"));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(map_error_response(resp).await);
        }
        resp.json()
            .await
            .map_err(|e| ClientError::Serialization(e.to_string()))
    }

    pub async fn revoke_other_sessions(&self) -> ClientResult<u64> {
        let token = self.bearer_token().await?;
        let saved = self.storage.load_refresh_token(&self.clients.server_key)?;
        let url = self
            .clients
            .endpoint("/api/v1/auth/sessions/revoke-others")?;
        let mut req = self.clients.api.post(url).bearer_auth(token);
        if let Some(refresh) = saved {
            req = req.header(COOKIE, format!("{REFRESH_COOKIE_NAME}={refresh}"));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;
        if !resp.status().is_success() {
            return Err(map_error_response(resp).await);
        }
        let body: messenger_protocol::auth::RevokeOtherSessionsResponse = resp
            .json()
            .await
            .map_err(|e| ClientError::Serialization(e.to_string()))?;
        Ok(body.revoked_count)
    }

    pub async fn revoke_session(&self, family_id: uuid::Uuid) -> ClientResult<()> {
        let path = format!("/api/v1/auth/sessions/{family_id}");
        self.send_empty_authorized(Method::DELETE, &path, Option::<&()>::None)
            .await
    }

    pub(crate) async fn bearer_token(&self) -> ClientResult<String> {
        self.session
            .read()
            .await
            .as_ref()
            .map(|s| s.access_token.clone())
            .ok_or_else(|| ClientError::Unauthorized("not signed in".to_owned()))
    }

    /// Executes an authenticated JSON request with automatic single-flight 401 retry.
    pub async fn request_json<B, R>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> ClientResult<R>
    where
        B: Serialize + Sync,
        R: DeserializeOwned,
    {
        let token = self
            .session
            .read()
            .await
            .as_ref()
            .map(|s| s.access_token.clone())
            .ok_or_else(|| ClientError::Unauthorized("not signed in".to_owned()))?;

        let resp = self
            .send_authorized(method.clone(), path, &token, body)
            .await?;
        if resp.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_if_needed(&token).await?;
            let retry_resp = self.send_authorized(method, path, &refreshed, body).await?;
            return parse_json_response(retry_resp).await;
        }

        parse_json_response(resp).await
    }

    /// Executes an authenticated request returning `Ok(None)` on `204 No Content`.
    pub async fn request_optional_json<R: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
    ) -> ClientResult<Option<R>> {
        let token = self.bearer_token().await?;
        let resp = self
            .send_authorized(method.clone(), path, &token, Option::<&()>::None)
            .await?;
        let final_resp = if resp.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_if_needed(&token).await?;
            self.send_authorized(method, path, &refreshed, Option::<&()>::None)
                .await?
        } else {
            resp
        };
        if final_resp.status() == StatusCode::NO_CONTENT {
            return Ok(None);
        }
        parse_json_response(final_resp).await.map(Some)
    }

    /// Executes an authenticated request expecting a 2xx response with no JSON body.
    pub(crate) async fn send_empty_authorized<B: Serialize + Sync>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> ClientResult<()> {
        let token = self
            .session
            .read()
            .await
            .as_ref()
            .map(|s| s.access_token.clone())
            .ok_or_else(|| ClientError::Unauthorized("not signed in".to_owned()))?;

        let resp = self
            .send_authorized(method.clone(), path, &token, body)
            .await?;
        let final_resp = if resp.status() == StatusCode::UNAUTHORIZED {
            let refreshed = self.refresh_if_needed(&token).await?;
            self.send_authorized(method, path, &refreshed, body).await?
        } else {
            resp
        };

        if !final_resp.status().is_success() {
            return Err(map_error_response(final_resp).await);
        }
        Ok(())
    }

    async fn send_authorized<B: Serialize + Sync>(
        &self,
        method: Method,
        path: &str,
        bearer: &str,
        body: Option<&B>,
    ) -> ClientResult<Response> {
        let url = self.clients.endpoint(path)?;
        let mut req = self
            .clients
            .api
            .request(method, url)
            .header(AUTHORIZATION, format!("Bearer {bearer}"));
        if let Some(payload) = body {
            req = req.json(payload);
        }
        req.send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))
    }

    async fn execute_refresh(&self, raw_refresh: &str) -> ClientResult<UserSummaryDto> {
        let url = self.clients.endpoint("/api/v1/auth/refresh")?;
        let resp = self
            .clients
            .api
            .post(url)
            .header(COOKIE, format!("{REFRESH_COOKIE_NAME}={raw_refresh}"))
            .send()
            .await
            .map_err(|e| ClientError::Network(e.to_string()))?;

        let (_, user) = self.consume_auth_response(resp).await?;
        Ok(user)
    }

    async fn consume_auth_response(
        &self,
        resp: Response,
    ) -> ClientResult<(AuthTokenResponse, UserSummaryDto)> {
        if !resp.status().is_success() {
            return Err(map_error_response(resp).await);
        }

        let new_refresh = extract_refresh_cookie(resp.headers());
        let auth: AuthTokenResponse = resp
            .json()
            .await
            .map_err(|e| ClientError::Serialization(e.to_string()))?;

        if let Some(token) = new_refresh {
            self.storage
                .save_refresh_token(&self.clients.server_key, &token)?;
        }

        let user = auth.user.clone();
        *self.session.write().await = Some(AccessSession {
            access_token: auth.access_token.clone(),
            expires_at: auth.expires_at,
            user: user.clone(),
        });

        Ok((auth, user))
    }
}

fn is_wrong_current_password(err: &ClientError) -> bool {
    matches!(err, ClientError::Unauthorized(msg) if msg.to_lowercase().contains("current password"))
}

fn extract_refresh_cookie(headers: &reqwest::header::HeaderMap) -> Option<String> {
    let prefix = format!("{REFRESH_COOKIE_NAME}=");
    for val in headers.get_all(SET_COOKIE) {
        let Ok(raw) = val.to_str() else {
            continue;
        };
        if let Some(pair) = raw.split(';').next()
            && let Some(token) = pair.trim().strip_prefix(&prefix)
            && !token.is_empty()
        {
            return Some(token.to_owned());
        }
    }
    None
}

pub(crate) async fn parse_json_response<T: DeserializeOwned>(resp: Response) -> ClientResult<T> {
    if !resp.status().is_success() {
        return Err(map_error_response(resp).await);
    }
    resp.json()
        .await
        .map_err(|e| ClientError::Serialization(e.to_string()))
}

pub(crate) async fn map_error_response(resp: Response) -> ClientError {
    let status = resp.status();
    let status_code = status.as_u16();
    let text = resp.text().await.unwrap_or_default();
    let problem = serde_json::from_str::<ProblemDetails>(&text).unwrap_or(ProblemDetails {
        code: match status {
            StatusCode::UNAUTHORIZED => ApiErrorCode::Unauthorized,
            StatusCode::FORBIDDEN => ApiErrorCode::Forbidden,
            StatusCode::NOT_FOUND => ApiErrorCode::NotFound,
            StatusCode::CONFLICT => ApiErrorCode::Conflict,
            StatusCode::TOO_MANY_REQUESTS => ApiErrorCode::RateLimited,
            _ => ApiErrorCode::Internal,
        },
        message: if text.is_empty() {
            status.to_string()
        } else {
            text
        },
        field_errors: BTreeMap::new(),
        request_id: None,
    });

    match status {
        StatusCode::UNAUTHORIZED => ClientError::Unauthorized(problem.message),
        StatusCode::FORBIDDEN => ClientError::Forbidden(problem.message),
        _ => ClientError::Api {
            status: status_code,
            problem,
        },
    }
}
