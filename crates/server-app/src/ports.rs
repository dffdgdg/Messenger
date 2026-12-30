//! Abstract infrastructure ports implemented in `messenger-server-infra`.
//!
//! Note: transactional boundaries live inside repository methods rather than leaking
//! `sqlx::Transaction` or ORM types into the application layer.

use std::future::Future;

use chrono::{DateTime, NaiveDate, Utc};
use messenger_domain::enums::{
    CallEndReason, CallStatus, ChatRole, ChatType, MessageKind, SystemEventType, UserStatusType,
};
use messenger_domain::error::DomainResult;
use messenger_domain::ids::{
    ChatId, DepartmentId, DirectPair, FileId, KanbanCardId, MessageId, PollId, PollOptionId, UserId,
};
use uuid::Uuid;

/// Effective global capabilities computed server-side from DB state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UserRoles {
    pub is_admin: bool,
    pub is_department_head: bool,
}

/// Authenticated user projection returned across auth and profile use-cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserProfile {
    pub id: UserId,
    pub username: String,
    pub surname: Option<String>,
    pub name: Option<String>,
    pub midname: Option<String>,
    pub department_id: Option<DepartmentId>,
    pub avatar_key: Option<String>,
    pub status_type: UserStatusType,
    pub status_expires_at: Option<DateTime<Utc>>,
    pub last_online_at: Option<DateTime<Utc>>,
    pub is_banned: bool,
    pub role_version: i32,
    pub roles: UserRoles,
}

/// User record including password hash (used strictly inside authentication).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserAuthRecord {
    pub profile: UserProfile,
    pub password_hash: String,
}

/// Claims encoded inside short-lived access JWTs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessTokenClaims {
    pub user_id: UserId,
    pub jwt_id: Uuid,
    pub role_version: i32,
    pub roles: UserRoles,
    pub issued_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// Newly minted refresh token data to persist atomically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRefreshToken {
    pub token_hash: [u8; 32],
    pub jwt_id: Uuid,
    pub family_id: Uuid,
    pub expires_at: DateTime<Utc>,
}

/// Result of atomic refresh-token rotation inside a PostgreSQL transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshRotationOutcome {
    Rotated {
        profile: UserProfile,
        family_id: Uuid,
    },
    ReuseDetected,
    UserBanned,
    InvalidOrExpired,
}

/// Single-use WebSocket upgrade ticket returned to authenticated clients.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsTicket {
    pub ticket: String,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentSummary {
    None,
    Files { count: u32 },
    Voice,
    Poll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessagePreviewRecord {
    pub id: MessageId,
    pub kind: MessageKind,
    pub sender_id: Option<UserId>,
    pub target_user_id: Option<UserId>,
    pub system_event_type: Option<SystemEventType>,
    pub content: Option<String>,
    pub attachment: AttachmentSummary,
    pub is_deleted: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "four independent per-chat member permission flags"
)]
pub struct ChatPermissionsRecord {
    pub allow_members_send: bool,
    pub allow_members_poll: bool,
    pub allow_members_pin: bool,
    pub allow_members_add: bool,
}

