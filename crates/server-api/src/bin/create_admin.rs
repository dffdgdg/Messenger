//! Production-safe administrator bootstrap CLI.
//!
//! Never prints passwords to stdout or logs.
//! Usage:
//! ```powershell
//! $env:DATABASE_URL = "postgres://..."
//! $env:ADMIN_USERNAME = "admin"
//! $env:ADMIN_PASSWORD = "ChangeThisStrongPassword!123"
//! cargo run --release -p messenger-server-api --bin create_admin
//! ```

use messenger_domain::validation::validate_username;
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::password::Argon2PasswordHasher;
use sqlx::postgres::PgPoolOptions;

const MIN_ADMIN_PASSWORD_LEN: usize = 8;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_url = std::env::var("DATABASE_URL").map_err(|_| "DATABASE_URL env var is required")?;
    let raw_username =
        std::env::var("ADMIN_USERNAME").map_err(|_| "ADMIN_USERNAME env var is required")?;
    let username = validate_username(&raw_username)?;
    let password =
        std::env::var("ADMIN_PASSWORD").map_err(|_| "ADMIN_PASSWORD env var is required")?;
    if password.len() < MIN_ADMIN_PASSWORD_LEN {
        return Err(
            format!("ADMIN_PASSWORD must be at least {MIN_ADMIN_PASSWORD_LEN} characters").into(),
        );
    }

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&db_url)
        .await?;
    let hasher = Argon2PasswordHasher::new()?;
    let password_hash = hasher.hash_password(password).await?;

    let id: i64 = sqlx::query_scalar(
        r"
        INSERT INTO users (username, password_hash, is_admin)
        VALUES ($1, $2, true)
        ON CONFLICT ((lower(username))) DO UPDATE SET
            is_admin = true,
            is_banned = false,
            role_version = users.role_version + 1
        RETURNING id
        ",
    )
    .bind(username)
    .bind(&password_hash)
    .fetch_one(&pool)
    .await?;

    println!("admin account '{username}' ensured (id={id})");
    Ok(())
}
