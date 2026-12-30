//! Real PostgreSQL 17 + Redis 7.4 integration tests for Slice 3B:
//! single-pass multipart uploads with extension/magic-byte guards, atomic pending-upload
//! consumption, authenticated Range downloads with history cutoff, WebP avatars with
//! transactional deletion outbox + reaper, and post-auth per-user rate limiting.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::http::{StatusCode, header};
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_protocol::chat::{AddChatMemberRequest, ChatDto, CreateChatRequest};
use messenger_protocol::enums::ChatType;
use messenger_protocol::error::{ApiErrorCode, ProblemDetails};
use messenger_protocol::file::{AvatarUpdatedResponse, PendingUploadDto};
use messenger_protocol::ids::UserId as ProtoUserId;
use messenger_protocol::message::{MessageDto, MessagePageDto, SendMessageRequest};
use messenger_server_api::build_router;
use messenger_server_api::rate_limit::RateLimitConfig;
use messenger_server_api::state::{AppState, AppStateOptions};
use messenger_server_api::workers::run_file_maintenance_tick;
use messenger_server_app::files::UploadLimits;
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
use reqwest::{Method, multipart};
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

// Valid 1x1 red PNG pixel (no extra dev-dependency needed).
const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x08, 0xd7, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0x18, 0xdd, 0x8d, 0xb0, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