impl Default for ChatPermissionsRecord {
    fn default() -> Self {
        Self {
            allow_members_send: true,
            allow_members_poll: true,
            allow_members_pin: false,
            allow_members_add: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatPermissionsPatch {
    pub allow_members_send: Option<bool>,
    pub allow_members_poll: Option<bool>,
    pub allow_members_pin: Option<bool>,
    pub allow_members_add: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSummaryRecord {
    pub id: ChatId,
    pub chat_type: ChatType,
    pub name: Option<String>,
    pub avatar_key: Option<String>,
    pub show_history_for_new_members: bool,
    pub created_at: DateTime<Utc>,
    pub last_message: Option<MessagePreviewRecord>,
    pub unread_count: u64,
    pub notifications_enabled: bool,
    pub my_role: ChatRole,
    pub peer_user_id: Option<UserId>,
    pub permissions: ChatPermissionsRecord,
    pub is_saved_messages: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMemberAccess {
    pub chat_id: ChatId,
    pub chat_type: ChatType,
    pub show_history_for_new_members: bool,
    pub my_role: ChatRole,
    pub joined_at: DateTime<Utc>,
    pub permissions: ChatPermissionsRecord,
    pub is_saved_messages: bool,
}

impl ChatMemberAccess {
    /// Returns the history visibility cutoff timestamp when history hiding is enabled.
    pub const fn history_cutoff(&self) -> Option<DateTime<Utc>> {
        if self.show_history_for_new_members {
            None
        } else {
            Some(self.joined_at)
        }
    }

    pub const fn can_send(&self) -> bool {
        matches!(self.chat_type, ChatType::Direct)
            || self.permissions.allow_members_send
            || matches!(self.my_role, ChatRole::Admin | ChatRole::Owner)
    }

    pub const fn can_poll(&self) -> bool {
        matches!(self.chat_type, ChatType::Direct)
            || self.permissions.allow_members_poll
            || matches!(self.my_role, ChatRole::Admin | ChatRole::Owner)
    }

    pub const fn can_pin(&self) -> bool {
        self.permissions.allow_members_pin
            || matches!(self.my_role, ChatRole::Admin | ChatRole::Owner)
    }

    pub const fn can_add_member(&self) -> bool {
        !matches!(self.chat_type, ChatType::Direct)
            && (self.permissions.allow_members_add
                || matches!(self.my_role, ChatRole::Admin | ChatRole::Owner))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMemberRecord {
    pub user_id: UserId,
    pub role: ChatRole,
    pub joined_at: DateTime<Utc>,
    pub last_read_message_id: Option<MessageId>,
    pub last_read_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatCountsRecord {
    pub messages: u64,
    pub files: u64,
    pub photos: u64,
    pub polls: u64,
    pub pinned: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageFileRecord {
    pub id: FileId,
    pub message_id: MessageId,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageReactionRecord {
    pub emoji: String,
    pub count: u64,
    pub user_ids: Vec<UserId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageRecord {
    pub id: MessageId,
    pub chat_id: ChatId,
    pub kind: MessageKind,
    pub sender_id: Option<UserId>,
    pub target_user_id: Option<UserId>,
    pub system_event_type: Option<SystemEventType>,
    pub content: Option<String>,
    pub reply_to: Option<MessagePreviewRecord>,
    pub forwarded_from_id: Option<MessageId>,
    pub root_forwarded_from_id: Option<MessageId>,
    pub is_deleted: bool,
    pub created_at: DateTime<Utc>,
    pub edited_at: Option<DateTime<Utc>>,
    pub pinned_at: Option<DateTime<Utc>>,
    pub pinned_by_user_id: Option<UserId>,
    pub is_silent: bool,
    pub reply_count: u32,
    pub files: Vec<MessageFileRecord>,
    pub voice: Option<VoiceMessageRecord>,
    pub poll: Option<PollRecord>,
    pub reactions: Vec<MessageReactionRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceMessageRecord {
    pub message_id: MessageId,
    pub mime_type: String,
    pub duration_ms: u32,
    pub size_bytes: u64,
    pub waveform: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceDownloadRecord {
    pub message_id: MessageId,
    pub storage_key: String,
    pub mime_type: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVoiceMessage {
    pub chat_id: ChatId,
    pub sender_id: UserId,
    pub storage_key: String,
    pub mime_type: String,
    pub duration_ms: u32,
    pub size_bytes: u64,
    pub waveform: Vec<u8>,
    pub reply_to_message_id: Option<MessageId>,
}

pub trait VoiceRepository: Send + Sync {
    fn create_voice_message(
        &self,
        voice: &NewVoiceMessage,
    ) -> impl Future<Output = DomainResult<MessageRecord>> + Send;

    fn get_voice_for_viewer(
        &self,
        message_id: MessageId,
        viewer_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<VoiceDownloadRecord>>> + Send;

    fn list_chat_voices(
        &self,
        chat_id: ChatId,
        cutoff: Option<DateTime<Utc>>,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> impl Future<Output = DomainResult<Vec<MessageRecord>>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessagePageRecord {
    pub items: Vec<MessageRecord>,
    pub has_older: bool,
    pub has_newer: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryQuery {
    Latest { limit: u32 },
    Before { before_id: MessageId, limit: u32 },
    After { after_id: MessageId, limit: u32 },
    Around { anchor_id: MessageId, limit: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUserMessage {
    pub chat_id: ChatId,
    pub sender_id: UserId,
    pub content: Option<String>,
    pub reply_to_message_id: Option<MessageId>,
    pub forwarded_from_id: Option<MessageId>,
    pub is_silent: bool,
    pub upload_token_hashes: Vec<[u8; 32]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingUploadRecord {
    pub token_hash: [u8; 32],
    pub user_id: UserId,
    pub chat_id: ChatId,
    pub storage_key: String,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: u64,
    pub sha256: [u8; 32],
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDownloadRecord {
    pub id: FileId,
    pub storage_key: String,
    pub file_name: String,
    pub content_type: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingUsage {
    pub user_bytes: u64,
    pub global_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletionOutboxItem {
    pub id: i64,
    pub storage_key: String,
    pub attempts: i32,
}

pub trait FileRepository: Send + Sync {
    fn get_pending_usage(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<PendingUsage>> + Send;

    fn insert_pending_upload(
        &self,
        upload: &PendingUploadRecord,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn get_file_for_viewer(
        &self,
        file_id: FileId,
        viewer_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<FileDownloadRecord>>> + Send;

    /// Atomically updates `users.avatar_key` and queues the previous key in `file_deletion_outbox`.
    fn swap_user_avatar(
        &self,
        user_id: UserId,
        new_key: Option<&str>,
    ) -> impl Future<Output = DomainResult<bool>> + Send;

    fn get_user_avatar_key(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<String>>> + Send;

    /// Moves expired `pending_uploads` storage keys into `file_deletion_outbox` atomically.
    fn reap_expired_pending_uploads(&self) -> impl Future<Output = DomainResult<u64>> + Send;

    fn claim_due_deletions(
        &self,
        limit: u32,
    ) -> impl Future<Output = DomainResult<Vec<DeletionOutboxItem>>> + Send;

    fn complete_deletion(&self, id: i64) -> impl Future<Output = DomainResult<()>> + Send;

    fn retry_deletion(
        &self,
        id: i64,
        attempts: i32,
    ) -> impl Future<Output = DomainResult<()>> + Send;
}

pub trait ImageProcessor: Send + Sync {
    /// Decodes, validates dimensions/memory limits, resizes, and encodes an avatar as WebP.
    fn process_avatar_to_webp(
        &self,
        bytes: Vec<u8>,
    ) -> impl Future<Output = DomainResult<Vec<u8>>> + Send;

    /// Reads `(width, height)` header metadata safely without allocating a full pixel buffer.
    fn read_image_dimensions(
        &self,
        path: std::path::PathBuf,
    ) -> impl Future<Output = Option<(u32, u32)>> + Send;

    /// Generates a bounded WebP thumbnail (max edge `max_px`) from a stored image file.
    fn make_thumbnail_webp(
        &self,
        path: std::path::PathBuf,
        max_px: u32,
    ) -> impl Future<Output = DomainResult<Vec<u8>>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadReceiptRecord {
    pub chat_id: ChatId,
    pub user_id: UserId,
    pub last_read_message_id: MessageId,
    pub last_read_at: DateTime<Utc>,
    pub unread_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMutationResult {
    pub chat_id: ChatId,
    pub system_message: Option<MessageRecord>,
    pub member_ids: Vec<UserId>,
}

/// Domain-level realtime events dispatched by `server-api` onto Redis Pub/Sub.
#[derive(Debug, Clone, PartialEq)]
pub enum RealtimeEvent {
    MessageCreated {
        message: Box<MessageRecord>,
        client_nonce: Option<String>,
    },
    MessageUpdated {
        message: Box<MessageRecord>,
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
        reactions: Vec<MessageReactionRecord>,
    },
    UserTyping {
        chat_id: ChatId,
        user_id: UserId,
        is_typing: bool,
    },
    ReadPointerUpdated {
        receipt: ReadReceiptRecord,
    },
    ChatRemoved {
        chat_id: ChatId,
    },
    WorkspaceStateUpdated,
    ChatPermissionsUpdated {
        chat_id: ChatId,
        permissions: ChatPermissionsRecord,
    },
    StatusChanged {
        user_id: UserId,
        status_type: UserStatusType,
        status_expires_at: Option<DateTime<Utc>>,
    },
    PollUpdated {
        chat_id: ChatId,
        message_id: MessageId,
    },
    CallInvited {
        state: CallStateRecord,
    },
    CallStateUpdated {
        state: CallStateRecord,
    },
    CallEnded {
        ended: CallEndedRecord,
    },
    CallChatMessage {
        message: CallChatMessageRecord,
    },
    CallParticipantState {
        call_id: Uuid,
        user_id: UserId,
        is_muted: bool,
        is_speaking: bool,
    },
    CallBoardUpdated {
        call_id: Uuid,
        op: BoardOpRecord,
    },
    CallBoardCursor {
        call_id: Uuid,
        user_id: UserId,
        x: f32,
        y: f32,
    },
    CallPresentationUpdated {
        call_id: Uuid,
        presentation: Option<CallPresentationRecord>,
    },
    KanbanUpdated {
        department_id: DepartmentId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSettingsRecord {
    pub theme: String,
    pub notifications_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPageRecord {
    pub items: Vec<MessageRecord>,
    pub has_older: bool,
    pub next_before_id: Option<MessageId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollVoterRecord {
    pub user_id: UserId,
    pub voted_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollOptionRecord {
    pub id: PollOptionId,
    pub text: String,
    pub position: u32,
    pub votes_count: u64,
    pub voter_ids: Vec<UserId>,
    pub votes: Vec<PollVoterRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PollRecord {
    pub id: PollId,
    pub is_anonymous: bool,
    pub allows_multiple_answers: bool,
    pub closes_at: Option<DateTime<Utc>>,
    pub total_votes: u64,
    pub options: Vec<PollOptionRecord>,
    pub my_option_ids: Vec<PollOptionId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepartmentRecord {
    pub id: DepartmentId,
    pub name: String,
    pub parent_department_id: Option<DepartmentId>,
    pub chat_id: Option<ChatId>,
    pub head_id: Option<UserId>,
    pub is_admin_department: bool,
}

pub trait UserDirectoryRepository: Send + Sync {
    fn list_users(
        &self,
        limit: u32,
        after_id: Option<UserId>,
    ) -> impl Future<Output = DomainResult<Vec<UserProfile>>> + Send;

    fn get_user(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<UserProfile>>> + Send;

    fn update_profile(
        &self,
        user_id: UserId,
        surname: Option<&str>,
        name: Option<&str>,
        midname: Option<&str>,
    ) -> impl Future<Output = DomainResult<UserProfile>> + Send;

    fn update_status(
        &self,
        user_id: UserId,
        status_type: UserStatusType,
        expires_at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = DomainResult<UserProfile>> + Send;

    fn get_settings(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<UserSettingsRecord>> + Send;

    fn upsert_settings(
        &self,
        user_id: UserId,
        settings: &UserSettingsRecord,
    ) -> impl Future<Output = DomainResult<UserSettingsRecord>> + Send;

    fn list_shared_chat_peer_ids(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Vec<UserId>>> + Send;

    /// Resets expired statuses to `online` under a non-blocking Postgres advisory lock.
    fn expire_statuses(&self) -> impl Future<Output = DomainResult<Vec<UserId>>> + Send;
}

#[derive(Debug, Clone, Default)]
pub struct SearchFilterParams {
    pub sender_id: Option<UserId>,
    pub chat_id: Option<ChatId>,
    pub group_only: bool,
    pub date_from: Option<DateTime<Utc>>,
    pub date_to: Option<DateTime<Utc>>,
    pub content_type: SearchContentKind,
    pub sort_asc: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchContentKind {
    #[default]
    Any,
    Text,
    Files,
    Voice,
    Polls,
}

impl SearchFilterParams {
    pub const fn has_active_filter(&self) -> bool {
        self.sender_id.is_some()
            || self.chat_id.is_some()
            || self.date_from.is_some()
            || self.date_to.is_some()
            || !matches!(self.content_type, SearchContentKind::Any)
    }
}

pub trait SearchRepository: Send + Sync {
    #[expect(
        clippy::too_many_arguments,
        reason = "in-chat search requires viewer_id to load per-viewer poll votes alongside history cutoff and filters"
    )]
    fn search_in_chat(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        query: &str,
        filters: &SearchFilterParams,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> impl Future<Output = DomainResult<SearchPageRecord>> + Send;

    fn search_global(
        &self,
        user_id: UserId,
        query: &str,
        filters: &SearchFilterParams,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> impl Future<Output = DomainResult<SearchPageRecord>> + Send;
}

pub trait PollRepository: Send + Sync {
    #[expect(
        clippy::too_many_arguments,
        reason = "poll creation parameters mirror validated domain inputs"
    )]
    fn create_poll(
        &self,
        chat_id: ChatId,
        sender_id: UserId,
        question: &str,
        options: &[String],
        is_anonymous: bool,
        allows_multiple_answers: bool,
        closes_at: Option<DateTime<Utc>>,
    ) -> impl Future<Output = DomainResult<(MessageId, PollRecord)>> + Send;

    fn get_poll_location(
        &self,
        poll_id: PollId,
    ) -> impl Future<Output = DomainResult<Option<(ChatId, MessageId)>>> + Send;

    fn get_poll(
        &self,
        poll_id: PollId,
        viewer_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<PollRecord>>> + Send;

    fn vote_atomic(
        &self,
        poll_id: PollId,
        voter_id: UserId,
        option_ids: &[PollOptionId],
    ) -> impl Future<Output = DomainResult<PollRecord>> + Send;

    fn retract_vote_atomic(
        &self,
        poll_id: PollId,
        voter_id: UserId,
    ) -> impl Future<Output = DomainResult<PollRecord>> + Send;

    fn close_poll(
        &self,
        poll_id: PollId,
        actor_id: UserId,
    ) -> impl Future<Output = DomainResult<PollRecord>> + Send;
}

pub trait DepartmentRepository: Send + Sync {
    fn list_all(&self) -> impl Future<Output = DomainResult<Vec<DepartmentRecord>>> + Send;

    fn get(
        &self,
        id: DepartmentId,
    ) -> impl Future<Output = DomainResult<Option<DepartmentRecord>>> + Send;

    fn create(
        &self,
        creator_id: UserId,
        name: &str,
        parent_department_id: Option<DepartmentId>,
        head_id: Option<UserId>,
    ) -> impl Future<Output = DomainResult<DepartmentRecord>> + Send;

    fn update(
        &self,
        id: DepartmentId,
        name: Option<&str>,
        parent_department_id: Option<Option<DepartmentId>>,
        head_id: Option<Option<UserId>>,
    ) -> impl Future<Output = DomainResult<DepartmentRecord>> + Send;

    fn assign_user(
        &self,
        dept_id: DepartmentId,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn remove_user(
        &self,
        dept_id: DepartmentId,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn delete(&self, dept_id: DepartmentId) -> impl Future<Output = DomainResult<()>> + Send;
}

/// Transactional auth persistence port.
pub trait AuthRepository: Send + Sync {
    fn find_user_for_login(
        &self,
        username: &str,
    ) -> impl Future<Output = DomainResult<Option<UserAuthRecord>>> + Send;

    fn find_user_profile(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<UserProfile>>> + Send;

    fn create_session_token(
        &self,
        user_id: UserId,
        token: &NewRefreshToken,
        max_active_sessions: usize,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn rotate_refresh_token(
        &self,
        old_token_hash: [u8; 32],
        new_jwt_id: Uuid,
        new_token_hash: [u8; 32],
        new_expires_at: DateTime<Utc>,
    ) -> impl Future<Output = DomainResult<RefreshRotationOutcome>> + Send;

    fn revoke_family_by_hash(
        &self,
        token_hash: [u8; 32],
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn update_password_and_revoke_all(
        &self,
        user_id: UserId,
        new_password_hash: &str,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn find_family_id_by_hash(
        &self,
        user_id: UserId,
        token_hash: [u8; 32],
    ) -> impl Future<Output = DomainResult<Option<Uuid>>> + Send;

    fn list_active_sessions(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Vec<ActiveSessionRecord>>> + Send;

    fn revoke_other_sessions(
        &self,
        user_id: UserId,
        keep_family_id: Uuid,
    ) -> impl Future<Output = DomainResult<u64>> + Send;

    fn revoke_session_family(
        &self,
        user_id: UserId,
        family_id: Uuid,
    ) -> impl Future<Output = DomainResult<bool>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSessionRecord {
    pub family_id: Uuid,
    pub created_at: DateTime<Utc>,
    pub last_active_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUserRecord {
    pub username: String,
    pub password_hash: String,
    pub surname: Option<String>,
    pub name: Option<String>,
    pub midname: Option<String>,
    pub department_id: Option<DepartmentId>,
    pub is_admin: bool,
}

pub trait AdminUserRepository: Send + Sync {
    fn create_user(
        &self,
        new_user: &NewUserRecord,
    ) -> impl Future<Output = DomainResult<UserProfile>> + Send;

    fn set_banned_and_revoke(
        &self,
        user_id: UserId,
        is_banned: bool,
    ) -> impl Future<Output = DomainResult<UserProfile>> + Send;

    fn set_admin_and_bump_role(
        &self,
        user_id: UserId,
        is_admin: bool,
    ) -> impl Future<Output = DomainResult<UserProfile>> + Send;

    fn update_user(
        &self,
        user_id: UserId,
        surname: Option<&str>,
        name: Option<&str>,
        midname: Option<&str>,
        department_id: Option<Option<DepartmentId>>,
    ) -> impl Future<Output = DomainResult<UserProfile>> + Send;
}

/// Transactional chat persistence port (uses single `LATERAL JOIN` query for chat lists).
pub trait ChatRepository: Send + Sync {
    fn list_user_chats(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Vec<ChatSummaryRecord>>> + Send;

    fn get_chat_for_user(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<ChatSummaryRecord>>> + Send;

    fn get_member_access(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<ChatMemberAccess>>> + Send;

    /// Returns existing 1:1 chat if present, otherwise creates chat + `contact_pairs` atomically.
    fn get_or_create_direct_chat(
        &self,
        creator_id: UserId,
        pair: DirectPair,
    ) -> impl Future<Output = DomainResult<(ChatId, bool)>> + Send;

    fn get_or_create_saved_chat(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<ChatId>> + Send;

    fn create_group_chat(
        &self,
        creator_id: UserId,
        name: &str,
        member_ids: &[UserId],
        show_history_for_new_members: bool,
    ) -> impl Future<Output = DomainResult<ChatMutationResult>> + Send;

    fn list_members(
        &self,
        chat_id: ChatId,
    ) -> impl Future<Output = DomainResult<Vec<ChatMemberRecord>>> + Send;

    fn list_member_ids(
        &self,
        chat_id: ChatId,
    ) -> impl Future<Output = DomainResult<Vec<UserId>>> + Send;

    fn add_member(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        target_user_id: UserId,
    ) -> impl Future<Output = DomainResult<ChatMutationResult>> + Send;

    fn remove_member(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        target_user_id: UserId,
        is_self_leave: bool,
    ) -> impl Future<Output = DomainResult<ChatMutationResult>> + Send;

    fn update_chat(
        &self,
        chat_id: ChatId,
        name: Option<&str>,
        show_history_for_new_members: Option<bool>,
        permissions: ChatPermissionsPatch,
    ) -> impl Future<Output = DomainResult<bool>> + Send;

    fn set_notifications_enabled(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        enabled: bool,
    ) -> impl Future<Output = DomainResult<bool>> + Send;

    fn set_member_role(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        target_user_id: UserId,
        role: ChatRole,
    ) -> impl Future<Output = DomainResult<Option<ChatMutationResult>>> + Send;

    fn swap_chat_avatar(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        new_key: Option<&str>,
    ) -> impl Future<Output = DomainResult<Option<ChatMutationResult>>> + Send;

    fn get_chat_avatar_key(
        &self,
        chat_id: ChatId,
    ) -> impl Future<Output = DomainResult<Option<String>>> + Send;

    fn append_system_event(
        &self,
        chat_id: ChatId,
        actor_id: UserId,
        event: SystemEventType,
    ) -> impl Future<Output = DomainResult<ChatMutationResult>> + Send;

    fn delete_group_chat(
        &self,
        chat_id: ChatId,
    ) -> impl Future<Output = DomainResult<Vec<UserId>>> + Send;
}

/// Transactional message persistence port (keyset pagination, single-query forward resolution).
pub trait MessageRepository: Send + Sync {
    fn send_user_message(
        &self,
        msg: &NewUserMessage,
    ) -> impl Future<Output = DomainResult<MessageRecord>> + Send;

    fn find_message_chat_and_sender(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
    ) -> impl Future<Output = DomainResult<Option<(Option<UserId>, bool)>>> + Send;

    fn list_messages(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        query: HistoryQuery,
    ) -> impl Future<Output = DomainResult<MessagePageRecord>> + Send;

    fn edit_message(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        content: &str,
    ) -> impl Future<Output = DomainResult<Option<MessageRecord>>> + Send;

    fn soft_delete_message(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
    ) -> impl Future<Output = DomainResult<bool>> + Send;

    fn set_pinned(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        actor_id: UserId,
        pinned: bool,
    ) -> impl Future<Output = DomainResult<Option<DateTime<Utc>>>> + Send;

    fn toggle_reaction(
        &self,
        chat_id: ChatId,
        message_id: MessageId,
        user_id: UserId,
        emoji: &str,
    ) -> impl Future<Output = DomainResult<Option<Vec<MessageReactionRecord>>>> + Send;

    fn list_thread(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        root_id: MessageId,
        limit: u32,
    ) -> impl Future<Output = DomainResult<Option<(MessageRecord, Vec<MessageRecord>)>>> + Send;

    fn mark_read(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        last_read_message_id: MessageId,
        cutoff: Option<DateTime<Utc>>,
    ) -> impl Future<Output = DomainResult<Option<ReadReceiptRecord>>> + Send;

    fn get_chat_counts(
        &self,
        chat_id: ChatId,
        cutoff: Option<DateTime<Utc>>,
    ) -> impl Future<Output = DomainResult<ChatCountsRecord>> + Send;

    fn list_pinned_messages(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
    ) -> impl Future<Output = DomainResult<Vec<MessageRecord>>> + Send;

    fn list_chat_files(
        &self,
        chat_id: ChatId,
        cutoff: Option<DateTime<Utc>>,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> impl Future<Output = DomainResult<Vec<MessageFileRecord>>> + Send;

    fn list_chat_polls(
        &self,
        chat_id: ChatId,
        viewer_id: UserId,
        cutoff: Option<DateTime<Utc>>,
        before_id: Option<MessageId>,
        limit: u32,
    ) -> impl Future<Output = DomainResult<Vec<MessageRecord>>> + Send;
}

/// Publishes realtime domain events to specific users (no global O(N^2) broadcast).
pub trait RealtimePublisher: Send + Sync {
    fn publish_to_users(
        &self,
        recipients: &[UserId],
        event: &RealtimeEvent,
    ) -> impl Future<Output = DomainResult<()>> + Send;
}

/// Async password hashing port (implementations must offload CPU work off the async executor).
pub trait PasswordHasher: Send + Sync {
    fn hash_password(&self, plain: String) -> impl Future<Output = DomainResult<String>> + Send;

    fn verify_password(
        &self,
        plain: String,
        hash: String,
    ) -> impl Future<Output = DomainResult<bool>> + Send;

    fn verify_dummy(&self, plain: String) -> impl Future<Output = DomainResult<()>> + Send;
}

/// JWT and CSPRNG refresh-token port.
pub trait TokenIssuer: Send + Sync {
    fn issue_access_token(
        &self,
        user_id: UserId,
        role_version: i32,
        roles: UserRoles,
    ) -> DomainResult<(String, Uuid, DateTime<Utc>)>;

    fn verify_access_token(&self, token: &str) -> DomainResult<AccessTokenClaims>;

    fn generate_refresh_token(&self) -> (String, [u8; 32]);

    fn hash_token(&self, raw_token: &str) -> [u8; 32];
}

/// Single-use ticket storage for authenticating `/ws/v1` upgrades without JWT in URL logs.
pub trait WsTicketStore: Send + Sync {
    fn issue_ticket(
        &self,
        user_id: UserId,
        ttl_seconds: u64,
    ) -> impl Future<Output = DomainResult<WsTicket>> + Send;

    fn consume_ticket(
        &self,
        raw_ticket: &str,
    ) -> impl Future<Output = DomainResult<Option<UserId>>> + Send;
}

/// Pub/sub-ready presence store supporting multi-tab connections and horizontal scaling.
pub trait PresenceStore: Send + Sync {
    fn mark_connected(
        &self,
        user_id: UserId,
        connection_id: &str,
    ) -> impl Future<Output = DomainResult<bool>> + Send;

    fn mark_disconnected(
        &self,
        user_id: UserId,
        connection_id: &str,
    ) -> impl Future<Output = DomainResult<bool>> + Send;

    fn is_online(&self, user_id: UserId) -> impl Future<Output = DomainResult<bool>> + Send;

    fn touch_connection(
        &self,
        user_id: UserId,
        connection_id: &str,
    ) -> impl Future<Output = DomainResult<()>> + Send;
}

/// Checks chat membership without leaking DB details into application logic.
pub trait MembershipReader: Send + Sync {
    fn is_member(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<bool>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IceServerRecord {
    pub urls: Vec<String>,
    pub username: Option<String>,
    pub credential: Option<String>,
}

/// Issued credentials for joining a large SFU call room (e.g., `LiveKit`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallRoomCredentials {
    pub room_name: String,
    pub sfu_url: String,
    pub access_token: String,
    pub ttl_seconds: u64,
    pub ice_servers: Vec<IceServerRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallStateRecord {
    pub call_id: Uuid,
    pub chat_id: ChatId,
    pub room_name: String,
    pub status: CallStatus,
    pub initiator_id: UserId,
    pub started_at: DateTime<Utc>,
    pub participant_ids: Vec<UserId>,
    pub muted_user_ids: Vec<UserId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallChatMessageRecord {
    pub id: Uuid,
    pub call_id: Uuid,
    pub sender_id: UserId,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardPointRecord {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BoardStrokeStyleRecord {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BoardElementKindRecord {
    Stroke {
        points: Vec<BoardPointRecord>,
    },
    Line {
        start: BoardPointRecord,
        end: BoardPointRecord,
    },
    Arrow {
        start: BoardPointRecord,
        end: BoardPointRecord,
    },
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        filled: bool,
    },
    Diamond {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    },
    Ellipse {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        filled: bool,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        font_size: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct BoardElementRecord {
    pub id: Uuid,
    pub author_id: UserId,
    pub version: u32,
    pub color: String,
    pub stroke_width: f32,
    pub fill_color: Option<String>,
    pub stroke_style: BoardStrokeStyleRecord,
    pub roughness: u8,
    pub rounded: bool,
    pub opacity: f32,
    pub z_index: i32,
    pub kind: BoardElementKindRecord,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BoardOpRecord {
    Upsert { element: BoardElementRecord },
    Delete { element_id: Uuid },
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallEndedRecord {
    pub call_id: Uuid,
    pub chat_id: ChatId,
    pub reason: CallEndReason,
    pub ended_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallHistoryDirectionRecord {
    Incoming,
    Outgoing,
    Missed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CallHistoryFilterRecord {
    #[default]
    All,
    Missed,
    Incoming,
    Outgoing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallHistoryItemRecord {
    pub call_id: Uuid,
    pub chat_id: ChatId,
    pub initiator_id: Option<UserId>,
    pub started_at: DateTime<Utc>,
    pub answered_at: Option<DateTime<Utc>>,
    pub ended_at: Option<DateTime<Utc>>,
    pub duration_seconds: u32,
    pub direction: CallHistoryDirectionRecord,
    pub is_active: bool,
    pub joined_user_ids: Vec<UserId>,
}

/// Persistent call history storage enforcing chat membership and join-time visibility.
pub trait CallHistoryRepository: Send + Sync {
    fn record_started(
        &self,
        call_id: Uuid,
        chat_id: ChatId,
        initiator_id: UserId,
        started_at: DateTime<Utc>,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn record_joined(
        &self,
        call_id: Uuid,
        user_id: UserId,
        joined_at: DateTime<Utc>,
        is_initiator: bool,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn record_ended(
        &self,
        call_id: Uuid,
        ended_at: DateTime<Utc>,
        reason: CallEndReason,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn list_for_user(
        &self,
        user_id: UserId,
        filter: CallHistoryFilterRecord,
        limit: u32,
        before: Option<DateTime<Utc>>,
    ) -> impl Future<Output = DomainResult<Vec<CallHistoryItemRecord>>> + Send;
}

/// Multi-replica call state persistence backed by Redis with TTL cleanup.
pub trait CallStateStore: Send + Sync {
    fn get_active_for_chat(
        &self,
        chat_id: ChatId,
    ) -> impl Future<Output = DomainResult<Option<CallStateRecord>>> + Send;

    fn get_by_id(
        &self,
        call_id: Uuid,
    ) -> impl Future<Output = DomainResult<Option<CallStateRecord>>> + Send;

    fn save_active(
        &self,
        state: &CallStateRecord,
        ttl_seconds: u64,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn delete_active(
        &self,
        call_id: Uuid,
        chat_id: ChatId,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn append_chat_message(
        &self,
        msg: &CallChatMessageRecord,
        ttl_seconds: u64,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn list_chat_messages(
        &self,
        call_id: Uuid,
    ) -> impl Future<Output = DomainResult<Vec<CallChatMessageRecord>>> + Send;

    fn list_board_elements(
        &self,
        call_id: Uuid,
    ) -> impl Future<Output = DomainResult<Vec<BoardElementRecord>>> + Send;

    fn apply_board_op(
        &self,
        call_id: Uuid,
        op: &BoardOpRecord,
        max_elements: usize,
        ttl_seconds: u64,
    ) -> impl Future<Output = DomainResult<bool>> + Send;

    fn get_presentation(
        &self,
        call_id: Uuid,
    ) -> impl Future<Output = DomainResult<Option<CallPresentationRecord>>> + Send;

    fn set_presentation(
        &self,
        call_id: Uuid,
        presentation: Option<&CallPresentationRecord>,
        ttl_seconds: u64,
    ) -> impl Future<Output = DomainResult<()>> + Send;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallPresentationKindRecord {
    Whiteboard,
    Kanban {
        department_id: DepartmentId,
    },
    Screen,
    Timer {
        duration_secs: u32,
        remaining_secs: u32,
        running: bool,
        updated_at_ms: i64,
    },
    Poker {
        topic: String,
        revealed: bool,
        votes: std::collections::BTreeMap<UserId, String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallPresentationRecord {
    pub presenter_id: UserId,
    pub kind: CallPresentationKindRecord,
    pub started_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallActivityActionRecord {
    TimerToggle,
    TimerReset { duration_secs: u32 },
    PokerVote { card: String },
    PokerReveal,
    PokerReset { topic: String },
}

/// Abstracts SFU media orchestration so `server-api` never handles raw RTP/UDP audio.
pub trait CallMediaProvider: Send + Sync {
    fn ensure_room(&self, room_name: &str) -> impl Future<Output = DomainResult<()>> + Send;

    fn issue_join_credentials(
        &self,
        room_name: &str,
        user_id: UserId,
        display_name: &str,
        can_publish: bool,
    ) -> impl Future<Output = DomainResult<CallRoomCredentials>> + Send;

    fn remove_participant(
        &self,
        room_name: &str,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<()>> + Send;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KanbanColumnKind {
    Todo,
    InProgress,
    Review,
    Done,
}

impl KanbanColumnKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Done => "done",
        }
    }

    #[must_use]
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "todo" => Some(Self::Todo),
            "in_progress" => Some(Self::InProgress),
            "review" => Some(Self::Review),
            "done" => Some(Self::Done),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KanbanPriorityKind {
    Low,
    Medium,
    High,
    Urgent,
}

impl KanbanPriorityKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }

    #[must_use]
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "low" => Some(Self::Low),
            "medium" => Some(Self::Medium),
            "high" => Some(Self::High),
            "urgent" => Some(Self::Urgent),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanbanCardRecord {
    pub id: KanbanCardId,
    pub department_id: DepartmentId,
    pub title: String,
    pub description: String,
    pub column: KanbanColumnKind,
    pub priority: KanbanPriorityKind,
    pub position: i32,
    pub assignee_id: Option<UserId>,
    pub created_by_id: Option<UserId>,
    pub due_date: Option<NaiveDate>,
    pub labels: Vec<String>,
    pub is_archived: bool,
    pub archived_at: Option<DateTime<Utc>>,
    pub source_message_id: Option<MessageId>,
    pub checklist_done: u32,
    pub checklist_total: u32,
    pub comments_count: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewKanbanCard {
    pub department_id: DepartmentId,
    pub title: String,
    pub description: String,
    pub column: KanbanColumnKind,
    pub priority: KanbanPriorityKind,
    pub assignee_id: Option<UserId>,
    pub created_by_id: UserId,
    pub due_date: Option<NaiveDate>,
    pub labels: Vec<String>,
    pub source_message_id: Option<MessageId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateKanbanCardPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<KanbanPriorityKind>,
    pub assignee_id: Option<Option<UserId>>,
    pub due_date: Option<Option<NaiveDate>>,
    pub labels: Option<Vec<String>>,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "five independent per-department Kanban permission/policy flags"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanbanBoardSettingsRecord {
    pub department_id: DepartmentId,
    pub wip_todo: Option<i32>,
    pub wip_in_progress: Option<i32>,
    pub wip_review: Option<i32>,
    pub wip_done: Option<i32>,
    pub allow_members_create: bool,
    pub allow_members_edit_others: bool,
    pub allow_members_move_to_done: bool,
    pub allow_members_delete_own: bool,
    pub require_due_date: bool,
}

impl KanbanBoardSettingsRecord {
    #[must_use]
    pub const fn default_for(department_id: DepartmentId) -> Self {
        Self {
            department_id,
            wip_todo: None,
            wip_in_progress: None,
            wip_review: None,
            wip_done: None,
            allow_members_create: true,
            allow_members_edit_others: true,
            allow_members_move_to_done: true,
            allow_members_delete_own: true,
            require_due_date: false,
        }
    }

    #[must_use]
    pub const fn wip_limit(&self, col: KanbanColumnKind) -> Option<i32> {
        match col {
            KanbanColumnKind::Todo => self.wip_todo,
            KanbanColumnKind::InProgress => self.wip_in_progress,
            KanbanColumnKind::Review => self.wip_review,
            KanbanColumnKind::Done => self.wip_done,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanbanChecklistItemRecord {
    pub id: i64,
    pub card_id: KanbanCardId,
    pub text: String,
    pub is_done: bool,
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanbanCommentRecord {
    pub id: i64,
    pub card_id: KanbanCardId,
    pub author_id: Option<UserId>,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KanbanCardDetailsRecord {
    pub card: KanbanCardRecord,
    pub checklist: Vec<KanbanChecklistItemRecord>,
    pub comments: Vec<KanbanCommentRecord>,
}

/// Persistent per-department Kanban board storage with atomic column ordering.
pub trait KanbanRepository: Send + Sync {
    fn list_by_department(
        &self,
        department_id: DepartmentId,
        include_archived: bool,
    ) -> impl Future<Output = DomainResult<Vec<KanbanCardRecord>>> + Send;

    fn get(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
    ) -> impl Future<Output = DomainResult<Option<KanbanCardRecord>>> + Send;

    fn count_active_in_column(
        &self,
        department_id: DepartmentId,
        column: KanbanColumnKind,
    ) -> impl Future<Output = DomainResult<i64>> + Send;

    fn create(
        &self,
        card: &NewKanbanCard,
    ) -> impl Future<Output = DomainResult<KanbanCardRecord>> + Send;

    fn update(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
        patch: &UpdateKanbanCardPatch,
    ) -> impl Future<Output = DomainResult<KanbanCardRecord>> + Send;

    fn move_card(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
        column: KanbanColumnKind,
        position: i32,
    ) -> impl Future<Output = DomainResult<KanbanCardRecord>> + Send;

    fn set_archived(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
        archived: bool,
    ) -> impl Future<Output = DomainResult<KanbanCardRecord>> + Send;

    fn delete(
        &self,
        department_id: DepartmentId,
        card_id: KanbanCardId,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn get_settings(
        &self,
        department_id: DepartmentId,
    ) -> impl Future<Output = DomainResult<KanbanBoardSettingsRecord>> + Send;

    fn upsert_settings(
        &self,
        settings: &KanbanBoardSettingsRecord,
    ) -> impl Future<Output = DomainResult<KanbanBoardSettingsRecord>> + Send;

    fn list_checklist(
        &self,
        card_id: KanbanCardId,
    ) -> impl Future<Output = DomainResult<Vec<KanbanChecklistItemRecord>>> + Send;

    fn add_checklist_item(
        &self,
        card_id: KanbanCardId,
        text: &str,
    ) -> impl Future<Output = DomainResult<KanbanChecklistItemRecord>> + Send;

    fn update_checklist_item(
        &self,
        card_id: KanbanCardId,
        item_id: i64,
        text: Option<&str>,
        is_done: Option<bool>,
    ) -> impl Future<Output = DomainResult<KanbanChecklistItemRecord>> + Send;

    fn delete_checklist_item(
        &self,
        card_id: KanbanCardId,
        item_id: i64,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn list_comments(
        &self,
        card_id: KanbanCardId,
    ) -> impl Future<Output = DomainResult<Vec<KanbanCommentRecord>>> + Send;

    fn add_comment(
        &self,
        card_id: KanbanCardId,
        author_id: UserId,
        body: &str,
    ) -> impl Future<Output = DomainResult<KanbanCommentRecord>> + Send;

    fn get_comment(
        &self,
        card_id: KanbanCardId,
        comment_id: i64,
    ) -> impl Future<Output = DomainResult<Option<KanbanCommentRecord>>> + Send;

    fn delete_comment(
        &self,
        card_id: KanbanCardId,
        comment_id: i64,
    ) -> impl Future<Output = DomainResult<()>> + Send;

    fn user_department_id(
        &self,
        user_id: UserId,
    ) -> impl Future<Output = DomainResult<Option<DepartmentId>>> + Send;

    fn list_watcher_ids(
        &self,
        department_id: DepartmentId,
    ) -> impl Future<Output = DomainResult<Vec<UserId>>> + Send;
}
