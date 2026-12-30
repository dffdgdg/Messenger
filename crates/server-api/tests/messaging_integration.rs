//! Real PostgreSQL 17 + Redis 7.4 integration tests for Slice 2 chats, messages,
//! keyset pagination, cross-chat ACLs, atomic read receipts, and Redis Pub/Sub `/ws/v1` fanout.

use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::error::ClientError;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_client_core::ws::{WsConnectionEvent, spawn_ws_loop};
use messenger_protocol::chat::{AddChatMemberRequest, ChatCountsDto, ChatDto, CreateChatRequest};
use messenger_protocol::enums::ChatType;
use messenger_protocol::ids::{MessageId, UserId as ProtoUserId};
use messenger_protocol::message::{
    EditMessageRequest, MarkReadRequest, MessageDto, MessagePageDto, ReadReceiptResponse,
    SendMessageRequest,
};
use messenger_protocol::ws::ServerEvent;
use messenger_server_api::build_router;
use messenger_server_api::state::AppState;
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
    hasher: Arc<Argon2PasswordHasher>,
    task: tokio::task::JoinHandle<()>,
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
        "slice2-msg-test-jwt-secret-key-at-least-32-bytes",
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

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, build_router(state, &[])).await;
    });

    Ok(Some(LiveServer {
        base_url: format!("http://{addr}"),
        pool,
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

async fn wait_for_event<F>(
    rx: &mut mpsc::Receiver<WsConnectionEvent>,
    predicate: F,
) -> Option<ServerEvent>
where
    F: Fn(&ServerEvent) -> bool,
{
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(ev)) = tokio::time::timeout(Duration::from_secs(2), rx.recv()).await
            && let WsConnectionEvent::ServerEvent(se) = ev
            && predicate(&se)
        {
            return Some(*se);
        }
    }
    None
}

async fn wait_for_connected(rx: &mut mpsc::Receiver<WsConnectionEvent>) -> bool {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::Connected { .. })) =
            tokio::time::timeout(Duration::from_secs(2), rx.recv()).await
        {
            return true;
        }
    }
    false
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end integration scenario covering chat ACLs, IDOR, keyset, and read receipts"
)]
async fn direct_uniqueness_acl_idor_keyset_and_read_receipts()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "al").await?;
    let (bob_id, bob) = seed_and_login(&srv, "bo").await?;
    let (charlie_id, charlie) = seed_and_login(&srv, "ch").await?;

    // 1. Direct chat uniqueness: (Alice, Bob) == (Bob, Alice).
    let d1: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Direct,
                name: None,
                member_ids: vec![ProtoUserId(bob_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;
    let d2: ChatDto = bob
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Direct,
                name: None,
                member_ids: vec![ProtoUserId(alice_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;
    assert_eq!(d1.id, d2.id);
    assert_eq!(d1.peer_user_id, Some(ProtoUserId(bob_id)));

    // 2. Direct chat rejects adding a 3rd member.
    let add_to_direct = alice
        .request_json::<_, serde_json::Value>(
            Method::POST,
            &format!("/api/v1/chats/{}/members", d1.id),
            Some(&AddChatMemberRequest {
                user_id: ProtoUserId(charlie_id),
            }),
        )
        .await;
    assert!(matches!(
        add_to_direct,
        Err(ClientError::Api { status, .. }) if status == StatusCode::BAD_REQUEST.as_u16()
    ));

    // 3. Send 4 messages in direct chat, test keyset pagination, forward chain, and cross-chat IDOR.
    let mut sent_ids = Vec::new();
    for i in 1..=4 {
        let m: MessageDto = alice
            .request_json(
                Method::POST,
                &format!("/api/v1/chats/{}/messages", d1.id),
                Some(&SendMessageRequest {
                    client_nonce: format!("n-{i}"),
                    content: Some(format!("msg-{i}")),
                    reply_to_message_id: None,
                    forwarded_from_id: None,
                    is_silent: false,
                    upload_tokens: Vec::new(),
                }),
            )
            .await?;
        sent_ids.push(m.id);
    }

    let latest: MessagePageDto = bob
        .request_json(
            Method::GET,
            &format!("/api/v1/chats/{}/messages?limit=2", d1.id),
            Option::<&()>::None,
        )
        .await?;
    assert_eq!(latest.items.len(), 2);
    assert!(latest.has_older);
    assert!(!latest.has_newer);
    assert_eq!(latest.items[0].id, sent_ids[2]);

    let before: MessagePageDto = bob
        .request_json(
            Method::GET,
            &format!(
                "/api/v1/chats/{}/messages?before={}&limit=2",
                d1.id, sent_ids[2]
            ),
            Option::<&()>::None,
        )
        .await?;
    assert_eq!(before.items.len(), 2);
    assert!(!before.has_older);
    assert_eq!(before.items[0].id, sent_ids[0]);

    // Group for Charlie (not in Alice-Bob direct chat).
    let group: ChatDto = charlie
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Charlie Group".to_owned()),
                member_ids: vec![],
                show_history_for_new_members: false,
            }),
        )
        .await?;

    // Cross-chat forward IDOR must be rejected with 403!
    let fwd_idor = charlie
        .request_json::<_, MessageDto>(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", group.id),
            Some(&SendMessageRequest {
                client_nonce: "idor".to_owned(),
                content: None,
                reply_to_message_id: None,
                forwarded_from_id: Some(sent_ids[0]),
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await;
    assert!(matches!(fwd_idor, Err(ClientError::Forbidden(_))));

    // Cross-chat `around` anchor must be rejected with 404!
    let around_idor = charlie
        .request_json::<_, MessagePageDto>(
            Method::GET,
            &format!("/api/v1/chats/{}/messages?around={}", group.id, sent_ids[0]),
            Option::<&()>::None,
        )
        .await;
    assert!(matches!(
        around_idor,
        Err(ClientError::Api { status, .. }) if status == StatusCode::NOT_FOUND.as_u16()
    ));

    // Read receipts never regress (GREATEST).
    let r_high: ReadReceiptResponse = bob
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/read", d1.id),
            Some(&MarkReadRequest {
                last_read_message_id: sent_ids[2],
            }),
        )
        .await?;
    assert_eq!(r_high.last_read_message_id, sent_ids[2]);
    assert_eq!(r_high.unread_count, 1);

    let r_low: ReadReceiptResponse = bob
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/read", d1.id),
            Some(&MarkReadRequest {
                last_read_message_id: sent_ids[0],
            }),
        )
        .await?;
    assert_eq!(r_low.last_read_message_id, sent_ids[2]);
    assert_eq!(r_low.unread_count, 1);

    let counts: ChatCountsDto = bob
        .request_json(
            Method::GET,
            &format!("/api/v1/chats/{}/counts", d1.id),
            Option::<&()>::None,
        )
        .await?;
    assert_eq!(counts.messages, 4);

    // Edit own message works; Bob cannot edit Alice's message.
    let edited: MessageDto = alice
        .request_json(
            Method::PUT,
            &format!("/api/v1/chats/{}/messages/{}", d1.id, sent_ids[0]),
            Some(&EditMessageRequest {
                content: "edited-1".to_owned(),
            }),
        )
        .await?;
    assert_eq!(edited.content.as_deref(), Some("edited-1"));
    assert!(edited.edited_at.is_some());

    let bob_edit = bob
        .request_json::<_, MessageDto>(
            Method::PUT,
            &format!("/api/v1/chats/{}/messages/{}", d1.id, sent_ids[0]),
            Some(&EditMessageRequest {
                content: "hack".to_owned(),
            }),
        )
        .await;
    assert!(matches!(bob_edit, Err(ClientError::Forbidden(_))));

    // Forward chain A -> B -> C preserves root_forwarded_from_id == A.
    let hop1: MessageDto = bob
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", d1.id),
            Some(&SendMessageRequest {
                client_nonce: "f1".to_owned(),
                content: None,
                reply_to_message_id: None,
                forwarded_from_id: Some(sent_ids[0]),
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await?;
    assert_eq!(hop1.root_forwarded_from_id, Some(sent_ids[0]));

    let hop2: MessageDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", d1.id),
            Some(&SendMessageRequest {
                client_nonce: "f2".to_owned(),
                content: None,
                reply_to_message_id: None,
                forwarded_from_id: Some(hop1.id),
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await?;
    assert_eq!(hop2.root_forwarded_from_id, Some(sent_ids[0]));

    // Cleanup.
    srv.task.abort();
    for cid in [d1.id.get(), group.id.get()] {
        sqlx::query("DELETE FROM chats WHERE id = $1")
            .bind(cid)
            .execute(&srv.pool)
            .await?;
    }
    for uid in [alice_id, bob_id, charlie_id] {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(&srv.pool)
            .await?;
    }
    Ok(())
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "end-to-end integration scenario covering Redis Pub/Sub WS fanout and kick revocation"
)]
async fn redis_pubsub_ws_fanout_and_kick_revocation() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "wa").await?;
    let (bob_id, bob) = seed_and_login(&srv, "wb").await?;
    let (charlie_id, charlie) = seed_and_login(&srv, "wc").await?;

    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Live Fanout".to_owned()),
                member_ids: vec![ProtoUserId(bob_id), ProtoUserId(charlie_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;

    // Regular member Bob cannot add or remove others.
    let bob_kick = bob
        .clients()
        .api
        .delete(
            bob.clients()
                .endpoint(&format!("/api/v1/chats/{}/members/{charlie_id}", group.id))?,
        )
        .bearer_auth(
            bob.current_session()
                .await
                .ok_or("missing bob session")?
                .access_token,
        )
        .send()
        .await?;
    assert_eq!(bob_kick.status(), StatusCode::FORBIDDEN);

    let cfg = ClientConfig::new(srv.base_url.clone());
    let (bob_tx, mut bob_rx) = mpsc::channel(32);
    let (ch_tx, mut ch_rx) = mpsc::channel(32);
    let (stop_tx, stop_rx) = watch::channel(false);
    let bob_ws = spawn_ws_loop(Arc::clone(&bob), cfg.clone(), bob_tx, stop_rx.clone());
    let ch_ws = spawn_ws_loop(Arc::clone(&charlie), cfg, ch_tx, stop_rx);
    assert!(wait_for_connected(&mut bob_rx).await);
    assert!(wait_for_connected(&mut ch_rx).await);

    // Alice sends a message; Bob receives it live over Redis Pub/Sub -> /ws/v1.
    let msg: MessageDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", group.id),
            Some(&SendMessageRequest {
                client_nonce: "live-42".to_owned(),
                content: Some("hello realtime".to_owned()),
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await?;
    let expected_id = MessageId(msg.id.get());
    let bob_ev = wait_for_event(
        &mut bob_rx,
        |ev| matches!(ev, ServerEvent::MessageCreated { message, .. } if message.id == expected_id),
    )
    .await;
    assert!(matches!(
        bob_ev,
        Some(ServerEvent::MessageCreated {
            client_nonce: Some(ref n),
            ..
        }) if n == "live-42"
    ));

    // Owner Alice kicks Charlie; Charlie receives ChatRemoved and stops receiving new messages.
    let kick_status = alice
        .clients()
        .api
        .delete(
            alice
                .clients()
                .endpoint(&format!("/api/v1/chats/{}/members/{charlie_id}", group.id))?,
        )
        .bearer_auth(
            alice
                .current_session()
                .await
                .ok_or("missing alice session")?
                .access_token,
        )
        .send()
        .await?;
    assert_eq!(kick_status.status(), StatusCode::NO_CONTENT);

    let removed_ev = wait_for_event(
        &mut ch_rx,
        |ev| matches!(ev, ServerEvent::ChatRemoved { chat_id } if *chat_id == group.id),
    )
    .await;
    assert!(removed_ev.is_some());

    let after_kick: MessageDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/messages", group.id),
            Some(&SendMessageRequest {
                client_nonce: "post-kick".to_owned(),
                content: Some("secret after kick".to_owned()),
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await?;
    let leaked = tokio::time::timeout(Duration::from_millis(500), async {
        while let Some(ev) = ch_rx.recv().await {
            if let WsConnectionEvent::ServerEvent(se) = ev
                && matches!(*se, ServerEvent::MessageCreated { ref message, .. } if message.id == after_kick.id)
            {
                return true;
            }
        }
        false
    })
    .await;
    assert_ne!(
        leaked,
        Ok(true),
        "kicked user must not receive new messages"
    );

    // Verify list_user_chats returns chat cleanly via single LATERAL JOIN query.
    let bob_chats: Vec<ChatDto> = bob
        .request_json(Method::GET, "/api/v1/chats", Option::<&()>::None)
        .await?;
    assert!(bob_chats.iter().any(|c| c.id == group.id));

    let _ = stop_tx.send(true);
    let _ = bob_ws.await;
    let _ = ch_ws.await;
    srv.task.abort();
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

#[tokio::test]
async fn bidirectional_history_after_around_and_deleted_boundaries()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        return Ok(());
    };
    let (alice_id, alice) = seed_and_login(&srv, "bidir_a").await?;
    let (bob_id, bob) = seed_and_login(&srv, "bidir_b").await?;

    let group: ChatDto = alice
        .create_group_chat("Bidir Window".to_owned(), vec![ProtoUserId(bob_id)], true)
        .await?;

    let mut ids = Vec::new();
    for i in 1..=7 {
        let m = alice
            .send_message(group.id, format!("bidir-{i}"), format!("msg-{i}"), None)
            .await?;
        ids.push(m.id);
    }

    // Jump into the middle with around.
    let mid = bob.list_messages_around(group.id, ids[3], 4).await?;
    assert!(mid.has_older);
    assert!(mid.has_newer);
    let mid_ids: Vec<_> = mid.items.iter().map(|m| m.id).collect();
    assert!(mid_ids.contains(&ids[3]));

    // Page forward with after from the last message in mid.
    let last_mid = mid.items.last().map_or(ids[3], |m| m.id);
    let fwd = bob.list_messages_after(group.id, last_mid, 10).await?;
    assert!(fwd.has_older);
    assert!(!fwd.has_newer);
    assert_eq!(fwd.items.last().map(|m| m.id), Some(ids[6]));

    // Delete the newest message (ids[6]) and query before ids[6]: has_newer must be false.
    alice.delete_message(group.id, ids[6]).await?;
    let before_deleted = bob.list_messages(group.id, Some(ids[6]), 2).await?;
    assert!(before_deleted.has_older);
    assert!(!before_deleted.has_newer);

    // Delete the oldest user message (ids[0]): group still has the earlier "chat created" system message.
    alice.delete_message(group.id, ids[0]).await?;
    let after_with_system = bob.list_messages_after(group.id, ids[0], 2).await?;
    assert!(after_with_system.has_older);
    assert!(after_with_system.has_newer);
    assert_eq!(after_with_system.items.first().map(|m| m.id), Some(ids[1]));

    // Once the earlier system message is also deleted, has_older must become false.
    sqlx::query("UPDATE messages SET is_deleted = true WHERE chat_id = $1 AND id < $2")
        .bind(group.id.get())
        .bind(ids[0].get())
        .execute(&srv.pool)
        .await?;
    let after_deleted = bob.list_messages_after(group.id, ids[0], 2).await?;
    assert!(!after_deleted.has_older);
    assert!(after_deleted.has_newer);
    assert_eq!(after_deleted.items.first().map(|m| m.id), Some(ids[1]));

    // Clean up.
    srv.task.abort();
    sqlx::query("DELETE FROM chats WHERE id = $1")
        .bind(group.id.get())
        .execute(&srv.pool)
        .await?;
    for uid in [alice_id, bob_id] {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(&srv.pool)
            .await?;
    }
    Ok(())
}

#[tokio::test]
async fn group_chat_delete_enforces_owner_and_cleans_up() -> Result<(), Box<dyn std::error::Error>>
{
    let Some(srv) = start_server().await? else {
        return Ok(());
    };
    let (owner_id, owner) = seed_and_login(&srv, "delgrp_o").await?;
    let (member_id, member) = seed_and_login(&srv, "delgrp_m").await?;

    let group: ChatDto = owner
        .create_group_chat("Delete Me".to_owned(), vec![ProtoUserId(member_id)], true)
        .await?;
    let direct: ChatDto = owner.create_direct_chat(ProtoUserId(member_id)).await?;

    // Non-owner member cannot delete the group.
    let member_del = member.delete_chat(group.id).await;
    assert!(
        matches!(member_del, Err(ClientError::Forbidden(_))),
        "expected Forbidden (403) for member delete, got: {member_del:?}"
    );
    // Direct chat cannot be deleted via group delete endpoint.
    let direct_del = owner.delete_chat(direct.id).await;
    assert!(
        matches!(direct_del, Err(ClientError::Api { status, .. }) if status == StatusCode::BAD_REQUEST.as_u16()),
        "expected 400 for direct delete, got: {direct_del:?}"
    );

    // Owner deletes the group cleanly.
    owner.delete_chat(group.id).await?;
    let owner_chats = owner.list_chats().await?;
    assert!(!owner_chats.iter().any(|c| c.id == group.id));
    let member_chats = member.list_chats().await?;
    assert!(!member_chats.iter().any(|c| c.id == group.id));

    srv.task.abort();
    sqlx::query("DELETE FROM chats WHERE id = $1")
        .bind(direct.id.get())
        .execute(&srv.pool)
        .await?;
    for uid in [owner_id, member_id] {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(&srv.pool)
            .await?;
    }
    Ok(())
}