struct LiveServer {
    base_url: String,
    pool: PgPool,
    state: AppState,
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

async fn start_server(
    rate_limits: RateLimitConfig,
) -> Result<Option<LiveServer>, Box<dyn std::error::Error>> {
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
        "slice3b-test-jwt-secret-key-at-least-32-bytes-ok",
        900,
    )?);
    let uploads_dir = std::env::temp_dir().join(format!("messenger_rs_test_{}", Uuid::new_v4()));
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
            rate_limits,
            trusted_proxies: Vec::new(),
            livekit: messenger_server_infra::livekit::LiveKitConfig::disabled_dev(),
        },
    );

    let router_state = state.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, build_router(router_state, &[])).await;
    });

    Ok(Some(LiveServer {
        base_url: format!("http://{addr}"),
        pool,
        state,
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

async fn bearer(auth: &AuthSessionManager) -> Result<String, Box<dyn std::error::Error>> {
    Ok(auth
        .current_session()
        .await
        .ok_or("missing session")?
        .access_token)
}

async fn upload_part(
    auth: &AuthSessionManager,
    url: &str,
    file_name: &str,
    bytes: Vec<u8>,
    method: Method,
) -> Result<reqwest::Response, Box<dyn std::error::Error>> {
    let form = multipart::Form::new().part(
        "file",
        multipart::Part::bytes(bytes).file_name(file_name.to_owned()),
    );
    Ok(auth
        .clients()
        .api
        .request(method, auth.clients().endpoint(url)?)
        .bearer_auth(bearer(auth).await?)
        .multipart(form)
        .send()
        .await?)
}

async fn cleanup(pool: &PgPool, chat_ids: &[i64], user_ids: &[i64]) -> Result<(), sqlx::Error> {
    for &cid in chat_ids {
        sqlx::query("DELETE FROM chats WHERE id = $1")
            .bind(cid)
            .execute(pool)
            .await?;
    }
    for &uid in user_ids {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(pool)
            .await?;
    }
    Ok(())
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end check of extension/magic guards, atomic token consumption, Range, and cutoff ACL"
)]
async fn streaming_upload_magic_bytes_atomic_consume_and_range_download()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server(RateLimitConfig::default()).await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "fa").await?;
    let (bob_id, bob) = seed_and_login(&srv, "fb").await?;
    let (charlie_id, charlie) = seed_and_login(&srv, "fc").await?;

    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Files Group".to_owned()),
                member_ids: vec![],
                show_history_for_new_members: false,
            }),
        )
        .await?;
    let other_group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Other Group".to_owned()),
                member_ids: vec![ProtoUserId(bob_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;

    let upload_url = format!("/api/v1/chats/{}/uploads", group.id);

    // 1. Blocked active/executable extensions must be rejected immediately.
    for bad_name in ["evil.dll", "doc.chm", "xss.svg", "index.html"] {
        let res = upload_part(
            &alice,
            &upload_url,
            bad_name,
            b"hello".to_vec(),
            Method::POST,
        )
        .await?;
        assert_eq!(
            res.status(),
            StatusCode::BAD_REQUEST,
            "should block {bad_name}"
        );
    }

    // 2. Disguised PE executable renamed to `.pdf` must fail magic-byte check and leave no file.
    let fake_pdf = b"MZ\x90\x00\x03\x00\x00\x00not a real pdf".to_vec();
    let fake_res = upload_part(&alice, &upload_url, "report.pdf", fake_pdf, Method::POST).await?;
    assert_eq!(fake_res.status(), StatusCode::BAD_REQUEST);
    let files_dir = srv.uploads_dir.join("files");
    if files_dir.exists() {
        assert_eq!(std::fs::read_dir(&files_dir)?.count(), 0);
    }

    // 3. Valid PDF upload succeeds single-pass.
    let pdf_bytes = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n%%EOF\n".to_vec();
    let up_res = upload_part(
        &alice,
        &upload_url,
        "../../secret/spec.pdf",
        pdf_bytes.clone(),
        Method::POST,
    )
    .await?;
    assert_eq!(up_res.status(), StatusCode::CREATED);
    let pending: PendingUploadDto = up_res.json().await?;
    assert_eq!(pending.file_name, "spec.pdf");
    assert_eq!(pending.content_type, "application/pdf");
    assert_eq!(pending.size_bytes, pdf_bytes.len() as u64);

    // 4. Cross-chat token theft/reuse by Alice in `other_group` must fail.
    let wrong_chat = alice
        .request_json::<_, MessageDto>(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", other_group.id),
            Some(&SendMessageRequest {
                client_nonce: "steal-chat".to_owned(),
                content: None,
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: vec![pending.upload_token.clone()],
            }),
        )
        .await;
    assert!(wrong_chat.is_err());

    // 5. Cross-user token theft by Bob in `other_group` must fail.
    let wrong_user = bob
        .request_json::<_, MessageDto>(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", other_group.id),
            Some(&SendMessageRequest {
                client_nonce: "steal-user".to_owned(),
                content: None,
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: vec![pending.upload_token.clone()],
            }),
        )
        .await;
    assert!(wrong_user.is_err());

    // 6. Legitimate attachment-only message (`content: None`) consumes token atomically.
    let msg: MessageDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", group.id),
            Some(&SendMessageRequest {
                client_nonce: "ok-file".to_owned(),
                content: None,
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: vec![pending.upload_token.clone()],
            }),
        )
        .await?;
    assert_eq!(msg.files.len(), 1);
    let dl_url = &msg.files[0].download_url;

    // 7. Reusing consumed token fails.
    let reuse = alice
        .request_json::<_, MessageDto>(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", group.id),
            Some(&SendMessageRequest {
                client_nonce: "reuse".to_owned(),
                content: None,
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: vec![pending.upload_token],
            }),
        )
        .await;
    assert!(reuse.is_err());

    // 8. History listing batch-loads attached files.
    let page: MessagePageDto = alice
        .request_json(
            Method::GET,
            &format!("/api/v1/chats/{}/messages", group.id),
            Option::<&()>::None,
        )
        .await?;
    let loaded = page
        .items
        .iter()
        .find(|m| m.id == msg.id)
        .ok_or("uploaded file message missing from history page")?;
    assert_eq!(loaded.files.len(), 1);

    // 9. Full authenticated download checks security headers.
    let full = alice
        .clients()
        .api
        .get(alice.clients().endpoint(dl_url)?)
        .bearer_auth(bearer(&alice).await?)
        .send()
        .await?;
    assert_eq!(full.status(), StatusCode::OK);
    assert_eq!(
        full.headers()
            .get(header::X_CONTENT_TYPE_OPTIONS)
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    assert!(
        full.headers()
            .get(header::CONTENT_DISPOSITION)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("attachment;"))
    );
    assert_eq!(full.bytes().await?.as_ref(), pdf_bytes.as_slice());

    // 10. Range download (`206 Partial Content`) and unsatisfiable range (`416`).
    let partial = alice
        .clients()
        .api
        .get(alice.clients().endpoint(dl_url)?)
        .bearer_auth(bearer(&alice).await?)
        .header(header::RANGE, "bytes=0-4")
        .send()
        .await?;
    assert_eq!(partial.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        partial
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok()),
        Some(format!("bytes 0-4/{}", pdf_bytes.len()).as_str())
    );
    assert_eq!(partial.bytes().await?.as_ref(), b"%PDF-");

    let bad_range = alice
        .clients()
        .api
        .get(alice.clients().endpoint(dl_url)?)
        .bearer_auth(bearer(&alice).await?)
        .header(header::RANGE, "bytes=999999-1000000")
        .send()
        .await?;
    assert_eq!(bad_range.status(), StatusCode::RANGE_NOT_SATISFIABLE);

    // 11. Non-member Charlie cannot download.
    let charlie_dl = charlie
        .clients()
        .api
        .get(charlie.clients().endpoint(dl_url)?)
        .bearer_auth(bearer(&charlie).await?)
        .send()
        .await?;
    assert_eq!(charlie_dl.status(), StatusCode::NOT_FOUND);

    // 12. Late-joining Bob on hidden-history group cannot download pre-join attachment.
    tokio::time::sleep(Duration::from_millis(40)).await;
    let add_res = alice
        .clients()
        .api
        .post(
            alice
                .clients()
                .endpoint(&format!("/api/v1/chats/{}/members", group.id))?,
        )
        .bearer_auth(bearer(&alice).await?)
        .json(&AddChatMemberRequest {
            user_id: ProtoUserId(bob_id),
        })
        .send()
        .await?;
    assert_eq!(add_res.status(), StatusCode::NO_CONTENT);

    let bob_dl = bob
        .clients()
        .api
        .get(bob.clients().endpoint(dl_url)?)
        .bearer_auth(bearer(&bob).await?)
        .send()
        .await?;
    assert_eq!(bob_dl.status(), StatusCode::NOT_FOUND);

    cleanup(
        &srv.pool,
        &[group.id.get(), other_group.id.get()],
        &[alice_id, bob_id, charlie_id],
    )
    .await?;
    Ok(())
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "verifies WebP avatar conversion, transactional outbox deletion, and expired upload reaper"
)]
async fn avatar_webp_conversion_and_deletion_outbox_reaper()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server(RateLimitConfig::default()).await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "ava").await?;
    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Reaper Group".to_owned()),
                member_ids: vec![],
                show_history_for_new_members: true,
            }),
        )
        .await?;

    // Reject non-image avatar payload.
    let bad = upload_part(
        &alice,
        "/api/v1/users/me/avatar",
        "bad.png",
        b"not an image".to_vec(),
        Method::PUT,
    )
    .await?;
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);

    // Upload 1st avatar (PNG -> WebP).
    let r1 = upload_part(
        &alice,
        "/api/v1/users/me/avatar",
        "a.png",
        TINY_PNG.to_vec(),
        Method::PUT,
    )
    .await?;
    assert_eq!(r1.status(), StatusCode::OK);
    let av1: AvatarUpdatedResponse = r1.json().await?;
    let av_url = av1.avatar_url.ok_or("missing avatar_url")?;
    let key1: String = sqlx::query_scalar("SELECT avatar_key FROM users WHERE id = $1")
        .bind(alice_id)
        .fetch_one(&srv.pool)
        .await?;
    let path1 = srv.uploads_dir.join(&key1);
    assert!(path1.exists());

    // Serve returns real WebP (`RIFF....WEBP`) with nosniff.
    let served = alice
        .clients()
        .api
        .get(alice.clients().endpoint(&av_url)?)
        .bearer_auth(bearer(&alice).await?)
        .send()
        .await?;
    assert_eq!(served.status(), StatusCode::OK);
    assert_eq!(
        served
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("image/webp")
    );
    let body = served.bytes().await?;
    assert!(body.starts_with(b"RIFF") && &body[8..12] == b"WEBP");

    // Replace avatar -> old file stays until outbox worker commits unlink!
    let r2 = upload_part(
        &alice,
        "/api/v1/users/me/avatar",
        "b.png",
        TINY_PNG.to_vec(),
        Method::PUT,
    )
    .await?;
    assert_eq!(r2.status(), StatusCode::OK);
    let key2: String = sqlx::query_scalar("SELECT avatar_key FROM users WHERE id = $1")
        .bind(alice_id)
        .fetch_one(&srv.pool)
        .await?;
    assert_ne!(key1, key2);
    assert!(
        path1.exists(),
        "old avatar must not be deleted synchronously before worker"
    );

    // Insert an expired pending upload backed by a real file to verify reaper.
    let stale_key = format!("files/stale_{}.txt", Uuid::new_v4());
    let stale_path = srv.uploads_dir.join(&stale_key);
    tokio::fs::create_dir_all(srv.uploads_dir.join("files")).await?;
    tokio::fs::write(&stale_path, b"expired").await?;
    let stale_hash: [u8; 32] = Sha256::digest(Uuid::new_v4().as_bytes()).into();
    sqlx::query(
        "INSERT INTO pending_uploads \
         (token_hash, user_id, chat_id, storage_key, file_name, content_type, size_bytes, expires_at) \
         VALUES ($1, $2, $3, $4, 'stale.txt', 'text/plain', 7, now() - interval '5 minutes')",
    )
    .bind(stale_hash.as_slice())
    .bind(alice_id)
    .bind(group.id.get())
    .bind(&stale_key)
    .execute(&srv.pool)
    .await?;

    let (reaped, deleted) = run_file_maintenance_tick(&srv.state).await;
    assert!(reaped >= 1);
    assert!(deleted >= 2);
    assert!(!path1.exists(), "outbox worker must delete old avatar");
    assert!(
        !stale_path.exists(),
        "reaper + outbox must delete expired pending file"
    );
    assert!(
        srv.uploads_dir.join(&key2).exists(),
        "active avatar must remain"
    );

    // Delete avatar -> tick removes final file too.
    let del = alice
        .clients()
        .api
        .delete(alice.clients().endpoint("/api/v1/users/me/avatar")?)
        .bearer_auth(bearer(&alice).await?)
        .send()
        .await?;
    assert_eq!(del.status(), StatusCode::NO_CONTENT);
    let _ = run_file_maintenance_tick(&srv.state).await;
    assert!(!srv.uploads_dir.join(&key2).exists());

    cleanup(&srv.pool, &[group.id.get()], &[alice_id]).await?;
    Ok(())
}

