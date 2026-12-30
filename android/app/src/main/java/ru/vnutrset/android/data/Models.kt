package ru.vnutrset.android.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json

val AppJson = Json {
    ignoreUnknownKeys = true
    encodeDefaults = true
    explicitNulls = false
}

@Serializable
data class LoginRequest(
    val username: String,
    val password: String,
)

@Serializable
data class UserRolesDto(
    @SerialName("is_admin") val isAdmin: Boolean = false,
    @SerialName("is_department_head") val isDepartmentHead: Boolean = false,
)

@Serializable
data class UserSummaryDto(
    val id: Long,
    val username: String,
    val surname: String? = null,
    val name: String? = null,
    val midname: String? = null,
    @SerialName("department_id") val departmentId: Long? = null,
    @SerialName("avatar_url") val avatarUrl: String? = null,
    @SerialName("status_type") val statusType: String = "online",
    @SerialName("is_online") val isOnline: Boolean = false,
    @SerialName("is_banned") val isBanned: Boolean = false,
    val roles: UserRolesDto = UserRolesDto(),
) {
    fun displayName(): String {
        val parts = listOfNotNull(surname, name).map { it.trim() }.filter { it.isNotEmpty() }
        return if (parts.isNotEmpty()) parts.joinToString(" ") else "@$username"
    }

    fun initials(): String {
        val s = surname?.trim()?.firstOrNull()
        val n = name?.trim()?.firstOrNull()
        return when {
            s != null && n != null -> "$s$n".uppercase()
            s != null -> s.uppercase()
            n != null -> n.uppercase()
            else -> username.take(2).uppercase()
        }
    }
}

@Serializable
data class AuthTokenResponse(
    @SerialName("access_token") val accessToken: String,
    @SerialName("expires_at") val expiresAt: String,
    val user: UserSummaryDto,
)

@Serializable
data class WsTicketResponse(
    val ticket: String,
    @SerialName("expires_at") val expiresAt: String,
)

@Serializable
data class MessagePreviewDto(
    val id: Long,
    val kind: String = "text",
    @SerialName("sender_id") val senderId: Long? = null,
    val content: String? = null,
    @SerialName("is_deleted") val isDeleted: Boolean = false,
    @SerialName("created_at") val createdAt: String = "",
)

@Serializable
data class MessageFileDto(
    val id: Long,
    @SerialName("file_name") val fileName: String,
    @SerialName("content_type") val contentType: String,
    @SerialName("size_bytes") val sizeBytes: Long,
    val width: Int? = null,
    val height: Int? = null,
    @SerialName("download_url") val downloadUrl: String,
) {
    val isImage: Boolean get() = contentType.startsWith("image/")
}

@Serializable
data class VoiceMessageDto(
    @SerialName("mime_type") val mimeType: String,
    @SerialName("duration_ms") val durationMs: Int,
    @SerialName("size_bytes") val sizeBytes: Long,
    val waveform: List<Int> = emptyList(),
    @SerialName("download_url") val downloadUrl: String,
)

@Serializable
data class MessageReactionDto(
    val emoji: String,
    val count: Long,
    @SerialName("user_ids") val userIds: List<Long> = emptyList(),
)

@Serializable
data class PollOptionDto(
    val id: Long,
    val text: String,
    val position: Int = 0,
    @SerialName("votes_count") val votesCount: Long = 0,
)

@Serializable
data class PollDto(
    val id: Long,
    @SerialName("is_anonymous") val isAnonymous: Boolean = false,
    @SerialName("allows_multiple_answers") val allowsMultipleAnswers: Boolean = false,
    @SerialName("closes_at") val closesAt: String? = null,
    @SerialName("total_votes") val totalVotes: Long = 0,
    val options: List<PollOptionDto> = emptyList(),
    @SerialName("my_option_ids") val myOptionIds: List<Long> = emptyList(),
)

@Serializable
data class VotePollRequest(
    @SerialName("option_ids") val optionIds: List<Long>,
)

@Serializable
data class SetStatusRequest(
    @SerialName("status_type") val statusType: String,
    @SerialName("expires_at") val expiresAt: String? = null,
)

@Serializable
data class GlobalSearchHitDto(
    @SerialName("chat_id") val chatId: Long,
    val message: MessageDto,
)

