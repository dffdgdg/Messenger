package ru.vnutrset.android.data

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.decodeFromJsonElement
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.MultipartBody
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.util.UUID
import java.util.concurrent.TimeUnit

/**
 * REST client matching `crates/server-api` v1 routes with single-flight refresh via
 * the `messenger_refresh` cookie stored securely in [SessionStore].
 */
class ApiClient(private val sessionStore: SessionStore) {
    val http: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(6, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .writeTimeout(20, TimeUnit.SECONDS)
        .build()

    private val mediaClient: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(6, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .build()

    private val jsonType = "application/json; charset=utf-8".toMediaType()
    private val refreshLock = Any()

    @Volatile
    var accessToken: String? = null
        private set

    var baseUrl: String
        get() = SessionStore.normalizeUrl(sessionStore.serverUrl)
        set(value) {
            sessionStore.serverUrl = value
        }

    fun wsBaseUrl(): String = baseUrl
        .replaceFirst("https://", "wss://")
        .replaceFirst("http://", "ws://")

    suspend fun login(username: String, password: String): AuthTokenResponse =
        withContext(Dispatchers.IO) {
            val body = AppJson.encodeToString(LoginRequest(username.trim(), password))
                .toRequestBody(jsonType)
            val req = Request.Builder()
                .url("$baseUrl/api/v1/auth/login")
                .post(body)
                .build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) throw apiError(resp, "Неверный логин или пароль")
                captureRefreshCookie(resp)
                val auth = AppJson.decodeFromString<AuthTokenResponse>(resp.body?.string().orEmpty())
                accessToken = auth.accessToken
                sessionStore.lastUsername = auth.user.username
                auth
            }
        }

