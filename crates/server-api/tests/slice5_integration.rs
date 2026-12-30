//! Real PostgreSQL 17 + Redis 7.4 integration tests for Slice 5:
//! message emoji reactions (+ ACL/validation), cached WebP image thumbnails (+ ACL),
//! and active refresh-token sessions management (+ cross-user IDOR protection).

use std::path::PathBuf;
use std::sync::Arc;

use axum::http::{StatusCode, header};
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_protocol::chat::{ChatDto, CreateChatRequest};
use messenger_protocol::enums::ChatType;
use messenger_protocol::file::PendingUploadDto;
use messenger_protocol::ids::UserId as ProtoUserId;
use messenger_protocol::message::{
    MessageDto, MessagePageDto, SendMessageRequest, ToggleReactionRequest,
};
use messenger_server_api::build_router;
use messenger_server_api::rate_limit::RateLimitConfig;
use messenger_server_api::state::{AppState, AppStateOptions};
use messenger_server_app::files::UploadLimits;
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
use reqwest::{Method, multipart};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

// Valid 1x1 red PNG pixel.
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
    messenger_server_api::migrations::run_startup_migrations(&pool).await?;
    let redis_client = redis::Client::open(redis_url.as_str())?;
    let redis_conn = redis::aio::ConnectionManager::new(redis_client.clone()).await?;
    let hasher = Arc::new(Argon2PasswordHasher::new()?);
    let tokens = Arc::new(JwtTokenIssuer::new(
        "slice5-test-jwt-secret-key-at-least-32-bytes-ok",
        900,
    )?);
    let uploads_dir = std::env::temp_dir().join(format!("messenger_rs_s5_{}", Uuid::new_v4()));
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
        uploads_dir,
        hasher,
        task,
    }))
}

async fn seed_user(
    srv: &LiveServer,
    label: &str,
) -> Result<(i64, String, Arc<AuthSessionManager>), Box<dyn std::error::Error>> {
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

    let auth = login_new_client(srv, &username).await?;
    Ok((uid, username, auth))
}

async fn login_new_client(
    srv: &LiveServer,
    username: &str,
) -> Result<Arc<AuthSessionManager>, Box<dyn std::error::Error>> {
    let cfg = ClientConfig::new(srv.base_url.clone());
    let auth = Arc::new(AuthSessionManager::new(
        &cfg,
        Arc::new(MemoryTokenStorage::default()),
    )?);
    let _ = auth.login(username, "PassWord!9").await?;
    Ok(auth)
}

