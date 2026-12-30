//! Real PostgreSQL 17 + Redis 7.4 integration tests for Slice 3A:
//! users/profile/settings/status peer broadcast, hybrid FTS/`pg_trgm` search with history cutoff,
//! polls with anonymity and atomic voting, and departments with multi-head/rename/cycle sync.

use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use chrono::{TimeDelta, Utc};
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::error::ClientError;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_client_core::ws::{WsConnectionEvent, spawn_ws_loop};
use messenger_protocol::chat::{AddChatMemberRequest, ChatDto, CreateChatRequest};
use messenger_protocol::department::{
    AssignDepartmentMemberRequest, CreateDepartmentRequest, DepartmentDto,
};
use messenger_protocol::enums::{ChatType, UiTheme, UserStatusType};
use messenger_protocol::features::{
    CreatePollRequest, CreatedPollResponse, SearchMessagesRequest, SearchResultsDto,
    VotePollRequest,
};
use messenger_protocol::ids::{MessageId, UserId as ProtoUserId};
use messenger_protocol::message::{MessageDto, PollDto, SendMessageRequest};
use messenger_protocol::user::{
    SetStatusRequest, UpdateProfileRequest, UserSettingsDto, UserSummaryDto,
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
    let redis_client = redis::Client::open(redis_url.as_str())?;
    let redis_conn = redis::aio::ConnectionManager::new(redis_client.clone()).await?;

    let hasher = Arc::new(Argon2PasswordHasher::new()?);
    let tokens = Arc::new(JwtTokenIssuer::new(
        "slice3a-test-jwt-secret-key-at-least-32-bytes-ok",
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

async fn send_msg(
    auth: &AuthSessionManager,
    chat_id: i64,
    nonce: &str,
    content: &str,
) -> Result<MessageDto, Box<dyn std::error::Error>> {
    Ok(auth
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{chat_id}/messages"),
            Some(&SendMessageRequest {
                client_nonce: nonce.to_owned(),
                content: Some(content.to_owned()),
                reply_to_message_id: None,
                forwarded_from_id: None,
                is_silent: false,
                upload_tokens: Vec::new(),
            }),
        )
        .await?)
}

async fn cleanup_users_and_chats(
    pool: &PgPool,
    chat_ids: &[i64],
    user_ids: &[i64],
) -> Result<(), sqlx::Error> {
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
    reason = "verifies keyset user directory, profile, settings, and shared-chat peer WS status broadcast"
)]
async fn users_profile_settings_and_status_peer_broadcast() -> Result<(), Box<dyn std::error::Error>>
{
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "ua", false).await?;
    let (bob_id, bob) = seed_and_login(&srv, "ub", false).await?;
    let (charlie_id, charlie) = seed_and_login(&srv, "uc", false).await?;

    // Alice shares a direct chat with Bob, but NOT with Charlie.
    let dm: ChatDto = alice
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

    // Keyset pagination on /api/v1/users.
    let page1: Vec<UserSummaryDto> = alice
        .request_json(Method::GET, "/api/v1/users?limit=2", Option::<&()>::None)
        .await?;
    assert_eq!(page1.len(), 2);
    let page2: Vec<UserSummaryDto> = alice
        .request_json(
            Method::GET,
            &format!("/api/v1/users?after_id={}&limit=50", page1[1].id),
            Option::<&()>::None,
        )
        .await?;
    assert!(page2.iter().all(|u| u.id > page1[1].id));

    // Profile update persists.
    let updated: UserSummaryDto = alice
        .request_json(
            Method::PUT,
            "/api/v1/users/me/profile",
            Some(&UpdateProfileRequest {
                surname: Some("Ivanova".to_owned()),
                name: Some("Alice".to_owned()),
                midname: None,
            }),
        )
        .await?;
    assert_eq!(updated.surname.as_deref(), Some("Ivanova"));
    assert_eq!(updated.name.as_deref(), Some("Alice"));
    let fetched: UserSummaryDto = bob
        .request_json(
            Method::GET,
            &format!("/api/v1/users/{alice_id}"),
            Option::<&()>::None,
        )
        .await?;
    assert_eq!(fetched.name.as_deref(), Some("Alice"));

    // Settings defaults and upsert.
    let def_settings: UserSettingsDto = alice
        .request_json(
            Method::GET,
            "/api/v1/users/me/settings",
            Option::<&()>::None,
        )
        .await?;
    assert_eq!(def_settings.theme, UiTheme::System);
    assert!(def_settings.notifications_enabled);

    let saved: UserSettingsDto = alice
        .request_json(
            Method::PUT,
            "/api/v1/users/me/settings",
            Some(&UserSettingsDto {
                theme: UiTheme::Dark,
                notifications_enabled: false,
            }),
        )
        .await?;
    assert_eq!(saved.theme, UiTheme::Dark);
    assert!(!saved.notifications_enabled);
    let reloaded: UserSettingsDto = alice
        .request_json(
            Method::GET,
            "/api/v1/users/me/settings",
            Option::<&()>::None,
        )
        .await?;
    assert_eq!(reloaded, saved);

    // Status persistence + shared-chat peer WS broadcast (non-peer Charlie gets nothing).
    let cfg = ClientConfig::new(srv.base_url.clone());
    let (bob_tx, mut bob_rx) = mpsc::channel(32);
    let (ch_tx, mut ch_rx) = mpsc::channel(32);
    let (stop_tx, stop_rx) = watch::channel(false);
    let bob_ws = spawn_ws_loop(Arc::clone(&bob), cfg.clone(), bob_tx, stop_rx.clone());
    let ch_ws = spawn_ws_loop(Arc::clone(&charlie), cfg, ch_tx, stop_rx);
    assert!(wait_for_connected(&mut bob_rx).await);
    assert!(wait_for_connected(&mut ch_rx).await);

    let expires = Utc::now() + TimeDelta::hours(2);
    let status_res: UserSummaryDto = alice
        .request_json(
            Method::POST,
            "/api/v1/users/me/status",
            Some(&SetStatusRequest {
                status_type: UserStatusType::Busy,
                expires_at: Some(expires),
            }),
        )
        .await?;
    assert_eq!(status_res.status_type, UserStatusType::Busy);

    let bob_ev = wait_for_event(&mut bob_rx, |ev| {
        matches!(
            ev,
            ServerEvent::StatusChanged {
                user_id,
                status_type: UserStatusType::Busy,
                ..
            } if user_id.get() == alice_id
        )
    })
    .await;
    assert!(bob_ev.is_some(), "shared-chat peer must get StatusChanged");

    let ch_leaked = tokio::time::timeout(Duration::from_millis(400), async {
        while let Some(ev) = ch_rx.recv().await {
            if let WsConnectionEvent::ServerEvent(se) = ev
                && matches!(*se, ServerEvent::StatusChanged { user_id, .. } if user_id.get() == alice_id)
            {
                return true;
            }
        }
        false
    })
    .await;
    assert_ne!(
        ch_leaked,
        Ok(true),
        "non-peer must NOT receive StatusChanged"
    );

    let persisted: UserSummaryDto = bob
        .request_json(
            Method::GET,
            &format!("/api/v1/users/{alice_id}"),
            Option::<&()>::None,
        )
        .await?;
    assert_eq!(persisted.status_type, UserStatusType::Busy);

    let _ = stop_tx.send(true);
    let _ = bob_ws.await;
    let _ = ch_ws.await;
    srv.task.abort();
    cleanup_users_and_chats(&srv.pool, &[dm.id.get()], &[alice_id, bob_id, charlie_id]).await?;
    Ok(())
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "verifies Russian FTS stemming, escaped ILIKE wildcards, history cutoff, keyset, and 403"
)]
async fn search_fts_escape_cutoff_and_keyset() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "sa", false).await?;
    let (bob_id, bob) = seed_and_login(&srv, "sb", false).await?;
    let (charlie_id, charlie) = seed_and_login(&srv, "sc", false).await?;

    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Search Group".to_owned()),
                member_ids: vec![],
                show_history_for_new_members: false,
            }),
        )
        .await?;

    let m_stem = send_msg(
        &alice,
        group.id.get(),
        "s1",
        "Обсуждаем архитектурные решения команды",
    )
    .await?;
    let _m_plain = send_msg(&alice, group.id.get(), "s2", "Выпуск 1000 копий завтра").await?;
    let m_wild = send_msg(&alice, group.id.get(), "s3", "Скидка 100% на проект_альфа").await?;

    tokio::time::sleep(Duration::from_millis(60)).await;
    let add_status = alice
        .clients()
        .api
        .post(
            alice
                .clients()
                .endpoint(&format!("/api/v1/chats/{}/members", group.id))?,
        )
        .bearer_auth(
            alice
                .current_session()
                .await
                .ok_or("missing alice session")?
                .access_token,
        )
        .json(&AddChatMemberRequest {
            user_id: ProtoUserId(bob_id),
        })
        .send()
        .await?;
    assert_eq!(add_status.status(), StatusCode::NO_CONTENT);
    tokio::time::sleep(Duration::from_millis(30)).await;

    let m_after = send_msg(
        &alice,
        group.id.get(),
        "s4",
        "Новое решение после добавления участника",
    )
    .await?;

    // Russian FTS stemming matches both m_after and m_stem for Alice, paginated with keyset.
    let p1: SearchResultsDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/search", group.id),
            Some(&SearchMessagesRequest {
                query: "решение".to_owned(),
                before_id: None,
                limit: Some(1),
                ..Default::default()
            }),
        )
        .await?;
    assert_eq!(p1.items.len(), 1);
    assert_eq!(p1.items[0].id, m_after.id);
    assert!(p1.has_older);
    assert_eq!(p1.next_before_id, Some(m_after.id));

    let p2: SearchResultsDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/search", group.id),
            Some(&SearchMessagesRequest {
                query: "решение".to_owned(),
                before_id: p1.next_before_id,
                limit: Some(5),
                ..Default::default()
            }),
        )
        .await?;
    assert_eq!(p2.items.len(), 1);
    assert_eq!(p2.items[0].id, m_stem.id);
    assert!(!p2.has_older);

    // Escaped ILIKE: literal `100%` matches `m_wild`, NOT `1000`.
    let wild_res: SearchResultsDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/search", group.id),
            Some(&SearchMessagesRequest {
                query: "100%".to_owned(),
                before_id: None,
                limit: Some(10),
                ..Default::default()
            }),
        )
        .await?;
    assert_eq!(wild_res.items.len(), 1);
    assert_eq!(wild_res.items[0].id, m_wild.id);

    // Escaped underscore `_`: `проект_альфа` matches `m_wild`.
    let under_res: SearchResultsDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/search", group.id),
            Some(&SearchMessagesRequest {
                query: "проект_альфа".to_owned(),
                before_id: None,
                limit: Some(10),
                ..Default::default()
            }),
        )
        .await?;
    assert_eq!(under_res.items.len(), 1);
    assert_eq!(under_res.items[0].id, m_wild.id);

    // Cutoff enforcement for Bob (in-chat AND global search).
    let bob_chat_res: SearchResultsDto = bob
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/search", group.id),
            Some(&SearchMessagesRequest {
                query: "решение".to_owned(),
                before_id: None,
                limit: Some(10),
                ..Default::default()
            }),
        )
        .await?;
    assert_eq!(bob_chat_res.items.len(), 1);
    assert_eq!(bob_chat_res.items[0].id, m_after.id);

    let bob_global_res: SearchResultsDto = bob
        .request_json(
            Method::POST,
            "/api/v1/search",
            Some(&SearchMessagesRequest {
                query: "решение".to_owned(),
                before_id: None,
                limit: Some(10),
                ..Default::default()
            }),
        )
        .await?;
    assert_eq!(bob_global_res.items.len(), 1);
    assert_eq!(bob_global_res.items[0].id, m_after.id);

    // Non-member Charlie receives 403 on in-chat search.
    let denied = charlie
        .request_json::<_, SearchResultsDto>(
            Method::POST,
            &format!("/api/v1/chats/{}/search", group.id),
            Some(&SearchMessagesRequest {
                query: "решение".to_owned(),
                before_id: None,
                limit: Some(10),
                ..Default::default()
            }),
        )
        .await;
    assert!(matches!(denied, Err(ClientError::Forbidden(_))));

    srv.task.abort();
    cleanup_users_and_chats(
        &srv.pool,
        &[group.id.get()],
        &[alice_id, bob_id, charlie_id],
    )
    .await?;
    Ok(())
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "verifies poll anonymity, multi-choice dedup, closes_at, WS privacy, and close ACL"
)]
async fn polls_anonymity_voting_rules_ws_and_close() -> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (alice_id, alice) = seed_and_login(&srv, "pa", true).await?;
    let (bob_id, bob) = seed_and_login(&srv, "pb", false).await?;

    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Poll Group".to_owned()),
                member_ids: vec![ProtoUserId(bob_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;

    let cfg = ClientConfig::new(srv.base_url.clone());
    let (bob_tx, mut bob_rx) = mpsc::channel(32);
    let (stop_tx, stop_rx) = watch::channel(false);
    let bob_ws = spawn_ws_loop(Arc::clone(&bob), cfg, bob_tx, stop_rx);
    assert!(wait_for_connected(&mut bob_rx).await);

    // 1. Anonymous single-choice poll.
    let anon: CreatedPollResponse = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/polls", group.id),
            Some(&CreatePollRequest {
                question: "Когда релиз?".to_owned(),
                options: vec!["Пятница".to_owned(), "Понедельник".to_owned()],
                is_anonymous: true,
                allows_multiple_answers: false,
                closes_at: None,
            }),
        )
        .await?;
    let poll_id = anon.poll.id;
    let opt0 = anon.poll.options[0].id;
    let opt1 = anon.poll.options[1].id;

    // Single-choice rejects two options.
    let two_err = bob
        .request_json::<_, PollDto>(
            Method::POST,
            &format!("/api/v1/polls/{poll_id}/vote"),
            Some(&VotePollRequest {
                option_ids: vec![opt0, opt1],
            }),
        )
        .await;
    assert!(matches!(
        two_err,
        Err(ClientError::Api { status, .. }) if status == StatusCode::BAD_REQUEST.as_u16()
    ));

    // Alice votes opt0; Bob receives PollUpdated with poll: None (no leak of my_option_ids).
    let alice_vote: PollDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/polls/{poll_id}/vote"),
            Some(&VotePollRequest {
                option_ids: vec![opt0],
            }),
        )
        .await?;
    assert_eq!(alice_vote.my_option_ids, vec![opt0]);
    assert!(alice_vote.options.iter().all(|o| o.voter_ids.is_empty()));

    let expected_msg_id = MessageId(anon.message_id.get());
    let ws_ev = wait_for_event(&mut bob_rx, |ev| {
        matches!(ev, ServerEvent::PollUpdated { message_id, .. } if *message_id == expected_msg_id)
    })
    .await;
    assert!(matches!(
        ws_ev,
        Some(ServerEvent::PollUpdated { poll: None, .. })
    ));

    // Bob votes opt1; changes nothing for Alice's view except total count, voters still hidden.
    let bob_vote: PollDto = bob
        .request_json(
            Method::POST,
            &format!("/api/v1/polls/{poll_id}/vote"),
            Some(&VotePollRequest {
                option_ids: vec![opt1],
            }),
        )
        .await?;
    assert_eq!(bob_vote.total_votes, 2);
    assert_eq!(bob_vote.my_option_ids, vec![opt1]);
    assert!(bob_vote.options.iter().all(|o| o.voter_ids.is_empty()));

    // History batch-loads polls strictly per viewer (no leak of Alice's vote into Bob's view).
    let bob_history: messenger_protocol::message::MessagePageDto = bob
        .request_json(
            Method::GET,
            &format!("/api/v1/chats/{}/messages", group.id),
            Option::<&()>::None,
        )
        .await?;
    let loaded_poll = bob_history
        .items
        .iter()
        .find(|m| m.id == expected_msg_id)
        .and_then(|m| m.poll.as_ref())
        .ok_or("poll not batch-loaded in history")?;
    assert_eq!(loaded_poll.total_votes, 2);
    assert_eq!(loaded_poll.my_option_ids, vec![opt1]);
    assert!(loaded_poll.options.iter().all(|o| o.voter_ids.is_empty()));
    assert!(loaded_poll.options.iter().all(|o| o.votes.is_empty()));

    // Non-admin Bob cannot close the poll.
    let bob_close = bob
        .request_json::<_, PollDto>(
            Method::POST,
            &format!("/api/v1/polls/{poll_id}/close"),
            Option::<&()>::None,
        )
        .await;
    assert!(matches!(bob_close, Err(ClientError::Forbidden(_))));

    // Admin Alice closes the poll -> closes_at set -> subsequent vote rejected.
    let closed: PollDto = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/polls/{poll_id}/close"),
            Option::<&()>::None,
        )
        .await?;
    assert!(closed.closes_at.is_some());

    let after_close = bob
        .request_json::<_, PollDto>(
            Method::POST,
            &format!("/api/v1/polls/{poll_id}/vote"),
            Some(&VotePollRequest {
                option_ids: vec![opt0],
            }),
        )
        .await;
    assert!(after_close.is_err());

    // 2. Non-anonymous multi-choice poll exposes voter_ids and deduplicates duplicate options.
    let public_poll: CreatedPollResponse = alice
        .request_json(
            Method::POST,
            &format!("/api/v1/chats/{}/polls", group.id),
            Some(&CreatePollRequest {
                question: "Стек?".to_owned(),
                options: vec!["Rust".to_owned(), "Postgres".to_owned()],
                is_anonymous: false,
                allows_multiple_answers: true,
                closes_at: None,
            }),
        )
        .await?;
    let p_opt0 = public_poll.poll.options[0].id;
    let p_opt1 = public_poll.poll.options[1].id;
    let voted_multi: PollDto = bob
        .request_json(
            Method::POST,
            &format!("/api/v1/polls/{}/vote", public_poll.poll.id),
            Some(&VotePollRequest {
                option_ids: vec![p_opt0, p_opt1, p_opt0],
            }),
        )
        .await?;
    assert_eq!(voted_multi.total_votes, 2);
    assert_eq!(voted_multi.options[0].voter_ids, vec![ProtoUserId(bob_id)]);
    assert_eq!(voted_multi.options[1].voter_ids, vec![ProtoUserId(bob_id)]);
    assert_eq!(voted_multi.options[0].votes.len(), 1);
    assert_eq!(voted_multi.options[0].votes[0].user_id, ProtoUserId(bob_id));
    assert_eq!(voted_multi.options[1].votes.len(), 1);
    assert_eq!(voted_multi.options[1].votes[0].user_id, ProtoUserId(bob_id));

    // Re-voting without retracting is rejected; retracting on open poll clears the vote.
    let double_vote = bob
        .request_json::<_, PollDto>(
            Method::POST,
            &format!("/api/v1/polls/{}/vote", public_poll.poll.id),
            Some(&VotePollRequest {
                option_ids: vec![p_opt0],
            }),
        )
        .await;
    assert!(matches!(
        double_vote,
        Err(ClientError::Api { status: 409, .. })
    ));

    let retracted: PollDto = bob
        .request_json(
            Method::DELETE,
            &format!("/api/v1/polls/{}/vote", public_poll.poll.id),
            Option::<&()>::None,
        )
        .await?;
    assert_eq!(retracted.my_option_ids, Vec::new());
    assert_eq!(retracted.total_votes, 0);

    // Retracting on a closed poll is rejected.
    let retract_closed = alice
        .request_json::<_, PollDto>(
            Method::DELETE,
            &format!("/api/v1/polls/{poll_id}/vote"),
            Option::<&()>::None,
        )
        .await;
    assert!(matches!(
        retract_closed,
        Err(ClientError::Api { status: 409, .. })
    ));

    let _ = stop_tx.send(true);
    let _ = bob_ws.await;
    srv.task.abort();
    cleanup_users_and_chats(&srv.pool, &[group.id.get()], &[alice_id, bob_id]).await?;
    Ok(())
}

