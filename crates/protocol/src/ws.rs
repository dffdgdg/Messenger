use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::call::{
    BoardOpDto, CallChatMessageDto, CallEndedDto, CallPresentationDto, CallStateDto,
};
use crate::chat::ChatDto;
use crate::enums::UserStatusType;
use crate::ids::{ChatId, DepartmentId, MessageId, UserId};
use crate::message::{MessageDto, MessageReactionDto, PollDto};
use crate::user::UserRolesDto;

/// Events sent from client to server over `/ws/v1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientEvent {
    Hello {
        protocol_version: u16,
    },
    Ping {
        nonce: u64,
    },
    Typing {
        chat_id: ChatId,
        is_typing: bool,
    },
    MarkRead {
        chat_id: ChatId,
        last_read_message_id: MessageId,
    },
    CallMediaState {
        call_id: uuid::Uuid,
        is_muted: bool,
        is_speaking: bool,
    },
    CallBoardCursor {
        call_id: uuid::Uuid,
        x: f32,
        y: f32,
    },
}

/// Events sent from server to client over `/ws/v1`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerEvent {
    Hello {
        protocol_version: u16,
        user_id: UserId,
        server_time: DateTime<Utc>,
    },
    Pong {
        nonce: u64,
    },
    Error {
        code: String,
        message: String,
    },
    MessageCreated {
        message: Box<MessageDto>,
        client_nonce: Option<String>,
    },
    MessageUpdated {
        message: Box<MessageDto>,
    },
    MessageDeleted {
        chat_id: ChatId,
        message_id: MessageId,
    },
    MessagePinned {
        chat_id: ChatId,
        message_id: MessageId,
        pinned_by_user_id: UserId,
        pinned_at: DateTime<Utc>,
    },
    MessageUnpinned {
        chat_id: ChatId,
        message_id: MessageId,
    },
    MessageReactionsUpdated {
        chat_id: ChatId,
        message_id: MessageId,
        reactions: Vec<MessageReactionDto>,
    },
    UserTyping {
        chat_id: ChatId,
        user_id: UserId,
        is_typing: bool,
    },
    ReadPointerUpdated {
        chat_id: ChatId,
        user_id: UserId,
        last_read_message_id: MessageId,
        last_read_at: DateTime<Utc>,
    },
    UnreadCountUpdated {
        chat_id: ChatId,
        unread_count: u64,
    },
    PresenceChanged {
        user_id: UserId,
        is_online: bool,
        last_online_at: Option<DateTime<Utc>>,
    },
    StatusChanged {
        user_id: UserId,
        status_type: UserStatusType,
        status_expires_at: Option<DateTime<Utc>>,
    },
    PollUpdated {
        chat_id: ChatId,
        message_id: MessageId,
        /// Optional per-user poll payload; omitted in shared broadcasts so private votes never leak.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        poll: Option<PollDto>,
    },
    ChatUpdated {
        chat: Box<ChatDto>,
    },
    ChatPermissionsUpdated {
        chat_id: ChatId,
        permissions: crate::chat::ChatPermissionsDto,
    },
    ChatRemoved {
        chat_id: ChatId,
    },
    WorkspaceStateUpdated,
    UserRolesChanged {
        user_id: UserId,
        roles: UserRolesDto,
    },
    CallInvited {
        state: CallStateDto,
    },
    CallStateUpdated {
        state: CallStateDto,
    },
    CallEnded {
        ended: CallEndedDto,
    },
    CallChatMessage {
        message: CallChatMessageDto,
    },
    CallParticipantState {
        call_id: uuid::Uuid,
        user_id: UserId,
        is_muted: bool,
        is_speaking: bool,
    },
    CallBoardUpdated {
        call_id: uuid::Uuid,
        op: BoardOpDto,
    },
    CallBoardCursor {
        call_id: uuid::Uuid,
        user_id: UserId,
        x: f32,
        y: f32,
    },
    CallPresentationUpdated {
        call_id: uuid::Uuid,
        presentation: Option<CallPresentationDto>,
    },
    KanbanUpdated {
        department_id: DepartmentId,
    },
}

#[cfg(test)]
mod tests {
    use chrono::Utc;

    use super::*;
    use crate::enums::ChatType;

    #[test]
    fn client_event_uses_snake_case_tag() -> Result<(), serde_json::Error> {
        let event = ClientEvent::MarkRead {
            chat_id: ChatId(42),
            last_read_message_id: MessageId(1001),
        };
        let json = serde_json::to_string(&event)?;
        assert_eq!(
            json,
            r#"{"type":"mark_read","chat_id":42,"last_read_message_id":1001}"#
        );
        let decoded: ClientEvent = serde_json::from_str(&json)?;
        assert_eq!(decoded, event);
        Ok(())
    }

    #[test]
    fn enums_serialize_as_snake_case() -> Result<(), serde_json::Error> {
        let raw = serde_json::to_string(&ChatType::DepartmentHeads)?;
        assert_eq!(raw, r#""department_heads""#);
        Ok(())
    }

    #[test]
    fn server_hello_roundtrip() -> Result<(), serde_json::Error> {
        let now = Utc::now();
        let event = ServerEvent::Hello {
            protocol_version: crate::PROTOCOL_VERSION,
            user_id: UserId(7),
            server_time: now,
        };
        let json = serde_json::to_string(&event)?;
        assert!(json.contains(r#""type":"hello""#));
        let decoded: ServerEvent = serde_json::from_str(&json)?;
        assert_eq!(decoded, event);
        Ok(())
    }
}
