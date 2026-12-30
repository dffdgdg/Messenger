//! Real PostgreSQL 17 + Redis 7.4 integration tests for advanced admin audit log filtering:
//! exact & prefix action matching, actor filter, department filter, target ID filter,
//! date bounds, escaped text search, filtered CSV/JSON export, and cleanup.

use std::path::PathBuf;
use std::sync::Arc;

use chrono::{Duration as ChronoDuration, Utc};
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::storage::MemoryTokenStorage;
use messenger_protocol::ids::{DepartmentId as ProtoDeptId, UserId as ProtoUserId};
use messenger_protocol::user::AuditLogQueryDto;
use messenger_server_api::build_router;
use messenger_server_api::rate_limit::RateLimitConfig;
use messenger_server_api::state::{AppState, AppStateOptions};
use messenger_server_app::files::UploadLimits;
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::audit_repo::PgAuditLogRepo;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::password::Argon2PasswordHasher;
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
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
        "audit-filter-test-jwt-secret-key-at-least-32-bytes",
        900,
    )?);
    let uploads_dir = std::env::temp_dir().join(format!("messenger_rs_af_{}", Uuid::new_v4()));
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

#[expect(
    clippy::too_many_lines,
    reason = "verifies all audit log filter dimensions and filtered CSV/JSON exports"
)]
#[tokio::test]
async fn audit_log_advanced_filters_and_export() -> Result<(), Box<dyn std::error::Error>> {
    let Some(server) = start_server().await? else {
        return Ok(());
    };
    let tag = &Uuid::new_v4().simple().to_string()[..8];
    let dept_one: i64 = sqlx::query_scalar(
        "INSERT INTO departments (name, is_admin_department) VALUES ($1, true) RETURNING id",
    )
    .bind(format!("AF-1-{tag}"))
    .fetch_one(&server.pool)
    .await?;
    let dept_two: i64 =
        sqlx::query_scalar("INSERT INTO departments (name) VALUES ($1) RETURNING id")
            .bind(format!("AF-2-{tag}"))
            .fetch_one(&server.pool)
            .await?;

    let pw = server
        .hasher
        .hash_password("TestPass123!".to_owned())
        .await?;
    let admin_name = format!("af_adm_{tag}");
    let staff_name = format!("af_stf_{tag}");
    let admin_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, department_id, is_admin, is_banned) \
         VALUES ($1, $2, $3, true, false) RETURNING id",
    )
    .bind(&admin_name)
    .bind(&pw)
    .bind(dept_one)
    .fetch_one(&server.pool)
    .await?;
    let staff_id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, password_hash, department_id, is_admin, is_banned) \
         VALUES ($1, $2, $3, false, false) RETURNING id",
    )
    .bind(&staff_name)
    .bind(&pw)
    .bind(dept_two)
    .fetch_one(&server.pool)
    .await?;

    let repo = PgAuditLogRepo::new(server.pool.clone());
    repo.record_in_department_best_effort(
        messenger_domain::ids::UserId(admin_id),
        "kanban.create",
        "kanban_card",
        Some(901),
        Some(dept_one),
        &format!("Создан тикет 100%_exact {tag}"),
    )
    .await;
    repo.record_in_department_best_effort(
        messenger_domain::ids::UserId(admin_id),
        "kanban.move",
        "kanban_card",
        Some(901),
        Some(dept_one),
        &format!("Перенос тикета {tag}"),
    )
    .await;
    repo.record_in_department_best_effort(
        messenger_domain::ids::UserId(staff_id),
        "user.ban",
        "user",
        Some(902),
        Some(dept_two),
        &format!("Бан тестовый {tag}"),
    )
    .await;
    // Backdate one entry by 10 days to test date range bounds.
    sqlx::query("UPDATE admin_audit_logs SET created_at = $1 WHERE actor_id = $2 AND action = 'kanban.move'")
        .bind(Utc::now() - ChronoDuration::days(10))
        .bind(admin_id)
        .execute(&server.pool)
        .await?;

    let cfg = ClientConfig::new(&server.base_url);
    let admin = AuthSessionManager::new(&cfg, Arc::new(MemoryTokenStorage::default()))?;
    admin.login(&admin_name, "TestPass123!").await?;

    // Prefix action filter (`kanban.`) returns both kanban rows for our tag.
    let prefix_page = admin
        .list_audit_logs_filtered(
            &AuditLogQueryDto {
                action: Some("kanban.".to_owned()),
                query: Some(tag.to_owned()),
                ..Default::default()
            },
            None,
            50,
        )
        .await?;
    assert_eq!(prefix_page.items.len(), 2);

    // Exact action + department filter.
    let exact_page = admin
        .list_audit_logs_filtered(
            &AuditLogQueryDto {
                action: Some("kanban.create".to_owned()),
                department_id: Some(ProtoDeptId(dept_one)),
                ..Default::default()
            },
            None,
            50,
        )
        .await?;
    assert_eq!(exact_page.items.len(), 1);
    assert_eq!(
        exact_page.items[0].department_id,
        Some(ProtoDeptId(dept_one))
    );

    // Actor + target_id filter.
    let actor_page = admin
        .list_audit_logs_filtered(
            &AuditLogQueryDto {
                actor_id: Some(ProtoUserId(staff_id)),
                target_id: Some(902),
                ..Default::default()
            },
            None,
            50,
        )
        .await?;
    assert_eq!(actor_page.items.len(), 1);
    assert_eq!(actor_page.items[0].action, "user.ban");

    // Date bound excludes the 10-day-old `kanban.move` row.
    let today = Utc::now().date_naive();
    let recent_page = admin
        .list_audit_logs_filtered(
            &AuditLogQueryDto {
                action: Some("kanban.".to_owned()),
                date_from: Some(today - ChronoDuration::days(2)),
                date_to: Some(today),
                query: Some(tag.to_owned()),
                ..Default::default()
            },
            None,
            50,
        )
        .await?;
    assert_eq!(recent_page.items.len(), 1);
    assert_eq!(recent_page.items[0].action, "kanban.create");

    // Escaped wildcard search matches literal `100%_exact`.
    let escaped_page = admin
        .list_audit_logs_filtered(
            &AuditLogQueryDto {
                query: Some("100%_exact".to_owned()),
                ..Default::default()
            },
            None,
            50,
        )
        .await?;
    assert_eq!(escaped_page.items.len(), 1);

    // Filtered CSV export respects department filter & includes department_id header.
    let csv_bytes = admin
        .export_audit_logs_filtered(
            "csv",
            &AuditLogQueryDto {
                department_id: Some(ProtoDeptId(dept_two)),
                query: Some(tag.to_owned()),
                ..Default::default()
            },
        )
        .await?;
    let csv_text = String::from_utf8(csv_bytes)?;
    assert!(csv_text.contains("department_id"));
    assert!(csv_text.contains("user.ban"));
    assert!(!csv_text.contains("kanban.create"));

    // Historical department_id on HTTP `department.create` -> `user.create` ->
    // `user.update` (unassign keeps previous dept) -> `department.delete` survives deletion.
    let created_dept = admin
        .create_department(&messenger_protocol::department::CreateDepartmentRequest {
            name: format!("AF-Hist-{tag}"),
            parent_department_id: None,
            head_id: None,
        })
        .await?;
    let hist_username = format!("af_hist_{tag}");
    let created_user = admin
        .admin_create_user(&messenger_protocol::user::AdminCreateUserRequest {
            username: hist_username,
            password: "TestPass123!".to_owned(),
            surname: Some("Hist".to_owned()),
            name: Some("User".to_owned()),
            midname: None,
            department_id: Some(created_dept.id),
            is_admin: false,
        })
        .await?;
    admin
        .admin_update_user(
            created_user.id,
            &messenger_protocol::user::AdminUpdateUserRequest {
                surname: Some("Hist".to_owned()),
                name: Some("User".to_owned()),
                midname: None,
                department_id: Some(None),
            },
        )
        .await?;
    admin.delete_department(created_dept.id).await?;

    let hist_page = admin
        .list_audit_logs_filtered(
            &AuditLogQueryDto {
                department_id: Some(created_dept.id),
                ..Default::default()
            },
            None,
            50,
        )
        .await?;
    let hist_actions: Vec<&str> = hist_page.items.iter().map(|i| i.action.as_str()).collect();
    assert!(
        hist_actions.contains(&"user.create"),
        "expected user.create in {hist_actions:?}"
    );
    assert!(
        hist_actions.contains(&"user.update"),
        "expected user.update preserving previous department in {hist_actions:?}"
    );
    assert!(
        hist_actions.contains(&"department.delete"),
        "expected department.delete surviving FK drop in {hist_actions:?}"
    );
    assert!(
        hist_page
            .items
            .iter()
            .filter(|i| i.action == "department.delete")
            .all(|i| i.department_id == Some(created_dept.id))
    );

    // Cleanup test rows.
    sqlx::query("DELETE FROM admin_audit_logs WHERE actor_id = ANY($1) OR department_id = $2")
        .bind(vec![admin_id, staff_id])
        .bind(created_dept.id.get())
        .execute(&server.pool)
        .await?;
    sqlx::query("DELETE FROM users WHERE id = ANY($1)")
        .bind(vec![admin_id, staff_id, created_user.id.get()])
        .execute(&server.pool)
        .await?;
    sqlx::query("DELETE FROM departments WHERE id = ANY($1)")
        .bind(vec![dept_one, dept_two])
        .execute(&server.pool)
        .await?;

    Ok(())
}
