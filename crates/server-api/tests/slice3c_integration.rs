//! Real PostgreSQL 17 + Redis 7.4 integration tests for Slice 3C:
//! admin user management (create/ban/unban/role/reset-password), chat management (rename,
//! history toggle, mute IDOR fix, member roles, pinned/files/polls tabs, WebP chat avatar),
//! and advisory-locked status expiry worker with peer WS broadcast.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::error::ClientError;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_client_core::ws::{WsConnectionEvent, spawn_ws_loop};
use messenger_protocol::chat::{ChatDto, CreateChatRequest, UpdateChatRequest};
use messenger_protocol::department::CreateDepartmentRequest;
use messenger_protocol::enums::{ChatRole, ChatType, UserStatusType};
use messenger_protocol::features::CreatePollRequest;
use messenger_protocol::ids::UserId as ProtoUserId;
use messenger_protocol::message::{MessageDto, SendMessageRequest};
use messenger_protocol::user::AdminCreateUserRequest;
use messenger_protocol::ws::ServerEvent;
use messenger_server_api::build_router;
use messenger_server_api::rate_limit::RateLimitConfig;
use messenger_server_api::state::{AppState, AppStateOptions};
use messenger_server_api::workers::run_file_maintenance_tick;
use messenger_server_app::files::UploadLimits;
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
use reqwest::Method;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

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
        "slice3c-test-jwt-secret-key-at-least-32-bytes-ok",
        900,
    )?);
    let uploads_dir = std::env::temp_dir().join(format!("messenger_rs_3c_{}", Uuid::new_v4()));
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
    is_admin: bool,
) -> Result<(i64, Arc<AuthSessionManager>), Box<dyn std::error::Error>> {
    let raw = format!("{label}_{}", Uuid::new_v4().simple());
    let username: String = raw.chars().take(24).collect();
    let hash = srv.hasher.hash_password("PassWord!9".to_owned()).await?;
    let admin_dept_id: Option<i64> = if is_admin {
        sqlx::query_scalar("SELECT id FROM departments WHERE is_admin_department = true LIMIT 1")
            .fetch_optional(&srv.pool)
            .await?
    } else {
        None
    };
    let uid: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, is_admin, department_id) VALUES ($1, $2, $3, $4) RETURNING id",
    )
    .bind(&username)
    .bind(&hash)
    .bind(is_admin)
    .bind(admin_dept_id)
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