#[tokio::test]
async fn post_auth_rate_limiter_runs_after_jwt() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server(RateLimitConfig {
        api_per_user_per_min: 2,
        auth_per_ip_per_min: 100,
        window: Duration::from_secs(60),
    })
    .await?
    else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "rla").await?;
    let (bob_id, bob) = seed_and_login(&srv, "rlb").await?;
    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("RL Group".to_owned()),
                member_ids: vec![ProtoUserId(bob_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;

    // Unauthenticated call returns 401 (JWT runs BEFORE rate limit).
    let unauth = reqwest::Client::new()
        .post(format!(
            "{}/api/v1/chats/{}/messages",
            srv.base_url, group.id
        ))
        .json(&SendMessageRequest {
            client_nonce: "noauth".to_owned(),
            content: Some("hi".to_owned()),
            reply_to_message_id: None,
            forwarded_from_id: None,
            is_silent: false,
            upload_tokens: vec![],
        })
        .send()
        .await?;
    assert_eq!(unauth.status(), StatusCode::UNAUTHORIZED);

    // Alice gets 2 successes then 429 + Retry-After.
    for i in 1..=2 {
        let _: MessageDto = alice
            .request_json(
                Method::POST,
                &format!("/api/v1/chats/{}/messages", group.id),
                Some(&SendMessageRequest {
                    client_nonce: format!("ok-{i}"),
                    content: Some(format!("msg-{i}")),
                    reply_to_message_id: None,
                    forwarded_from_id: None,
                    is_silent: false,
                    upload_tokens: vec![],
                }),
            )
            .await?;
    }

    let throttled = alice
        .clients()
        .api
        .post(
            alice
                .clients()
                .endpoint(&format!("/api/v1/chats/{}/messages", group.id))?,
        )
        .bearer_auth(bearer(&alice).await?)
        .json(&SendMessageRequest {
            client_nonce: "over".to_owned(),
            content: Some("too many".to_owned()),
            reply_to_message_id: None,
            forwarded_from_id: None,
            is_silent: false,
            upload_tokens: vec![],
        })
        .send()
        .await?;
    assert_eq!(throttled.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(throttled.headers().get(header::RETRY_AFTER).is_some());
    let err: ProblemDetails = throttled.json().await?;
    assert_eq!(err.code, ApiErrorCode::RateLimited);

    // Bob has his own independent per-user quota.
    let bob_ok = bob
        .request_json::<_, MessageDto>(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", group.id),
            Some(&SendMessageRequest {
                client_nonce: "bob-1".to_owned(),
                content: Some("bob ok".to_owned()),
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: vec![],
            }),
        )
        .await;
    assert!(bob_ok.is_ok(), "unexpected error for bob: {bob_ok:?}");

    cleanup(&srv.pool, &[group.id.get()], &[alice_id, bob_id]).await?;
    Ok(())
}
