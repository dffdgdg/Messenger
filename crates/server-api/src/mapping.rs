//! Mappers converting internal `server-app` records into versioned `protocol` wire DTOs.

use messenger_domain::enums::{
    CallEndReason, CallStatus, ChatRole, ChatType, MessageKind, SystemEventType, UserStatusType,
};
use messenger_protocol::call::{
    BoardElementDto, BoardElementKind, BoardOpDto, BoardPoint, BoardStrokeStyle,
    CallActivityAction, CallChatMessageDto, CallEndedDto, CallHistoryDirection, CallHistoryFilter,
    CallHistoryItemDto, CallJoinCredentialsDto, CallPresentationDto, CallPresentationKind,
    CallStateDto, IceServerDto,
};
use messenger_protocol::chat::{ChatCountsDto, ChatDto, ChatMemberDto};
use messenger_protocol::department::DepartmentDto;
use messenger_protocol::enums::{
    CallEndReason as ProtoCallEndReason, CallStatus as ProtoCallStatus, ChatRole as ProtoChatRole,
    ChatType as ProtoChatType, MessageKind as ProtoMessageKind,
    SystemEventType as ProtoSystemEventType, UiTheme as ProtoTheme,
    UserStatusType as ProtoStatusType,
};
use messenger_protocol::features::SearchResultsDto;
use messenger_protocol::ids::{
    ChatId as ProtoChatId, DepartmentId as ProtoDeptId, FileId as ProtoFileId,
    KanbanCardId as ProtoKanbanCardId, MessageId as ProtoMessageId, PollId as ProtoPollId,
    PollOptionId as ProtoPollOptionId, UserId as ProtoUserId,
};
use messenger_protocol::kanban::{
    KanbanBoardSettingsDto, KanbanCardDetailsDto, KanbanCardDto, KanbanChecklistItemDto,
    KanbanColumn, KanbanCommentDto, KanbanPriority,
};
use messenger_protocol::message::{
    MessageDto, MessageFileDto, MessagePageDto, MessagePreviewDto, MessageReactionDto, PollDto,
    PollOptionDto, PollVoterDto, PreviewAttachment, VoiceMessageDto,
};
use messenger_protocol::user::{UserRolesDto, UserSettingsDto, UserSummaryDto};
use messenger_protocol::ws::ServerEvent;
use messenger_server_app::ports::{
    AttachmentSummary, BoardElementKindRecord, BoardElementRecord, BoardOpRecord, BoardPointRecord,
    BoardStrokeStyleRecord, CallActivityActionRecord, CallChatMessageRecord, CallEndedRecord,
    CallHistoryDirectionRecord, CallHistoryFilterRecord, CallHistoryItemRecord,
    CallPresentationKindRecord, CallPresentationRecord, CallRoomCredentials, CallStateRecord,
    ChatCountsRecord, ChatMemberRecord, ChatSummaryRecord, DepartmentRecord,
    KanbanBoardSettingsRecord, KanbanCardDetailsRecord, KanbanCardRecord,
    KanbanChecklistItemRecord, KanbanColumnKind, KanbanCommentRecord, KanbanPriorityKind,
    MessagePageRecord, MessagePreviewRecord, MessageRecord, PollRecord, RealtimeEvent,
    SearchPageRecord, UserProfile, UserSettingsRecord,
};

pub const fn map_status(status: UserStatusType) -> ProtoStatusType {
    match status {
        UserStatusType::Online => ProtoStatusType::Online,
        UserStatusType::Away => ProtoStatusType::Away,
        UserStatusType::Busy => ProtoStatusType::Busy,
        UserStatusType::DoNotDisturb => ProtoStatusType::DoNotDisturb,
    }
}

pub const fn map_chat_type(chat_type: ChatType) -> ProtoChatType {
    match chat_type {
        ChatType::Direct => ProtoChatType::Direct,
        ChatType::Group => ProtoChatType::Group,
        ChatType::Department => ProtoChatType::Department,
        ChatType::DepartmentHeads => ProtoChatType::DepartmentHeads,
    }
}

pub const fn map_chat_type_from_proto(chat_type: ProtoChatType) -> ChatType {
    match chat_type {
        ProtoChatType::Direct => ChatType::Direct,
        ProtoChatType::Group => ChatType::Group,
        ProtoChatType::Department => ChatType::Department,
        ProtoChatType::DepartmentHeads => ChatType::DepartmentHeads,
    }
}

pub const fn map_chat_role(role: ChatRole) -> ProtoChatRole {
    match role {
        ChatRole::Member => ProtoChatRole::Member,
        ChatRole::Admin => ProtoChatRole::Admin,
        ChatRole::Owner => ProtoChatRole::Owner,
    }
}

