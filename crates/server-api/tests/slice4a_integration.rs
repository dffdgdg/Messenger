//! Real PostgreSQL 17 + Redis 7.4 integration tests for Slice 4A voice messages:
//! RFC 7845 Ogg/Opus muxing + waveform, rejection of uncompressed WAV/garbage, live WS
//! `MessageCreated`, batched history & `/voices` listing, Range streaming, and cutoff ACLs.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::http::{StatusCode, header};
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_client_core::ws::{WsConnectionEvent, spawn_ws_loop};
use messenger_domain::voice::VOICE_MIME_TYPE;
use messenger_media_engine::ogg_opus::wrap_opus_packets_in_ogg;
use messenger_media_engine::waveform::compute_waveform;
use messenger_protocol::chat::{ChatDto, CreateChatRequest};
use messenger_protocol::enums::ChatType;
use messenger_protocol::ids::UserId as ProtoUserId;
use messenger_protocol::message::MessagePageDto;
use messenger_protocol::ws::ServerEvent;
use messenger_server_api::build_router;
use messenger_server_api::rate_limit::RateLimitConfig;
use messenger_server_api::state::{AppState, AppStateOptions};
use messenger_server_app::files::UploadLimits;
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
use reqwest::Method;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

struct LiveServer {
    base_url: String,
    pool: PgPool,
    uploads_dir: PathBuf,
    hasher: Arc<Argon2PasswordHasher>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for LiveServer {
    fn drop(&mut self) {
        self.task.abort();
        let _ = std::fs::remove_dir_all(&self.uploads_dir);
    }
}

async fn start_server() -> Result<Option<LiveServer>, Box<dyn std::error::Error>> {
    let Ok(db_url) = std::env::var("TEST_DATABASE_URL") else {
        return Ok(None);
    };
    let Ok(redis_url) = std::env::var("TEST_REDIS_URL") else {
        return Ok(None);
    };

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&db_url)
        .await?;
    let redis_client = redis::Client::open(redis_url.as_str())?;
    let redis_conn = redis::aio::ConnectionManager::new(redis_client.clone()).await?;
    let hasher = Arc::new(Argon2PasswordHasher::new()?);
    let tokens = Arc::new(JwtTokenIssuer::new(
        "slice4a-test-jwt-secret-key-at-least-32-bytes-ok",
        900,
    )?);
    let uploads_dir = std::env::temp_dir().join(format!("messenger_rs_4a_{}", Uuid::new_v4()));
    tokio::fs::create_dir_all(&uploads_dir).await?;

    let state = AppState::wire_with_options(
        pool.clone(),
        redis_client,
        redis_conn,
        Arc::clone(&hasher),
        tokens,
        AppStateOptions {
            cookie_secure: false,
            uploads_dir: uploads_dir.clone(),
            upload_limits: UploadLimits::default(),
            rate_limits: RateLimitConfig::default(),
            trusted_proxies: Vec::new(),
            livekit: messenger_server_infra::livekit::LiveKitConfig::disabled_dev(),
        },
    );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, build_router(state, &[])).await;
    });

    Ok(Some(LiveServer {
        base_url: format!("http://{addr}"),
        pool,
        uploads_dir,
        hasher,
        task,
    }))
}

