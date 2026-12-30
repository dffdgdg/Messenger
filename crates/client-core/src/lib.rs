//! Headless messenger client core decoupled from any GUI framework.
//!
//! Design invariants (fixing legacy .NET client bugs):
//! - Separate `reqwest::Client` instances for API calls (15s timeout) and file transfers (no total cutoff).
//! - OS keyring storage (`keyring` v3) instead of predictable PBKDF2/AES keys.
//! - Double-checked single-flight token refresh (concurrent 401s trigger exactly one `/refresh`).
//! - Single-writer SQLite WAL cache + FTS5 + persistent offline outbox (proper multi-statement tx).
//! - Typed `/ws/v1` client authenticating via single-use ticket (JWT never appears in URLs).
//! - Zero UI framework dependencies so desktop (`Iced`) and future mobile (`uniffi`) stay thin.

pub mod api;
pub mod auth;
pub mod cache;
pub mod error;
pub mod features_api;
pub mod http;
pub mod storage;
pub mod ws;

use std::time::Duration;

/// Explicit timeout budgets preventing the legacy shared-`HttpClient` 30s download failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientConfig {
    pub api_base_url: String,
    pub api_timeout: Duration,
    pub connect_timeout: Duration,
    pub download_read_timeout: Duration,
    pub max_concurrent_downloads: usize,
    pub image_mem_cache_bytes: u64,
    pub image_disk_cache_bytes: u64,
    pub ws_heartbeat_interval: Duration,
    pub ws_reconnect_min_backoff: Duration,
    pub ws_reconnect_max_backoff: Duration,
}

impl ClientConfig {
    pub fn new(api_base_url: impl Into<String>) -> Self {
        Self {
            api_base_url: api_base_url.into(),
            api_timeout: Duration::from_secs(15),
            connect_timeout: Duration::from_secs(5),
            download_read_timeout: Duration::from_secs(60),
            max_concurrent_downloads: 3,
            image_mem_cache_bytes: 64 * 1024 * 1024,
            image_disk_cache_bytes: 256 * 1024 * 1024,
            ws_heartbeat_interval: Duration::from_secs(25),
            ws_reconnect_min_backoff: Duration::from_secs(1),
            ws_reconnect_max_backoff: Duration::from_secs(30),
        }
    }
}