@Serializable
data class GlobalSearchResultsDto(
    val items: List<GlobalSearchHitDto> = emptyList(),
    @SerialName("has_older") val hasOlder: Boolean = false,
)

@Serializable
data class MessageDto(
    val id: Long,
    @SerialName("chat_id") val chatId: Long,
    val kind: String = "text",
    @SerialName("sender_id") val senderId: Long? = null,
    val content: String? = null,
    @SerialName("reply_to") val replyTo: MessagePreviewDto? = null,
    @SerialName("reply_count") val replyCount: Int = 0,
    @SerialName("is_deleted") val isDeleted: Boolean = false,
    @SerialName("created_at") val createdAt: String = "",
    @SerialName("edited_at") val editedAt: String? = null,
    @SerialName("pinned_at") val pinnedAt: String? = null,
    val files: List<MessageFileDto> = emptyList(),
    val voice: VoiceMessageDto? = null,
    val poll: PollDto? = null,
    val reactions: List<MessageReactionDto> = emptyList(),
)

@Serializable
data class MessagePageDto(
    val items: List<MessageDto> = emptyList(),
    @SerialName("has_older") val hasOlder: Boolean = false,
    @SerialName("has_newer") val hasNewer: Boolean = false,
)

@Serializable
data class ThreadDto(
    val root: MessageDto,
    val replies: List<MessageDto> = emptyList(),
)

@Serializable
data class ScheduledMessageDto(
    val id: Long,
    @SerialName("chat_id") val chatId: Long,
    val content: String,
    @SerialName("reply_to_message_id") val replyToMessageId: Long? = null,
    @SerialName("is_silent") val isSilent: Boolean = false,
    @SerialName("scheduled_for") val scheduledFor: String = "",
    @SerialName("created_at") val createdAt: String = "",
)

@Serializable
data class CreateScheduledMessageRequest(
    val content: String,
    @SerialName("reply_to_message_id") val replyToMessageId: Long? = null,
    @SerialName("is_silent") val isSilent: Boolean = false,
    @SerialName("scheduled_for") val scheduledFor: String,
)

@Serializable
data class KanbanCardDto(
    val id: Long,
    @SerialName("department_id") val departmentId: Long,
    val title: String,
    val description: String = "",
    val column: String = "todo",
    val priority: String = "medium",
    val position: Int = 0,
    @SerialName("assignee_id") val assigneeId: Long? = null,
    @SerialName("due_date") val dueDate: String? = null,
    val labels: List<String> = emptyList(),
)

@Serializable
data class KanbanChecklistItemDto(
    val id: Long,
    @SerialName("card_id") val cardId: Long,
    val text: String,
    @SerialName("is_done") val isDone: Boolean = false,
    val position: Int = 0,
)

@Serializable
data class KanbanCommentDto(
    val id: Long,
    @SerialName("card_id") val cardId: Long,
    @SerialName("author_id") val authorId: Long? = null,
    val body: String,
    @SerialName("created_at") val createdAt: String = "",
)

@Serializable
data class KanbanCardDetailsDto(
    val card: KanbanCardDto,
    val checklist: List<KanbanChecklistItemDto> = emptyList(),
    val comments: List<KanbanCommentDto> = emptyList(),
)

@Serializable
data class MoveKanbanCardRequest(
    val column: String,
    val position: Int = 0,
)

@Serializable
data class UpdateChecklistItemRequest(
    @SerialName("is_done") val isDone: Boolean,
)

@Serializable
data class CreateChecklistItemRequest(
    val text: String,
)

@Serializable
data class ArchiveKanbanCardRequest(
    val archived: Boolean = true,
)

@Serializable
data class CreateKanbanCommentRequest(
    val body: String,
)

@Serializable
data class ApiMetaDto(
    val service: String = "",
    val version: String = "",
    @SerialName("protocol_version") val protocolVersion: Int = 1,
)

@Serializable
data class DepartmentDto(
    val id: Long,
    val name: String,
    @SerialName("parent_department_id") val parentDepartmentId: Long? = null,
    @SerialName("chat_id") val chatId: Long? = null,
    @SerialName("head_id") val headId: Long? = null,
)

@Serializable
data class CreateKanbanCardRequest(
    val title: String,
    val description: String = "",
    val column: String = "todo",
    val priority: String = "medium",
    @SerialName("assignee_id") val assigneeId: Long? = null,
    @SerialName("due_date") val dueDate: String? = null,
    val labels: List<String> = emptyList(),
)