pub const fn map_message_kind(kind: MessageKind) -> ProtoMessageKind {
    match kind {
        MessageKind::User => ProtoMessageKind::User,
        MessageKind::System => ProtoMessageKind::System,
    }
}

pub const fn map_system_event(ev: SystemEventType) -> ProtoSystemEventType {
    match ev {
        SystemEventType::ChatCreated => ProtoSystemEventType::ChatCreated,
        SystemEventType::MemberAdded => ProtoSystemEventType::MemberAdded,
        SystemEventType::MemberRemoved => ProtoSystemEventType::MemberRemoved,
        SystemEventType::MemberLeft => ProtoSystemEventType::MemberLeft,
        SystemEventType::RoleChanged => ProtoSystemEventType::RoleChanged,
        SystemEventType::CallStarted => ProtoSystemEventType::CallStarted,
        SystemEventType::CallEnded => ProtoSystemEventType::CallEnded,
        SystemEventType::MessagePinned => ProtoSystemEventType::MessagePinned,
        SystemEventType::MessageUnpinned => ProtoSystemEventType::MessageUnpinned,
        SystemEventType::ChatAvatarUpdated => ProtoSystemEventType::ChatAvatarUpdated,
    }
}

pub const fn map_attachment(att: AttachmentSummary) -> PreviewAttachment {
    match att {
        AttachmentSummary::None => PreviewAttachment::None,
        AttachmentSummary::Files { count } => PreviewAttachment::Files { count },
        AttachmentSummary::Voice => PreviewAttachment::Voice,
        AttachmentSummary::Poll => PreviewAttachment::Poll,
    }
}

pub fn to_user_summary(profile: UserProfile, is_online: bool) -> UserSummaryDto {
    UserSummaryDto {
        id: ProtoUserId(profile.id.get()),
        username: profile.username,
        surname: profile.surname,
        name: profile.name,
        midname: profile.midname,
        department_id: profile.department_id.map(|d| ProtoDeptId(d.get())),
        avatar_url: profile
            .avatar_key
            .map(|_| format!("/api/v1/users/{}/avatar", profile.id)),
        status_type: map_status(profile.status_type),
        status_expires_at: profile.status_expires_at,
        last_online_at: profile.last_online_at,
        is_online,
        is_banned: profile.is_banned,
        roles: UserRolesDto {
            is_admin: profile.roles.is_admin,
            is_department_head: profile.roles.is_department_head,
        },
    }
}

pub fn to_preview_dto(rec: MessagePreviewRecord) -> MessagePreviewDto {
    MessagePreviewDto {
        id: ProtoMessageId(rec.id.get()),
        kind: map_message_kind(rec.kind),
        sender_id: rec.sender_id.map(|id| ProtoUserId(id.get())),
        target_user_id: rec.target_user_id.map(|id| ProtoUserId(id.get())),
        system_event_type: rec.system_event_type.map(map_system_event),
        content: rec.content,
        attachment: map_attachment(rec.attachment),
        is_deleted: rec.is_deleted,
        created_at: rec.created_at,
    }
}

pub fn to_chat_dto(rec: ChatSummaryRecord) -> ChatDto {
    ChatDto {
        id: ProtoChatId(rec.id.get()),
        chat_type: map_chat_type(rec.chat_type),
        name: rec.name,
        avatar_url: rec
            .avatar_key
            .map(|_| format!("/api/v1/chats/{}/avatar", rec.id)),
        show_history_for_new_members: rec.show_history_for_new_members,
        created_at: rec.created_at,
        last_message: rec.last_message.map(to_preview_dto),
        unread_count: rec.unread_count,
        notifications_enabled: rec.notifications_enabled,
        my_role: map_chat_role(rec.my_role),
        peer_user_id: rec.peer_user_id.map(|id| ProtoUserId(id.get())),
        permissions: messenger_protocol::chat::ChatPermissionsDto {
            allow_members_send: rec.permissions.allow_members_send,
            allow_members_poll: rec.permissions.allow_members_poll,
            allow_members_pin: rec.permissions.allow_members_pin,
            allow_members_add: rec.permissions.allow_members_add,
        },
        is_saved_messages: rec.is_saved_messages,
    }
}

pub const fn to_chat_member_dto(rec: &ChatMemberRecord) -> ChatMemberDto {
    ChatMemberDto {
        user_id: ProtoUserId(rec.user_id.get()),
        role: map_chat_role(rec.role),
        joined_at: rec.joined_at,
        last_read_message_id: match rec.last_read_message_id {
            Some(id) => Some(ProtoMessageId(id.get())),
            None => None,
        },
        last_read_at: rec.last_read_at,
    }
}

pub const fn to_chat_counts_dto(rec: ChatCountsRecord) -> ChatCountsDto {
    ChatCountsDto {
        messages: rec.messages,
        files: rec.files,
        photos: rec.photos,
        polls: rec.polls,
        pinned: rec.pinned,
    }
}