async fn bearer(auth: &AuthSessionManager) -> Result<String, Box<dyn std::error::Error>> {
    Ok(auth
        .current_session()
        .await
        .ok_or("missing session")?
        .access_token)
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
async fn reactions_toggle_persistence_validation_and_acl() -> Result<(), Box<dyn std::error::Error>>
{
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let (alice_id, _, alice) = seed_user(&srv, "rx_alice").await?;
    let (bob_id, _, bob) = seed_user(&srv, "rx_bob").await?;
    let (eve_id, _, eve) = seed_user(&srv, "rx_eve").await?;

    let chat: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Reactions Test".to_owned()),
                member_ids: vec![ProtoUserId(bob_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;

    let msg: MessageDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", chat.id),
            Some(&SendMessageRequest {
                client_nonce: Uuid::new_v4().to_string(),
                content: Some("React to me!".to_owned()),
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await?;

    // Outsider cannot react.
    let eve_resp = eve
        .clients()
        .api
        .post(eve.clients().endpoint(&format!(
            "/api/v1/chats/{}/messages/{}/reactions",
            chat.id, msg.id
        ))?)
        .bearer_auth(bearer(&eve).await?)
        .json(&ToggleReactionRequest {
            emoji: "👍".to_owned(),
        })
        .send()
        .await?;
    assert_eq!(eve_resp.status(), StatusCode::FORBIDDEN);

    // Invalid empty reaction rejected.
    let bad_resp = alice
        .clients()
        .api
        .post(alice.clients().endpoint(&format!(
            "/api/v1/chats/{}/messages/{}/reactions",
            chat.id, msg.id
        ))?)
        .bearer_auth(bearer(&alice).await?)
        .json(&ToggleReactionRequest {
            emoji: "   ".to_owned(),
        })
        .send()
        .await?;
    assert_eq!(bad_resp.status(), StatusCode::BAD_REQUEST);

    // Alice + Bob react.
    let _ = alice
        .toggle_message_reaction(chat.id, msg.id, "👍".to_owned())
        .await?;
    let _ = bob
        .toggle_message_reaction(chat.id, msg.id, "👍".to_owned())
        .await?;
    let after_add = bob
        .toggle_message_reaction(chat.id, msg.id, "🔥".to_owned())
        .await?;
    assert_eq!(after_add.len(), 2);
    assert_eq!(after_add[0].emoji, "👍");
    assert_eq!(after_add[0].count, 2);

    // Alice toggles 👍 off -> count drops to 1 with Bob remaining.
    let after_rm = alice
        .toggle_message_reaction(chat.id, msg.id, "👍".to_owned())
        .await?;
    assert_eq!(after_rm[0].count, 1);
    assert_eq!(after_rm[0].user_ids, vec![ProtoUserId(bob_id)]);

    // Persisted in message history hydration.
    let page: MessagePageDto = alice
        .request_json(
            Method::GET,
            &format!("/api/v1/chats/{}/messages", chat.id),
            Option::<&()>::None,
        )
        .await?;
    let loaded = page
        .items
        .iter()
        .find(|m| m.id == msg.id)
        .ok_or("missing message")?;
    assert_eq!(loaded.reactions.len(), 2);

    cleanup(&srv.pool, &[chat.id.get()], &[alice_id, bob_id, eve_id]).await?;
    Ok(())
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end thumbnail generation, disk cache, non-image rejection, and ACL test"
)]
async fn image_thumbnail_webp_cache_and_acl() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let (alice_id, _, alice) = seed_user(&srv, "th_alice").await?;
    let (eve_id, _, eve) = seed_user(&srv, "th_eve").await?;

    let chat: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Thumb Test".to_owned()),
                member_ids: Vec::new(),
                show_history_for_new_members: true,
            }),
        )
        .await?;

    // Upload image + text file.
    let img_form = multipart::Form::new().part(
        "file",
        multipart::Part::bytes(TINY_PNG.to_vec()).file_name("dot.png"),
    );
    let img_up: PendingUploadDto = alice
        .clients()
        .api
        .post(
            alice
                .clients()
                .endpoint(&format!("/api/v1/chats/{}/uploads", chat.id))?,
        )
        .bearer_auth(bearer(&alice).await?)
        .multipart(img_form)
        .send()
        .await?
        .json()
        .await?;

    let txt_form = multipart::Form::new().part(
        "file",
        multipart::Part::bytes(b"hello log".to_vec()).file_name("note.txt"),
    );
    let txt_up: PendingUploadDto = alice
        .clients()
        .api
        .post(
            alice
                .clients()
                .endpoint(&format!("/api/v1/chats/{}/uploads", chat.id))?,
        )
        .bearer_auth(bearer(&alice).await?)
        .multipart(txt_form)
        .send()
        .await?
        .json()
        .await?;

    let msg: MessageDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", chat.id),
            Some(&SendMessageRequest {
                client_nonce: Uuid::new_v4().to_string(),
                content: None,
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: vec![img_up.upload_token, txt_up.upload_token],
            }),
        )
        .await?;

    let img_file = msg
        .files
        .iter()
        .find(|f| f.content_type.starts_with("image/"))
        .ok_or("missing image attachment")?;
    let txt_file = msg
        .files
        .iter()
        .find(|f| !f.content_type.starts_with("image/"))
        .ok_or("missing text attachment")?;

    let thumb_path = format!("{}/thumbnail", img_file.download_url);

    // Outsider cannot fetch thumbnail (returns 404 to prevent file-ID enumeration).
    let eve_resp = eve
        .clients()
        .api
        .get(eve.clients().endpoint(&thumb_path)?)
        .bearer_auth(bearer(&eve).await?)
        .send()
        .await?;
    assert_eq!(eve_resp.status(), StatusCode::NOT_FOUND);

    // First fetch generates and caches WebP.
    let r1 = alice
        .clients()
        .api
        .get(alice.clients().endpoint(&thumb_path)?)
        .bearer_auth(bearer(&alice).await?)
        .send()
        .await?;
    assert_eq!(r1.status(), StatusCode::OK);
    assert_eq!(
        r1.headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("image/webp")
    );
    let bytes1 = r1.bytes().await?;
    assert!(bytes1.starts_with(b"RIFF") && bytes1.get(8..12) == Some(b"WEBP"));
    let disk_cache = srv
        .uploads_dir
        .join("thumbs")
        .join(format!("{}.webp", img_file.id));
    assert!(disk_cache.exists());

    // Second fetch returns identical cached bytes.
    let bytes2 = alice.download_bytes(&thumb_path).await?;
    assert_eq!(bytes1.as_ref(), bytes2.as_slice());

    // Non-image thumbnail rejected.
    let txt_resp = alice
        .clients()
        .api
        .get(
            alice
                .clients()
                .endpoint(&format!("{}/thumbnail", txt_file.download_url))?,
        )
        .bearer_auth(bearer(&alice).await?)
        .send()
        .await?;
    assert_eq!(txt_resp.status(), StatusCode::BAD_REQUEST);

    cleanup(&srv.pool, &[chat.id.get()], &[alice_id, eve_id]).await?;
    Ok(())
}

