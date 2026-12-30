//! Post-authentication per-user and unauthenticated IP fixed-window rate limiters.
//!
//! Fixes legacy .NET bug where `UseRateLimiter` ran *before* `UseAuthentication`:
//! authenticated routes invoke `check_user` strictly *after* `CurrentUser` JWT extraction.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::Json;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use messenger_domain::ids::UserId;
use messenger_protocol::error::{ApiErrorCode, ProblemDetails};

const MAX_TRACKED_KEYS: usize = 16_384;

#[derive(Debug, Clone, Copy)]
struct WindowBucket {
    count: u32,
    window_start: Instant,
}

#[derive(Debug)]
struct FixedWindowTable<K> {
    limit: u32,
    window: Duration,
    entries: Mutex<HashMap<K, WindowBucket>>,
}

impl<K: Eq + std::hash::Hash + Copy> FixedWindowTable<K> {
    fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit: limit.max(1),
            window,
            entries: Mutex::new(HashMap::new()),
        }
    }

    fn check(&self, key: K) -> Result<(), u64> {
        let now = Instant::now();
        let mut map = self
            .entries
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        if map.len() >= MAX_TRACKED_KEYS {
            map.retain(|_, b| now.duration_since(b.window_start) < self.window);
        }

        let bucket = map.entry(key).or_insert(WindowBucket {
            count: 0,
            window_start: now,
        });
        let elapsed = now.duration_since(bucket.window_start);
        if elapsed >= self.window {
            bucket.count = 1;
            bucket.window_start = now;
            return Ok(());
        }
        if bucket.count >= self.limit {
            let remaining = self.window.saturating_sub(elapsed).as_secs().max(1);
            return Err(remaining);
        }
        bucket.count += 1;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RateLimitConfig {
    pub api_per_user_per_min: u32,
    pub auth_per_ip_per_min: u32,
    pub window: Duration,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            api_per_user_per_min: 300,
            auth_per_ip_per_min: 30,
            window: Duration::from_secs(60),
        }
    }
}

#[derive(Debug)]
pub struct RateLimiter {
    users: FixedWindowTable<UserId>,
    ips: FixedWindowTable<IpAddr>,
}

impl RateLimiter {
    pub fn new(cfg: RateLimitConfig) -> Self {
        Self {
            users: FixedWindowTable::new(cfg.api_per_user_per_min, cfg.window),
            ips: FixedWindowTable::new(cfg.auth_per_ip_per_min, cfg.window),
        }
    }

    /// Checks per-user quota strictly *after* JWT authentication has succeeded.
    pub fn check_user(&self, user_id: UserId) -> Result<(), Response> {
        self.users
            .check(user_id)
            .map_err(too_many_requests_response)
    }

    pub fn check_ip(&self, ip: IpAddr) -> Result<(), Response> {
        self.ips.check(ip).map_err(too_many_requests_response)
    }
}

fn too_many_requests_response(retry_after_secs: u64) -> Response {
    let body = ProblemDetails {
        code: ApiErrorCode::RateLimited,
        message: format!("Rate limit exceeded. Retry after {retry_after_secs}s."),
        field_errors: std::collections::BTreeMap::new(),
        request_id: None,
    };
    let mut response = (StatusCode::TOO_MANY_REQUESTS, Json(body)).into_response();
    if let Ok(val) = HeaderValue::from_str(&retry_after_secs.to_string()) {
        response.headers_mut().insert(header::RETRY_AFTER, val);
    }
    response
}