pub fn to_message_dto(rec: MessageRecord) -> MessageDto {
    MessageDto {
        id: ProtoMessageId(rec.id.get()),
        chat_id: ProtoChatId(rec.chat_id.get()),
        kind: map_message_kind(rec.kind),
        sender_id: rec.sender_id.map(|id| ProtoUserId(id.get())),
        target_user_id: rec.target_user_id.map(|id| ProtoUserId(id.get())),
        system_event_type: rec.system_event_type.map(map_system_event),
        content: rec.content,
        reply_to: rec.reply_to.map(to_preview_dto),
        forwarded_from_id: rec.forwarded_from_id.map(|id| ProtoMessageId(id.get())),
        root_forwarded_from_id: rec
            .root_forwarded_from_id
            .map(|id| ProtoMessageId(id.get())),
        is_deleted: rec.is_deleted,
        created_at: rec.created_at,
        edited_at: rec.edited_at,
        pinned_at: rec.pinned_at,
        pinned_by_user_id: rec.pinned_by_user_id.map(|id| ProtoUserId(id.get())),
        is_silent: rec.is_silent,
        reply_count: rec.reply_count,
        files: rec
            .files
            .into_iter()
            .map(|f| MessageFileDto {
                id: ProtoFileId(f.id.get()),
                file_name: f.file_name,
                content_type: f.content_type,
                size_bytes: f.size_bytes,
                width: f.width,
                height: f.height,
                download_url: format!("/api/v1/files/{}", f.id),
                message_id: Some(ProtoMessageId(f.message_id.get())),
                created_at: f.created_at.or(Some(rec.created_at)),
            })
            .collect(),
        voice: rec.voice.map(|v| VoiceMessageDto {
            mime_type: v.mime_type,
            duration_ms: v.duration_ms,
            size_bytes: v.size_bytes,
            waveform: v.waveform,
            download_url: format!("/api/v1/voice/{}", v.message_id),
        }),
        poll: rec.poll.map(to_poll_dto),
        reactions: rec.reactions.iter().map(to_reaction_dto).collect(),
    }
}

pub fn to_message_page_dto(page: MessagePageRecord) -> MessagePageDto {
    MessagePageDto {
        items: page.items.into_iter().map(to_message_dto).collect(),
        has_older: page.has_older,
        has_newer: page.has_newer,
    }
}

