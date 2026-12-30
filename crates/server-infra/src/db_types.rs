//! Shared PostgreSQL enum mappings for `sqlx` runtime queries.

use messenger_domain::enums::{ChatRole, ChatType, MessageKind, SystemEventType, UserStatusType};
use messenger_domain::error::DomainError;
use messenger_domain::ids::{MessageId, UserId};
use messenger_server_app::ports::{AttachmentSummary, MessagePreviewRecord};
use sqlx::Row as _;
use sqlx::postgres::PgRow;

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "chat_type", rename_all = "snake_case")]
pub enum DbChatType {
    Direct,
    Group,
    Department,
    DepartmentHeads,
}

impl From<DbChatType> for ChatType {
    fn from(v: DbChatType) -> Self {
        match v {
            DbChatType::Direct => Self::Direct,
            DbChatType::Group => Self::Group,
            DbChatType::Department => Self::Department,
            DbChatType::DepartmentHeads => Self::DepartmentHeads,
        }
    }
}

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "chat_role", rename_all = "snake_case")]
pub enum DbChatRole {
    Member,
    Admin,
    Owner,
}

impl From<DbChatRole> for ChatRole {
    fn from(v: DbChatRole) -> Self {
        match v {
            DbChatRole::Member => Self::Member,
            DbChatRole::Admin => Self::Admin,
            DbChatRole::Owner => Self::Owner,
        }
    }
}

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "message_kind", rename_all = "snake_case")]
pub enum DbMessageKind {
    User,
    System,
}

impl From<DbMessageKind> for MessageKind {
    fn from(v: DbMessageKind) -> Self {
        match v {
            DbMessageKind::User => Self::User,
            DbMessageKind::System => Self::System,
        }
    }
}

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "system_event_type", rename_all = "snake_case")]
pub enum DbSystemEventType {
    ChatCreated,
    MemberAdded,
    MemberRemoved,
    MemberLeft,
    RoleChanged,
    CallStarted,
    CallEnded,
    MessagePinned,
    MessageUnpinned,
    ChatAvatarUpdated,
}

impl From<DbSystemEventType> for SystemEventType {
    fn from(v: DbSystemEventType) -> Self {
        match v {
            DbSystemEventType::ChatCreated => Self::ChatCreated,
            DbSystemEventType::MemberAdded => Self::MemberAdded,
            DbSystemEventType::MemberRemoved => Self::MemberRemoved,
            DbSystemEventType::MemberLeft => Self::MemberLeft,
            DbSystemEventType::RoleChanged => Self::RoleChanged,
            DbSystemEventType::CallStarted => Self::CallStarted,
            DbSystemEventType::CallEnded => Self::CallEnded,
            DbSystemEventType::MessagePinned => Self::MessagePinned,
            DbSystemEventType::MessageUnpinned => Self::MessageUnpinned,
            DbSystemEventType::ChatAvatarUpdated => Self::ChatAvatarUpdated,
        }
    }
}

#[derive(Debug, Clone, Copy, sqlx::Type)]
#[sqlx(type_name = "user_status_type", rename_all = "snake_case")]
pub enum DbUserStatusType {
    Online,
    Away,
    Busy,
    DoNotDisturb,
}

impl From<DbUserStatusType> for UserStatusType {
    fn from(v: DbUserStatusType) -> Self {
        match v {
            DbUserStatusType::Online => Self::Online,
            DbUserStatusType::Away => Self::Away,
            DbUserStatusType::Busy => Self::Busy,
            DbUserStatusType::DoNotDisturb => Self::DoNotDisturb,
        }
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "passed directly to Result::map_err"
)]
pub fn map_db_err(err: sqlx::Error) -> DomainError {
    tracing::error!(error = %err, "database error");
    DomainError::internal("database operation failed")
}

pub fn decode_attachment_summary(
    file_count: i32,
    has_voice: bool,
    has_poll: bool,
) -> AttachmentSummary {
    if has_poll {
        AttachmentSummary::Poll
    } else if has_voice {
        AttachmentSummary::Voice
    } else if file_count > 0 {
        AttachmentSummary::Files {
            count: u32::try_from(file_count).unwrap_or(0),
        }
    } else {
        AttachmentSummary::None
    }
}

pub fn try_decode_preview(
    row: &PgRow,
    prefix: &str,
) -> Result<Option<MessagePreviewRecord>, sqlx::Error> {
    let id_col = format!("{prefix}id");
    let Some(id): Option<i64> = row.try_get(id_col.as_str())? else {
        return Ok(None);
    };

    let kind: DbMessageKind = row.try_get(format!("{prefix}kind").as_str())?;
    let sender_id: Option<i64> = row.try_get(format!("{prefix}sender_id").as_str())?;
    let target_user_id: Option<i64> = row.try_get(format!("{prefix}target_user_id").as_str())?;
    let event_type: Option<DbSystemEventType> =
        row.try_get(format!("{prefix}event_type").as_str())?;
    let content: Option<String> = row.try_get(format!("{prefix}content").as_str())?;
    let is_deleted: bool = row.try_get(format!("{prefix}is_deleted").as_str())?;
    let created_at = row.try_get(format!("{prefix}created_at").as_str())?;
    let file_count: i32 = row.try_get(format!("{prefix}file_count").as_str())?;
    let has_voice: bool = row.try_get(format!("{prefix}has_voice").as_str())?;
    let has_poll: bool = row.try_get(format!("{prefix}has_poll").as_str())?;

    Ok(Some(MessagePreviewRecord {
        id: MessageId(id),
        kind: kind.into(),
        sender_id: sender_id.map(UserId),
        target_user_id: target_user_id.map(UserId),
        system_event_type: event_type.map(Into::into),
        content: if is_deleted { None } else { content },
        attachment: if is_deleted {
            AttachmentSummary::None
        } else {
            decode_attachment_summary(file_count, has_voice, has_poll)
        },
        is_deleted,
        created_at,
    }))
}
