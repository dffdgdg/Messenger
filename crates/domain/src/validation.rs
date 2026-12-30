use crate::error::{DomainError, DomainResult};

pub const MIN_USERNAME_LEN: usize = 3;
pub const MAX_USERNAME_LEN: usize = 32;
pub const MIN_PASSWORD_LEN: usize = 8;
pub const MAX_CHAT_NAME_LEN: usize = 100;
pub const MAX_MESSAGE_CONTENT_LEN: usize = 10_000;
pub const MAX_PAGE_SIZE: u32 = 100;

pub fn validate_chat_name(raw: &str) -> DomainResult<&str> {
    let trimmed = raw.trim();
    let len = trimmed.chars().count();
    if len == 0 || len > MAX_CHAT_NAME_LEN {
        return Err(DomainError::validation(format!(
            "chat name length must be between 1 and {MAX_CHAT_NAME_LEN}"
        )));
    }
    Ok(trimmed)
}

pub fn validate_message_content(raw: &str) -> DomainResult<&str> {
    let trimmed = raw.trim();
    let len = trimmed.chars().count();
    if len == 0 {
        return Err(DomainError::validation("message content must not be empty"));
    }
    if len > MAX_MESSAGE_CONTENT_LEN {
        return Err(DomainError::validation(format!(
            "message content exceeds {MAX_MESSAGE_CONTENT_LEN} characters"
        )));
    }
    Ok(trimmed)
}

pub fn validate_username(raw: &str) -> DomainResult<&str> {
    let trimmed = raw.trim();
    let len = trimmed.chars().count();
    if !(MIN_USERNAME_LEN..=MAX_USERNAME_LEN).contains(&len) {
        return Err(DomainError::validation(format!(
            "username length must be between {MIN_USERNAME_LEN} and {MAX_USERNAME_LEN}"
        )));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(DomainError::validation(
            "username may contain only ASCII letters, digits, '_', '-', and '.'",
        ));
    }
    Ok(trimmed)
}

pub fn validate_password(raw: &str) -> DomainResult<()> {
    if raw.chars().count() < MIN_PASSWORD_LEN {
        return Err(DomainError::validation(format!(
            "password must be at least {MIN_PASSWORD_LEN} characters long"
        )));
    }
    Ok(())
}

pub fn clamp_page_size(requested: Option<u32>, default_size: u32) -> u32 {
    requested.unwrap_or(default_size).clamp(1, MAX_PAGE_SIZE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{DirectPair, UserId};

    #[test]
    fn direct_pair_is_canonical_and_rejects_self() {
        assert_eq!(DirectPair::try_new(UserId(5), UserId(5)), None);
        let p1 = DirectPair::try_new(UserId(9), UserId(2));
        let p2 = DirectPair::try_new(UserId(2), UserId(9));
        assert_eq!(p1, p2);
        assert_eq!(p1.map(DirectPair::low), Some(UserId(2)));
        assert_eq!(p1.map(DirectPair::high), Some(UserId(9)));
    }

    #[test]
    fn page_size_is_clamped() {
        assert_eq!(clamp_page_size(None, 30), 30);
        assert_eq!(clamp_page_size(Some(0), 30), 1);
        assert_eq!(clamp_page_size(Some(9999), 30), MAX_PAGE_SIZE);
    }

    #[test]
    fn username_validation_accepts_valid_and_rejects_invalid() {
        assert_eq!(validate_username(" alice_01 "), Ok("alice_01"));
        assert!(validate_username("ab").is_err());
        assert!(validate_username("bad name!").is_err());
    }
}