pub fn to_reaction_dto(
    r: &messenger_server_app::ports::MessageReactionRecord,
) -> MessageReactionDto {
    MessageReactionDto {
        emoji: r.emoji.clone(),
        count: r.count,
        user_ids: r.user_ids.iter().map(|u| ProtoUserId(u.get())).collect(),
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "exhaustive 1:1 wire mapping over RealtimeEvent variants"
)]
pub fn to_server_event(event: &RealtimeEvent) -> ServerEvent {
    match event {
        RealtimeEvent::MessageCreated {
            message,
            client_nonce,
        } => ServerEvent::MessageCreated {
            message: Box::new(to_message_dto((**message).clone())),
            client_nonce: client_nonce.clone(),
        },
        RealtimeEvent::MessageUpdated { message } => ServerEvent::MessageUpdated {
            message: Box::new(to_message_dto((**message).clone())),
        },
        RealtimeEvent::MessageDeleted {
            chat_id,
            message_id,
        } => ServerEvent::MessageDeleted {
            chat_id: ProtoChatId(chat_id.get()),
            message_id: ProtoMessageId(message_id.get()),
        },
        RealtimeEvent::MessagePinned {
            chat_id,
            message_id,
            pinned_by_user_id,
            pinned_at,
        } => ServerEvent::MessagePinned {
            chat_id: ProtoChatId(chat_id.get()),
            message_id: ProtoMessageId(message_id.get()),
            pinned_by_user_id: ProtoUserId(pinned_by_user_id.get()),
            pinned_at: *pinned_at,
        },
        RealtimeEvent::MessageUnpinned {
            chat_id,
            message_id,
        } => ServerEvent::MessageUnpinned {
            chat_id: ProtoChatId(chat_id.get()),
            message_id: ProtoMessageId(message_id.get()),
        },
        RealtimeEvent::UserTyping {
            chat_id,
            user_id,
            is_typing,
        } => ServerEvent::UserTyping {
            chat_id: ProtoChatId(chat_id.get()),
            user_id: ProtoUserId(user_id.get()),
            is_typing: *is_typing,
        },
        RealtimeEvent::ReadPointerUpdated { receipt } => ServerEvent::ReadPointerUpdated {
            chat_id: ProtoChatId(receipt.chat_id.get()),
            user_id: ProtoUserId(receipt.user_id.get()),
            last_read_message_id: ProtoMessageId(receipt.last_read_message_id.get()),
            last_read_at: receipt.last_read_at,
        },
        RealtimeEvent::ChatRemoved { chat_id } => ServerEvent::ChatRemoved {
            chat_id: ProtoChatId(chat_id.get()),
        },
        RealtimeEvent::WorkspaceStateUpdated => ServerEvent::WorkspaceStateUpdated,
        RealtimeEvent::ChatPermissionsUpdated {
            chat_id,
            permissions,
        } => ServerEvent::ChatPermissionsUpdated {
            chat_id: ProtoChatId(chat_id.get()),
            permissions: messenger_protocol::chat::ChatPermissionsDto {
                allow_members_send: permissions.allow_members_send,
                allow_members_poll: permissions.allow_members_poll,
                allow_members_pin: permissions.allow_members_pin,
                allow_members_add: permissions.allow_members_add,
            },
        },
        RealtimeEvent::StatusChanged {
            user_id,
            status_type,
            status_expires_at,
        } => ServerEvent::StatusChanged {
            user_id: ProtoUserId(user_id.get()),
            status_type: map_status(*status_type),
            status_expires_at: *status_expires_at,
        },
        RealtimeEvent::PollUpdated {
            chat_id,
            message_id,
        } => ServerEvent::PollUpdated {
            chat_id: ProtoChatId(chat_id.get()),
            message_id: ProtoMessageId(message_id.get()),
            poll: None,
        },
        RealtimeEvent::MessageReactionsUpdated {
            chat_id,
            message_id,
            reactions,
        } => ServerEvent::MessageReactionsUpdated {
            chat_id: ProtoChatId(chat_id.get()),
            message_id: ProtoMessageId(message_id.get()),
            reactions: reactions.iter().map(to_reaction_dto).collect(),
        },
        RealtimeEvent::CallInvited { state } => ServerEvent::CallInvited {
            state: to_call_state_dto(state),
        },
        RealtimeEvent::CallStateUpdated { state } => ServerEvent::CallStateUpdated {
            state: to_call_state_dto(state),
        },
        RealtimeEvent::CallEnded { ended } => ServerEvent::CallEnded {
            ended: to_call_ended_dto(ended),
        },
        RealtimeEvent::CallChatMessage { message } => ServerEvent::CallChatMessage {
            message: to_call_chat_message_dto(message),
        },
        RealtimeEvent::CallParticipantState {
            call_id,
            user_id,
            is_muted,
            is_speaking,
        } => ServerEvent::CallParticipantState {
            call_id: *call_id,
            user_id: ProtoUserId(user_id.get()),
            is_muted: *is_muted,
            is_speaking: *is_speaking,
        },
        RealtimeEvent::CallBoardUpdated { call_id, op } => ServerEvent::CallBoardUpdated {
            call_id: *call_id,
            op: to_board_op_dto(op),
        },
        RealtimeEvent::CallBoardCursor {
            call_id,
            user_id,
            x,
            y,
        } => ServerEvent::CallBoardCursor {
            call_id: *call_id,
            user_id: ProtoUserId(user_id.get()),
            x: *x,
            y: *y,
        },
        RealtimeEvent::CallPresentationUpdated {
            call_id,
            presentation,
        } => ServerEvent::CallPresentationUpdated {
            call_id: *call_id,
            presentation: presentation.as_ref().map(to_call_presentation_dto),
        },
        RealtimeEvent::KanbanUpdated { department_id } => ServerEvent::KanbanUpdated {
            department_id: ProtoDeptId(department_id.get()),
        },
    }
}

pub fn map_call_presentation_kind_from_proto(
    kind: &CallPresentationKind,
) -> CallPresentationKindRecord {
    match kind {
        CallPresentationKind::Whiteboard => CallPresentationKindRecord::Whiteboard,
        CallPresentationKind::Kanban { department_id } => CallPresentationKindRecord::Kanban {
            department_id: messenger_domain::ids::DepartmentId(department_id.get()),
        },
        CallPresentationKind::Screen => CallPresentationKindRecord::Screen,
        CallPresentationKind::Timer {
            duration_secs,
            remaining_secs,
            running,
            updated_at_ms,
        } => CallPresentationKindRecord::Timer {
            duration_secs: *duration_secs,
            remaining_secs: *remaining_secs,
            running: *running,
            updated_at_ms: *updated_at_ms,
        },
        CallPresentationKind::Poker { topic, .. } => CallPresentationKindRecord::Poker {
            topic: topic.clone(),
            revealed: false,
            votes: std::collections::BTreeMap::new(),
        },
    }
}

