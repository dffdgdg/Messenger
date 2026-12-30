use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::enums::{ChatRole, ChatType};
use crate::ids::{ChatId, MessageId, UserId};
use crate::message::MessagePreviewDto;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "four independent per-chat member permission flags"
)]
pub struct ChatPermissionsDto {
    #[serde(default = "default_true")]
    pub allow_members_send: bool,
    #[serde(default = "default_true")]
    pub allow_members_poll: bool,
    #[serde(default)]
    pub allow_members_pin: bool,
    #[serde(default)]
    pub allow_members_add: bool,
}

impl Default for ChatPermissionsDto {
    fn default() -> Self {
        Self {
            allow_members_send: true,
            allow_members_poll: true,
            allow_members_pin: false,
            allow_members_add: false,
        }
    }
}

const fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatDto {
    pub id: ChatId,
    pub chat_type: ChatType,
    pub name: Option<String>,
    pub avatar_url: Option<String>,
    pub show_history_for_new_members: bool,
    pub created_at: DateTime<Utc>,
    pub last_message: Option<MessagePreviewDto>,
    pub unread_count: u64,
    pub notifications_enabled: bool,
    pub my_role: ChatRole,
    pub peer_user_id: Option<UserId>,
    #[serde(default)]
    pub permissions: ChatPermissionsDto,
    #[serde(default)]
    pub is_saved_messages: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMemberDto {
    pub user_id: UserId,
    pub role: ChatRole,
    pub joined_at: DateTime<Utc>,
    pub last_read_message_id: Option<MessageId>,
    pub last_read_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatCountsDto {
    pub messages: u64,
    pub files: u64,
    pub photos: u64,
    pub polls: u64,
    pub pinned: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateChatRequest {
    pub chat_type: ChatType,
    pub name: Option<String>,
    pub member_ids: Vec<UserId>,
    #[serde(default = "default_show_history")]
    pub show_history_for_new_members: bool,
}

const fn default_show_history() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddChatMemberRequest {
    pub user_id: UserId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UpdateChatPermissionsRequest {
    pub allow_members_send: Option<bool>,
    pub allow_members_poll: Option<bool>,
    pub allow_members_pin: Option<bool>,
    pub allow_members_add: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UpdateChatRequest {
    pub name: Option<String>,
    pub show_history_for_new_members: Option<bool>,
    #[serde(default)]
    pub permissions: Option<UpdateChatPermissionsRequest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetChatNotificationsRequest {
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetChatMemberRoleRequest {
    pub role: ChatRole,
}