@Serializable
data class UpdateProfileRequest(
    val surname: String? = null,
    val name: String? = null,
    val midname: String? = null,
)

@Serializable
data class ChangePasswordRequest(
    @SerialName("current_password") val currentPassword: String,
    @SerialName("new_password") val newPassword: String,
)

@Serializable
data class ActiveSessionDto(
    @SerialName("family_id") val familyId: String,
    @SerialName("created_at") val createdAt: String = "",
    @SerialName("last_active_at") val lastActiveAt: String = "",
    @SerialName("expires_at") val expiresAt: String = "",
    @SerialName("is_current") val isCurrent: Boolean = false,
)

@Serializable
data class RevokeOtherSessionsResponse(
    @SerialName("revoked_count") val revokedCount: Long = 0,
)

@Serializable
data class ChatFolderDto(
    val id: Long = 0,
    val name: String,
    @SerialName("chat_ids") val chatIds: List<Long> = emptyList(),
)

@Serializable
data class ReplaceFoldersRequest(
    val folders: List<ChatFolderDto>,
)

@Serializable
data class WorkspaceStateDto(
    val folders: List<ChatFolderDto> = emptyList(),
    @SerialName("archived_chat_ids") val archivedChatIds: List<Long> = emptyList(),
    @SerialName("manual_unread_chat_ids") val manualUnreadChatIds: List<Long> = emptyList(),
    val drafts: Map<String, String> = emptyMap(),
)

@Serializable
data class UpdateUserChatStateRequest(
    @SerialName("is_archived") val isArchived: Boolean? = null,
    @SerialName("is_manual_unread") val isManualUnread: Boolean? = null,
    @SerialName("draft_text") val draftText: String? = null,
)

@Serializable
data class CreatePollRequest(
    val question: String,
    val options: List<String>,
    @SerialName("is_anonymous") val isAnonymous: Boolean = false,
    @SerialName("allows_multiple_answers") val allowsMultipleAnswers: Boolean = false,
    @SerialName("closes_at") val closesAt: String? = null,
)

@Serializable
data class SendMessageRequest(
    @SerialName("client_nonce") val clientNonce: String,
    val content: String? = null,
    @SerialName("reply_to_message_id") val replyToMessageId: Long? = null,
    @SerialName("forwarded_from_id") val forwardedFromId: Long? = null,
    @SerialName("is_silent") val isSilent: Boolean = false,
    @SerialName("upload_tokens") val uploadTokens: List<String> = emptyList(),
)

@Serializable
data class ToggleReactionRequest(
    val emoji: String,
)

@Serializable
data class MarkReadRequest(
    @SerialName("last_read_message_id") val lastReadMessageId: Long,
)

@Serializable
data class ChatPermissionsDto(
    @SerialName("allow_members_send") val allowMembersSend: Boolean = true,
    @SerialName("allow_members_poll") val allowMembersPoll: Boolean = true,
    @SerialName("allow_members_pin") val allowMembersPin: Boolean = false,
    @SerialName("allow_members_add") val allowMembersAdd: Boolean = false,
)

@Serializable
data class ChatMemberDto(
    @SerialName("user_id") val userId: Long,
    val role: String = "member",
    @SerialName("joined_at") val joinedAt: String = "",
    @SerialName("last_read_message_id") val lastReadMessageId: Long? = null,
    @SerialName("last_read_at") val lastReadAt: String? = null,
)

@Serializable
data class AddChatMemberRequest(
    @SerialName("user_id") val userId: Long,
)

@Serializable
data class SetChatMemberRoleRequest(
    val role: String,
)

@Serializable
data class SetChatNotificationsRequest(
    val enabled: Boolean,
)

@Serializable
data class AvatarUpdatedResponse(
    @SerialName("avatar_url") val avatarUrl: String? = null,
)

@Serializable
data class UpdateChatPermissionsRequest(
    @SerialName("allow_members_send") val allowMembersSend: Boolean? = null,
    @SerialName("allow_members_poll") val allowMembersPoll: Boolean? = null,
    @SerialName("allow_members_pin") val allowMembersPin: Boolean? = null,
    @SerialName("allow_members_add") val allowMembersAdd: Boolean? = null,
)