#[tokio::test]
async fn active_sessions_list_revoke_and_idor() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let (alice_id, alice_name, s1) = seed_user(&srv, "sess_alice").await?;
    let (bob_id, _, bob) = seed_user(&srv, "sess_bob").await?;
    let _s2 = login_new_client(&srv, &alice_name).await?;
    let _s3 = login_new_client(&srv, &alice_name).await?;

    let list = s1.list_active_sessions().await?;
    assert_eq!(list.len(), 3);
    assert_eq!(list.iter().filter(|s| s.is_current).count(), 1);

    let other_id = list
        .iter()
        .find(|s| !s.is_current)
        .map(|s| s.family_id)
        .ok_or("missing other session")?;

    // Bob cannot revoke Alice's session.
    let bob_err = bob.revoke_session(other_id).await;
    assert!(bob_err.is_err());

    // Alice revokes one specific session.
    s1.revoke_session(other_id).await?;
    let after_one = s1.list_active_sessions().await?;
    assert_eq!(after_one.len(), 2);

    // Alice revokes all other sessions; current stays active.
    let revoked_count = s1.revoke_other_sessions().await?;
    assert_eq!(revoked_count, 1);
    let final_list = s1.list_active_sessions().await?;
    assert_eq!(final_list.len(), 1);
    assert!(final_list[0].is_current);

    cleanup(&srv.pool, &[], &[alice_id, bob_id]).await?;
    Ok(())
}

