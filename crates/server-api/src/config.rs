use std::net::IpAddr;
use std::path::PathBuf;

use axum::http::HeaderValue;
use messenger_domain::error::{DomainError, DomainResult};
use messenger_server_infra::security::validate_secret;

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub port: u16,
    pub database_url: String,
    pub redis_url: String,
    pub jwt_secret: String,
    pub access_token_ttl_seconds: i64,
    pub cookie_secure: bool,
    pub allowed_origins: Vec<HeaderValue>,
    pub uploads_dir: PathBuf,
    pub max_upload_bytes: u64,
    pub max_avatar_bytes: u64,
    pub api_rate_limit_per_min: u32,
    pub auth_rate_limit_per_min: u32,
    pub trusted_proxies: Vec<IpAddr>,
    pub livekit_url: String,
    pub livekit_api_url: String,
    pub livekit_api_key: String,
    pub livekit_api_secret: String,
    pub turn_urls: Vec<String>,
    pub turn_secret: Option<String>,
}

impl ServerConfig {
    pub fn from_env() -> DomainResult<Self> {
        let database_url = required_env("DATABASE_URL")?;
        let redis_url = required_env("REDIS_URL")?;
        let jwt_secret = required_env("JWT_SECRET")?;
        validate_secret("JWT_SECRET", &jwt_secret)?;

        let port = std::env::var("API_PORT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(8080);

        let access_token_ttl_seconds = std::env::var("ACCESS_TOKEN_TTL_SECONDS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(900);

        let cookie_secure = std::env::var("COOKIE_SECURE").map_or(true, |v| {
            !matches!(v.to_ascii_lowercase().as_str(), "false" | "0" | "no")
        });

        let allowed_origins = parse_allowed_origins(
            std::env::var("ALLOWED_ORIGINS")
                .unwrap_or_default()
                .as_str(),
        )?;

        let uploads_dir =
            std::env::var("UPLOADS_DIR").map_or_else(|_| PathBuf::from("uploads"), PathBuf::from);
        let max_upload_bytes = std::env::var("MAX_UPLOAD_BYTES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(100 * 1024 * 1024);
        let max_avatar_bytes = std::env::var("MAX_AVATAR_BYTES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(10 * 1024 * 1024);
        let api_rate_limit_per_min = std::env::var("API_RATE_LIMIT_PER_MIN")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(300);
        let auth_rate_limit_per_min = std::env::var("AUTH_RATE_LIMIT_PER_MIN")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(30);
        let trusted_proxies = std::env::var("TRUSTED_PROXIES")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<IpAddr>().ok())
            .collect();
        let livekit_url = std::env::var("LIVEKIT_URL").unwrap_or_default();
        let livekit_api_url = std::env::var("LIVEKIT_API_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                livekit_url
                    .replacen("wss://", "https://", 1)
                    .replacen("ws://", "http://", 1)
            });
        let livekit_api_key = std::env::var("LIVEKIT_API_KEY").unwrap_or_default();
        let livekit_api_secret = std::env::var("LIVEKIT_API_SECRET").unwrap_or_default();
        let turn_urls = std::env::var("TURN_URLS")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let turn_secret = std::env::var("TURN_SECRET")
            .ok()
            .filter(|s| !s.trim().is_empty());

        Ok(Self {
            port,
            database_url,
            redis_url,
            jwt_secret,
            access_token_ttl_seconds,
            cookie_secure,
            allowed_origins,
            uploads_dir,
            max_upload_bytes,
            max_avatar_bytes,
            api_rate_limit_per_min,
            auth_rate_limit_per_min,
            trusted_proxies,
            livekit_url,
            livekit_api_url,
            livekit_api_key,
            livekit_api_secret,
            turn_urls,
            turn_secret,
        })
    }
}

fn required_env(name: &str) -> DomainResult<String> {
    std::env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| DomainError::validation(format!("missing required env var {name}")))
}

fn parse_allowed_origins(raw: &str) -> DomainResult<Vec<HeaderValue>> {
    let mut out = Vec::new();
    for entry in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        if entry == "*" {
            return Err(DomainError::validation(
                "ALLOWED_ORIGINS must not contain wildcard '*'",
            ));
        }
        let header = HeaderValue::from_str(entry)
            .map_err(|_| DomainError::validation(format!("invalid origin header: {entry}")))?;
        out.push(header);
    }
    Ok(out)
}
