//! `Argon2id` password hasher with one-time startup dummy hash and `spawn_blocking` offload.

use std::sync::Arc;

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher as _, PasswordVerifier as _, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_server_app::ports::PasswordHasher;

/// Production `Argon2id` hasher.
///
/// The dummy hash is computed once in [`Self::new`] (fixing the legacy .NET bug where
/// `BCrypt.HashPassword` ran synchronously inside a Scoped constructor on every request).
#[derive(Debug, Clone)]
pub struct Argon2PasswordHasher {
    inner: Arc<HasherInner>,
}

#[derive(Debug)]
struct HasherInner {
    argon2: Argon2<'static>,
    dummy_hash: String,
}

impl Argon2PasswordHasher {
    pub fn new() -> DomainResult<Self> {
        let params = Params::new(19 * 1024, 2, 1, None)
            .map_err(|e| DomainError::internal(format!("invalid Argon2 params: {e}")))?;
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let salt = SaltString::generate(&mut OsRng);
        let dummy_hash = argon2
            .hash_password(b"__messenger_dummy_password__", &salt)
            .map_err(|e| DomainError::internal(format!("failed to generate dummy hash: {e}")))?
            .to_string();

        Ok(Self {
            inner: Arc::new(HasherInner { argon2, dummy_hash }),
        })
    }

    fn verify_sync(argon2: &Argon2<'static>, plain: &str, hash: &str) -> DomainResult<bool> {
        let parsed = PasswordHash::new(hash)
            .map_err(|e| DomainError::internal(format!("corrupt password hash: {e}")))?;
        match argon2.verify_password(plain.as_bytes(), &parsed) {
            Ok(()) => Ok(true),
            Err(argon2::password_hash::Error::Password) => Ok(false),
            Err(e) => Err(DomainError::internal(format!(
                "password verification error: {e}"
            ))),
        }
    }
}

impl PasswordHasher for Argon2PasswordHasher {
    async fn hash_password(&self, plain: String) -> DomainResult<String> {
        let inner = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let salt = SaltString::generate(&mut OsRng);
            inner
                .argon2
                .hash_password(plain.as_bytes(), &salt)
                .map(|h| h.to_string())
                .map_err(|e| DomainError::internal(format!("password hashing failed: {e}")))
        })
        .await
        .map_err(|e| DomainError::internal(format!("hashing task failed: {e}")))?
    }

    async fn verify_password(&self, plain: String, hash: String) -> DomainResult<bool> {
        let inner = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || Self::verify_sync(&inner.argon2, &plain, &hash))
            .await
            .map_err(|e| DomainError::internal(format!("verification task failed: {e}")))?
    }

    async fn verify_dummy(&self, plain: String) -> DomainResult<()> {
        let inner = Arc::clone(&self.inner);
        tokio::task::spawn_blocking(move || {
            let _ = Self::verify_sync(&inner.argon2, &plain, &inner.dummy_hash)?;
            Ok(())
        })
        .await
        .map_err(|e| DomainError::internal(format!("dummy verify task failed: {e}")))?
    }
}