@Serializable
data class UpdateChatRequest(
    val name: String? = null,
    @SerialName("show_history_for_new_members") val showHistoryForNewMembers: Boolean? = null,
    val permissions: UpdateChatPermissionsRequest? = null,
)

@Serializable
data class ChatDto(
    val id: Long,
    @SerialName("chat_type") val chatType: String = "direct",
    val name: String? = null,
    @SerialName("avatar_url") val avatarUrl: String? = null,
    @SerialName("show_history_for_new_members") val showHistoryForNewMembers: Boolean = true,
    @SerialName("last_message") val lastMessage: MessagePreviewDto? = null,
    @SerialName("unread_count") val unreadCount: Long = 0,
    @SerialName("notifications_enabled") val notificationsEnabled: Boolean = true,
    @SerialName("my_role") val myRole: String = "member",
    @SerialName("peer_user_id") val peerUserId: Long? = null,
    val permissions: ChatPermissionsDto = ChatPermissionsDto(),
    @SerialName("is_saved_messages") val isSavedMessages: Boolean = false,
) {
    fun title(users: Map<Long, UserSummaryDto>): String = when {
        isSavedMessages -> "Избранное"
        !name.isNullOrBlank() -> name
        peerUserId != null -> users[peerUserId]?.displayName() ?: "Диалог #$peerUserId"
        else -> "Чат #$id"
    }
}

@Serializable
data class CallStateDto(
    @SerialName("call_id") val callId: String,
    @SerialName("chat_id") val chatId: Long,
    val status: String = "active",
    @SerialName("initiator_id") val initiatorId: Long,
    @SerialName("started_at") val startedAt: String = "",
    @SerialName("participant_ids") val participantIds: List<Long> = emptyList(),
    @SerialName("muted_user_ids") val mutedUserIds: List<Long> = emptyList(),
)

@Serializable
data class CallEndedDto(
    @SerialName("call_id") val callId: String,
    @SerialName("chat_id") val chatId: Long,
    val reason: String = "ended",
    @SerialName("ended_at") val endedAt: String = "",
)

@Serializable
data class CallJoinCredentialsDto(
    @SerialName("call_id") val callId: String,
    @SerialName("room_name") val roomName: String = "",
    @SerialName("sfu_url") val sfuUrl: String = "",
)

@Serializable
data class EditMessageRequest(
    val content: String,
)

@Serializable
data class SearchMessagesRequest(
    val query: String,
    @SerialName("before_id") val beforeId: Long? = null,
    val limit: Int? = 30,
)

@Serializable
data class SearchResultsDto(
    val items: List<MessageDto> = emptyList(),
    @SerialName("has_older") val hasOlder: Boolean = false,
)

@Serializable
data class CallHistoryItemDto(
    @SerialName("call_id") val callId: String,
    @SerialName("chat_id") val chatId: Long,
    @SerialName("initiator_id") val initiatorId: Long? = null,
    @SerialName("started_at") val startedAt: String = "",
    @SerialName("duration_seconds") val durationSeconds: Int = 0,
    val direction: String = "outgoing",
    @SerialName("is_active") val isActive: Boolean = false,
    @SerialName("joined_user_ids") val joinedUserIds: List<Long> = emptyList(),
)

@Serializable
data class CallChatMessageDto(
    val id: String,
    @SerialName("call_id") val callId: String,
    @SerialName("sender_id") val senderId: Long,
    val content: String,
    @SerialName("created_at") val createdAt: String = "",
)

@Serializable
data class SendCallChatMessageRequest(
    val content: String,
)

@Serializable
data class PendingUploadDto(
    @SerialName("upload_token") val uploadToken: String,
    @SerialName("file_name") val fileName: String,
    @SerialName("content_type") val contentType: String,
    @SerialName("size_bytes") val sizeBytes: Long,
    val width: Int? = null,
    val height: Int? = null,
)

@Serializable
data class CreateChatRequest(
    @SerialName("chat_type") val chatType: String = "direct",
    val name: String? = null,
    @SerialName("member_ids") val memberIds: List<Long>,
    @SerialName("show_history_for_new_members") val showHistoryForNewMembers: Boolean = true,
)

@Serializable
data class BoardPointDto(
    val x: Float = 0f,
    val y: Float = 0f,
)

