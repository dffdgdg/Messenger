//! `LiveKit` SFU adapter (HS256 room tokens + Twirp `RoomService` API + ephemeral HMAC-SHA1 TURN).

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use chrono::Utc;
use hmac::{Hmac, Mac as _};
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::UserId;
use messenger_server_app::ports::{CallMediaProvider, CallRoomCredentials, IceServerRecord};
use serde::Serialize;
use sha1::Sha1;

type HmacSha1 = Hmac<Sha1>;

#[derive(Debug, Clone)]
pub struct LiveKitConfig {
    /// WebSocket SFU endpoint returned to clients (e.g., `ws://127.0.0.1:7880`).
    pub sfu_url: String,
    /// HTTP Twirp API base URL used by `server-api` (e.g., `http://127.0.0.1:7880`).
    pub api_url: String,
    pub api_key: String,
    pub api_secret: String,
    pub turn_urls: Vec<String>,
    pub turn_secret: Option<String>,
    pub token_ttl_seconds: u64,
}

impl LiveKitConfig {
    pub fn disabled_dev() -> Self {
        Self {
            sfu_url: String::new(),
            api_url: String::new(),
            api_key: String::new(),
            api_secret: String::new(),
            turn_urls: Vec::new(),
            turn_secret: None,
            token_ttl_seconds: 900,
        }
    }

    pub fn is_enabled(&self) -> bool {
        !self.sfu_url.trim().is_empty()
            && !self.api_key.trim().is_empty()
            && !self.api_secret.trim().is_empty()
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct VideoGrant {
    #[serde(skip_serializing_if = "Option::is_none")]
    room_create: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    room_admin: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    room_join: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    room: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_publish: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_subscribe: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    can_publish_data: Option<bool>,
}

#[derive(Debug, Serialize)]
struct LiveKitClaims {
    iss: String,
    sub: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    nbf: i64,
    exp: i64,
    video: VideoGrant,
}

#[derive(Debug, Serialize)]
struct CreateRoomPayload<'a> {
    name: &'a str,
    empty_timeout: u32,
    max_participants: u32,
}

#[derive(Debug, Serialize)]
struct RemoveParticipantPayload<'a> {
    room: &'a str,
    identity: String,
}

#[derive(Clone)]
pub struct LiveKitProvider {
    cfg: LiveKitConfig,
    http: reqwest::Client,
}

impl std::fmt::Debug for LiveKitProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveKitProvider")
            .field("enabled", &self.cfg.is_enabled())
            .field("sfu_url", &self.cfg.sfu_url)
            .finish_non_exhaustive()
    }
}

impl LiveKitProvider {
    pub fn new(cfg: LiveKitConfig) -> DomainResult<Self> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|_| DomainError::internal("failed to build LiveKit HTTP client"))?;
        Ok(Self { cfg, http })
    }

    pub fn is_enabled(&self) -> bool {
        self.cfg.is_enabled()
    }

    fn sign_token(
        &self,
        sub: String,
        name: Option<String>,
        grant: VideoGrant,
        ttl_seconds: u64,
    ) -> DomainResult<String> {
        let now = Utc::now().timestamp();
        let ttl = i64::try_from(ttl_seconds).unwrap_or(900);
        let claims = LiveKitClaims {
            iss: self.cfg.api_key.clone(),
            sub,
            name,
            nbf: now - 5,
            exp: now + ttl,
            video: grant,
        };
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(self.cfg.api_secret.as_bytes()),
        )
        .map_err(|_| DomainError::internal("failed to sign LiveKit token"))
    }

    /// Generates time-limited `coturn` REST credentials (`HMAC-SHA1(secret, "{exp}:{uid}")`).
    pub fn issue_ice_servers(&self, user_id: UserId, ttl_seconds: u64) -> Vec<IceServerRecord> {
        let (Some(secret), false) = (
            self.cfg.turn_secret.as_deref().filter(|s| !s.is_empty()),
            self.cfg.turn_urls.is_empty(),
        ) else {
            return Vec::new();
        };

        let expires = Utc::now().timestamp() + i64::try_from(ttl_seconds).unwrap_or(900);
        let username = format!("{expires}:{user_id}");
        let Ok(mut mac) = HmacSha1::new_from_slice(secret.as_bytes()) else {
            return Vec::new();
        };
        mac.update(username.as_bytes());
        let credential = STANDARD.encode(mac.finalize().into_bytes());

        vec![IceServerRecord {
            urls: self.cfg.turn_urls.clone(),
            username: Some(username),
            credential: Some(credential),
        }]
    }

    fn admin_token(&self, room: Option<&str>) -> DomainResult<String> {
        self.sign_token(
            "messenger-server-api".to_owned(),
            None,
            VideoGrant {
                room_create: Some(true),
                room_admin: Some(true),
                room_join: None,
                room: room.map(str::to_owned),
                can_publish: None,
                can_subscribe: None,
                can_publish_data: None,
            },
            60,
        )
    }

    fn twirp_url(&self, path: &str) -> String {
        format!("{}{}", self.cfg.api_url.trim_end_matches('/'), path)
    }
}

