//! Cross-platform OS keyring storage for refresh tokens (no homemade AES/PBKDF2).

use std::collections::HashMap;
use std::sync::Mutex;

use crate::error::{ClientError, ClientResult};

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
const KEYRING_SERVICE: &str = "messenger-rs-desktop";

/// Secure persistence port for the refresh token scoped by server origin.
pub trait TokenStorage: Send + Sync {
    fn load_refresh_token(&self, server_key: &str) -> ClientResult<Option<String>>;
    fn save_refresh_token(&self, server_key: &str, token: &str) -> ClientResult<()>;
    fn clear_refresh_token(&self, server_key: &str) -> ClientResult<()>;
}

/// OS-native credential vault (Windows Credential Manager, macOS Keychain, Linux Secret Service).
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
#[derive(Debug, Default, Clone)]
pub struct KeyringTokenStorage;

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
impl KeyringTokenStorage {
    fn entry(server_key: &str) -> ClientResult<keyring::Entry> {
        keyring::Entry::new(KEYRING_SERVICE, server_key)
            .map_err(|e| ClientError::Storage(e.to_string()))
    }
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
impl TokenStorage for KeyringTokenStorage {
    fn load_refresh_token(&self, server_key: &str) -> ClientResult<Option<String>> {
        match Self::entry(server_key)?.get_password() {
            Ok(secret) if !secret.trim().is_empty() => Ok(Some(secret)),
            Ok(_) | Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(ClientError::Storage(e.to_string())),
        }
    }

    fn save_refresh_token(&self, server_key: &str, token: &str) -> ClientResult<()> {
        Self::entry(server_key)?
            .set_password(token)
            .map_err(|e| ClientError::Storage(e.to_string()))
    }

    fn clear_refresh_token(&self, server_key: &str) -> ClientResult<()> {
        match Self::entry(server_key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(ClientError::Storage(e.to_string())),
        }
    }
}

/// In-memory vault used strictly for headless tests.
#[derive(Debug, Default)]
pub struct MemoryTokenStorage {
    tokens: Mutex<HashMap<String, String>>,
}

impl TokenStorage for MemoryTokenStorage {
    fn load_refresh_token(&self, server_key: &str) -> ClientResult<Option<String>> {
        let guard = self
            .tokens
            .lock()
            .map_err(|_| ClientError::Storage("memory token lock poisoned".to_owned()))?;
        Ok(guard.get(server_key).cloned())
    }

    fn save_refresh_token(&self, server_key: &str, token: &str) -> ClientResult<()> {
        let mut guard = self
            .tokens
            .lock()
            .map_err(|_| ClientError::Storage("memory token lock poisoned".to_owned()))?;
        guard.insert(server_key.to_owned(), token.to_owned());
        Ok(())
    }

    fn clear_refresh_token(&self, server_key: &str) -> ClientResult<()> {
        let mut guard = self
            .tokens
            .lock()
            .map_err(|_| ClientError::Storage("memory token lock poisoned".to_owned()))?;
        guard.remove(server_key);
        Ok(())
    }
}
