//! Shared v1 HTTP and WebSocket wire contracts.
//!
//! Design rules:
//! - Zero I/O, DB, crypto, or UI dependencies.
//! - Zero UI-only flags (e.g., `is_own` is computed client-side as `sender_id == me`).
//! - Zero localized display strings (clients render `SystemEventType` + parameters).
//! - All enums serialize as `snake_case` strings matching PostgreSQL enums.
//! - Strongly typed newtype IDs prevent mixing `ChatId`, `UserId`, and `MessageId`.

pub mod auth;
pub mod call;
pub mod chat;
pub mod department;
pub mod enums;
pub mod error;
pub mod features;
pub mod file;
pub mod ids;
pub mod kanban;
pub mod message;
pub mod user;
pub mod ws;

/// Current wire protocol version exchanged during WebSocket handshake.
pub const PROTOCOL_VERSION: u16 = 1;