pub fn map_call_activity_action_from_proto(action: CallActivityAction) -> CallActivityActionRecord {
    match action {
        CallActivityAction::TimerToggle => CallActivityActionRecord::TimerToggle,
        CallActivityAction::TimerReset { duration_secs } => {
            CallActivityActionRecord::TimerReset { duration_secs }
        }
        CallActivityAction::PokerVote { card } => CallActivityActionRecord::PokerVote { card },
        CallActivityAction::PokerReveal => CallActivityActionRecord::PokerReveal,
        CallActivityAction::PokerReset { topic } => CallActivityActionRecord::PokerReset { topic },
    }
}

pub fn to_call_presentation_dto(rec: &CallPresentationRecord) -> CallPresentationDto {
    CallPresentationDto {
        presenter_id: ProtoUserId(rec.presenter_id.get()),
        kind: match &rec.kind {
            CallPresentationKindRecord::Whiteboard => CallPresentationKind::Whiteboard,
            CallPresentationKindRecord::Kanban { department_id } => CallPresentationKind::Kanban {
                department_id: ProtoDeptId(department_id.get()),
            },
            CallPresentationKindRecord::Screen => CallPresentationKind::Screen,
            CallPresentationKindRecord::Timer {
                duration_secs,
                remaining_secs,
                running,
                updated_at_ms,
            } => CallPresentationKind::Timer {
                duration_secs: *duration_secs,
                remaining_secs: *remaining_secs,
                running: *running,
                updated_at_ms: *updated_at_ms,
            },
            CallPresentationKindRecord::Poker {
                topic,
                revealed,
                votes,
            } => CallPresentationKind::Poker {
                topic: topic.clone(),
                revealed: *revealed,
                voted_user_ids: votes.keys().map(|u| ProtoUserId(u.get())).collect(),
                revealed_votes: if *revealed {
                    votes
                        .iter()
                        .map(|(u, c)| (ProtoUserId(u.get()), c.clone()))
                        .collect()
                } else {
                    std::collections::BTreeMap::new()
                },
            },
        },
        started_at: rec.started_at,
        expires_at: rec.expires_at,
    }
}

pub fn to_board_element_dto(rec: &BoardElementRecord) -> BoardElementDto {
    let kind = match &rec.kind {
        BoardElementKindRecord::Stroke { points } => BoardElementKind::Stroke {
            points: points
                .iter()
                .map(|p| BoardPoint { x: p.x, y: p.y })
                .collect(),
        },
        BoardElementKindRecord::Line { start, end } => BoardElementKind::Line {
            start: BoardPoint {
                x: start.x,
                y: start.y,
            },
            end: BoardPoint { x: end.x, y: end.y },
        },
        BoardElementKindRecord::Arrow { start, end } => BoardElementKind::Arrow {
            start: BoardPoint {
                x: start.x,
                y: start.y,
            },
            end: BoardPoint { x: end.x, y: end.y },
        },
        BoardElementKindRecord::Rect {
            x,
            y,
            width,
            height,
            filled,
        } => BoardElementKind::Rect {
            x: *x,
            y: *y,
            width: *width,
            height: *height,
            filled: *filled,
        },
        BoardElementKindRecord::Diamond {
            x,
            y,
            width,
            height,
        } => BoardElementKind::Diamond {
            x: *x,
            y: *y,
            width: *width,
            height: *height,
        },
        BoardElementKindRecord::Ellipse {
            x,
            y,
            width,
            height,
            filled,
        } => BoardElementKind::Ellipse {
            x: *x,
            y: *y,
            width: *width,
            height: *height,
            filled: *filled,
        },
        BoardElementKindRecord::Text {
            x,
            y,
            text,
            font_size,
        } => BoardElementKind::Text {
            x: *x,
            y: *y,
            text: text.clone(),
            font_size: *font_size,
        },
    };
    BoardElementDto {
        id: rec.id,
        author_id: ProtoUserId(rec.author_id.get()),
        version: rec.version,
        color: rec.color.clone(),
        stroke_width: rec.stroke_width,
        fill_color: rec.fill_color.clone(),
        stroke_style: match rec.stroke_style {
            BoardStrokeStyleRecord::Solid => BoardStrokeStyle::Solid,
            BoardStrokeStyleRecord::Dashed => BoardStrokeStyle::Dashed,
            BoardStrokeStyleRecord::Dotted => BoardStrokeStyle::Dotted,
        },
        roughness: rec.roughness,
        rounded: rec.rounded,
        opacity: rec.opacity,
        z_index: rec.z_index,
        kind,
    }
}

pub fn to_board_op_dto(op: &BoardOpRecord) -> BoardOpDto {
    match op {
        BoardOpRecord::Upsert { element } => BoardOpDto::Upsert {
            element: to_board_element_dto(element),
        },
        BoardOpRecord::Delete { element_id } => BoardOpDto::Delete {
            element_id: *element_id,
        },
        BoardOpRecord::Clear => BoardOpDto::Clear,
    }
}

