//! Real PostgreSQL 17 + Redis 7.4 integration tests for per-department Kanban boards:
//! CRUD, tri-state PATCH clears, transactional reordering/column moves, department ACLs,
//! cross-department assignee validation, delete permissions, live WS notifications, and cleanup.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use chrono::NaiveDate;
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::error::ClientError;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_client_core::ws::{WsConnectionEvent, spawn_ws_loop};
use messenger_protocol::ids::{DepartmentId as ProtoDeptId, UserId as ProtoUserId};
use messenger_protocol::kanban::{
    CreateKanbanCardRequest, KanbanColumn, KanbanPriority, MoveKanbanCardRequest,
    UpdateChecklistItemRequest, UpdateKanbanBoardSettingsRequest, UpdateKanbanCardRequest,
};
use messenger_protocol::ws::ServerEvent;
use messenger_server_api::build_router;
use messenger_server_api::rate_limit::RateLimitConfig;
use messenger_server_api::state::{AppState, AppStateOptions};
use messenger_server_app::files::UploadLimits;
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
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
    messenger_server_api::migrations::run_startup_migrations(&pool).await?;
    let redis_client = redis::Client::open(redis_url.as_str())?;
    let redis_conn = redis::aio::ConnectionManager::new(redis_client.clone()).await?;
    let hasher = Arc::new(Argon2PasswordHasher::new()?);
    let tokens = Arc::new(JwtTokenIssuer::new(
        "kanban-test-jwt-secret-key-at-least-32-bytes-ok",
        900,
    )?);
    let uploads_dir = std::env::temp_dir().join(format!("messenger_rs_kb_{}", Uuid::new_v4()));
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
    let router = build_router(state, &[]);
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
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
    pool: &PgPool,
    hasher: &Argon2PasswordHasher,
    username: &str,
    dept_id: i64,
    is_admin: bool,
) -> Result<i64, Box<dyn std::error::Error>> {
    let pw_hash = hasher.hash_password("TestPass123!".to_owned()).await?;
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, department_id, is_admin, is_banned) \
         VALUES ($1, $2, $3, $4, false) RETURNING id",
    )
    .bind(username)
    .bind(pw_hash)
    .bind(dept_id)
    .bind(is_admin)
    .fetch_one(pool)
    .await?;
    Ok(id)
}