async fn seed_and_login(
    srv: &LiveServer,
    label: &str,
) -> Result<(i64, Arc<AuthSessionManager>), Box<dyn std::error::Error>> {
    let raw = format!("{label}_{}", Uuid::new_v4().simple());
    let username: String = raw.chars().take(24).collect();
    let hash = srv.hasher.hash_password("PassWord!9".to_owned()).await?;
    let uid: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash) VALUES ($1, $2) RETURNING id",
    )
    .bind(&username)
    .bind(&hash)
    .fetch_one(&srv.pool)
    .await?;

    let cfg = ClientConfig::new(srv.base_url.clone());
    let auth = Arc::new(AuthSessionManager::new(
        &cfg,
        Arc::new(MemoryTokenStorage::default()),
    )?);
    let _ = auth.login(&username, "PassWord!9").await?;
    Ok((uid, auth))
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end voice message flow covering Ogg/Opus validation, WS broadcast, Range, and cutoff ACL"
)]
async fn voice_ogg_opus_upload_ws_range_and_cutoff() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "va").await?;
    let (bob_id, bob) = seed_and_login(&srv, "vb").await?;
    let (charlie_id, charlie) = seed_and_login(&srv, "vc").await?;

    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Voice Group".to_owned()),
                member_ids: vec![],
                show_history_for_new_members: false,
            }),
        )
        .await?;

    // 1. Reject uncompressed WAV masquerading as voice message and leave zero files on disk.
    let mut wav = b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec();
    wav.resize(128, 0);
    let bad_wav = alice
        .send_voice_message(group.id, wav, 1000, &[10, 20, 30], None)
        .await;
    assert!(bad_wav.is_err(), "WAV voice messages must be rejected");
    let voice_dir = srv.uploads_dir.join("voice");
    if voice_dir.exists() {
        assert_eq!(std::fs::read_dir(&voice_dir)?.count(), 0);
    }

    // 2. Build real RFC 7845 Ogg/Opus stream + RMS waveform via `messenger-media-engine`.
    let frames = vec![vec![0xF8, 0xFF, 0xFE]; 75]; // 75 * 20ms = 1500ms
    let ogg_bytes = wrap_opus_packets_in_ogg(&frames, 48_000, 1, 312, 960)?;
    let pcm: Vec<f32> = (0..1000)
        .map(|i| if i % 2 == 0 { 0.5 } else { -0.5 })
        .collect();
    let waveform = compute_waveform(&pcm, 24);
    assert_eq!(waveform.len(), 24);

    // 3. Upload voice message -> verify MessageDto.voice and real-time WS delivery to Alice.
    let cfg = ClientConfig::new(srv.base_url.clone());
    let (ev_tx, mut ev_rx) = mpsc::channel(32);
    let (stop_tx, stop_rx) = watch::channel(false);
    let ws_task = spawn_ws_loop(Arc::clone(&alice), cfg, ev_tx, stop_rx);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::Connected { .. })) =
            tokio::time::timeout(Duration::from_secs(2), ev_rx.recv()).await
        {
            break;
        }
    }

    let created = alice
        .send_voice_message(group.id, ogg_bytes.clone(), 1500, &waveform, None)
        .await?;
    let v = created.voice.as_ref().ok_or("missing voice dto")?;
    assert_eq!(v.mime_type, VOICE_MIME_TYPE);
    assert_eq!(v.duration_ms, 1500);
    assert_eq!(v.size_bytes, ogg_bytes.len() as u64);
    assert_eq!(v.waveform, waveform);

    let mut saw_ws = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::ServerEvent(se))) =
            tokio::time::timeout(Duration::from_secs(2), ev_rx.recv()).await
            && matches!(*se, ServerEvent::MessageCreated { ref message, .. } if message.id == created.id && message.voice.is_some())
        {
            saw_ws = true;
            break;
        }
    }
    assert!(saw_ws, "WS MessageCreated must carry voice metadata");

    // 4. History listing and `/voices` tab batch-load voice metadata.
    let page: MessagePageDto = alice
        .request_json(
            Method::GET,
            &format!("/api/v1/chats/{}/messages", group.id),
            Option::<&()>::None,
        )
        .await?;
    assert!(
        page.items
            .iter()
            .any(|m| m.id == created.id && m.voice.is_some())
    );
    let voices = alice.list_chat_voices(group.id, None, 10).await?;
    assert_eq!(voices.len(), 1);
    assert_eq!(voices[0].id, created.id);

    // 5. Full download + Range (`206`) + unsatisfiable (`416`) with security headers.
    let downloaded = alice.download_voice(created.id).await?;
    assert_eq!(downloaded, ogg_bytes);

    let token = alice
        .current_session()
        .await
        .ok_or("missing session")?
        .access_token;
    let partial = alice
        .clients()
        .api
        .get(alice.clients().endpoint(&v.download_url)?)
        .bearer_auth(&token)
        .header(header::RANGE, "bytes=0-3")
        .send()
        .await?;
    assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        partial
            .headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|val| val.to_str().ok()),
        Some("nosniff")
    );
    assert_eq!(partial.bytes().await?.as_ref(), b"OggS");

    let bad_range = alice
        .clients()
        .api
        .get(alice.clients().endpoint(&v.download_url)?)
        .bearer_auth(&token)
        .header(header::RANGE, "bytes=999999-1000000")
        .send()
        .await?;
    assert_eq!(bad_range.status(), StatusCode::RANGE_NOT_SATISFIABLE);

    // 6. Non-member Charlie and late-joining Bob (hidden history) cannot stream pre-join voice.
    assert!(charlie.download_voice(created.id).await.is_err());

    tokio::time::sleep(Duration::from_millis(40)).await;
    alice.add_chat_member(group.id, ProtoUserId(bob_id)).await?;
    assert!(bob.download_voice(created.id).await.is_err());
    assert_eq!(bob.list_chat_voices(group.id, None, 10).await?, Vec::new());

    let _ = stop_tx.send(true);
    let _ = ws_task.await;
    sqlx::query("DELETE FROM chats WHERE id = $1")
        .bind(group.id.get())
        .execute(&srv.pool)
        .await?;
    for uid in [alice_id, bob_id, charlie_id] {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(&srv.pool)
            .await?;
    }
    Ok(())
}
