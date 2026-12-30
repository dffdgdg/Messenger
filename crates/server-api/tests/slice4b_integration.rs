//! Real PostgreSQL 17 + Redis 7.4 + local mock `LiveKit` Twirp server tests for Slice 4B:
//! signed `LiveKit` room JWTs, ephemeral HMAC-SHA1 TURN credentials, Redis call state,
//! membership ACLs, kick revocation hitting Twirp `RemoveParticipant`, and auto-end.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::post;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::error::ClientError;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_client_core::ws::{WsConnectionEvent, spawn_ws_loop};
use messenger_protocol::chat::{ChatDto, CreateChatRequest};
use messenger_protocol::enums::{ChatType, SystemEventType};
use messenger_protocol::ids::UserId as ProtoUserId;
use messenger_protocol::message::MessagePageDto;
use messenger_protocol::ws::ServerEvent;
use messenger_server_api::build_router;
use messenger_server_api::rate_limit::RateLimitConfig;
use messenger_server_api::state::{AppState, AppStateOptions};
use messenger_server_app::files::UploadLimits;
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::livekit::LiveKitConfig;
use messenger_server_infra::password::Argon2PasswordHasher;
use reqwest::Method;
use serde_json::Value;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

#[derive(Debug, Default, Clone)]
struct TwirpRecorder {
    created_rooms: Arc<Mutex<Vec<(String, String)>>>,
    removed_participants: Arc<Mutex<Vec<(String, String, String)>>>,
}

async fn mock_create_room(
    State(rec): State<TwirpRecorder>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let room = body
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    rec.created_rooms
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((room, auth));
    Json(serde_json::json!({ "name": body.get("name") }))
}