async fn cleanup(
    pool: &PgPool,
    dept_ids: &[i64],
    chat_ids: &[i64],
    user_ids: &[i64],
) -> Result<(), sqlx::Error> {
    for &did in dept_ids {
        sqlx::query("DELETE FROM departments WHERE id = $1")
            .bind(did)
            .execute(pool)
            .await?;
    }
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
    reason = "covers admin RBAC, department auto-join, self-protection, ban revocation, role bump, and password reset"
)]
async fn admin_user_provisioning_ban_role_and_password_reset()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (admin_id, admin) = seed_and_login(&srv, "aa", true).await?;
    let (bob_id, bob) = seed_and_login(&srv, "ab", false).await?;

    let new_username: String = format!("nw_{}", Uuid::new_v4().simple())
        .chars()
        .take(20)
        .collect();

    // Non-admin Bob is forbidden.
    let bob_create = bob
        .admin_create_user(&AdminCreateUserRequest {
            username: new_username.clone(),
            password: "TempPass!123".to_owned(),
            surname: None,
            name: None,
            midname: None,
            department_id: None,
            is_admin: false,
        })
        .await;
    assert!(matches!(bob_create, Err(ClientError::Forbidden(_))));

    // Admin creates department and provisions user directly inside it.
    let dept = admin
        .create_department(&CreateDepartmentRequest {
            name: format!("Eng_{}", Uuid::new_v4().simple()),
            parent_department_id: None,
            head_id: None,
        })
        .await?;
    let dept_chat_id = dept.chat_id.ok_or("missing dept chat")?.get();

    let created = admin
        .admin_create_user(&AdminCreateUserRequest {
            username: new_username.clone(),
            password: "TempPass!123".to_owned(),
            surname: Some("Petrov".to_owned()),
            name: Some("Ivan".to_owned()),
            midname: None,
            department_id: Some(dept.id),
            is_admin: false,
        })
        .await?;
    assert_eq!(created.username, new_username);
    assert_eq!(created.department_id, Some(dept.id));

    let in_dept_chat: i64 =
        sqlx::query_scalar("SELECT count(*) FROM chat_members WHERE chat_id = $1 AND user_id = $2")
            .bind(dept_chat_id)
            .bind(created.id.get())
            .fetch_one(&srv.pool)
            .await?;
    assert_eq!(in_dept_chat, 1);

    // Duplicate username returns 409 Conflict.
    let dup = admin
        .admin_create_user(&AdminCreateUserRequest {
            username: new_username.clone(),
            password: "TempPass!123".to_owned(),
            surname: None,
            name: None,
            midname: None,
            department_id: None,
            is_admin: false,
        })
        .await;
    assert!(matches!(
        dup,
        Err(ClientError::Api { status, .. }) if status == StatusCode::CONFLICT.as_u16()
    ));

    // Self-ban and self-demote rejected.
    assert!(
        admin
            .admin_set_banned(ProtoUserId(admin_id), true)
            .await
            .is_err()
    );
    assert!(
        admin
            .admin_set_role(ProtoUserId(admin_id), false)
            .await
            .is_err()
    );

    // User logs in, gets banned -> refresh is rejected immediately.
    let cfg = ClientConfig::new(srv.base_url.clone());
    let new_client = Arc::new(AuthSessionManager::new(
        &cfg,
        Arc::new(MemoryTokenStorage::default()),
    )?);
    let _ = new_client.login(&new_username, "TempPass!123").await?;
    let old_tok = new_client
        .current_session()
        .await
        .ok_or("missing session")?
        .access_token;

    let banned = admin.admin_set_banned(created.id, true).await?;
    assert!(banned.is_banned);
    assert!(new_client.refresh_if_needed(&old_tok).await.is_err());

    // Unban, check role rule (department-derived when an admin department exists), reset password.
    let unbanned = admin.admin_set_banned(created.id, false).await?;
    assert!(!unbanned.is_banned);
    let has_admin_dept: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM departments WHERE is_admin_department = true)",
    )
    .fetch_one(&srv.pool)
    .await?;
    let promoted = admin.admin_set_role(created.id, true).await?;
    assert_eq!(promoted.roles.is_admin, !has_admin_dept);
    admin
        .admin_reset_password(created.id, "NewStrong!456".to_owned())
        .await?;
    assert!(
        new_client
            .login(&new_username, "TempPass!123")
            .await
            .is_err()
    );
    let relog = new_client.login(&new_username, "NewStrong!456").await?;
    assert_eq!(relog.roles.is_admin, promoted.roles.is_admin);

    cleanup(
        &srv.pool,
        &[dept.id.get()],
        &[dept_chat_id],
        &[admin_id, bob_id, created.id.get()],
    )
    .await?;
    Ok(())
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "covers chat rename, mute IDOR fix, member roles, pinned/files/polls tabs, cutoff, and WebP chat avatar outbox"
)]
async fn chat_management_mute_idor_roles_tabs_and_chat_avatar()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "ca", false).await?;
    let (bob_id, bob) = seed_and_login(&srv, "cb", false).await?;
    let (charlie_id, charlie) = seed_and_login(&srv, "cc", false).await?;

    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Initial Group".to_owned()),
                member_ids: vec![ProtoUserId(bob_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;

    // Non-member Charlie cannot mute, view pinned, files, or polls (fixes legacy ToggleMute IDOR).
    assert!(matches!(
        charlie.set_chat_notifications(group.id, false).await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        charlie.list_pinned_messages(group.id).await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        charlie.list_chat_files(group.id, None, 10).await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        charlie.list_chat_polls(group.id, None, 10).await,
        Err(ClientError::Forbidden(_))
    ));

    // Regular member Bob cannot rename group, change roles, or upload chat avatar.
    assert!(matches!(
        bob.update_chat(
            group.id,
            &UpdateChatRequest {
                name: Some("Hijack".to_owned()),
                show_history_for_new_members: None,
                permissions: None,
            },
        )
        .await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        bob.set_chat_member_role(group.id, ProtoUserId(alice_id), ChatRole::Member)
            .await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        bob.upload_chat_avatar(group.id, "a.png".to_owned(), TINY_PNG.to_vec())
            .await,
        Err(ClientError::Forbidden(_))
    ));

    // Bob CAN toggle his own notifications.
    bob.set_chat_notifications(group.id, false).await?;
    let bob_chats = bob.list_chats().await?;
    assert!(
        bob_chats
            .iter()
            .any(|c| c.id == group.id && !c.notifications_enabled)
    );

    // Owner Alice renames group and hides history for future joiners.
    let updated = alice
        .update_chat(
            group.id,
            &UpdateChatRequest {
                name: Some("Renamed Group".to_owned()),
                show_history_for_new_members: Some(false),
                permissions: None,
            },
        )
        .await?;
    assert_eq!(updated.name.as_deref(), Some("Renamed Group"));
    assert!(!updated.show_history_for_new_members);

    // Owner promotes Bob to admin.
    alice
        .set_chat_member_role(group.id, ProtoUserId(bob_id), ChatRole::Admin)
        .await?;
    let members = alice.list_chat_members(group.id).await?;
    assert!(
        members
            .iter()
            .any(|m| m.user_id.get() == bob_id && m.role == ChatRole::Admin)
    );

    // Alice pins a message, attaches a PDF, and creates a poll.
    let pdf = b"%PDF-1.7\n%%EOF\n".to_vec();
    let up = alice
        .upload_file(group.id, "guide.pdf".to_owned(), pdf)
        .await?;
    let file_msg: MessageDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", group.id),
            Some(&SendMessageRequest {
                client_nonce: "f-tab".to_owned(),
                content: Some("Pinned guide".to_owned()),
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: vec![up.upload_token],
            }),
        )
        .await?;
    alice.pin_message(group.id, file_msg.id).await?;
    let _poll = alice
        .create_poll(
            group.id,
            &CreatePollRequest {
                question: "OK?".to_owned(),
                options: vec!["Yes".to_owned(), "No".to_owned()],
                is_anonymous: true,
                allows_multiple_answers: false,
                closes_at: None,
            },
        )
        .await?;

    assert_eq!(alice.list_pinned_messages(group.id).await?.len(), 1);
    assert_eq!(alice.list_chat_files(group.id, None, 10).await?.len(), 1);
    assert_eq!(alice.list_chat_polls(group.id, None, 10).await?.len(), 1);

    // Late-joining Charlie respects hidden-history cutoff across pinned/files/polls!
    tokio::time::sleep(Duration::from_millis(40)).await;
    alice
        .add_chat_member(group.id, ProtoUserId(charlie_id))
        .await?;
    assert_eq!(
        charlie.list_pinned_messages(group.id).await?,
        Vec::<MessageDto>::new()
    );
    assert_eq!(
        charlie.list_chat_files(group.id, None, 10).await?,
        Vec::new()
    );
    assert_eq!(
        charlie.list_chat_polls(group.id, None, 10).await?,
        Vec::<MessageDto>::new()
    );

    // Chat avatar upload -> WebP served -> delete queues outbox cleanup.
    let av = alice
        .upload_chat_avatar(group.id, "group.png".to_owned(), TINY_PNG.to_vec())
        .await?;
    let av_url = av.avatar_url.ok_or("missing chat avatar_url")?;
    let av_key: String = sqlx::query_scalar("SELECT avatar_key FROM chats WHERE id = $1")
        .bind(group.id.get())
        .fetch_one(&srv.pool)
        .await?;
    let av_path = srv.uploads_dir.join(&av_key);
    assert!(av_path.exists());

    let av_bytes = bob.download_bytes(&av_url).await?;
    assert!(av_bytes.starts_with(b"RIFF") && &av_bytes[8..12] == b"WEBP");

    let del_status = alice
        .clients()
        .api
        .delete(alice.clients().endpoint(&av_url)?)
        .bearer_auth(
            alice
                .current_session()
                .await
                .ok_or("missing alice session")?
                .access_token,
        )
        .send()
        .await?;
    assert_eq!(del_status.status(), StatusCode::NO_CONTENT);
    let _ = run_file_maintenance_tick(&srv.state).await;
    assert!(!av_path.exists());

    cleanup(
        &srv.pool,
        &[],
        &[group.id.get()],
        &[alice_id, bob_id, charlie_id],
    )
    .await?;
    Ok(())
}