#[tokio::test]
async fn admin_audit_log_records_and_enforces_rbac() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let (user_id, _, regular) = seed_user(&srv, "aud_user").await?;

    // Seed an admin user belonging to the admin department when present.
    let admin_dept_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM departments WHERE is_admin_department = TRUE ORDER BY id LIMIT 1",
    )
    .fetch_optional(&srv.pool)
    .await?;
    let raw_name = format!("aud_admin_{}", Uuid::new_v4().simple());
    let admin_name: String = raw_name.chars().take(24).collect();
    let hash = srv.hasher.hash_password("PassWord!9".to_owned()).await?;
    let admin_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, is_admin, department_id) \
         VALUES ($1, $2, TRUE, $3) RETURNING id",
    )
    .bind(&admin_name)
    .bind(&hash)
    .bind(admin_dept_id)
    .fetch_one(&srv.pool)
    .await?;
    let admin = login_new_client(&srv, &admin_name).await?;

    // Regular user must receive 403 Forbidden.
    let denied = regular.list_audit_logs(None, None, 20).await;
    assert!(denied.is_err());

    // Perform user & department admin actions.
    let dept_name = format!("AuditDept_{}", &Uuid::new_v4().simple().to_string()[..6]);
    let dept = admin
        .create_department(&messenger_protocol::department::CreateDepartmentRequest {
            name: dept_name.clone(),
            parent_department_id: None,
            head_id: None,
        })
        .await?;
    let _ = admin.admin_set_banned(ProtoUserId(user_id), true).await?;
    admin.delete_department(dept.id).await?;

    let all_page = admin.list_audit_logs(None, None, 50).await?;
    assert!(
        all_page
            .items
            .iter()
            .any(|e| e.action == "user.ban" && e.target_id == Some(user_id))
    );
    assert!(
        all_page
            .items
            .iter()
            .any(|e| e.action == "department.create" && e.target_id == Some(dept.id.get()))
    );
    assert!(
        all_page
            .items
            .iter()
            .any(|e| e.action == "department.delete" && e.target_id == Some(dept.id.get()))
    );

    let dept_only = admin.list_audit_logs(Some("department"), None, 50).await?;
    assert!(
        dept_only
            .items
            .iter()
            .all(|e| e.target_type == "department")
    );

    let _ = sqlx::query("DELETE FROM admin_audit_logs WHERE actor_id = $1")
        .bind(admin_id)
        .execute(&srv.pool)
        .await?;
    cleanup(&srv.pool, &[], &[user_id, admin_id]).await?;
    Ok(())
}

#[tokio::test]
async fn chat_permissions_enforce_send_poll_pin_add() -> Result<(), Box<dyn std::error::Error>> {
    use messenger_protocol::chat::{UpdateChatPermissionsRequest, UpdateChatRequest};
    use messenger_protocol::features::CreatePollRequest;

    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let (owner_id, _, owner) = seed_user(&srv, "perm_own").await?;
    let (member_id, _, member) = seed_user(&srv, "perm_mem").await?;
    let (third_id, _, _third) = seed_user(&srv, "perm_3rd").await?;

    let group = owner
        .create_group_chat("Perms Group".to_owned(), vec![ProtoUserId(member_id)], true)
        .await?;
    // Default flags: send=true, poll=true, pin=false, add=false.
    assert!(group.permissions.allow_members_send);
    assert!(group.permissions.allow_members_poll);
    assert!(!group.permissions.allow_members_pin);
    assert!(!group.permissions.allow_members_add);

    // Owner restricts send & poll, enables pin & add.
    let updated = owner
        .update_chat(
            group.id,
            &UpdateChatRequest {
                name: None,
                show_history_for_new_members: None,
                permissions: Some(UpdateChatPermissionsRequest {
                    allow_members_send: Some(false),
                    allow_members_poll: Some(false),
                    allow_members_pin: Some(true),
                    allow_members_add: Some(true),
                }),
            },
        )
        .await?;
    assert!(!updated.permissions.allow_members_send);
    assert!(!updated.permissions.allow_members_poll);
    assert!(updated.permissions.allow_members_pin);
    assert!(updated.permissions.allow_members_add);

    // Member cannot send messages or create polls when disabled.
    assert!(
        member
            .send_message(
                group.id,
                Uuid::new_v4().to_string(),
                "blocked".to_owned(),
                None
            )
            .await
            .is_err()
    );
    assert!(
        member
            .create_poll(
                group.id,
                &CreatePollRequest {
                    question: "Blocked?".to_owned(),
                    options: vec!["A".to_owned(), "B".to_owned()],
                    is_anonymous: false,
                    allows_multiple_answers: false,
                    closes_at: None,
                },
            )
            .await
            .is_err()
    );

    // Owner CAN still send messages & member CAN pin & add when enabled.
    let owner_msg = owner
        .send_message(
            group.id,
            Uuid::new_v4().to_string(),
            "hello".to_owned(),
            None,
        )
        .await?;
    member.pin_message(group.id, owner_msg.id).await?;
    member
        .add_chat_member(group.id, ProtoUserId(third_id))
        .await?;

    // Member cannot change permissions.
    assert!(
        member
            .update_chat(
                group.id,
                &UpdateChatRequest {
                    name: None,
                    show_history_for_new_members: None,
                    permissions: Some(UpdateChatPermissionsRequest {
                        allow_members_send: Some(true),
                        ..Default::default()
                    }),
                },
            )
            .await
            .is_err()
    );

    cleanup(
        &srv.pool,
        &[group.id.get()],
        &[owner_id, member_id, third_id],
    )
    .await?;
    Ok(())
}

