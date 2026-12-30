//! Fail-fast configuration and filesystem containment helpers.

use std::path::{Component, Path, PathBuf};

use messenger_domain::error::{DomainError, DomainResult};

pub const MIN_JWT_SECRET_LEN: usize = 32;

/// Rejects missing, short, or placeholder secrets at startup instead of failing at runtime.
pub fn validate_secret(name: &str, value: &str) -> DomainResult<()> {
    let trimmed = value.trim();
    if trimmed.len() < MIN_JWT_SECRET_LEN {
        return Err(DomainError::validation(format!(
            "{name} must be at least {MIN_JWT_SECRET_LEN} bytes long"
        )));
    }
    if trimmed.to_ascii_lowercase().contains("change-me")
        || trimmed.to_ascii_lowercase().contains("your-secret")
    {
        return Err(DomainError::validation(format!(
            "{name} must not use a placeholder value"
        )));
    }
    Ok(())
}

/// Resolves a storage key strictly beneath `root`, preventing sibling-prefix and `..` traversal.
///
/// Unlike string `StartsWith`, `Path::starts_with` compares path components.
pub fn resolve_under_root(root: &Path, relative_key: &str) -> DomainResult<PathBuf> {
    if relative_key.is_empty() {
        return Err(DomainError::validation("storage key must not be empty"));
    }

    let rel = Path::new(relative_key);
    let mut saw_component = false;
    if rel.is_absolute() {
        return Err(DomainError::validation("storage key must be relative"));
    }
    for component in rel.components() {
        if !matches!(component, Component::Normal(_)) {
            return Err(DomainError::validation("invalid storage key"));
        }
        saw_component = true;
    }
    if !saw_component {
        return Err(DomainError::validation("storage key must not be empty"));
    }

    let joined = root.join(rel);
    if !joined.starts_with(root) {
        return Err(DomainError::forbidden("storage key escapes upload root"));
    }

    Ok(joined)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_validation_rejects_short_and_placeholders() {
        assert!(validate_secret("JWT_SECRET", "short").is_err());
        assert!(
            validate_secret("JWT_SECRET", "change-me-at-least-32-bytes-random-secret").is_err()
        );
        assert!(
            validate_secret(
                "JWT_SECRET",
                "9f8e7d6c5b4a39281726354453627180abcdef1234567890"
            )
            .is_ok()
        );
    }

    #[test]
    fn resolve_under_root_blocks_traversal_and_absolute_paths() {
        let root = Path::new("uploads");
        assert!(resolve_under_root(root, "chats/1/file.ogg").is_ok());
        assert!(resolve_under_root(root, "../uploads_other/file.ogg").is_err());
        assert!(resolve_under_root(root, "../secret.txt").is_err());
        assert!(resolve_under_root(root, "chats/../../secret.txt").is_err());
        assert!(resolve_under_root(root, "/etc/passwd").is_err());
        assert!(resolve_under_root(root, "").is_err());
        assert!(resolve_under_root(root, ".").is_err());
    }
}