@Serializable
data class BoardElementDto(
    val id: String,
    val color: String = "#2563EB",
    @SerialName("stroke_width") val strokeWidth: Float = 2f,
    @SerialName("fill_color") val fillColor: String? = null,
    val opacity: Float = 1f,
    @SerialName("z_index") val zIndex: Int = 0,
    val shape: String = "unknown",
    val points: List<BoardPointDto> = emptyList(),
    val start: BoardPointDto? = null,
    val end: BoardPointDto? = null,
    val x: Float = 0f,
    val y: Float = 0f,
    val width: Float = 0f,
    val height: Float = 0f,
    val filled: Boolean = false,
    val text: String = "",
    @SerialName("font_size") val fontSize: Float = 16f,
)

sealed interface BoardOpEvent {
    data class Upsert(val element: BoardElementDto) : BoardOpEvent
    data class Delete(val elementId: String) : BoardOpEvent
    data object Clear : BoardOpEvent
}

@Serializable
data class CallPresentationDto(
    @SerialName("presenter_id") val presenterId: Long,
    val kind: PresentationKind,
    @SerialName("started_at") val startedAt: String = "",
    @SerialName("expires_at") val expiresAt: String? = null,
)

sealed interface PresentationKind {
    data object Screen : PresentationKind
    data object Whiteboard : PresentationKind
    data class Kanban(val departmentId: Long) : PresentationKind
    data class Timer(
        val durationSecs: Int,
        val remainingSecs: Int,
        val running: Boolean,
        val updatedAtMs: Long,
    ) : PresentationKind
    data class Poker(
        val topic: String,
        val revealed: Boolean,
        val votedUserIds: List<Long>,
        val revealedVotes: Map<Long, String>,
    ) : PresentationKind
    data class Other(val raw: String) : PresentationKind
}

sealed interface ServerEvent {
    data class Hello(val userId: Long) : ServerEvent
    data class MessageCreated(val message: MessageDto) : ServerEvent
    data class MessageUpdated(val message: MessageDto) : ServerEvent
    data class MessageDeleted(val chatId: Long, val messageId: Long) : ServerEvent
    data class MessageReactionsUpdated(
        val chatId: Long,
        val messageId: Long,
        val reactions: List<MessageReactionDto>,
    ) : ServerEvent
    data class UserTyping(
        val chatId: Long,
        val userId: Long,
        val isTyping: Boolean,
    ) : ServerEvent
    data class CallChatMessage(
        val message: CallChatMessageDto,
    ) : ServerEvent
    data class UnreadCountUpdated(val chatId: Long, val unreadCount: Long) : ServerEvent
    data class ReadPointerUpdated(
        val chatId: Long,
        val userId: Long,
        val lastReadMessageId: Long,
        val lastReadAt: String,
    ) : ServerEvent
    data class PresenceChanged(val userId: Long, val isOnline: Boolean) : ServerEvent
    data class StatusChanged(val userId: Long, val statusType: String) : ServerEvent
    data class MessagePinned(val chatId: Long, val messageId: Long, val pinnedAt: String) : ServerEvent
    data class MessageUnpinned(val chatId: Long, val messageId: Long) : ServerEvent
    data class PollUpdated(val chatId: Long, val messageId: Long, val poll: PollDto?) : ServerEvent
    data class ChatUpdated(val chat: ChatDto) : ServerEvent
    data class ChatRemoved(val chatId: Long) : ServerEvent
    data object WorkspaceStateUpdated : ServerEvent
    data class CallInvited(val state: CallStateDto) : ServerEvent
    data class CallStateUpdated(val state: CallStateDto) : ServerEvent
    data class CallEnded(val ended: CallEndedDto) : ServerEvent
    data class CallParticipantState(
        val callId: String,
        val userId: Long,
        val isMuted: Boolean,
        val isSpeaking: Boolean,
    ) : ServerEvent
    data class CallPresentationUpdated(
        val callId: String,
        val presentation: CallPresentationDto?,
    ) : ServerEvent
    data class CallBoardUpdated(
        val callId: String,
        val op: BoardOpEvent,
    ) : ServerEvent
    data class KanbanUpdated(val departmentId: Long) : ServerEvent
    data object Disconnected : ServerEvent
    data object Connected : ServerEvent
}
