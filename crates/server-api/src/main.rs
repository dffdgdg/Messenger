use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use messenger_protocol::PROTOCOL_VERSION;
use messenger_server_api::build_router;
use messenger_server_api::config::ServerConfig;
use messenger_server_api::rate_limit::RateLimitConfig;
use messenger_server_api::state::{AppState, AppStateOptions};
use messenger_server_api::workers::{spawn_file_maintenance, spawn_scheduled_dispatcher};
use messenger_server_app::files::UploadLimits;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
use sqlx::postgres::PgPoolOptions;
use tokio::sync::watch;
use tracing::info;

async fn shutdown_signal(shutdown_tx: watch::Sender<bool>) {
    if let Err(err) = tokio::signal::ctrl_c().await {
        tracing::error!(error = %err, "failed to install Ctrl+C handler");
    }
    let _ = shutdown_tx.send(true);
    info!("shutdown signal received");
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let cfg = ServerConfig::from_env()?;
    tokio::fs::create_dir_all(&cfg.uploads_dir).await?;

    let pool = PgPoolOptions::new()
        .max_connections(32)
        .acquire_timeout(Duration::from_secs(5))
        .connect(&cfg.database_url)
        .await?;
    messenger_server_api::migrations::run_startup_migrations(&pool).await?;

    let redis_client = redis::Client::open(cfg.redis_url.as_str())?;
    let redis_conn = redis::aio::ConnectionManager::new(redis_client.clone()).await?;

    let hasher = Arc::new(Argon2PasswordHasher::new()?);
    let tokens = Arc::new(JwtTokenIssuer::new(
        &cfg.jwt_secret,
        cfg.access_token_ttl_seconds,
    )?);

    let upload_limits = UploadLimits {
        max_file_bytes: cfg.max_upload_bytes,
        max_avatar_bytes: cfg.max_avatar_bytes,
        ..UploadLimits::default()
    };
    let rate_limits = RateLimitConfig {
        api_per_user_per_min: cfg.api_rate_limit_per_min,
        auth_per_ip_per_min: cfg.auth_rate_limit_per_min,
        window: Duration::from_secs(60),
    };
    let state = AppState::wire_with_options(
        pool,
        redis_client,
        redis_conn,
        hasher,
        tokens,
        AppStateOptions {
            cookie_secure: cfg.cookie_secure,
            uploads_dir: cfg.uploads_dir.clone(),
            upload_limits,
            rate_limits,
            trusted_proxies: cfg.trusted_proxies.clone(),
            livekit: messenger_server_infra::livekit::LiveKitConfig {
                sfu_url: cfg.livekit_url.clone(),
                api_url: cfg.livekit_api_url.clone(),
                api_key: cfg.livekit_api_key.clone(),
                api_secret: cfg.livekit_api_secret.clone(),
                turn_urls: cfg.turn_urls.clone(),
                turn_secret: cfg.turn_secret.clone(),
                token_ttl_seconds: 900,
            },
        },
    );

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let maintenance =
        spawn_file_maintenance(state.clone(), Duration::from_secs(30), shutdown_rx.clone());
    let scheduler = spawn_scheduled_dispatcher(state.clone(), Duration::from_secs(5), shutdown_rx);

    let addr = SocketAddr::from(([0, 0, 0, 0], cfg.port));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    info!(%addr, protocol_version = PROTOCOL_VERSION, "starting messenger-server-api");

    axum::serve(
        listener,
        build_router(state, &cfg.allowed_origins)
            .into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal(shutdown_tx))
    .await?;

    let _ = maintenance.await;
    let _ = scheduler.await;
    Ok(())
}