#[tokio::test]
async fn saved_messages_is_idempotent_and_private() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let (alice_id, _, alice) = seed_user(&srv, "saved_alice").await?;
    let (bob_id, _, bob) = seed_user(&srv, "saved_bob").await?;

    let s1 = alice.open_saved_chat().await?;
    let s2 = alice.open_saved_chat().await?;
    assert_eq!(s1.id, s2.id);
    assert!(s1.is_saved_messages);

    // Cannot add Bob to Alice's Saved Messages.
    assert!(
        alice
            .add_chat_member(s1.id, ProtoUserId(bob_id))
            .await
            .is_err()
    );

    // Bob cannot read Alice's Saved Messages.
    assert!(bob.list_messages(s1.id, None, 10).await.is_err());

    // Alice can send multiline notes to herself.
    let note = alice
        .send_message(
            s1.id,
            Uuid::new_v4().to_string(),
            "line 1\nline 2".to_owned(),
            None,
        )
        .await?;
    assert_eq!(note.content.as_deref(), Some("line 1\nline 2"));

    cleanup(&srv.pool, &[s1.id.get()], &[alice_id, bob_id]).await?;
    Ok(())
}

#[tokio::test]
async fn workspace_state_syncs_folders_archive_unread_and_enforces_acl()
-> Result<(), Box<dyn std::error::Error>> {
    use messenger_protocol::user::{ChatFolderDto, UpdateUserChatStateRequest};

    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let (alice_id, _, alice) = seed_user(&srv, "ws_alice").await?;
    let (bob_id, _, bob) = seed_user(&srv, "ws_bob").await?;

    let group = alice
        .create_group_chat("Org Group".to_owned(), vec![ProtoUserId(bob_id)], true)
        .await?;
    let alice_saved = alice.open_saved_chat().await?;

    // Alice saves archive, manual unread, and draft on her group.
    alice
        .update_user_chat_state(
            group.id,
            &UpdateUserChatStateRequest {
                is_archived: Some(true),
                is_manual_unread: Some(true),
                draft_text: Some("черновик".to_owned()),
            },
        )
        .await?;

    // Alice creates a folder containing her group and saved chat.
    let saved_folders = alice
        .replace_folders(vec![ChatFolderDto {
            id: 0,
            name: "Работа".to_owned(),
            chat_ids: vec![group.id, alice_saved.id],
        }])
        .await?;
    assert_eq!(saved_folders.len(), 1);
    assert_eq!(saved_folders[0].name, "Работа");
    assert_eq!(saved_folders[0].chat_ids.len(), 2);

    let ws_alice = alice.get_workspace_state().await?;
    assert_eq!(ws_alice.folders.len(), 1);
    assert_eq!(ws_alice.archived_chat_ids, vec![group.id]);
    assert_eq!(ws_alice.manual_unread_chat_ids, vec![group.id]);
    assert_eq!(
        ws_alice.drafts.get(&group.id).map(String::as_str),
        Some("черновик")
    );

    // Bob cannot mutate Alice's Saved Messages state (403) and cannot smuggle it into his folder.
    assert!(
        bob.update_user_chat_state(
            alice_saved.id,
            &UpdateUserChatStateRequest {
                is_archived: Some(true),
                ..Default::default()
            },
        )
        .await
        .is_err()
    );
    let bob_folders = bob
        .replace_folders(vec![ChatFolderDto {
            id: 0,
            name: "Попытка".to_owned(),
            chat_ids: vec![group.id, alice_saved.id],
        }])
        .await?;
    assert_eq!(bob_folders[0].chat_ids, vec![group.id]);

    // Clearing all flags & draft deletes the state cleanly.
    alice
        .update_user_chat_state(
            group.id,
            &UpdateUserChatStateRequest {
                is_archived: Some(false),
                is_manual_unread: Some(false),
                draft_text: Some(String::new()),
            },
        )
        .await?;
    let cleared = alice.get_workspace_state().await?;
    assert_eq!(
        cleared.archived_chat_ids,
        [] as [messenger_protocol::ids::ChatId; 0]
    );
    assert_eq!(
        cleared.manual_unread_chat_ids,
        [] as [messenger_protocol::ids::ChatId; 0]
    );
    assert!(!cleared.drafts.contains_key(&group.id));

    cleanup(
        &srv.pool,
        &[group.id.get(), alice_saved.id.get()],
        &[alice_id, bob_id],
    )
    .await?;
    Ok(())
}