pub fn board_op_from_dto(op: BoardOpDto) -> BoardOpRecord {
    match op {
        BoardOpDto::Upsert { element } => {
            let kind = match element.kind {
                BoardElementKind::Stroke { points } => BoardElementKindRecord::Stroke {
                    points: points
                        .into_iter()
                        .map(|p| BoardPointRecord { x: p.x, y: p.y })
                        .collect(),
                },
                BoardElementKind::Line { start, end } => BoardElementKindRecord::Line {
                    start: BoardPointRecord {
                        x: start.x,
                        y: start.y,
                    },
                    end: BoardPointRecord { x: end.x, y: end.y },
                },
                BoardElementKind::Arrow { start, end } => BoardElementKindRecord::Arrow {
                    start: BoardPointRecord {
                        x: start.x,
                        y: start.y,
                    },
                    end: BoardPointRecord { x: end.x, y: end.y },
                },
                BoardElementKind::Rect {
                    x,
                    y,
                    width,
                    height,
                    filled,
                } => BoardElementKindRecord::Rect {
                    x,
                    y,
                    width,
                    height,
                    filled,
                },
                BoardElementKind::Diamond {
                    x,
                    y,
                    width,
                    height,
                } => BoardElementKindRecord::Diamond {
                    x,
                    y,
                    width,
                    height,
                },
                BoardElementKind::Ellipse {
                    x,
                    y,
                    width,
                    height,
                    filled,
                } => BoardElementKindRecord::Ellipse {
                    x,
                    y,
                    width,
                    height,
                    filled,
                },
                BoardElementKind::Text {
                    x,
                    y,
                    text,
                    font_size,
                } => BoardElementKindRecord::Text {
                    x,
                    y,
                    text,
                    font_size,
                },
            };
            BoardOpRecord::Upsert {
                element: BoardElementRecord {
                    id: element.id,
                    author_id: messenger_domain::ids::UserId(element.author_id.get()),
                    version: element.version,
                    color: element.color,
                    stroke_width: element.stroke_width,
                    fill_color: element.fill_color,
                    stroke_style: match element.stroke_style {
                        BoardStrokeStyle::Solid => BoardStrokeStyleRecord::Solid,
                        BoardStrokeStyle::Dashed => BoardStrokeStyleRecord::Dashed,
                        BoardStrokeStyle::Dotted => BoardStrokeStyleRecord::Dotted,
                    },
                    roughness: element.roughness,
                    rounded: element.rounded,
                    opacity: element.opacity,
                    z_index: element.z_index,
                    kind,
                },
            }
        }
        BoardOpDto::Delete { element_id } => BoardOpRecord::Delete { element_id },
        BoardOpDto::Clear => BoardOpRecord::Clear,
    }
}

pub const fn map_call_status(status: CallStatus) -> ProtoCallStatus {
    match status {
        CallStatus::Ringing => ProtoCallStatus::Ringing,
        CallStatus::Active => ProtoCallStatus::Active,
        CallStatus::Ended => ProtoCallStatus::Ended,
    }
}

pub const fn map_call_end_reason(reason: CallEndReason) -> ProtoCallEndReason {
    match reason {
        CallEndReason::Ended => ProtoCallEndReason::Ended,
        CallEndReason::Cancelled => ProtoCallEndReason::Cancelled,
        CallEndReason::Timeout => ProtoCallEndReason::Timeout,
        CallEndReason::Declined => ProtoCallEndReason::Declined,
    }
}

pub fn to_call_state_dto(rec: &CallStateRecord) -> CallStateDto {
    CallStateDto {
        call_id: rec.call_id,
        chat_id: ProtoChatId(rec.chat_id.get()),
        status: map_call_status(rec.status),
        initiator_id: ProtoUserId(rec.initiator_id.get()),
        started_at: rec.started_at,
        participant_ids: rec
            .participant_ids
            .iter()
            .map(|id| ProtoUserId(id.get()))
            .collect(),
        muted_user_ids: rec
            .muted_user_ids
            .iter()
            .map(|id| ProtoUserId(id.get()))
            .collect(),
    }
}

pub fn to_call_chat_message_dto(rec: &CallChatMessageRecord) -> CallChatMessageDto {
    CallChatMessageDto {
        id: rec.id,
        call_id: rec.call_id,
        sender_id: ProtoUserId(rec.sender_id.get()),
        content: rec.content.clone(),
        created_at: rec.created_at,
    }
}

pub const fn map_call_history_filter(filter: CallHistoryFilter) -> CallHistoryFilterRecord {
    match filter {
        CallHistoryFilter::All => CallHistoryFilterRecord::All,
        CallHistoryFilter::Missed => CallHistoryFilterRecord::Missed,
        CallHistoryFilter::Incoming => CallHistoryFilterRecord::Incoming,
        CallHistoryFilter::Outgoing => CallHistoryFilterRecord::Outgoing,
    }
}