async fn mock_remove_participant(
    State(rec): State<TwirpRecorder>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Json<Value> {
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let room = body
        .get("room")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let identity = body
        .get("identity")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    rec.removed_participants
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((room, identity, auth));
    Json(serde_json::json!({}))
}

fn decode_jwt_payload(jwt: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let payload_b64 = jwt.split('.').nth(1).ok_or("invalid JWT format")?;
    let bytes = URL_SAFE_NO_PAD.decode(payload_b64)?;
    Ok(serde_json::from_slice(&bytes)?)
}

async fn seed_and_login(
    pool: &PgPool,
    hasher: &Argon2PasswordHasher,
    base_url: &str,
    label: &str,
) -> Result<(i64, Arc<AuthSessionManager>), Box<dyn std::error::Error>> {
    let raw = format!("{label}_{}", Uuid::new_v4().simple());
    let username: String = raw.chars().take(24).collect();
    let hash = hasher.hash_password("PassWord!9".to_owned()).await?;
    let uid: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash) VALUES ($1, $2) RETURNING id",
    )
    .bind(&username)
    .bind(&hash)
    .fetch_one(pool)
    .await?;
    let cfg = ClientConfig::new(base_url.to_owned());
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
    reason = "end-to-end call flow covering LiveKit JWT, TURN HMAC, Twirp Create/Remove, WS events, and ACLs"
)]
async fn livekit_sfu_calls_signaling_turn_kick_and_auto_end()
-> Result<(), Box<dyn std::error::Error>> {
    let Ok(db_url) = std::env::var("TEST_DATABASE_URL") else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };
    let Ok(redis_url) = std::env::var("TEST_REDIS_URL") else {
        eprintln!("skipping: TEST_DATABASE_URL / TEST_REDIS_URL not set");
        return Ok(());
    };

    // Spin up local mock LiveKit Twirp server.
    let recorder = TwirpRecorder::default();
    let twirp_app = axum::Router::new()
        .route(
            "/twirp/livekit.RoomService/CreateRoom",
            post(mock_create_room),
        )
        .route(
            "/twirp/livekit.RoomService/RemoveParticipant",
            post(mock_remove_participant),
        )
        .with_state(recorder.clone());
    let twirp_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let twirp_addr = twirp_listener.local_addr()?;
    let twirp_task = tokio::spawn(async move {
        let _ = axum::serve(twirp_listener, twirp_app).await;
    });

    let pool = PgPoolOptions::new()
        .max_connections(8)
        .connect(&db_url)
        .await?;
    messenger_server_api::migrations::run_startup_migrations(&pool).await?;
    let redis_client = redis::Client::open(redis_url.as_str())?;
    let redis_conn = redis::aio::ConnectionManager::new(redis_client.clone()).await?;
    let hasher = Arc::new(Argon2PasswordHasher::new()?);
    let tokens = Arc::new(JwtTokenIssuer::new(
        "slice4b-test-jwt-secret-key-at-least-32-bytes-ok",
        900,
    )?);
    let state = AppState::wire_with_options(
        pool.clone(),
        redis_client,
        redis_conn,
        Arc::clone(&hasher),
        tokens,
        AppStateOptions {
            cookie_secure: false,
            uploads_dir: std::env::temp_dir().join(format!("messenger_4b_{}", Uuid::new_v4())),
            upload_limits: UploadLimits::default(),
            rate_limits: RateLimitConfig::default(),
            trusted_proxies: Vec::new(),
            livekit: LiveKitConfig {
                sfu_url: "ws://127.0.0.1:7880".to_owned(),
                api_url: format!("http://{twirp_addr}"),
                api_key: "devkey".to_owned(),
                api_secret: "secret-at-least-32-bytes-for-livekit-testing".to_owned(),
                turn_urls: vec!["turn:127.0.0.1:3478?transport=udp".to_owned()],
                turn_secret: Some("turn-secret-key-value".to_owned()),
                token_ttl_seconds: 900,
            },
        },
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let base_url = format!("http://{addr}");
    let srv_task = tokio::spawn(async move {
        let _ = axum::serve(listener, build_router(state, &[])).await;
    });

    let (alice_id, alice) = seed_and_login(&pool, &hasher, &base_url, "la").await?;
    let (bob_id, bob) = seed_and_login(&pool, &hasher, &base_url, "lb").await?;
    let (charlie_id, charlie) = seed_and_login(&pool, &hasher, &base_url, "lc").await?;

    let group: ChatDto = alice
        .request_json(
            Method::POST,
            "/api/v1/chats",
            Some(&CreateChatRequest {
                chat_type: ChatType::Group,
                name: Some("Calls Group".to_owned()),
                member_ids: vec![ProtoUserId(bob_id)],
                show_history_for_new_members: true,
            }),
        )
        .await?;

    let cfg = ClientConfig::new(base_url);
    let (bob_tx, mut bob_rx) = mpsc::channel(32);
    let (stop_tx, stop_rx) = watch::channel(false);
    let bob_ws = spawn_ws_loop(Arc::clone(&bob), cfg, bob_tx, stop_rx);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::Connected { .. })) =
            tokio::time::timeout(Duration::from_secs(2), bob_rx.recv()).await
        {
            break;
        }
    }

    // 1. Alice starts call -> Twirp CreateRoom called, valid LiveKit JWT + ephemeral TURN returned.
    let creds = alice.start_call(group.id).await?;
    assert_eq!(creds.sfu_url, "ws://127.0.0.1:7880");
    assert_eq!(creds.ice_servers.len(), 1);
    let turn_user = creds.ice_servers[0]
        .username
        .as_deref()
        .ok_or("missing TURN username")?;
    assert!(turn_user.ends_with(&format!(":{alice_id}")));
    assert!(creds.ice_servers[0].credential.is_some());

    let claims = decode_jwt_payload(&creds.access_token)?;
    assert_eq!(claims.get("iss").and_then(Value::as_str), Some("devkey"));
    assert_eq!(
        claims.get("sub").and_then(Value::as_str),
        Some(format!("user_{alice_id}").as_str())
    );
    assert_eq!(
        claims
            .get("video")
            .and_then(|v| v.get("canPublishData"))
            .and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(
        recorder
            .created_rooms
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len(),
        1
    );

    // 2. Bob receives CallInvited over live WS.
    let mut saw_invite = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::ServerEvent(se))) =
            tokio::time::timeout(Duration::from_secs(2), bob_rx.recv()).await
            && matches!(*se, ServerEvent::CallInvited { ref state } if state.call_id == creds.call_id)
        {
            saw_invite = true;
            break;
        }
    }
    assert!(saw_invite, "Bob must receive CallInvited");

    // 3. Non-member Charlie is blocked with 403 on every call endpoint.
    assert!(matches!(
        charlie.get_active_call(group.id).await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        charlie.join_call(creds.call_id).await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        charlie.leave_call(creds.call_id).await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        charlie.end_call(creds.call_id).await,
        Err(ClientError::Forbidden(_))
    ));

    // 4. Bob joins, Alice kicks Bob -> Twirp RemoveParticipant called.
    let _bob_creds = bob.join_call(creds.call_id).await?;
    let active = bob.get_active_call(group.id).await?.ok_or("call missing")?;
    assert_eq!(active.participant_ids.len(), 2);

    // 4b. Collaborative whiteboard during active call (WS broadcast, ACL, validation, LWW, cleanup).
    let el_id = Uuid::new_v4();
    let rect_v2 = messenger_protocol::call::BoardElementDto {
        id: el_id,
        author_id: ProtoUserId(alice_id),
        version: 2,
        color: "#2563EB".to_owned(),
        stroke_width: 3.0,
        fill_color: Some("#BFDBFE".to_owned()),
        stroke_style: messenger_protocol::call::BoardStrokeStyle::Dashed,
        roughness: 1,
        rounded: true,
        opacity: 0.9,
        z_index: 0,
        kind: messenger_protocol::call::BoardElementKind::Rect {
            x: 10.0,
            y: 20.0,
            width: 120.0,
            height: 80.0,
            filled: true,
        },
    };
    alice
        .apply_call_board_op(
            creds.call_id,
            &messenger_protocol::call::BoardOpDto::Upsert {
                element: rect_v2.clone(),
            },
        )
        .await?;
    let mut saw_board = false;
    let b_deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < b_deadline {
        if let Ok(Some(WsConnectionEvent::ServerEvent(se))) =
            tokio::time::timeout(Duration::from_secs(2), bob_rx.recv()).await
            && matches!(*se, ServerEvent::CallBoardUpdated { call_id, .. } if call_id == creds.call_id)
        {
            saw_board = true;
            break;
        }
    }
    assert!(saw_board, "Bob must receive CallBoardUpdated");
    assert!(matches!(
        charlie.list_call_board(creds.call_id).await,
        Err(ClientError::Forbidden(_))
    ));
    let mut bad_color = rect_v2.clone();
    bad_color.color = "not-hex".to_owned();
    assert!(matches!(
        alice
            .apply_call_board_op(
                creds.call_id,
                &messenger_protocol::call::BoardOpDto::Upsert { element: bad_color },
            )
            .await,
        Err(ClientError::Api { status: 400, .. })
    ));
    // Stale version (1 < 2) must be ignored by LWW.
    let mut older_rect = rect_v2.clone();
    older_rect.version = 1;
    older_rect.color = "#EF4444".to_owned();
    alice
        .apply_call_board_op(
            creds.call_id,
            &messenger_protocol::call::BoardOpDto::Upsert {
                element: older_rect,
            },
        )
        .await?;
    let board_items = bob.list_call_board(creds.call_id).await?;
    assert_eq!(board_items.len(), 1);
    assert_eq!(board_items[0].color, "#2563EB");
    alice
        .apply_call_board_op(creds.call_id, &messenger_protocol::call::BoardOpDto::Clear)
        .await?;
    assert_eq!(
        bob.list_call_board(creds.call_id).await?,
        [] as [messenger_protocol::call::BoardElementDto; 0]
    );

    // 4c. Call presentation stage: single active presenter, WS sync, 409 conflict, force takeover, auto-clear on kick.
    assert!(alice.get_call_presentation(creds.call_id).await?.is_none());
    let wb_pres = alice
        .set_call_presentation(
            creds.call_id,
            messenger_protocol::call::CallPresentationKind::Whiteboard,
            false,
            None,
        )
        .await?;
    assert_eq!(wb_pres.presenter_id, ProtoUserId(alice_id));
    let mut saw_pres = false;
    let p_deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < p_deadline {
        if let Ok(Some(WsConnectionEvent::ServerEvent(se))) =
            tokio::time::timeout(Duration::from_secs(2), bob_rx.recv()).await
            && matches!(
                *se,
                ServerEvent::CallPresentationUpdated { call_id, ref presentation }
                    if call_id == creds.call_id && presentation.as_ref().is_some_and(|p| p.presenter_id == ProtoUserId(alice_id))
            )
        {
            saw_pres = true;
            break;
        }
    }
    assert!(saw_pres, "Bob must receive CallPresentationUpdated");
    assert!(matches!(
        charlie.get_call_presentation(creds.call_id).await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        bob.set_call_presentation(
            creds.call_id,
            messenger_protocol::call::CallPresentationKind::Kanban {
                department_id: messenger_protocol::ids::DepartmentId(1),
            },
            false,
            None,
        )
        .await,
        Err(ClientError::Api { status: 409, .. })
    ));
    // Screen share honors max_duration_secs limit via expires_at.
    let scr_pres = alice
        .set_call_presentation(
            creds.call_id,
            messenger_protocol::call::CallPresentationKind::Screen,
            false,
            Some(900),
        )
        .await?;
    assert!(scr_pres.expires_at.is_some());

    // Planning Poker hides votes until PokerReveal, then reveals exact values.
    let _poker = alice
        .set_call_presentation(
            creds.call_id,
            messenger_protocol::call::CallPresentationKind::Poker {
                topic: "Спринт 1".to_owned(),
                revealed: false,
                voted_user_ids: Vec::new(),
                revealed_votes: std::collections::BTreeMap::new(),
            },
            false,
            None,
        )
        .await?;
    let after_vote = alice
        .send_call_activity_action(
            creds.call_id,
            &messenger_protocol::call::CallActivityAction::PokerVote {
                card: "5".to_owned(),
            },
        )
        .await?;
    match after_vote.kind {
        messenger_protocol::call::CallPresentationKind::Poker {
            revealed,
            voted_user_ids,
            revealed_votes,
            ..
        } => {
            assert!(!revealed);
            assert_eq!(voted_user_ids, vec![ProtoUserId(alice_id)]);
            assert!(
                revealed_votes.is_empty(),
                "votes must stay hidden before reveal"
            );
        }
        other => return Err(format!("expected poker, got {other:?}").into()),
    }
    let after_reveal = bob
        .send_call_activity_action(
            creds.call_id,
            &messenger_protocol::call::CallActivityAction::PokerReveal,
        )
        .await?;
    match after_reveal.kind {
        messenger_protocol::call::CallPresentationKind::Poker {
            revealed,
            revealed_votes,
            ..
        } => {
            assert!(revealed);
            assert_eq!(
                revealed_votes
                    .get(&ProtoUserId(alice_id))
                    .map(String::as_str),
                Some("5")
            );
        }
        other => return Err(format!("expected poker, got {other:?}").into()),
    }

    let bob_pres = bob
        .set_call_presentation(
            creds.call_id,
            messenger_protocol::call::CallPresentationKind::Kanban {
                department_id: messenger_protocol::ids::DepartmentId(1),
            },
            true,
            None,
        )
        .await?;
    assert_eq!(bob_pres.presenter_id, ProtoUserId(bob_id));
    assert!(matches!(
        bob_pres.kind,
        messenger_protocol::call::CallPresentationKind::Kanban {
            department_id: messenger_protocol::ids::DepartmentId(1)
        }
    ));

    // Kicking presenter Bob must automatically clear the active presentation.
    alice
        .kick_call_participant(creds.call_id, ProtoUserId(bob_id))
        .await?;
    assert!(alice.get_call_presentation(creds.call_id).await?.is_none());
    let removed = recorder
        .removed_participants
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert!(
        removed
            .iter()
            .any(|(room, id, auth)| room == &creds.room_name
                && id == &format!("user_{bob_id}")
                && auth.starts_with("Bearer "))
    );

    // 5. Alice (last participant) leaves -> call auto-ends + CallEnded WS + system messages recorded.
    alice.leave_call(creds.call_id).await?;
    assert!(alice.get_active_call(group.id).await?.is_none());

    let mut saw_ended = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(4);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::ServerEvent(se))) =
            tokio::time::timeout(Duration::from_secs(2), bob_rx.recv()).await
            && matches!(*se, ServerEvent::CallEnded { ref ended } if ended.call_id == creds.call_id)
        {
            saw_ended = true;
            break;
        }
    }
    assert!(saw_ended, "Bob must receive CallEnded");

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
            .any(|m| m.system_event_type == Some(SystemEventType::CallStarted))
    );
    assert!(
        page.items
            .iter()
            .any(|m| m.system_event_type == Some(SystemEventType::CallEnded))
    );

    // 6. Verify persistent call history (outgoing/incoming, non-member ACL, and missed call).
    let alice_out = alice
        .list_call_history(
            messenger_protocol::call::CallHistoryFilter::Outgoing,
            50,
            None,
        )
        .await?;
    let entry = alice_out
        .iter()
        .find(|h| h.call_id == creds.call_id)
        .ok_or("Alice missing outgoing call history entry")?;
    assert_eq!(
        entry.direction,
        messenger_protocol::call::CallHistoryDirection::Outgoing
    );
    assert!(!entry.is_active);
    assert!(entry.answered_at.is_some());
    assert!(entry.ended_at.is_some());
    assert_eq!(entry.joined_user_ids.len(), 2);

    let bob_incoming = bob
        .list_call_history(
            messenger_protocol::call::CallHistoryFilter::Incoming,
            50,
            None,
        )
        .await?;
    assert!(bob_incoming.iter().any(|h| h.call_id == creds.call_id));

    let charlie_all = charlie
        .list_call_history(messenger_protocol::call::CallHistoryFilter::All, 50, None)
        .await?;
    assert!(!charlie_all.iter().any(|h| h.call_id == creds.call_id));

    // Second call: Alice starts and ends without Bob joining -> missed for Bob, unanswered for Alice.
    let missed_creds = alice.start_call(group.id).await?;
    let alice_active = alice
        .list_call_history(
            messenger_protocol::call::CallHistoryFilter::Outgoing,
            50,
            None,
        )
        .await?;
    assert!(
        alice_active
            .iter()
            .any(|h| h.call_id == missed_creds.call_id && h.is_active)
    );
    alice.end_call(missed_creds.call_id).await?;

    let bob_missed = bob
        .list_call_history(
            messenger_protocol::call::CallHistoryFilter::Missed,
            50,
            None,
        )
        .await?;
    let missed_item = bob_missed
        .iter()
        .find(|h| h.call_id == missed_creds.call_id)
        .ok_or("Bob missing missed call history entry")?;
    assert_eq!(
        missed_item.direction,
        messenger_protocol::call::CallHistoryDirection::Missed
    );
    assert!(!missed_item.is_active);
    assert!(missed_item.answered_at.is_none());
    assert_eq!(missed_item.duration_seconds, 0);

    let bob_in_after = bob
        .list_call_history(
            messenger_protocol::call::CallHistoryFilter::Incoming,
            50,
            None,
        )
        .await?;
    assert!(
        !bob_in_after
            .iter()
            .any(|h| h.call_id == missed_creds.call_id)
    );

    let _ = stop_tx.send(true);
    let _ = bob_ws.await;
    srv_task.abort();
    twirp_task.abort();
    sqlx::query("DELETE FROM chats WHERE id = $1")
        .bind(group.id.get())
        .execute(&pool)
        .await?;
    for uid in [alice_id, bob_id, charlie_id] {
        sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(uid)
            .execute(&pool)
            .await?;
    }
    Ok(())
}