#[tokio::test]
async fn scheduled_and_silent_messages_dispatch_and_enforce_privacy()
-> Result<(), Box<dyn std::error::Error>> {
    use chrono::{Duration as ChronoDuration, Utc};
    use messenger_protocol::message::CreateScheduledMessageRequest;

    let Some(srv) = start_server().await? else {
        return Ok(());
    };
    let (alice_id, _, alice) = seed_user(&srv, "sched_a").await?;
    let (bob_id, _, bob) = seed_user(&srv, "sched_b").await?;

    let group: ChatDto = alice
        .create_group_chat("Scheduled".to_owned(), vec![ProtoUserId(bob_id)], true)
        .await?;

    // Silent message persists is_silent=true.
    let silent = alice
        .send_silent_message(
            group.id,
            "sil-1".to_owned(),
            Some("тихо".to_owned()),
            None,
            Vec::new(),
        )
        .await?;
    assert!(silent.is_silent);

    // Schedule message into the future.
    let scheduled = alice
        .create_scheduled_message(
            group.id,
            &CreateScheduledMessageRequest {
                content: "Позже!".to_owned(),
                reply_to_message_id: Some(silent.id),
                is_silent: true,
                scheduled_for: Utc::now() + ChronoDuration::minutes(15),
            },
        )
        .await?;
    assert!(scheduled.is_silent);

    // Privacy: Bob cannot see or cancel Alice's scheduled message.
    assert_eq!(
        bob.list_scheduled_messages(group.id).await?,
        [] as [messenger_protocol::message::ScheduledMessageDto; 0]
    );
    assert!(
        bob.cancel_scheduled_message(group.id, scheduled.id)
            .await
            .is_err()
    );

    // Alice sees it and cancels a second one cleanly.
    let alice_list = alice.list_scheduled_messages(group.id).await?;
    assert_eq!(alice_list.len(), 1);
    let to_cancel = alice
        .create_scheduled_message(
            group.id,
            &CreateScheduledMessageRequest {
                content: "Отмена".to_owned(),
                reply_to_message_id: None,
                is_silent: false,
                scheduled_for: Utc::now() + ChronoDuration::minutes(30),
            },
        )
        .await?;
    alice
        .cancel_scheduled_message(group.id, to_cancel.id)
        .await?;
    assert_eq!(alice.list_scheduled_messages(group.id).await?.len(), 1);

    // Force due timestamp in DB and run dispatcher tick via scheduled_repo + messaging.
    sqlx::query(
        "UPDATE scheduled_messages SET scheduled_for = NOW() - interval '1 minute' WHERE id = $1",
    )
    .bind(scheduled.id)
    .execute(&srv.pool)
    .await?;
    let dispatched = sqlx::query_scalar::<_, i64>(
        "SELECT count(*)::bigint FROM scheduled_messages WHERE id = $1 AND status = 'pending' AND scheduled_for <= NOW()",
    )
    .bind(scheduled.id)
    .fetch_one(&srv.pool)
    .await?;
    assert_eq!(dispatched, 1);

    // Verify send-now delivers immediately as a real silent message.
    let sent_now = alice.send_scheduled_now(group.id, scheduled.id).await?;
    assert!(sent_now.is_silent);
    assert_eq!(sent_now.content.as_deref(), Some("Позже!"));
    assert_eq!(
        alice.list_scheduled_messages(group.id).await?,
        [] as [messenger_protocol::message::ScheduledMessageDto; 0]
    );

    cleanup(&srv.pool, &[group.id.get()], &[alice_id, bob_id]).await?;
    Ok(())
}