pub fn to_call_history_item_dto(rec: CallHistoryItemRecord) -> CallHistoryItemDto {
    let direction = match rec.direction {
        CallHistoryDirectionRecord::Incoming => CallHistoryDirection::Incoming,
        CallHistoryDirectionRecord::Outgoing => CallHistoryDirection::Outgoing,
        CallHistoryDirectionRecord::Missed => CallHistoryDirection::Missed,
    };
    CallHistoryItemDto {
        call_id: rec.call_id,
        chat_id: ProtoChatId(rec.chat_id.get()),
        initiator_id: rec.initiator_id.map(|id| ProtoUserId(id.get())),
        started_at: rec.started_at,
        answered_at: rec.answered_at,
        ended_at: rec.ended_at,
        duration_seconds: rec.duration_seconds,
        direction,
        is_active: rec.is_active,
        joined_user_ids: rec
            .joined_user_ids
            .into_iter()
            .map(|id| ProtoUserId(id.get()))
            .collect(),
    }
}

pub const fn to_call_ended_dto(rec: &CallEndedRecord) -> CallEndedDto {
    CallEndedDto {
        call_id: rec.call_id,
        chat_id: ProtoChatId(rec.chat_id.get()),
        reason: map_call_end_reason(rec.reason),
        ended_at: rec.ended_at,
    }
}

pub fn to_call_credentials_dto(
    call_id: uuid::Uuid,
    creds: CallRoomCredentials,
) -> CallJoinCredentialsDto {
    let ttl_i64 = i64::try_from(creds.ttl_seconds).unwrap_or(900);
    CallJoinCredentialsDto {
        call_id,
        room_name: creds.room_name,
        sfu_url: creds.sfu_url,
        access_token: creds.access_token,
        expires_at: chrono::Utc::now() + chrono::TimeDelta::seconds(ttl_i64),
        ice_servers: creds
            .ice_servers
            .into_iter()
            .map(|s| IceServerDto {
                urls: s.urls,
                username: s.username,
                credential: s.credential,
            })
            .collect(),
    }
}

pub const fn map_status_from_proto(status: ProtoStatusType) -> UserStatusType {
    match status {
        ProtoStatusType::Online => UserStatusType::Online,
        ProtoStatusType::Away => UserStatusType::Away,
        ProtoStatusType::Busy => UserStatusType::Busy,
        ProtoStatusType::DoNotDisturb => UserStatusType::DoNotDisturb,
    }
}

pub fn to_settings_dto(rec: &UserSettingsRecord) -> UserSettingsDto {
    let theme = match rec.theme.as_str() {
        "light" => ProtoTheme::Light,
        "dark" => ProtoTheme::Dark,
        "colored" => ProtoTheme::Colored,
        _ => ProtoTheme::System,
    };
    UserSettingsDto {
        theme,
        notifications_enabled: rec.notifications_enabled,
    }
}

pub const fn theme_to_str(theme: ProtoTheme) -> &'static str {
    match theme {
        ProtoTheme::Light => "light",
        ProtoTheme::Dark => "dark",
        ProtoTheme::System => "system",
        ProtoTheme::Colored => "colored",
    }
}

pub fn to_search_results_dto(page: SearchPageRecord) -> SearchResultsDto {
    SearchResultsDto {
        items: page.items.into_iter().map(to_message_dto).collect(),
        has_older: page.has_older,
        next_before_id: page.next_before_id.map(|id| ProtoMessageId(id.get())),
    }
}

pub fn to_poll_dto(poll: PollRecord) -> PollDto {
    PollDto {
        id: ProtoPollId(poll.id.get()),
        is_anonymous: poll.is_anonymous,
        allows_multiple_answers: poll.allows_multiple_answers,
        closes_at: poll.closes_at,
        total_votes: poll.total_votes,
        options: poll
            .options
            .into_iter()
            .map(|o| PollOptionDto {
                id: ProtoPollOptionId(o.id.get()),
                text: o.text,
                position: o.position,
                votes_count: o.votes_count,
                voter_ids: o
                    .voter_ids
                    .into_iter()
                    .map(|u| ProtoUserId(u.get()))
                    .collect(),
                votes: o
                    .votes
                    .into_iter()
                    .map(|v| PollVoterDto {
                        user_id: ProtoUserId(v.user_id.get()),
                        voted_at: v.voted_at,
                    })
                    .collect(),
            })
            .collect(),
        my_option_ids: poll
            .my_option_ids
            .into_iter()
            .map(|id| ProtoPollOptionId(id.get()))
            .collect(),
    }
}

