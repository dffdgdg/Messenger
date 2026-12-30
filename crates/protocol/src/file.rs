use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Result of a single-pass streaming upload awaiting attachment to a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingUploadDto {
    pub upload_token: String,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvatarUpdatedResponse {
    pub avatar_url: Option<String>,
}
