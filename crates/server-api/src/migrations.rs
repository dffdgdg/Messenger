//! Embedded `SQLx` migrations runner with safe adoption of pre-`sqlx::migrate!` databases.

use sqlx::PgPool;
use sqlx::migrate::Migrator;

static MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

/// Applies any pending embedded migrations, safely adopting legacy databases that already
/// have tables created before `_sqlx_migrations` tracking was introduced.
pub async fn run_startup_migrations(pool: &PgPool) -> Result<(), Box<dyn std::error::Error>> {
    let has_tracker: bool =
        sqlx::query_scalar("SELECT to_regclass('public._sqlx_migrations') IS NOT NULL")
            .fetch_one(pool)
            .await?;
    let has_users: bool = sqlx::query_scalar("SELECT to_regclass('public.users') IS NOT NULL")
        .fetch_one(pool)
        .await?;

    if has_users && !has_tracker {
        adopt_existing_schema(pool).await?;
    }

    MIGRATOR.run(pool).await?;
    tracing::info!("database migrations are up to date");
    Ok(())
}

async fn has_table(pool: &PgPool, table: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
        .bind(format!("public.{table}"))
        .fetch_one(pool)
        .await
}

async fn has_column(pool: &PgPool, table: &str, column: &str) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM information_schema.columns \
         WHERE table_schema = 'public' AND table_name = $1 AND column_name = $2)",
    )
    .bind(table)
    .bind(column)
    .fetch_one(pool)
    .await
}

async fn adopt_existing_schema(pool: &PgPool) -> Result<(), sqlx::Error> {
    sqlx::query(
        r"
        CREATE TABLE IF NOT EXISTS _sqlx_migrations (
            version BIGINT PRIMARY KEY,
            description TEXT NOT NULL,
            installed_on TIMESTAMPTZ NOT NULL DEFAULT now(),
            success BOOLEAN NOT NULL,
            checksum BYTEA NOT NULL,
            execution_time BIGINT NOT NULL
        )
        ",
    )
    .execute(pool)
    .await?;

    for migration in MIGRATOR.iter() {
        let already_applied = match migration.version {
            1 => has_table(pool, "departments").await?,
            2 => has_column(pool, "departments", "is_admin_department").await?,
            3 => has_table(pool, "message_reactions").await?,
            4 => has_table(pool, "admin_audit_logs").await?,
            5 => has_column(pool, "chats", "allow_members_send").await?,
            6 => has_column(pool, "chats", "is_saved_messages").await?,
            7 => has_table(pool, "user_chat_folders").await?,
            8 => has_table(pool, "scheduled_messages").await?,
            9 => {
                sqlx::query_scalar::<_, bool>(
                    "SELECT to_regclass('public.idx_messages_thread_root') IS NOT NULL",
                )
                .fetch_one(pool)
                .await?
            }
            10 => has_table(pool, "call_history").await?,
            11 => has_table(pool, "kanban_cards").await?,
            12 => has_table(pool, "kanban_board_settings").await?,
            13 => has_column(pool, "admin_audit_logs", "department_id").await?,
            _ => false,
        };
        if already_applied {
            sqlx::query(
                "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
                 VALUES ($1, $2, TRUE, $3, 0) ON CONFLICT (version) DO NOTHING",
            )
            .bind(migration.version)
            .bind(migration.description.as_ref())
            .bind(migration.checksum.as_ref())
            .execute(pool)
            .await?;
            tracing::info!(
                version = migration.version,
                description = migration.description.as_ref(),
                "adopted pre-existing migration"
            );
        }
    }
    Ok(())
}