pub fn to_department_dto(dept: DepartmentRecord) -> DepartmentDto {
    DepartmentDto {
        id: ProtoDeptId(dept.id.get()),
        name: dept.name,
        parent_department_id: dept.parent_department_id.map(|d| ProtoDeptId(d.get())),
        chat_id: dept.chat_id.map(|c| ProtoChatId(c.get())),
        head_id: dept.head_id.map(|u| ProtoUserId(u.get())),
        is_admin_department: dept.is_admin_department,
    }
}

pub const fn map_kanban_column(col: KanbanColumnKind) -> KanbanColumn {
    match col {
        KanbanColumnKind::Todo => KanbanColumn::Todo,
        KanbanColumnKind::InProgress => KanbanColumn::InProgress,
        KanbanColumnKind::Review => KanbanColumn::Review,
        KanbanColumnKind::Done => KanbanColumn::Done,
    }
}

pub const fn map_kanban_column_from_proto(col: KanbanColumn) -> KanbanColumnKind {
    match col {
        KanbanColumn::Todo => KanbanColumnKind::Todo,
        KanbanColumn::InProgress => KanbanColumnKind::InProgress,
        KanbanColumn::Review => KanbanColumnKind::Review,
        KanbanColumn::Done => KanbanColumnKind::Done,
    }
}

pub const fn map_kanban_priority(p: KanbanPriorityKind) -> KanbanPriority {
    match p {
        KanbanPriorityKind::Low => KanbanPriority::Low,
        KanbanPriorityKind::Medium => KanbanPriority::Medium,
        KanbanPriorityKind::High => KanbanPriority::High,
        KanbanPriorityKind::Urgent => KanbanPriority::Urgent,
    }
}

pub const fn map_kanban_priority_from_proto(p: KanbanPriority) -> KanbanPriorityKind {
    match p {
        KanbanPriority::Low => KanbanPriorityKind::Low,
        KanbanPriority::Medium => KanbanPriorityKind::Medium,
        KanbanPriority::High => KanbanPriorityKind::High,
        KanbanPriority::Urgent => KanbanPriorityKind::Urgent,
    }
}

pub fn to_kanban_card_dto(rec: KanbanCardRecord) -> KanbanCardDto {
    KanbanCardDto {
        id: ProtoKanbanCardId(rec.id.get()),
        department_id: ProtoDeptId(rec.department_id.get()),
        title: rec.title,
        description: rec.description,
        column: map_kanban_column(rec.column),
        priority: map_kanban_priority(rec.priority),
        position: rec.position,
        assignee_id: rec.assignee_id.map(|u| ProtoUserId(u.get())),
        created_by_id: rec.created_by_id.map(|u| ProtoUserId(u.get())),
        due_date: rec.due_date,
        labels: rec.labels,
        is_archived: rec.is_archived,
        archived_at: rec.archived_at,
        source_message_id: rec.source_message_id.map(|m| ProtoMessageId(m.get())),
        checklist_done: rec.checklist_done,
        checklist_total: rec.checklist_total,
        comments_count: rec.comments_count,
        created_at: rec.created_at,
        updated_at: rec.updated_at,
    }
}

pub const fn to_kanban_settings_dto(rec: &KanbanBoardSettingsRecord) -> KanbanBoardSettingsDto {
    KanbanBoardSettingsDto {
        department_id: ProtoDeptId(rec.department_id.get()),
        wip_todo: rec.wip_todo,
        wip_in_progress: rec.wip_in_progress,
        wip_review: rec.wip_review,
        wip_done: rec.wip_done,
        allow_members_create: rec.allow_members_create,
        allow_members_edit_others: rec.allow_members_edit_others,
        allow_members_move_to_done: rec.allow_members_move_to_done,
        allow_members_delete_own: rec.allow_members_delete_own,
        require_due_date: rec.require_due_date,
    }
}

pub fn to_kanban_checklist_dto(rec: KanbanChecklistItemRecord) -> KanbanChecklistItemDto {
    KanbanChecklistItemDto {
        id: rec.id,
        card_id: ProtoKanbanCardId(rec.card_id.get()),
        text: rec.text,
        is_done: rec.is_done,
        position: rec.position,
    }
}

pub fn to_kanban_comment_dto(rec: KanbanCommentRecord) -> KanbanCommentDto {
    KanbanCommentDto {
        id: rec.id,
        card_id: ProtoKanbanCardId(rec.card_id.get()),
        author_id: rec.author_id.map(|u| ProtoUserId(u.get())),
        body: rec.body,
        created_at: rec.created_at,
    }
}

pub fn to_kanban_details_dto(rec: KanbanCardDetailsRecord) -> KanbanCardDetailsDto {
    KanbanCardDetailsDto {
        card: to_kanban_card_dto(rec.card),
        checklist: rec
            .checklist
            .into_iter()
            .map(to_kanban_checklist_dto)
            .collect(),
        comments: rec
            .comments
            .into_iter()
            .map(to_kanban_comment_dto)
            .collect(),
    }
}
