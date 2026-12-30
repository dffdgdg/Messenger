use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};

#[expect(
    clippy::option_option,
    reason = "tri-state PATCH distinguishes omitted field from explicit JSON null"
)]
fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

use crate::enums::{UiTheme, UserStatusType};
use crate::ids::{ChatId, DepartmentId, UserId};

/// Effective global capabilities computed server-side from `is_admin` and headed departments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UserRolesDto {
    pub is_admin: bool,
    pub is_department_head: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserSummaryDto {
    pub id: UserId,
    pub username: String,
    pub surname: Option<String>,
    pub name: Option<String>,
    pub midname: Option<String>,
    pub department_id: Option<DepartmentId>,
    pub avatar_url: Option<String>,
    pub status_type: UserStatusType,
    pub status_expires_at: Option<DateTime<Utc>>,
    pub last_online_at: Option<DateTime<Utc>>,
    pub is_online: bool,
    pub is_banned: bool,
    pub roles: UserRolesDto,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserSettingsDto {
    pub theme: UiTheme,
    pub notifications_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetStatusRequest {
    pub status_type: UserStatusType,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProfileRequest {
    pub surname: Option<String>,
    pub name: Option<String>,
    pub midname: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminCreateUserRequest {
    pub username: String,
    pub password: String,
    pub surname: Option<String>,
    pub name: Option<String>,
    pub midname: Option<String>,
    pub department_id: Option<DepartmentId>,
    #[serde(default)]
    pub is_admin: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminSetRoleRequest {
    pub is_admin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminResetPasswordRequest {
    pub new_password: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminUpdateUserRequest {
    pub surname: Option<String>,
    pub name: Option<String>,
    pub midname: Option<String>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub department_id: Option<Option<DepartmentId>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditLogEntryDto {
    pub id: i64,
    pub actor_id: Option<UserId>,
    pub actor_username: Option<String>,
    pub action: String,
    pub target_type: String,
    pub target_id: Option<i64>,
    #[serde(default)]
    pub department_id: Option<DepartmentId>,
    pub summary: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AuditLogQueryDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor_id: Option<UserId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_id: Option<DepartmentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_from: Option<chrono::NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date_to: Option<chrono::NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditLogPageDto {
    pub items: Vec<AuditLogEntryDto>,
    pub next_before_id: Option<i64>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatFolderDto {
    #[serde(default)]
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub chat_ids: Vec<ChatId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WorkspaceStateDto {
    #[serde(default)]
    pub folders: Vec<ChatFolderDto>,
    #[serde(default)]
    pub archived_chat_ids: Vec<ChatId>,
    #[serde(default)]
    pub manual_unread_chat_ids: Vec<ChatId>,
    #[serde(default)]
    pub drafts: BTreeMap<ChatId, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplaceFoldersRequest {
    pub folders: Vec<ChatFolderDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UpdateUserChatStateRequest {
    pub is_archived: Option<bool>,
    pub is_manual_unread: Option<bool>,
    pub draft_text: Option<String>,
}