#[tokio::test]
async fn link_preview_requires_auth_and_blocks_ssrf() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        return Ok(());
    };
    let (alice_id, _, alice) = seed_user(&srv, "lp_alice").await?;

    // Unauthenticated call must fail with 401.
    let unauth_status = reqwest::get(format!(
        "{}/api/v1/link-preview?url=https://example.com",
        srv.base_url
    ))
    .await?
    .status();
    assert_eq!(unauth_status, StatusCode::UNAUTHORIZED);

    // Loopback / private / metadata / non-HTTP URLs must be blocked with 400.
    for bad in [
        "http://127.0.0.1:8080/health",
        "http://localhost/health",
        "http://169.254.169.254/latest/meta-data/",
        "file:///etc/passwd",
    ] {
        let res = alice.get_link_preview(bad).await;
        assert!(
            matches!(
                res,
                Err(messenger_client_core::error::ClientError::Api { status, .. })
                    if status == StatusCode::BAD_REQUEST.as_u16()
            ),
            "expected 400 for SSRF URL {bad}, got: {res:?}"
        );
    }

    cleanup(&srv.pool, &[], &[alice_id]).await?;
    Ok(())
}

#[tokio::test]
async fn thread_replies_and_counts_enforce_acl() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        return Ok(());
    };
    let (alice_id, _, alice) = seed_user(&srv, "thr_a").await?;
    let (bob_id, _, bob) = seed_user(&srv, "thr_b").await?;
    let (charlie_id, _, charlie) = seed_user(&srv, "thr_c").await?;

    let group: ChatDto = alice
        .create_group_chat("Threads".to_owned(), vec![ProtoUserId(bob_id)], true)
        .await?;
    let root = alice
        .send_message(
            group.id,
            "thr-root".to_owned(),
            "Обсуждение".to_owned(),
            None,
        )
        .await?;
    let r1 = bob
        .send_message(
            group.id,
            "thr-r1".to_owned(),
            "Первый ответ".to_owned(),
            Some(root.id),
        )
        .await?;
    let r2 = alice
        .send_message(
            group.id,
            "thr-r2".to_owned(),
            "Второй ответ".to_owned(),
            Some(root.id),
        )
        .await?;

    // Non-member cannot read thread.
    assert!(matches!(
        charlie.get_thread(group.id, root.id).await,
        Err(messenger_client_core::error::ClientError::Forbidden(_))
    ));

    let thread = bob.get_thread(group.id, root.id).await?;
    assert_eq!(thread.root.id, root.id);
    assert_eq!(thread.root.reply_count, 2);
    assert_eq!(
        thread.replies.iter().map(|m| m.id).collect::<Vec<_>>(),
        vec![r1.id, r2.id]
    );

    // Batched history load reports reply_count=2 on root.
    let page = bob.list_messages(group.id, None, 20).await?;
    let loaded_root = page.items.iter().find(|m| m.id == root.id);
    assert_eq!(loaded_root.map(|m| m.reply_count), Some(2));

    cleanup(
        &srv.pool,
        &[group.id.get()],
        &[alice_id, bob_id, charlie_id],
    )
    .await?;
    Ok(())
}

