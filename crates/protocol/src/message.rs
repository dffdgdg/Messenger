use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::enums::{MessageKind, SystemEventType};
use crate::ids::{ChatId, FileId, MessageId, PollId, PollOptionId, UserId};

/// Compact summary of what a message preview carries, avoiding illegal flag combinations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PreviewAttachment {
    #[default]
    None,
    Files {
        count: u32,
    },
    Voice,
    Poll,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessagePreviewDto {
    pub id: MessageId,
    pub kind: MessageKind,
    pub sender_id: Option<UserId>,
    pub target_user_id: Option<UserId>,
    pub system_event_type: Option<SystemEventType>,
    pub content: Option<String>,
    #[serde(default)]
    pub attachment: PreviewAttachment,
    pub is_deleted: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageFileDto {
    pub id: FileId,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub download_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_id: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMessageDto {
    pub mime_type: String,
    pub duration_ms: u32,
    pub size_bytes: u64,
    /// Quantized amplitude peaks `0..=255` (sent compactly without Base64 string overhead).
    pub waveform: Vec<u8>,
    pub download_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollVoterDto {
    pub user_id: UserId,
    pub voted_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollOptionDto {
    pub id: PollOptionId,
    pub text: String,
    pub position: u32,
    pub votes_count: u64,
    /// Empty for anonymous polls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub voter_ids: Vec<UserId>,
    /// Empty for anonymous polls. Preserves exact vote timestamp for the results dialog.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub votes: Vec<PollVoterDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PollDto {
    pub id: PollId,
    pub is_anonymous: bool,
    pub allows_multiple_answers: bool,
    pub closes_at: Option<DateTime<Utc>>,
    pub total_votes: u64,
    pub options: Vec<PollOptionDto>,
    /// Per-user state — must NEVER be stored inside a shared chat-level cache entry.
    pub my_option_ids: Vec<PollOptionId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageReactionDto {
    pub emoji: String,
    pub count: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_ids: Vec<UserId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToggleReactionRequest {
    pub emoji: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageDto {
    pub id: MessageId,
    pub chat_id: ChatId,
    pub kind: MessageKind,
    pub sender_id: Option<UserId>,
    pub target_user_id: Option<UserId>,
    pub system_event_type: Option<SystemEventType>,
    pub content: Option<String>,
    pub reply_to: Option<MessagePreviewDto>,
    pub forwarded_from_id: Option<MessageId>,
    pub root_forwarded_from_id: Option<MessageId>,
    pub is_deleted: bool,
    pub created_at: DateTime<Utc>,
    pub edited_at: Option<DateTime<Utc>>,
    pub pinned_at: Option<DateTime<Utc>>,
    pub pinned_by_user_id: Option<UserId>,
    #[serde(default)]
    pub is_silent: bool,
    #[serde(default)]
    pub reply_count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<MessageFileDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<VoiceMessageDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<PollDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<MessageReactionDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessagePageDto {
    pub items: Vec<MessageDto>,
    pub has_older: bool,
    pub has_newer: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendMessageRequest {
    pub client_nonce: String,
    pub content: Option<String>,
    pub reply_to_message_id: Option<MessageId>,
    pub forwarded_from_id: Option<MessageId>,
    #[serde(default)]
    pub is_silent: bool,
    #[serde(default)]
    pub upload_tokens: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledMessageDto {
    pub id: i64,
    pub chat_id: ChatId,
    pub content: String,
    pub reply_to_message_id: Option<MessageId>,
    pub is_silent: bool,
    pub scheduled_for: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateScheduledMessageRequest {
    pub content: String,
    pub reply_to_message_id: Option<MessageId>,
    #[serde(default)]
    pub is_silent: bool,
    pub scheduled_for: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadDto {
    pub root: MessageDto,
    pub replies: Vec<MessageDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditMessageRequest {
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkReadRequest {
    pub last_read_message_id: MessageId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadReceiptResponse {
    pub chat_id: ChatId,
    pub last_read_message_id: MessageId,
    pub last_read_at: DateTime<Utc>,
    pub unread_count: u64,
}
