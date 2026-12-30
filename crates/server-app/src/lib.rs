//! Server application layer: use-cases and port traits.
//!
//! Depends only on `messenger-domain`, `chrono`, and `uuid`.
//! Concrete database, Redis, crypto, storage, and `LiveKit` implementations
//! live in `messenger-server-infra`.

pub mod admin;
pub mod auth;
pub mod calls;
pub mod features;
pub mod files;
pub mod kanban;
pub mod messaging;
pub mod ports;
pub mod voice;