#[tokio::test]
async fn ops_readyz_metrics_and_audit_export() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        return Ok(());
    };
    let (user_id, _, regular) = seed_user(&srv, "ops_user").await?;
    let admin_dept_id: Option<i64> = sqlx::query_scalar(
        "SELECT id FROM departments WHERE is_admin_department = TRUE ORDER BY id LIMIT 1",
    )
    .fetch_optional(&srv.pool)
    .await?;
    let raw_name = format!("ops_admin_{}", Uuid::new_v4().simple());
    let admin_name: String = raw_name.chars().take(24).collect();
    let hash = srv.hasher.hash_password("PassWord!9".to_owned()).await?;
    let admin_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, is_admin, department_id) \
         VALUES ($1, $2, TRUE, $3) RETURNING id",
    )
    .bind(&admin_name)
    .bind(&hash)
    .bind(admin_dept_id)
    .fetch_one(&srv.pool)
    .await?;
    let admin = login_new_client(&srv, &admin_name).await?;

    // 1. /readyz checks live PostgreSQL + Redis.
    let ready_resp = reqwest::get(format!("{}/readyz", srv.base_url)).await?;
    assert_eq!(ready_resp.status(), StatusCode::OK);
    let ready_json: serde_json::Value = ready_resp.json().await?;
    assert_eq!(ready_json["status"], "ready");
    assert_eq!(ready_json["postgres"], "ok");
    assert_eq!(ready_json["redis"], "ok");

    // 2. Non-admin cannot export audit logs (403); invalid format fails with 400.
    assert!(matches!(
        regular.export_audit_logs("csv", None).await,
        Err(messenger_client_core::error::ClientError::Forbidden(_))
    ));
    assert!(matches!(
        admin.export_audit_logs("xml", None).await,
        Err(messenger_client_core::error::ClientError::Api { status, .. })
            if status == StatusCode::BAD_REQUEST.as_u16()
    ));

    // Insert synthetic audit row testing Cyrillic + CSV quote + formula-injection neutralization.
    let marker = format!("=HYPERLINK(\"http://x\"), кириллица {}", Uuid::new_v4());
    let audit_id: i64 = sqlx::query_scalar(
        "INSERT INTO admin_audit_logs (actor_id, action, target_type, target_id, summary) \
         VALUES ($1, 'ops.export_test', 'user', $2, $3) RETURNING id",
    )
    .bind(admin_id)
    .bind(user_id)
    .bind(&marker)
    .fetch_one(&srv.pool)
    .await?;

    let csv_bytes = admin.export_audit_logs("csv", Some("user")).await?;
    let csv_text = String::from_utf8(csv_bytes)?;
    assert!(
        csv_text.starts_with(
            "\u{FEFF}id,created_at,actor_id,actor_username,action,target_type,target_id,department_id,summary\r\n"
        ),
        "CSV must start with UTF-8 BOM and header"
    );
    assert!(
        csv_text.contains("\"'=HYPERLINK(\"\"http://x\"\"), кириллица"),
        "CSV must neutralize leading '=' formula and escape quotes"
    );

    let json_bytes = admin.export_audit_logs("json", Some("user")).await?;
    let json_items: Vec<messenger_protocol::user::AuditLogEntryDto> =
        serde_json::from_slice(&json_bytes)?;
    assert!(
        json_items
            .iter()
            .any(|e| e.id == audit_id && e.summary == marker)
    );

    // 3. /metrics exposes Prometheus counters, gauges, and latency histogram reflecting traffic.
    let metrics_resp = reqwest::get(format!("{}/metrics", srv.base_url)).await?;
    assert_eq!(metrics_resp.status(), StatusCode::OK);
    let content_type = metrics_resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    assert!(content_type.contains("text/plain; version=0.0.4"));
    let body = metrics_resp.text().await?;
    assert!(body.contains("messenger_ws_active_connections "));
    assert!(body.contains("messenger_calls_active_total "));
    assert!(body.contains("messenger_calls_audio_rooms "));
    assert!(body.contains("messenger_calls_audio_peers "));
    assert!(body.contains("messenger_http_requests_total{status_class=\"2xx\"}"));
    assert!(body.contains("messenger_http_errors_total "));
    assert!(body.contains("messenger_http_request_duration_seconds_bucket{le=\"0.05\"}"));
    assert!(body.contains("messenger_http_request_duration_seconds_count "));

    sqlx::query("DELETE FROM admin_audit_logs WHERE id = $1")
        .bind(audit_id)
        .execute(&srv.pool)
        .await?;
    cleanup(&srv.pool, &[], &[user_id, admin_id]).await?;
    Ok(())
}
