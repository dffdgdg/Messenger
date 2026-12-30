//! Server infrastructure adapters (`sqlx`, `redis`, `argon2`, `jsonwebtoken`,
//! streaming file store, `image` with limits, and `LiveKit` SFU token/API provider).

pub mod audit_repo;
pub mod auth_repo;
pub mod call_history_repo;
pub mod call_store;
pub mod chat_repo;
pub mod db_types;
pub mod department_repo;
pub mod file_repo;
pub mod image_proc;
pub mod jwt;
pub mod kanban_repo;
pub mod link_preview;
pub mod livekit;
pub mod message_repo;
pub mod password;
pub mod poll_repo;
pub mod redis_store;
pub mod scheduled_repo;
pub mod security;
pub mod user_search_repo;
pub mod voice_repo;
pub mod workspace_repo;
