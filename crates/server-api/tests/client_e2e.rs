//! End-to-end integration test driving `messenger-client-core` against a live TCP
//! `messenger-server-api` listener backed by PostgreSQL 17 and Redis 7.4.

use std::sync::Arc;
use std::time::Duration;

use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_client_core::ws::{WsConnectionEvent, spawn_ws_loop};
use messenger_protocol::PROTOCOL_VERSION;
use messenger_server_api::build_router;
use messenger_server_api::state::AppState;
use messenger_server_app::ports::{PasswordHasher as _, PresenceStore as _};
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
use messenger_server_infra::redis_store::RedisPresenceStore;
use sqlx::postgres::PgPoolOptions;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

struct E2eServer {
    addr: std::net::SocketAddr,
    pool: sqlx::PgPool,
    hasher: Arc<Argon2PasswordHasher>,
    presence: Arc<RedisPresenceStore>,
    task: tokio::task::JoinHandle<()>,
}

async fn spawn_test_server(
    db_url: &str,
    redis_url: &str,
) -> Result<E2eServer, Box<dyn std::error::Error>> {
    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(db_url)
        .await?;
    let redis_client = redis::Client::open(redis_url)?;
    let redis_conn = redis::aio::ConnectionManager::new(redis_client.clone()).await?;

    let hasher = Arc::new(Argon2PasswordHasher::new()?);
    let tokens = Arc::new(JwtTokenIssuer::new(
        "e2e-test-jwt-secret-key-at-least-32-bytes-long-ok",
        900,
    )?);
    let state = AppState::wire(
        pool.clone(),
        redis_client,
        redis_conn,
        Arc::clone(&hasher),
        tokens,
        false,
    );
    let presence = Arc::clone(&state.presence);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, build_router(state, &[])).await;
    });

    Ok(E2eServer {
        addr,
        pool,
        hasher,
        presence,
        task,
    })
}

async fn wait_for_ws_hello_and_rtt(
    ev_rx: &mut mpsc::Receiver<WsConnectionEvent>,
    expected_user_id: i64,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut saw_connected = false;
    let mut saw_rtt = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline && (!saw_connected || !saw_rtt) {
        if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), ev_rx.recv()).await {
            match ev {
                WsConnectionEvent::Connected {
                    user_id: uid,
                    protocol_version,
                } => {
                    assert_eq!(uid.get(), expected_user_id);
                    assert_eq!(protocol_version, PROTOCOL_VERSION);
                    saw_connected = true;
                }
                WsConnectionEvent::PingRtt { millis } => {
                    assert!(millis < 2_000);
                    saw_rtt = true;
                }
                _ => {}
            }
        }
    }
    assert!(saw_connected, "never received WsConnectionEvent::Connected");
    assert!(saw_rtt, "never received WsConnectionEvent::PingRtt");
    Ok(())
}

#[tokio::test]
async fn client_core_login_coalesced_refresh_ws_and_logout()
-> Result<(), Box<dyn std::error::Error>> {
    let Ok(db_url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let Ok(redis_url) = std::env::var("TEST_REDIS_URL") else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let srv = spawn_test_server(&db_url, &redis_url).await?;

    let raw_name = format!("c_{}", Uuid::new_v4().simple());
    let username: String = raw_name.chars().take(24).collect();
    let hash = srv.hasher.hash_password("ClientPass!9".to_owned()).await?;
    let user_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, name, password_hash) VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(&username)
    .bind("Alice")
    .bind(&hash)
    .fetch_one(&srv.pool)
    .await?;

    let mut cfg = ClientConfig::new(format!("http://{}", srv.addr));
    cfg.ws_heartbeat_interval = Duration::from_millis(250);
    let storage = Arc::new(MemoryTokenStorage::default());
    let client_auth = Arc::new(AuthSessionManager::new(&cfg, storage)?);

    let logged_in = client_auth.login(&username, "ClientPass!9").await?;
    assert_eq!(logged_in.username, username);
    assert_eq!(logged_in.id.get(), user_id);
    assert_eq!(client_auth.fetch_me().await?.name.as_deref(), Some("Alice"));

    // 5 concurrent callers share ONE /refresh rotation.
    let failed_token = client_auth
        .current_session()
        .await
        .ok_or("missing session")?
        .access_token;
    let mut handles = Vec::new();
    for _ in 0..5 {
        let auth_clone = Arc::clone(&client_auth);
        let expired_jwt = failed_token.clone();
        handles.push(tokio::spawn(async move {
            auth_clone.refresh_if_needed(&expired_jwt).await
        }));
    }
    let mut refreshed_tokens = Vec::new();
    for handle in handles {
        refreshed_tokens.push(handle.await??);
    }
    let first = &refreshed_tokens[0];
    assert_ne!(first, &failed_token);
    assert!(refreshed_tokens.iter().all(|t| t == first));

    let (ev_tx, mut ev_rx) = mpsc::channel(32);
    let (stop_tx, stop_rx) = watch::channel(false);
    let ws_task = spawn_ws_loop(Arc::clone(&client_auth), cfg, ev_tx, stop_rx);
    wait_for_ws_hello_and_rtt(&mut ev_rx, user_id).await?;
    assert!(
        srv.presence
            .is_online(messenger_domain::ids::UserId(user_id))
            .await?
    );

    let _ = stop_tx.send(true);
    let _ = ws_task.await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !srv.presence
            .is_online(messenger_domain::ids::UserId(user_id))
            .await?
    );

    client_auth.logout().await?;
    assert!(client_auth.current_session().await.is_none());
    assert!(client_auth.restore_session().await?.is_none());

    srv.task.abort();
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user_id)
        .execute(&srv.pool)
        .await?;
    Ok(())
}