    suspend fun refreshSession(): AuthTokenResponse = withContext(Dispatchers.IO) {
        val prev = accessToken
        synchronized(refreshLock) {
            // If another thread already refreshed, reuse its token.
            if (accessToken != null && accessToken != prev) {
                val me = fetchMeLocked(accessToken!!)
                return@withContext AuthTokenResponse(accessToken!!, "", me)
            }
            val refresh = sessionStore.refreshToken
                ?: throw IOException("Нет сохранённой сессии")
            val req = Request.Builder()
                .url("$baseUrl/api/v1/auth/refresh")
                .header("Cookie", "$REFRESH_COOKIE_NAME=$refresh")
                .post("".toRequestBody(null))
                .build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    accessToken = null
                    sessionStore.clearAuth()
                    throw apiError(resp, "Сессия истекла — войдите снова")
                }
                captureRefreshCookie(resp)
                val auth = AppJson.decodeFromString<AuthTokenResponse>(resp.body?.string().orEmpty())
                accessToken = auth.accessToken
                auth
            }
        }
    }

    suspend fun logout() = withContext(Dispatchers.IO) {
        val refresh = sessionStore.refreshToken
        val reqBuilder = Request.Builder()
            .url("$baseUrl/api/v1/auth/logout")
            .post("".toRequestBody(null))
        if (!refresh.isNullOrBlank()) {
            reqBuilder.header("Cookie", "$REFRESH_COOKIE_NAME=$refresh")
        }
        accessToken?.let { reqBuilder.header("Authorization", "Bearer $it") }
        runCatching { http.newCall(reqBuilder.build()).execute().close() }
        accessToken = null
        sessionStore.clearAuth()
    }

    suspend fun issueWsTicket(): String = withContext(Dispatchers.IO) {
        val raw = authorizedText("POST", "/api/v1/auth/ws-ticket", null)
        AppJson.decodeFromString<WsTicketResponse>(raw).ticket
    }

    suspend fun listUsers(): List<UserSummaryDto> = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/users", null))
    }

    suspend fun listChats(): List<ChatDto> = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/chats", null))
    }

    suspend fun listMessages(chatId: Long, beforeId: Long? = null, limit: Int = 40): MessagePageDto =
        withContext(Dispatchers.IO) {
            val suffix = buildString {
                append("/api/v1/chats/$chatId/messages?limit=$limit")
                if (beforeId != null) append("&before=$beforeId")
            }
            AppJson.decodeFromString(authorizedText("GET", suffix, null))
        }

    suspend fun getThread(chatId: Long, messageId: Long): ThreadDto =
        withContext(Dispatchers.IO) {
            AppJson.decodeFromString(authorizedText("GET", "/api/v1/chats/$chatId/messages/$messageId/thread", null))
        }

    suspend fun sendMessage(
        chatId: Long,
        content: String,
        replyToId: Long? = null,
        uploadTokens: List<String> = emptyList(),
        forwardedFromId: Long? = null,
        isSilent: Boolean = false,
    ): MessageDto = withContext(Dispatchers.IO) {
        val text = content.trim().takeIf { it.isNotEmpty() }
        val payload = AppJson.encodeToString(
            SendMessageRequest(
                clientNonce = UUID.randomUUID().toString(),
                content = text,
                replyToMessageId = replyToId,
                forwardedFromId = forwardedFromId,
                isSilent = isSilent,
                uploadTokens = uploadTokens,
            ),
        )
        val raw = authorizedText("POST", "/api/v1/chats/$chatId/messages", payload)
        AppJson.decodeFromString(raw)
    }

    suspend fun openSavedChat(): ChatDto = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("POST", "/api/v1/chats/saved", ""))
    }

    suspend fun listScheduled(chatId: Long): List<ScheduledMessageDto> = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/chats/$chatId/scheduled", null))
    }

    suspend fun createScheduled(
        chatId: Long,
        content: String,
        scheduledForIso: String,
        replyToId: Long? = null,
        isSilent: Boolean = false,
    ): ScheduledMessageDto = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(
            CreateScheduledMessageRequest(
                content = content.trim(),
                replyToMessageId = replyToId,
                isSilent = isSilent,
                scheduledFor = scheduledForIso,
            ),
        )
        AppJson.decodeFromString(authorizedText("POST", "/api/v1/chats/$chatId/scheduled", payload))
    }

    suspend fun cancelScheduled(chatId: Long, scheduledId: Long) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/chats/$chatId/scheduled/$scheduledId", null)
    }

    suspend fun sendScheduledNow(chatId: Long, scheduledId: Long): MessageDto = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(
            authorizedText("POST", "/api/v1/chats/$chatId/scheduled/$scheduledId/send-now", ""),
        )
    }

    suspend fun listKanbanCards(departmentId: Long): List<KanbanCardDto> = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/departments/$departmentId/kanban", null))
    }

    suspend fun getKanbanCardDetails(departmentId: Long, cardId: Long): KanbanCardDetailsDto =
        withContext(Dispatchers.IO) {
            AppJson.decodeFromString(
                authorizedText("GET", "/api/v1/departments/$departmentId/kanban/$cardId/details", null),
            )
        }

    suspend fun moveKanbanCard(departmentId: Long, cardId: Long, column: String, position: Int = 0): KanbanCardDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(MoveKanbanCardRequest(column = column, position = position))
            AppJson.decodeFromString(
                authorizedText("POST", "/api/v1/departments/$departmentId/kanban/$cardId/move", payload),
            )
        }

    suspend fun toggleKanbanChecklist(departmentId: Long, cardId: Long, itemId: Long, isDone: Boolean): KanbanChecklistItemDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(UpdateChecklistItemRequest(isDone = isDone))
            AppJson.decodeFromString(
                authorizedText("PATCH", "/api/v1/departments/$departmentId/kanban/$cardId/checklist/$itemId", payload),
            )
        }

    suspend fun addKanbanChecklistItem(departmentId: Long, cardId: Long, text: String): KanbanChecklistItemDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(CreateChecklistItemRequest(text = text.trim()))
            AppJson.decodeFromString(
                authorizedText("POST", "/api/v1/departments/$departmentId/kanban/$cardId/checklist", payload),
            )
        }

    suspend fun archiveKanbanCard(departmentId: Long, cardId: Long, archived: Boolean = true) =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(ArchiveKanbanCardRequest(archived = archived))
            authorizedText("POST", "/api/v1/departments/$departmentId/kanban/$cardId/archive", payload)
        }

    suspend fun deleteKanbanCard(departmentId: Long, cardId: Long) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/departments/$departmentId/kanban/$cardId", null)
    }

    suspend fun addKanbanComment(departmentId: Long, cardId: Long, body: String): KanbanCommentDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(CreateKanbanCommentRequest(body = body.trim()))
            AppJson.decodeFromString(
                authorizedText("POST", "/api/v1/departments/$departmentId/kanban/$cardId/comments", payload),
            )
        }

    suspend fun fetchMeta(): ApiMetaDto = withContext(Dispatchers.IO) {
        val req = Request.Builder().url("$baseUrl/api/v1/meta").get().build()
        http.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw apiError(resp, "Не удалось получить /api/v1/meta")
            AppJson.decodeFromString(resp.body?.string().orEmpty())
        }
    }

    suspend fun listDepartments(): List<DepartmentDto> = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/departments", null))
    }

    suspend fun createKanbanCard(
        departmentId: Long,
        title: String,
        description: String,
        priority: String,
        column: String = "todo",
    ): KanbanCardDto = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(
            CreateKanbanCardRequest(
                title = title.trim(),
                description = description.trim(),
                column = column,
                priority = priority,
            ),
        )
        AppJson.decodeFromString(authorizedText("POST", "/api/v1/departments/$departmentId/kanban", payload))
    }

    suspend fun updateMyProfile(surname: String?, name: String?, midname: String?): UserSummaryDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(
                UpdateProfileRequest(
                    surname = surname?.trim()?.takeIf { it.isNotEmpty() },
                    name = name?.trim()?.takeIf { it.isNotEmpty() },
                    midname = midname?.trim()?.takeIf { it.isNotEmpty() },
                ),
            )
            AppJson.decodeFromString(authorizedText("PUT", "/api/v1/users/me/profile", payload))
        }

    suspend fun changePassword(currentPassword: String, newPassword: String) =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(
                ChangePasswordRequest(
                    currentPassword = currentPassword,
                    newPassword = newPassword,
                ),
            )
            authorizedText("POST", "/api/v1/auth/password", payload)
        }

    suspend fun createGroupChat(name: String, memberIds: List<Long>): ChatDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(
                CreateChatRequest(
                    chatType = "group",
                    name = name.trim(),
                    memberIds = memberIds,
                ),
            )
            val raw = authorizedText("POST", "/api/v1/chats", payload)
            AppJson.decodeFromString(raw)
        }

    suspend fun createPoll(
        chatId: Long,
        question: String,
        options: List<String>,
        isAnonymous: Boolean,
        allowsMultiple: Boolean,
    ) = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(
            CreatePollRequest(
                question = question.trim(),
                options = options.map { it.trim() }.filter { it.isNotEmpty() },
                isAnonymous = isAnonymous,
                allowsMultipleAnswers = allowsMultiple,
            ),
        )
        authorizedText("POST", "/api/v1/chats/$chatId/polls", payload)
    }

    suspend fun createDirectChat(peerUserId: Long): ChatDto = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(
            CreateChatRequest(
                chatType = "direct",
                memberIds = listOf(peerUserId),
            ),
        )
        val raw = authorizedText("POST", "/api/v1/chats", payload)
        AppJson.decodeFromString(raw)
    }

    suspend fun listChatMembers(chatId: Long): List<ChatMemberDto> = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/chats/$chatId/members", null))
    }

    suspend fun addChatMember(chatId: Long, userId: Long) = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(AddChatMemberRequest(userId = userId))
        authorizedText("POST", "/api/v1/chats/$chatId/members", payload)
    }

    suspend fun removeChatMember(chatId: Long, userId: Long) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/chats/$chatId/members/$userId", null)
    }

    suspend fun setChatMemberRole(chatId: Long, userId: Long, role: String) =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(SetChatMemberRoleRequest(role = role))
            authorizedText("PUT", "/api/v1/chats/$chatId/members/$userId/role", payload)
        }

    suspend fun deleteChat(chatId: Long) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/chats/$chatId", null)
    }

    suspend fun updateChat(
        chatId: Long,
        name: String? = null,
        showHistoryForNewMembers: Boolean? = null,
        permissions: UpdateChatPermissionsRequest? = null,
    ): ChatDto = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(
            UpdateChatRequest(
                name = name?.trim()?.takeIf { it.isNotEmpty() },
                showHistoryForNewMembers = showHistoryForNewMembers,
                permissions = permissions,
            ),
        )
        val raw = authorizedText("PATCH", "/api/v1/chats/$chatId", payload)
        AppJson.decodeFromString(raw)
    }

    suspend fun uploadMyAvatar(fileName: String, contentType: String, bytes: ByteArray): AvatarUpdatedResponse =
        withContext(Dispatchers.IO) {
            val body = MultipartBody.Builder()
                .setType(MultipartBody.FORM)
                .addFormDataPart("file", fileName, bytes.toRequestBody(contentType.toMediaType()))
                .build()
            val raw = authorizedMultipart("PUT", "/api/v1/users/me/avatar", body)
            AppJson.decodeFromString(raw)
        }

    suspend fun deleteMyAvatar() = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/users/me/avatar", null)
    }

    suspend fun uploadChatAvatar(
        chatId: Long,
        fileName: String,
        contentType: String,
        bytes: ByteArray,
    ): AvatarUpdatedResponse = withContext(Dispatchers.IO) {
        val body = MultipartBody.Builder()
            .setType(MultipartBody.FORM)
            .addFormDataPart("file", fileName, bytes.toRequestBody(contentType.toMediaType()))
            .build()
        val raw = authorizedMultipart("PUT", "/api/v1/chats/$chatId/avatar", body)
        AppJson.decodeFromString(raw)
    }

    suspend fun deleteChatAvatar(chatId: Long) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/chats/$chatId/avatar", null)
    }

    suspend fun setChatNotifications(chatId: Long, enabled: Boolean) = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(SetChatNotificationsRequest(enabled = enabled))
        authorizedText("PUT", "/api/v1/chats/$chatId/notifications", payload)
    }

    suspend fun listChatFiles(chatId: Long, limit: Int = 60): List<MessageFileDto> =
        withContext(Dispatchers.IO) {
            AppJson.decodeFromString(authorizedText("GET", "/api/v1/chats/$chatId/files?limit=$limit", null))
        }

    suspend fun listSessions(): List<ActiveSessionDto> = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(
            authorizedText("GET", "/api/v1/auth/sessions", null, includeRefreshCookie = true),
        )
    }

    suspend fun revokeSession(familyId: String) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/auth/sessions/$familyId", null)
    }

    suspend fun revokeOtherSessions(): Long = withContext(Dispatchers.IO) {
        val raw = authorizedText(
            "POST",
            "/api/v1/auth/sessions/revoke-others",
            "",
            includeRefreshCookie = true,
        )
        AppJson.decodeFromString<RevokeOtherSessionsResponse>(raw).revokedCount
    }

    suspend fun getWorkspaceState(): WorkspaceStateDto = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/users/me/workspace-state", null))
    }

    suspend fun saveChatDraft(chatId: Long, draftText: String) = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(UpdateUserChatStateRequest(draftText = draftText))
        runCatching { authorizedText("PUT", "/api/v1/users/me/chats/$chatId/state", payload) }
    }

    suspend fun updateChatState(
        chatId: Long,
        isArchived: Boolean? = null,
        isManualUnread: Boolean? = null,
    ) = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(
            UpdateUserChatStateRequest(
                isArchived = isArchived,
                isManualUnread = isManualUnread,
            ),
        )
        authorizedText("PUT", "/api/v1/users/me/chats/$chatId/state", payload)
    }

    suspend fun replaceFolders(folders: List<ChatFolderDto>): List<ChatFolderDto> =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(ReplaceFoldersRequest(folders = folders))
            AppJson.decodeFromString(authorizedText("PUT", "/api/v1/users/me/folders", payload))
        }

    suspend fun uploadFile(
        chatId: Long,
        fileName: String,
        contentType: String,
        bytes: ByteArray,
    ): PendingUploadDto = withContext(Dispatchers.IO) {
        val body = MultipartBody.Builder()
            .setType(MultipartBody.FORM)
            .addFormDataPart(
                "file",
                fileName,
                bytes.toRequestBody(contentType.toMediaType()),
            )
            .build()
        val raw = authorizedMultipart("POST", "/api/v1/chats/$chatId/uploads", body)
        AppJson.decodeFromString(raw)
    }

    suspend fun uploadVoice(
        chatId: Long,
        oggBytes: ByteArray,
        durationMs: Int,
        waveform: List<Int>,
        replyToId: Long? = null,
    ): MessageDto = withContext(Dispatchers.IO) {
        val wfJson = "[${waveform.joinToString(",")}]"
        val builder = MultipartBody.Builder()
            .setType(MultipartBody.FORM)
            .addFormDataPart("duration_ms", durationMs.toString())
            .addFormDataPart("waveform", wfJson)
            .addFormDataPart(
                "file",
                "voice.ogg",
                oggBytes.toRequestBody("audio/ogg".toMediaType()),
            )
        if (replyToId != null) {
            builder.addFormDataPart("reply_to_message_id", replyToId.toString())
        }
        val raw = authorizedMultipart("POST", "/api/v1/chats/$chatId/voice", builder.build())
        AppJson.decodeFromString(raw)
    }

    suspend fun sendActivityAction(callId: String, actionJson: String): CallPresentationDto? =
        withContext(Dispatchers.IO) {
            val raw = authorizedText("POST", "/api/v1/calls/$callId/presentation/action", actionJson).trim()
            if (raw.isEmpty() || raw == "null") null else parsePresentation(AppJson.parseToJsonElement(raw).jsonObject)
        }

    suspend fun listCallBoard(callId: String): List<BoardElementDto> = withContext(Dispatchers.IO) {
        val raw = authorizedText("GET", "/api/v1/calls/$callId/board", null)
        val arr = AppJson.parseToJsonElement(raw) as? JsonArray ?: return@withContext emptyList()
        arr.mapNotNull { el -> (el as? JsonObject)?.let(::parseBoardElement) }
    }

    suspend fun applyBoardOp(callId: String, opJson: String) = withContext(Dispatchers.IO) {
        authorizedText("POST", "/api/v1/calls/$callId/board/op", opJson)
    }

    suspend fun setPresentation(callId: String, bodyJson: String): CallPresentationDto? =
        withContext(Dispatchers.IO) {
            val raw = authorizedText("PUT", "/api/v1/calls/$callId/presentation", bodyJson).trim()
            if (raw.isEmpty() || raw == "null") null else parsePresentation(AppJson.parseToJsonElement(raw).jsonObject)
        }

    suspend fun stopPresentation(callId: String) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/calls/$callId/presentation", null)
    }

    suspend fun kickParticipant(callId: String, userId: Long) = withContext(Dispatchers.IO) {
        authorizedText("POST", "/api/v1/calls/$callId/kick/$userId", "")
    }

    suspend fun markRead(chatId: Long, lastMessageId: Long) = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(MarkReadRequest(lastMessageId))
        runCatching { authorizedText("POST", "/api/v1/chats/$chatId/read", payload) }
    }

    suspend fun toggleReaction(chatId: Long, messageId: Long, emoji: String) =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(ToggleReactionRequest(emoji))
            authorizedText("POST", "/api/v1/chats/$chatId/messages/$messageId/reactions", payload)
        }

    suspend fun editMessage(chatId: Long, messageId: Long, content: String): MessageDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(EditMessageRequest(content.trim()))
            val raw = authorizedText("PUT", "/api/v1/chats/$chatId/messages/$messageId", payload)
            AppJson.decodeFromString(raw)
        }

    suspend fun deleteMessage(chatId: Long, messageId: Long) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/chats/$chatId/messages/$messageId", null)
    }

    suspend fun searchInChat(chatId: Long, query: String): List<MessageDto> =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(SearchMessagesRequest(query = query.trim(), limit = 30))
            val raw = authorizedText("POST", "/api/v1/chats/$chatId/search", payload)
            AppJson.decodeFromString<SearchResultsDto>(raw).items
        }

    suspend fun searchGlobal(query: String): List<GlobalSearchHitDto> =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(SearchMessagesRequest(query = query.trim(), limit = 25))
            val raw = authorizedText("POST", "/api/v1/search", payload)
            AppJson.decodeFromString<GlobalSearchResultsDto>(raw).items
        }

    suspend fun listPinned(chatId: Long): List<MessageDto> = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/chats/$chatId/pinned", null))
    }

    suspend fun pinMessage(chatId: Long, messageId: Long) = withContext(Dispatchers.IO) {
        authorizedText("POST", "/api/v1/chats/$chatId/messages/$messageId/pin", "")
    }

    suspend fun unpinMessage(chatId: Long, messageId: Long) = withContext(Dispatchers.IO) {
        authorizedText("DELETE", "/api/v1/chats/$chatId/messages/$messageId/pin", null)
    }

    suspend fun votePoll(pollId: Long, optionIds: List<Long>): PollDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(VotePollRequest(optionIds))
            AppJson.decodeFromString(authorizedText("POST", "/api/v1/polls/$pollId/vote", payload))
        }

    suspend fun retractPollVote(pollId: Long): PollDto = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("DELETE", "/api/v1/polls/$pollId/vote", null))
    }

    suspend fun getPoll(pollId: Long): PollDto = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("GET", "/api/v1/polls/$pollId", null))
    }

    suspend fun closePoll(pollId: Long): PollDto = withContext(Dispatchers.IO) {
        AppJson.decodeFromString(authorizedText("POST", "/api/v1/polls/$pollId/close", ""))
    }

    suspend fun setMyStatus(statusType: String) = withContext(Dispatchers.IO) {
        val payload = AppJson.encodeToString(SetStatusRequest(statusType = statusType))
        authorizedText("POST", "/api/v1/users/me/status", payload)
    }

    suspend fun listCallHistory(filter: String = "all"): List<CallHistoryItemDto> =
        withContext(Dispatchers.IO) {
            val raw = authorizedText("GET", "/api/v1/calls/history?filter=$filter&limit=50", null)
            AppJson.decodeFromString(raw)
        }

    suspend fun listCallChat(callId: String): List<CallChatMessageDto> =
        withContext(Dispatchers.IO) {
            val raw = authorizedText("GET", "/api/v1/calls/$callId/chat", null)
            AppJson.decodeFromString(raw)
        }

    suspend fun sendCallChat(callId: String, content: String): CallChatMessageDto =
        withContext(Dispatchers.IO) {
            val payload = AppJson.encodeToString(SendCallChatMessageRequest(content.trim()))
            val raw = authorizedText("POST", "/api/v1/calls/$callId/chat", payload)
            AppJson.decodeFromString(raw)
        }

    suspend fun getActiveCall(chatId: Long): CallStateDto? = withContext(Dispatchers.IO) {
        val raw = authorizedText("GET", "/api/v1/chats/$chatId/calls/active", null).trim()
        if (raw.isEmpty() || raw == "null") null else AppJson.decodeFromString(raw)
    }

    suspend fun startCall(chatId: Long): CallJoinCredentialsDto = withContext(Dispatchers.IO) {
        val raw = authorizedText("POST", "/api/v1/chats/$chatId/calls", "")
        AppJson.decodeFromString(raw)
    }

    suspend fun joinCall(callId: String): CallJoinCredentialsDto = withContext(Dispatchers.IO) {
        val raw = authorizedText("POST", "/api/v1/calls/$callId/join", "")
        AppJson.decodeFromString(raw)
    }

    suspend fun leaveCall(callId: String) = withContext(Dispatchers.IO) {
        runCatching { authorizedText("POST", "/api/v1/calls/$callId/leave", "") }
    }

    suspend fun endCall(callId: String) = withContext(Dispatchers.IO) {
        runCatching { authorizedText("POST", "/api/v1/calls/$callId/end", "") }
    }

    suspend fun getPresentation(callId: String): CallPresentationDto? = withContext(Dispatchers.IO) {
        val raw = authorizedText("GET", "/api/v1/calls/$callId/presentation", null).trim()
        if (raw.isEmpty() || raw == "null") null else parsePresentation(AppJson.parseToJsonElement(raw).jsonObject)
    }

    suspend fun downloadAuthorized(relativeOrAbsoluteUrl: String): ByteArray =
        withContext(Dispatchers.IO) {
            val url = if (relativeOrAbsoluteUrl.startsWith("http")) {
                relativeOrAbsoluteUrl
            } else {
                "$baseUrl$relativeOrAbsoluteUrl"
            }
            val token = accessToken ?: refreshSession().accessToken
            val req = Request.Builder().url(url).header("Authorization", "Bearer $token").build()
            mediaClient.newCall(req).execute().use { resp ->
                if (resp.code == 401) {
                    val next = refreshSession().accessToken
                    val retry = Request.Builder().url(url).header("Authorization", "Bearer $next").build()
                    mediaClient.newCall(retry).execute().use { r2 ->
                        if (!r2.isSuccessful) throw apiError(r2, "Ошибка загрузки файла")
                        return@withContext r2.body?.bytes() ?: ByteArray(0)
                    }
                }
                if (!resp.isSuccessful) throw apiError(resp, "Ошибка загрузки файла")
                resp.body?.bytes() ?: ByteArray(0)
            }
        }

    private fun fetchMeLocked(token: String): UserSummaryDto {
        val req = Request.Builder()
            .url("$baseUrl/api/v1/auth/me")
            .header("Authorization", "Bearer $token")
            .get()
            .build()
        http.newCall(req).execute().use { resp ->
            if (!resp.isSuccessful) throw apiError(resp, "Не удалось загрузить профиль")
            return AppJson.decodeFromString(resp.body?.string().orEmpty())
        }
    }

    private fun authorizedText(
        method: String,
        path: String,
        jsonBody: String?,
        includeRefreshCookie: Boolean = false,
    ): String {
        val token = accessToken ?: throw IOException("Требуется авторизация")
        executeOnce(method, path, jsonBody, token, includeRefreshCookie).use { resp ->
            if (resp.code == 401) {
                resp.close()
                val refreshed = refreshTokenSync(token)
                executeOnce(method, path, jsonBody, refreshed, includeRefreshCookie).use { r2 ->
                    if (!r2.isSuccessful) throw apiError(r2, "Ошибка запроса (${r2.code})")
                    return r2.body?.string().orEmpty()
                }
            }
            if (!resp.isSuccessful) throw apiError(resp, "Ошибка запроса (${resp.code})")
            return resp.body?.string().orEmpty()
        }
    }

    private fun refreshTokenSync(failedToken: String): String {
        synchronized(refreshLock) {
            if (accessToken != null && accessToken != failedToken) return accessToken!!
            val refresh = sessionStore.refreshToken ?: throw IOException("Сессия истекла")
            val req = Request.Builder()
                .url("$baseUrl/api/v1/auth/refresh")
                .header("Cookie", "$REFRESH_COOKIE_NAME=$refresh")
                .post("".toRequestBody(null))
                .build()
            http.newCall(req).execute().use { resp ->
                if (!resp.isSuccessful) {
                    accessToken = null
                    sessionStore.clearAuth()
                    throw apiError(resp, "Сессия истекла — войдите снова")
                }
                captureRefreshCookie(resp)
                val auth = AppJson.decodeFromString<AuthTokenResponse>(resp.body?.string().orEmpty())
                accessToken = auth.accessToken
                return auth.accessToken
            }
        }
    }

    private fun authorizedMultipart(method: String, path: String, body: MultipartBody): String {
        val token = accessToken ?: throw IOException("Требуется авторизация")
        val req = Request.Builder()
            .url("$baseUrl$path")
            .header("Authorization", "Bearer $token")
            .method(method, body)
            .build()
        mediaClient.newCall(req).execute().use { resp ->
            if (resp.code == 401) {
                resp.close()
                val refreshed = refreshTokenSync(token)
                val retry = Request.Builder()
                    .url("$baseUrl$path")
                    .header("Authorization", "Bearer $refreshed")
                    .method(method, body)
                    .build()
                mediaClient.newCall(retry).execute().use { r2 ->
                    if (!r2.isSuccessful) throw apiError(r2, "Ошибка загрузки (${r2.code})")
                    return r2.body?.string().orEmpty()
                }
            }
            if (!resp.isSuccessful) throw apiError(resp, "Ошибка загрузки (${resp.code})")
            return resp.body?.string().orEmpty()
        }
    }

    private fun executeOnce(
        method: String,
        path: String,
        jsonBody: String?,
        token: String,
        includeRefreshCookie: Boolean = false,
    ): Response {
        val body = when {
            method == "GET" || method == "DELETE" -> null
            jsonBody == null -> "".toRequestBody(null)
            else -> jsonBody.toRequestBody(jsonType)
        }
        val builder = Request.Builder()
            .url("$baseUrl$path")
            .header("Authorization", "Bearer $token")
            .method(method, body)
        if (includeRefreshCookie) {
            sessionStore.refreshToken?.let { refresh ->
                builder.header("Cookie", "$REFRESH_COOKIE_NAME=$refresh")
            }
        }
        return http.newCall(builder.build()).execute()
    }

    private fun captureRefreshCookie(resp: Response) {
        val cookies = resp.headers("Set-Cookie")
        for (header in cookies) {
            if (header.startsWith("$REFRESH_COOKIE_NAME=")) {
                val value = header.substringAfter("$REFRESH_COOKIE_NAME=").substringBefore(";").trim()
                if (value.isNotEmpty()) {
                    sessionStore.refreshToken = value
                }
            }
        }
    }

    private fun apiError(resp: Response, fallback: String): IOException {
        val body = runCatching { resp.body?.string().orEmpty() }.getOrDefault("")
        val parsed = runCatching {
            AppJson.parseToJsonElement(body).jsonObject["message"]?.jsonPrimitive?.content
                ?: AppJson.parseToJsonElement(body).jsonObject["error"]?.jsonPrimitive?.content
        }.getOrNull()
        return IOException(parsed ?: "$fallback (HTTP ${resp.code})")
    }

    companion object {
        private const val REFRESH_COOKIE_NAME = "messenger_refresh"
        const val EXPECTED_PROTOCOL_VERSION = 1

        fun parsePresentation(obj: JsonObject): CallPresentationDto? {
            val presenterId = obj["presenter_id"]?.jsonPrimitive?.longOrNull ?: return null
            val kindObj = obj["kind"]?.jsonObject ?: return null
            val kindStr = kindObj["kind"]?.jsonPrimitive?.content ?: "unknown"
            val kind = when (kindStr) {
                "screen" -> PresentationKind.Screen
                "whiteboard" -> PresentationKind.Whiteboard
                "kanban" -> PresentationKind.Kanban(kindObj["department_id"]?.jsonPrimitive?.longOrNull ?: 0L)
                "timer" -> PresentationKind.Timer(
                    durationSecs = kindObj["duration_secs"]?.jsonPrimitive?.intOrNull ?: 0,
                    remainingSecs = kindObj["remaining_secs"]?.jsonPrimitive?.intOrNull ?: 0,
                    running = kindObj["running"]?.jsonPrimitive?.booleanOrNull ?: false,
                    updatedAtMs = kindObj["updated_at_ms"]?.jsonPrimitive?.longOrNull ?: 0L,
                )
                "poker" -> {
                    val voted = (kindObj["voted_user_ids"] as? JsonArray)
                        ?.mapNotNull { it.jsonPrimitive.longOrNull }
                        .orEmpty()
                    val revealedMap = (kindObj["revealed_votes"] as? JsonObject)
                        ?.entries
                        ?.mapNotNull { (k, v) ->
                            val uid = k.toLongOrNull() ?: return@mapNotNull null
                            uid to v.jsonPrimitive.content
                        }
                        ?.toMap()
                        .orEmpty()
                    PresentationKind.Poker(
                        topic = kindObj["topic"]?.jsonPrimitive?.content ?: "",
                        revealed = kindObj["revealed"]?.jsonPrimitive?.booleanOrNull ?: false,
                        votedUserIds = voted,
                        revealedVotes = revealedMap,
                    )
                }
                else -> PresentationKind.Other(kindStr)
            }
            return CallPresentationDto(
                presenterId = presenterId,
                kind = kind,
                startedAt = obj["started_at"]?.jsonPrimitive?.content ?: "",
                expiresAt = obj["expires_at"]?.jsonPrimitive?.content,
            )
        }

        fun parseBoardElement(obj: JsonObject): BoardElementDto? {
            val id = obj["id"]?.jsonPrimitive?.content ?: return null
            val kindObj = obj["kind"]?.jsonObject ?: return null
            val shape = kindObj["shape"]?.jsonPrimitive?.content ?: "unknown"
            val pts = (kindObj["points"] as? JsonArray)?.mapNotNull { item ->
                val p = item as? JsonObject ?: return@mapNotNull null
                BoardPointDto(
                    x = p["x"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                    y = p["y"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                )
            }.orEmpty()
            val startObj = kindObj["start"] as? JsonObject
            val endObj = kindObj["end"] as? JsonObject
            return BoardElementDto(
                id = id,
                color = obj["color"]?.jsonPrimitive?.content ?: "#2563EB",
                strokeWidth = obj["stroke_width"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 2f,
                fillColor = obj["fill_color"]?.jsonPrimitive?.content,
                opacity = obj["opacity"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 1f,
                zIndex = obj["z_index"]?.jsonPrimitive?.intOrNull ?: 0,
                shape = shape,
                points = pts,
                start = startObj?.let {
                    BoardPointDto(
                        it["x"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                        it["y"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                    )
                },
                end = endObj?.let {
                    BoardPointDto(
                        it["x"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                        it["y"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                    )
                },
                x = kindObj["x"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                y = kindObj["y"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                width = kindObj["width"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                height = kindObj["height"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 0f,
                filled = kindObj["filled"]?.jsonPrimitive?.booleanOrNull ?: false,
                text = kindObj["text"]?.jsonPrimitive?.content ?: "",
                fontSize = kindObj["font_size"]?.jsonPrimitive?.content?.toFloatOrNull() ?: 16f,
            )
        }

        fun parseBoardOp(obj: JsonObject): BoardOpEvent? = when (obj["op"]?.jsonPrimitive?.content) {
            "upsert" -> (obj["element"] as? JsonObject)?.let(::parseBoardElement)?.let(BoardOpEvent::Upsert)
            "delete" -> obj["element_id"]?.jsonPrimitive?.content?.let(BoardOpEvent::Delete)
            "clear" -> BoardOpEvent.Clear
            else -> null
        }

        fun parseServerEvent(raw: String): ServerEvent? = runCatching {
            val obj = AppJson.parseToJsonElement(raw).jsonObject
            when (obj["type"]?.jsonPrimitive?.content) {
                "hello" -> ServerEvent.Hello(obj["user_id"]?.jsonPrimitive?.longOrNull ?: return null)
                "message_created" -> ServerEvent.MessageCreated(
                    AppJson.decodeFromJsonElement<MessageDto>(obj["message"] ?: return null),
                )
                "message_updated" -> ServerEvent.MessageUpdated(
                    AppJson.decodeFromJsonElement<MessageDto>(obj["message"] ?: return null),
                )
                "message_deleted" -> ServerEvent.MessageDeleted(
                    chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    messageId = obj["message_id"]?.jsonPrimitive?.longOrNull ?: return null,
                )
                "message_reactions_updated" -> {
                    val arr = (obj["reactions"] as? JsonArray) ?: JsonArray(emptyList())
                    val list = arr.map { AppJson.decodeFromJsonElement<MessageReactionDto>(it) }
                    ServerEvent.MessageReactionsUpdated(
                        chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                        messageId = obj["message_id"]?.jsonPrimitive?.longOrNull ?: return null,
                        reactions = list,
                    )
                }
                "unread_count_updated" -> ServerEvent.UnreadCountUpdated(
                    chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    unreadCount = obj["unread_count"]?.jsonPrimitive?.longOrNull ?: 0L,
                )
                "read_pointer_updated" -> ServerEvent.ReadPointerUpdated(
                    chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    userId = obj["user_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    lastReadMessageId = obj["last_read_message_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    lastReadAt = obj["last_read_at"]?.jsonPrimitive?.content ?: "",
                )
                "user_typing" -> ServerEvent.UserTyping(
                    chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    userId = obj["user_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    isTyping = obj["is_typing"]?.jsonPrimitive?.booleanOrNull ?: false,
                )
                "call_chat_message" -> ServerEvent.CallChatMessage(
                    AppJson.decodeFromJsonElement<CallChatMessageDto>(obj["message"] ?: return null),
                )
                "presence_changed" -> ServerEvent.PresenceChanged(
                    userId = obj["user_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    isOnline = obj["is_online"]?.jsonPrimitive?.booleanOrNull ?: false,
                )
                "status_changed" -> ServerEvent.StatusChanged(
                    userId = obj["user_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    statusType = obj["status_type"]?.jsonPrimitive?.content ?: "online",
                )
                "message_pinned" -> ServerEvent.MessagePinned(
                    chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    messageId = obj["message_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    pinnedAt = obj["pinned_at"]?.jsonPrimitive?.content ?: "",
                )
                "message_unpinned" -> ServerEvent.MessageUnpinned(
                    chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    messageId = obj["message_id"]?.jsonPrimitive?.longOrNull ?: return null,
                )
                "poll_updated" -> {
                    val pollEl = obj["poll"]
                    val poll = if (pollEl is JsonObject) AppJson.decodeFromJsonElement<PollDto>(pollEl) else null
                    ServerEvent.PollUpdated(
                        chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                        messageId = obj["message_id"]?.jsonPrimitive?.longOrNull ?: return null,
                        poll = poll,
                    )
                }
                "chat_updated" -> ServerEvent.ChatUpdated(
                    AppJson.decodeFromJsonElement<ChatDto>(obj["chat"] ?: return null),
                )
                "chat_removed" -> ServerEvent.ChatRemoved(
                    chatId = obj["chat_id"]?.jsonPrimitive?.longOrNull ?: return null,
                )
                "workspace_state_updated" -> ServerEvent.WorkspaceStateUpdated
                "call_invited" -> ServerEvent.CallInvited(
                    AppJson.decodeFromJsonElement<CallStateDto>(obj["state"] ?: return null),
                )
                "call_state_updated" -> ServerEvent.CallStateUpdated(
                    AppJson.decodeFromJsonElement<CallStateDto>(obj["state"] ?: return null),
                )
                "call_ended" -> ServerEvent.CallEnded(
                    AppJson.decodeFromJsonElement<CallEndedDto>(obj["ended"] ?: return null),
                )
                "call_participant_state" -> ServerEvent.CallParticipantState(
                    callId = obj["call_id"]?.jsonPrimitive?.content ?: return null,
                    userId = obj["user_id"]?.jsonPrimitive?.longOrNull ?: return null,
                    isMuted = obj["is_muted"]?.jsonPrimitive?.booleanOrNull ?: false,
                    isSpeaking = obj["is_speaking"]?.jsonPrimitive?.booleanOrNull ?: false,
                )
                "call_presentation_updated" -> {
                    val callId = obj["call_id"]?.jsonPrimitive?.content ?: return null
                    val presEl: JsonElement? = obj["presentation"]
                    val pres = if (presEl is JsonObject) parsePresentation(presEl) else null
                    ServerEvent.CallPresentationUpdated(callId, pres)
                }
                "call_board_updated" -> {
                    val callId = obj["call_id"]?.jsonPrimitive?.content ?: return null
                    val opObj = obj["op"] as? JsonObject ?: return null
                    val op = parseBoardOp(opObj) ?: return null
                    ServerEvent.CallBoardUpdated(callId, op)
                }
                "kanban_updated" -> ServerEvent.KanbanUpdated(
                    departmentId = obj["department_id"]?.jsonPrimitive?.longOrNull ?: return null,
                )
                else -> null
            }
        }.getOrNull()
    }
}