#[expect(
    clippy::too_many_lines,
    reason = "end-to-end Kanban board integration scenario verifying CRUD, ACL, move ordering, and WS"
)]
#[tokio::test]
async fn department_kanban_crud_acl_reorder_and_ws() -> Result<(), Box<dyn std::error::Error>> {
    let Some(server) = start_server().await? else {
        return Ok(());
    };
    let tag = &Uuid::new_v4().simple().to_string()[..8];
    let dept_alpha_id: i64 =
        sqlx::query_scalar("INSERT INTO departments (name) VALUES ($1) RETURNING id")
            .bind(format!("KB-A-{tag}"))
            .fetch_one(&server.pool)
            .await?;
    let dept_beta_id: i64 =
        sqlx::query_scalar("INSERT INTO departments (name) VALUES ($1) RETURNING id")
            .bind(format!("KB-B-{tag}"))
            .fetch_one(&server.pool)
            .await?;

    let alice_name = format!("ka_{tag}");
    let bob_name = format!("kb_{tag}");
    let carol_name = format!("kc_{tag}");
    let head_name = format!("kh_{tag}");
    let alice_id = seed_user(
        &server.pool,
        &server.hasher,
        &alice_name,
        dept_alpha_id,
        false,
    )
    .await?;
    let bob_id = seed_user(
        &server.pool,
        &server.hasher,
        &bob_name,
        dept_alpha_id,
        false,
    )
    .await?;
    let carol_id = seed_user(
        &server.pool,
        &server.hasher,
        &carol_name,
        dept_beta_id,
        false,
    )
    .await?;
    let head_id = seed_user(
        &server.pool,
        &server.hasher,
        &head_name,
        dept_alpha_id,
        false,
    )
    .await?;
    sqlx::query("UPDATE departments SET head_id = $1 WHERE id = $2")
        .bind(head_id)
        .bind(dept_alpha_id)
        .execute(&server.pool)
        .await?;

    let mk_client = || -> Result<Arc<AuthSessionManager>, Box<dyn std::error::Error>> {
        let cfg = ClientConfig::new(&server.base_url);
        Ok(Arc::new(AuthSessionManager::new(
            &cfg,
            Arc::new(MemoryTokenStorage::default()),
        )?))
    };
    let alice = mk_client()?;
    let bob = mk_client()?;
    let carol = mk_client()?;
    let head = mk_client()?;
    alice.login(&alice_name, "TestPass123!").await?;
    bob.login(&bob_name, "TestPass123!").await?;
    carol.login(&carol_name, "TestPass123!").await?;
    head.login(&head_name, "TestPass123!").await?;

    let (ws_tx, mut ws_rx) = mpsc::channel(32);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let ws_handle = spawn_ws_loop(
        Arc::clone(&bob),
        ClientConfig::new(&server.base_url),
        ws_tx,
        shutdown_rx,
    );
    let mut connected = false;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        if let Ok(Some(WsConnectionEvent::Connected { .. })) =
            tokio::time::timeout(Duration::from_secs(2), ws_rx.recv()).await
        {
            connected = true;
            break;
        }
    }
    assert!(connected, "bob WS should connect");

    let dept_a = ProtoDeptId(dept_alpha_id);
    let due = NaiveDate::from_ymd_opt(2026, 12, 31);
    let c1 = alice
        .create_kanban_card(
            dept_a,
            &CreateKanbanCardRequest {
                title: "Первая задача".to_owned(),
                description: "Проверить API".to_owned(),
                column: KanbanColumn::Todo,
                priority: KanbanPriority::High,
                assignee_id: Some(ProtoUserId(bob_id)),
                due_date: due,
                labels: vec!["api".to_owned(), "API".to_owned(), "релиз".to_owned()],
                source_message_id: None,
            },
        )
        .await?;
    assert_eq!(c1.position, 0);
    assert_eq!(c1.labels, vec!["api", "релиз"]);
    assert_eq!(c1.due_date, due);

    // Wait for WS KanbanUpdated broadcast to bob.
    let mut saw_ws_update = false;
    let ws_deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < ws_deadline {
        if let Ok(Some(WsConnectionEvent::ServerEvent(se))) =
            tokio::time::timeout(Duration::from_secs(2), ws_rx.recv()).await
            && matches!(*se, ServerEvent::KanbanUpdated { department_id } if department_id == dept_a)
        {
            saw_ws_update = true;
            break;
        }
    }
    assert!(saw_ws_update, "bob should receive KanbanUpdated over WS");

    let c2 = alice
        .create_kanban_card(
            dept_a,
            &CreateKanbanCardRequest {
                title: "Вторая задача".to_owned(),
                description: String::new(),
                column: KanbanColumn::Todo,
                priority: KanbanPriority::Low,
                assignee_id: None,
                due_date: None,
                labels: vec![],
                source_message_id: None,
            },
        )
        .await?;
    assert_eq!(c2.position, 1);

    // Cross-department access must be rejected.
    let carol_list = carol.list_kanban_cards(dept_a).await;
    assert!(matches!(carol_list, Err(ClientError::Forbidden(_))));

    // Assigning user from another department must be rejected.
    let bad_assign = alice
        .create_kanban_card(
            dept_a,
            &CreateKanbanCardRequest {
                title: "Чужой исполнитель".to_owned(),
                description: String::new(),
                column: KanbanColumn::Todo,
                priority: KanbanPriority::Medium,
                assignee_id: Some(ProtoUserId(carol_id)),
                due_date: None,
                labels: vec![],
                source_message_id: None,
            },
        )
        .await;
    assert!(matches!(
        bad_assign,
        Err(ClientError::Api { status: 400, .. })
    ));

    // Reorder within Todo: move c2 above c1.
    let moved_up = bob
        .move_kanban_card(
            dept_a,
            c2.id,
            &MoveKanbanCardRequest {
                column: KanbanColumn::Todo,
                position: 0,
            },
        )
        .await?;
    assert_eq!(moved_up.position, 0);

    // Move c1 to InProgress.
    let moved_col = bob
        .move_kanban_card(
            dept_a,
            c1.id,
            &MoveKanbanCardRequest {
                column: KanbanColumn::InProgress,
                position: 0,
            },
        )
        .await?;
    assert_eq!(moved_col.column, KanbanColumn::InProgress);
    assert_eq!(moved_col.position, 0);

    // Tri-state PATCH clears assignee_id and due_date.
    let updated = alice
        .update_kanban_card(
            dept_a,
            c1.id,
            &UpdateKanbanCardRequest {
                title: Some("Обновлённая задача".to_owned()),
                description: None,
                priority: Some(KanbanPriority::Urgent),
                assignee_id: Some(None),
                due_date: Some(None),
                labels: None,
            },
        )
        .await?;
    assert_eq!(updated.title, "Обновлённая задача");
    assert_eq!(updated.priority, KanbanPriority::Urgent);
    assert_eq!(updated.assignee_id, None);
    assert_eq!(updated.due_date, None);
    assert_eq!(updated.labels, vec!["api", "релиз"]);

    // Non-creator regular member cannot delete alice's card.
    let bob_del = bob.delete_kanban_card(dept_a, c1.id).await;
    assert!(matches!(bob_del, Err(ClientError::Forbidden(_))));

    // === Kanban v2: checklist, comments, export, archival, policies, WIP limits ===
    let ck1 = alice
        .add_kanban_checklist_item(dept_a, c1.id, "Написать тест".to_owned())
        .await?;
    let ck2 = alice
        .add_kanban_checklist_item(dept_a, c1.id, "Проверить логи".to_owned())
        .await?;
    alice
        .update_kanban_checklist_item(
            dept_a,
            c1.id,
            ck1.id,
            &UpdateChecklistItemRequest {
                text: None,
                is_done: Some(true),
            },
        )
        .await?;
    let cm1 = alice
        .add_kanban_comment(dept_a, c1.id, "Готово на 50%".to_owned())
        .await?;
    let details = bob.get_kanban_card_details(dept_a, c1.id).await?;
    assert_eq!(details.card.checklist_done, 1);
    assert_eq!(details.card.checklist_total, 2);
    assert_eq!(details.card.comments_count, 1);
    assert_eq!(details.checklist.len(), 2);
    assert_eq!(details.comments.len(), 1);
    // Bob cannot delete alice's comment.
    assert!(matches!(
        bob.delete_kanban_comment(dept_a, c1.id, cm1.id).await,
        Err(ClientError::Forbidden(_))
    ));
    alice
        .delete_kanban_checklist_item(dept_a, c1.id, ck2.id)
        .await?;
    alice.delete_kanban_comment(dept_a, c1.id, cm1.id).await?;

    // Regular member cannot update board settings.
    let restricted = UpdateKanbanBoardSettingsRequest {
        wip_todo: None,
        wip_in_progress: Some(1),
        wip_review: None,
        wip_done: None,
        allow_members_create: false,
        allow_members_edit_others: false,
        allow_members_move_to_done: false,
        allow_members_delete_own: false,
        require_due_date: true,
    };
    assert!(matches!(
        bob.update_kanban_settings(dept_a, &restricted).await,
        Err(ClientError::Forbidden(_))
    ));
    let saved_settings = head.update_kanban_settings(dept_a, &restricted).await?;
    assert_eq!(saved_settings.wip_in_progress, Some(1));
    assert!(!saved_settings.allow_members_move_to_done);

    // WIP limit (1) blocks moving c2 into InProgress while c1 is there.
    assert!(matches!(
        head.move_kanban_card(
            dept_a,
            c2.id,
            &MoveKanbanCardRequest {
                column: KanbanColumn::InProgress,
                position: 0,
            },
        )
        .await,
        Err(ClientError::Api { status: 400, .. })
    ));

    // Members cannot create, edit others, move to Done, or delete own under strict policies.
    assert!(matches!(
        bob.create_kanban_card(
            dept_a,
            &CreateKanbanCardRequest {
                title: "Запрещено".to_owned(),
                description: String::new(),
                column: KanbanColumn::Todo,
                priority: KanbanPriority::Low,
                assignee_id: None,
                due_date: due,
                labels: vec![],
                source_message_id: None,
            },
        )
        .await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        bob.move_kanban_card(
            dept_a,
            c1.id,
            &MoveKanbanCardRequest {
                column: KanbanColumn::Done,
                position: 0,
            },
        )
        .await,
        Err(ClientError::Forbidden(_))
    ));
    assert!(matches!(
        alice.delete_kanban_card(dept_a, c1.id).await,
        Err(ClientError::Forbidden(_))
    ));

    // Head must still supply due_date when require_due_date = true.
    assert!(matches!(
        head.create_kanban_card(
            dept_a,
            &CreateKanbanCardRequest {
                title: "=SUM(1,2)".to_owned(),
                description: String::new(),
                column: KanbanColumn::Todo,
                priority: KanbanPriority::Low,
                assignee_id: None,
                due_date: None,
                labels: vec![],
                source_message_id: None,
            },
        )
        .await,
        Err(ClientError::Api { status: 400, .. })
    ));

    let formula_card = head
        .create_kanban_card(
            dept_a,
            &CreateKanbanCardRequest {
                title: "=SUM(1,2)".to_owned(),
                description: String::new(),
                column: KanbanColumn::Todo,
                priority: KanbanPriority::Low,
                assignee_id: None,
                due_date: due,
                labels: vec![],
                source_message_id: None,
            },
        )
        .await?;

    // CSV export includes UTF-8 BOM and formula-injection single-quote guard.
    let csv_bytes = head.export_kanban_board(dept_a, "csv", false).await?;
    let csv_text = String::from_utf8(csv_bytes)?;
    assert!(csv_text.starts_with('\u{FEFF}'));
    assert!(csv_text.contains("'=SUM(1,2)"));

    let json_bytes = head.export_kanban_board(dept_a, "json", false).await?;
    let json_text = String::from_utf8(json_bytes)?;
    assert!(json_text.contains("Обновлённая задача"));

    // Archiving c1 frees the WIP slot in InProgress.
    let archived = head.archive_kanban_card(dept_a, c1.id, true).await?;
    assert!(archived.is_archived);
    let active_only = head.list_kanban_cards(dept_a).await?;
    assert!(active_only.iter().all(|c| c.id != c1.id));
    let with_arch = head.list_kanban_cards_filtered(dept_a, true).await?;
    assert!(with_arch.iter().any(|c| c.id == c1.id && c.is_archived));
    head.move_kanban_card(
        dept_a,
        c2.id,
        &MoveKanbanCardRequest {
            column: KanbanColumn::InProgress,
            position: 0,
        },
    )
    .await?;

    // Restoring c1 into full InProgress fails until WIP slot is freed.
    assert!(matches!(
        head.archive_kanban_card(dept_a, c1.id, false).await,
        Err(ClientError::Api { status: 400, .. })
    ));

    // Department head can delete all cards.
    head.delete_kanban_card(dept_a, formula_card.id).await?;
    head.delete_kanban_card(dept_a, c1.id).await?;
    head.delete_kanban_card(dept_a, c2.id).await?;

    let remaining = alice.list_kanban_cards(dept_a).await?;
    assert_eq!(
        remaining,
        [] as [messenger_protocol::kanban::KanbanCardDto; 0]
    );

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM admin_audit_logs \
         WHERE target_type = 'kanban_card' AND actor_id = ANY($1)",
    )
    .bind(vec![alice_id, bob_id, head_id])
    .fetch_one(&server.pool)
    .await?;
    assert!(
        audit_count >= 5,
        "expected audit entries, got {audit_count}"
    );

    let _ = shutdown_tx.send(true);
    let _ = tokio::time::timeout(Duration::from_secs(2), ws_handle).await;

    // Cleanup test rows.
    sqlx::query("DELETE FROM admin_audit_logs WHERE actor_id = ANY($1)")
        .bind(vec![alice_id, bob_id, carol_id, head_id])
        .execute(&server.pool)
        .await?;
    sqlx::query("DELETE FROM departments WHERE id = ANY($1)")
        .bind(vec![dept_alpha_id, dept_beta_id])
        .execute(&server.pool)
        .await?;
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(vec![alice_id, bob_id, carol_id, head_id])
        .execute(&server.pool)
        .await?;

    Ok(())
}