async fn heads_count(pool: &PgPool, user_id: i64) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar::<_, i64>(
        "SELECT count(*) FROM chat_members cm JOIN chats c ON c.id = cm.chat_id \
         WHERE c.type = 'department_heads' AND cm.user_id = $1",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await
}

#[tokio::test]
#[expect(
    clippy::too_many_lines,
    reason = "verifies department RBAC, multi-head support, rename, cycle detection, and heads-chat sync"
)]
async fn departments_multi_head_rename_cycle_and_membership()
-> Result<(), Box<dyn std::error::Error>> {
    let Some(srv) = start_server().await? else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    let (admin_id, admin) = seed_and_login(&srv, "da", true).await?;
    let (bob_id, bob) = seed_and_login(&srv, "db", false).await?;
    let (charlie_id, _charlie) = seed_and_login(&srv, "dc", false).await?;

    // Non-admin Bob cannot create departments.
    let denied = bob
        .request_json::<_, DepartmentDto>(
            Method::POST,
            "/api/v1/departments",
            Some(&CreateDepartmentRequest {
                name: "ForbiddenDept".to_owned(),
                parent_department_id: None,
                head_id: None,
            }),
        )
        .await;
    assert!(matches!(denied, Err(ClientError::Forbidden(_))));

    // Create two departments both headed by Bob (head_id is non-unique).
    let d1_name = format!("Core_{}", Uuid::new_v4().simple());
    let d2_name = format!("Infra_{}", Uuid::new_v4().simple());
    let d1: DepartmentDto = admin
        .request_json(
            Method::POST,
            "/api/v1/departments",
            Some(&CreateDepartmentRequest {
                name: d1_name.clone(),
                parent_department_id: None,
                head_id: Some(ProtoUserId(bob_id)),
            }),
        )
        .await?;
    let d2: DepartmentDto = admin
        .request_json(
            Method::POST,
            "/api/v1/departments",
            Some(&CreateDepartmentRequest {
                name: d2_name.clone(),
                parent_department_id: Some(d1.id),
                head_id: Some(ProtoUserId(bob_id)),
            }),
        )
        .await?;
    assert!(d1.chat_id.is_some());
    assert!(d2.chat_id.is_some());

    let bob_profile: UserSummaryDto = admin
        .request_json(
            Method::GET,
            &format!("/api/v1/users/{bob_id}"),
            Option::<&()>::None,
        )
        .await?;
    assert!(bob_profile.roles.is_department_head);

    // Rename d1 -> department chat name must update.
    let renamed_name = format!("{d1_name}_Renamed");
    let renamed: DepartmentDto = admin
        .request_json(
            Method::PATCH,
            &format!("/api/v1/departments/{}", d1.id),
            Some(&serde_json::json!({ "name": renamed_name })),
        )
        .await?;
    assert_eq!(renamed.name, renamed_name);
    let chat_name: String = sqlx::query_scalar("SELECT name FROM chats WHERE id = $1")
        .bind(d1.chat_id.ok_or("missing d1 chat")?.get())
        .fetch_one(&srv.pool)
        .await?;
    assert_eq!(chat_name, format!("Отдел {renamed_name}"));

    // Cycle check: d2 -> d1 exists, so setting d1.parent = d2 must fail with 400.
    let cycle_err = admin
        .request_json::<_, DepartmentDto>(
            Method::PATCH,
            &format!("/api/v1/departments/{}", d1.id),
            Some(&serde_json::json!({ "parent_department_id": d2.id.get() })),
        )
        .await;
    assert!(matches!(
        cycle_err,
        Err(ClientError::Api { status, .. }) if status == StatusCode::BAD_REQUEST.as_u16()
    ));

    // Verify Bob's membership in the department_heads chat.
    assert_eq!(heads_count(&srv.pool, bob_id).await?, 1);

    // Clear head_id on d1 with explicit JSON null -> Bob still heads d2, stays in heads chat!
    let cleared_d1: DepartmentDto = admin
        .request_json(
            Method::PATCH,
            &format!("/api/v1/departments/{}", d1.id),
            Some(&serde_json::json!({ "head_id": serde_json::Value::Null })),
        )
        .await?;
    assert_eq!(cleared_d1.head_id, None);
    assert_eq!(heads_count(&srv.pool, bob_id).await?, 1);

    // Clear head_id on d2 -> Bob is no longer head of any department, leaves heads chat!
    let cleared_d2: DepartmentDto = admin
        .request_json(
            Method::PATCH,
            &format!("/api/v1/departments/{}", d2.id),
            Some(&serde_json::json!({ "head_id": serde_json::Value::Null })),
        )
        .await?;
    assert_eq!(cleared_d2.head_id, None);
    assert_eq!(heads_count(&srv.pool, bob_id).await?, 0);

    let bob_after: UserSummaryDto = admin
        .request_json(
            Method::GET,
            &format!("/api/v1/users/{bob_id}"),
            Option::<&()>::None,
        )
        .await?;
    assert!(!bob_after.roles.is_department_head);

    // Assign & remove Charlie syncs department chat membership.
    let d1_chat_id = d1.chat_id.ok_or("missing d1 chat")?.get();
    let assign_status = admin
        .clients()
        .api
        .post(
            admin
                .clients()
                .endpoint(&format!("/api/v1/departments/{}/members", d1.id))?,
        )
        .bearer_auth(
            admin
                .current_session()
                .await
                .ok_or("missing admin session")?
                .access_token,
        )
        .json(&AssignDepartmentMemberRequest {
            user_id: ProtoUserId(charlie_id),
        })
        .send()
        .await?;
    assert_eq!(assign_status.status(), StatusCode::NO_CONTENT);
    let in_chat: i64 =
        sqlx::query_scalar("SELECT count(*) FROM chat_members WHERE chat_id = $1 AND user_id = $2")
            .bind(d1_chat_id)
            .bind(charlie_id)
            .fetch_one(&srv.pool)
            .await?;
    assert_eq!(in_chat, 1);

    let del_status = admin
        .clients()
        .api
        .delete(admin.clients().endpoint(&format!(
            "/api/v1/departments/{}/members/{charlie_id}",
            d1.id
        ))?)
        .bearer_auth(
            admin
                .current_session()
                .await
                .ok_or("missing admin session")?
                .access_token,
        )
        .send()
        .await?;
    assert_eq!(del_status.status(), StatusCode::NO_CONTENT);
    let in_chat_after: i64 =
        sqlx::query_scalar("SELECT count(*) FROM chat_members WHERE chat_id = $1 AND user_id = $2")
            .bind(d1_chat_id)
            .bind(charlie_id)
            .fetch_one(&srv.pool)
            .await?;
    assert_eq!(in_chat_after, 0);

    // Delete departments and clean up chats/users.
    let token = admin
        .current_session()
        .await
        .ok_or("missing admin session")?
        .access_token;
    for dept_id in [d2.id, d1.id] {
        let s = admin
            .clients()
            .api
            .delete(
                admin
                    .clients()
                    .endpoint(&format!("/api/v1/departments/{dept_id}"))?,
            )
            .bearer_auth(&token)
            .send()
            .await?;
        assert_eq!(s.status(), StatusCode::NO_CONTENT);
    }

    srv.task.abort();
    let d2_chat_id = d2.chat_id.ok_or("missing d2 chat")?.get();
    cleanup_users_and_chats(
        &srv.pool,
        &[d1_chat_id, d2_chat_id],
        &[admin_id, bob_id, charlie_id],
    )
    .await?;
    Ok(())
}