#[tokio::test]
async fn status_expiry_worker_resets_and_broadcasts_to_peers()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "sa", false).await?;
    let (bob_id, bob) = seed_and_login(&srv, "sb", false).await?;
    let dm = alice.create_direct_chat(ProtoUserId(bob_id)).await?;

    let _ = alice
        .set_status(
            UserStatusType::Busy,
            Some(chrono::Utc::now() + chrono::TimeDelta::minutes(10)),
        )
        .await?;
    sqlx::query("UPDATE users SET status_expires_at = now() - interval '1 minute' WHERE id = $1")
        .bind(alice_id)
        .execute(&srv.pool)
        .await?;

    let cfg = ClientConfig::new(srv.base_url.clone());
    let (bob_tx, mut bob_rx) = mpsc::channel(32);
    let (stop_tx, stop_rx) = watch::channel(false);
    let bob_ws = spawn_ws_loop(Arc::clone(&bob), cfg, bob_tx, stop_rx);

    let mut connected = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::Connected { .. })) =
            tokio::time::timeout(Duration::from_secs(2), bob_rx.recv()).await
        {
            connected = true;
            break;
        }
    }
    assert!(connected);

    let _ = run_file_maintenance_tick(&srv.state).await;

    let mut saw_online = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::ServerEvent(se))) =
            tokio::time::timeout(Duration::from_secs(2), bob_rx.recv()).await
            && matches!(
                *se,
                ServerEvent::StatusChanged {
                    user_id,
                    status_type: UserStatusType::Online,
                    status_expires_at: None,
                } if user_id.get() == alice_id
            )
        {
            saw_online = true;
            break;
        }
    }
    assert!(
        saw_online,
        "peer must receive StatusChanged reset to online"
    );

    let _ = stop_tx.send(true);
    let _ = bob_ws.await;
    cleanup(&srv.pool, &[], &[dm.id.get()], &[alice_id, bob_id]).await?;
    Ok(())
}