impl CallMediaProvider for LiveKitProvider {
    async fn ensure_room(&self, room_name: &str) -> DomainResult<()> {
        if !self.cfg.is_enabled() {
            return Err(DomainError::validation(
                "SFU calls are not configured on this server (set LIVEKIT_URL/KEY/SECRET)",
            ));
        }
        let admin_jwt = self.admin_token(Some(room_name))?;
        let resp = self
            .http
            .post(self.twirp_url("/twirp/livekit.RoomService/CreateRoom"))
            .bearer_auth(admin_jwt)
            .json(&CreateRoomPayload {
                name: room_name,
                empty_timeout: 300,
                max_participants: 200,
            })
            .send()
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "LiveKit CreateRoom request failed");
                DomainError::internal("failed to reach SFU media server")
            })?;
        if !resp.status().is_success() {
            tracing::error!(status = %resp.status(), "LiveKit CreateRoom returned error");
            return Err(DomainError::internal("SFU room creation failed"));
        }
        Ok(())
    }

    fn issue_join_credentials(
        &self,
        room_name: &str,
        user_id: UserId,
        display_name: &str,
        can_publish: bool,
    ) -> impl std::future::Future<Output = DomainResult<CallRoomCredentials>> + Send {
        let res = if self.cfg.is_enabled() {
            self.sign_token(
                format!("user_{user_id}"),
                Some(display_name.to_owned()),
                VideoGrant {
                    room_create: None,
                    room_admin: None,
                    room_join: Some(true),
                    room: Some(room_name.to_owned()),
                    can_publish: Some(can_publish),
                    can_subscribe: Some(true),
                    can_publish_data: Some(false),
                },
                self.cfg.token_ttl_seconds,
            )
            .map(|access_token| CallRoomCredentials {
                room_name: room_name.to_owned(),
                sfu_url: self.cfg.sfu_url.clone(),
                access_token,
                ttl_seconds: self.cfg.token_ttl_seconds,
                ice_servers: self.issue_ice_servers(user_id, self.cfg.token_ttl_seconds),
            })
        } else {
            Err(DomainError::validation(
                "SFU calls are not configured on this server (set LIVEKIT_URL/KEY/SECRET)",
            ))
        };
        std::future::ready(res)
    }

    async fn remove_participant(&self, room_name: &str, user_id: UserId) -> DomainResult<()> {
        if !self.cfg.is_enabled() {
            return Ok(());
        }
        let admin_jwt = self.admin_token(Some(room_name))?;
        let resp = self
            .http
            .post(self.twirp_url("/twirp/livekit.RoomService/RemoveParticipant"))
            .bearer_auth(admin_jwt)
            .json(&RemoveParticipantPayload {
                room: room_name,
                identity: format!("user_{user_id}"),
            })
            .send()
            .await
            .map_err(|err| {
                tracing::warn!(error = %err, "LiveKit RemoveParticipant request failed");
                DomainError::internal("failed to remove participant from SFU")
            })?;
        if !resp.status().is_success() && resp.status() != reqwest::StatusCode::NOT_FOUND {
            tracing::warn!(status = %resp.status(), "LiveKit RemoveParticipant error");
        }
        Ok(())
    }
}
