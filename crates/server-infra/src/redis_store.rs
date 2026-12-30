//! Redis-backed single-use WebSocket tickets (`GETDEL`) and TTL multi-tab presence (`ZSET`).

use argon2::password_hash::rand_core::{OsRng, RngCore as _};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{Duration, Utc};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::UserId;
use messenger_server_app::ports::{PresenceStore, WsTicket, WsTicketStore};
use redis::AsyncCommands as _;
use redis::aio::ConnectionManager;
use sha2::{Digest as _, Sha256};

const TICKET_BYTES: usize = 32;
const PRESENCE_CONN_TTL_SECS: i64 = 90;

#[expect(
    clippy::needless_pass_by_value,
    reason = "passed directly to Result::map_err"
)]
fn map_redis_err(err: redis::RedisError) -> DomainError {
    tracing::error!(error = %err, "redis operation failed");
    DomainError::internal("cache operation failed")
}

fn ticket_key(raw_ticket: &str) -> String {
    let digest = Sha256::digest(raw_ticket.as_bytes());
    let mut hex = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{byte:02x}");
    }
    format!("ws_ticket:{hex}")
}

fn presence_key(user_id: UserId) -> String {
    format!("presence:conns:{user_id}")
}

#[derive(Clone)]
pub struct RedisWsTicketStore {
    conn: ConnectionManager,
}

impl std::fmt::Debug for RedisWsTicketStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedisWsTicketStore").finish_non_exhaustive()
    }
}

impl RedisWsTicketStore {
    pub const fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }
}

impl WsTicketStore for RedisWsTicketStore {
    async fn issue_ticket(&self, user_id: UserId, ttl_seconds: u64) -> DomainResult<WsTicket> {
        let mut raw = [0_u8; TICKET_BYTES];
        OsRng.fill_bytes(&mut raw);
        let ticket = URL_SAFE_NO_PAD.encode(raw);
        let key = ticket_key(&ticket);

        let mut conn = self.conn.clone();
        conn.set_ex::<_, _, ()>(&key, user_id.get(), ttl_seconds)
            .await
            .map_err(map_redis_err)?;

        let ttl_i64 = i64::try_from(ttl_seconds).unwrap_or(30);
        Ok(WsTicket {
            ticket,
            expires_at: Utc::now() + Duration::seconds(ttl_i64),
        })
    }

    async fn consume_ticket(&self, raw_ticket: &str) -> DomainResult<Option<UserId>> {
        if raw_ticket.trim().is_empty() {
            return Ok(None);
        }
        let key = ticket_key(raw_ticket);
        let mut conn = self.conn.clone();
        let user_id: Option<i64> = conn.get_del(&key).await.map_err(map_redis_err)?;
        Ok(user_id.map(UserId))
    }
}

/// Multi-instance presence store using a Redis `ZSET` scored by connection expiry timestamp.
///
/// If an API replica crashes without running disconnect handlers, dead connections age out
/// automatically once their heartbeat score passes `now`.
#[derive(Clone)]
pub struct RedisPresenceStore {
    conn: ConnectionManager,
}

impl std::fmt::Debug for RedisPresenceStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedisPresenceStore").finish_non_exhaustive()
    }
}

impl RedisPresenceStore {
    pub const fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }
}

impl PresenceStore for RedisPresenceStore {
    async fn mark_connected(&self, user_id: UserId, connection_id: &str) -> DomainResult<bool> {
        let key = presence_key(user_id);
        let now = Utc::now().timestamp();
        let expires = now + PRESENCE_CONN_TTL_SECS;

        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        pipe.atomic()
            .zrembyscore(&key, "-inf", now)
            .zcard(&key)
            .zadd(&key, connection_id, expires)
            .expire(&key, PRESENCE_CONN_TTL_SECS * 2);

        let (_, prev_count, _, _): (i64, i64, i64, bool) =
            pipe.query_async(&mut conn).await.map_err(map_redis_err)?;
        Ok(prev_count == 0)
    }

    async fn mark_disconnected(&self, user_id: UserId, connection_id: &str) -> DomainResult<bool> {
        let key = presence_key(user_id);
        let now = Utc::now().timestamp();

        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        pipe.atomic()
            .zrem(&key, connection_id)
            .zrembyscore(&key, "-inf", now)
            .zcard(&key);

        let (removed, _, remaining): (i64, i64, i64) =
            pipe.query_async(&mut conn).await.map_err(map_redis_err)?;
        Ok(removed > 0 && remaining == 0)
    }

    async fn is_online(&self, user_id: UserId) -> DomainResult<bool> {
        let key = presence_key(user_id);
        let now = Utc::now().timestamp();

        let mut conn = self.conn.clone();
        let count: i64 = conn
            .zcount(&key, now + 1, "+inf")
            .await
            .map_err(map_redis_err)?;
        Ok(count > 0)
    }

    async fn touch_connection(&self, user_id: UserId, connection_id: &str) -> DomainResult<()> {
        let key = presence_key(user_id);
        let expires = Utc::now().timestamp() + PRESENCE_CONN_TTL_SECS;

        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        pipe.atomic()
            .zadd(&key, connection_id, expires)
            .expire(&key, PRESENCE_CONN_TTL_SECS * 2);
        let _: (i64, bool) = pipe.query_async(&mut conn).await.map_err(map_redis_err)?;
        Ok(())
    }
}

pub fn user_ws_channel(user_id: UserId) -> String {
    format!("ws:user:{user_id}")
}

/// Redis Pub/Sub fanout bus enabling horizontal multi-replica WebSocket delivery.
#[derive(Clone)]
pub struct RedisPubSubBus {
    conn: ConnectionManager,
}

impl std::fmt::Debug for RedisPubSubBus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedisPubSubBus").finish_non_exhaustive()
    }
}

impl RedisPubSubBus {
    pub const fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }

    pub async fn publish_to_users(&self, recipients: &[UserId], payload: &str) -> DomainResult<()> {
        if recipients.is_empty() {
            return Ok(());
        }
        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        for &user_id in recipients {
            pipe.publish(user_ws_channel(user_id), payload);
        }
        let _: Vec<i64> = pipe.query_async(&mut conn).await.map_err(map_redis_err)?;
        Ok(())
    }
}
