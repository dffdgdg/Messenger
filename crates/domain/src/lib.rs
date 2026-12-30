//! Pure domain model, business invariants, and authorization rules.
//!
//! Intentionally depends on zero external crates (no DB, HTTP, crypto, or serialization).

pub mod department;
pub mod enums;
pub mod error;
pub mod file;
pub mod ids;
pub mod permissions;
pub mod validation;
pub mod voice;
