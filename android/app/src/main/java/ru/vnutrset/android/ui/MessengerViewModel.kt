package ru.vnutrset.android.ui

import android.app.Application
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.Ringtone
import android.media.RingtoneManager
import android.net.Uri
import android.provider.OpenableColumns
import androidx.core.content.FileProvider
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import ru.vnutrset.android.data.ActiveSessionDto
import ru.vnutrset.android.data.ApiClient
import ru.vnutrset.android.data.AppUpdateManifest
import ru.vnutrset.android.data.AppUpdater
import ru.vnutrset.android.data.BoardElementDto
import ru.vnutrset.android.data.BoardOpEvent
import ru.vnutrset.android.data.BoardPointDto
import ru.vnutrset.android.data.CallChatMessageDto
import ru.vnutrset.android.data.CallHistoryItemDto
import ru.vnutrset.android.data.CallPresentationDto
import ru.vnutrset.android.data.CallStateDto
import ru.vnutrset.android.data.ChatDto
import ru.vnutrset.android.data.ChatFolderDto
import ru.vnutrset.android.data.ChatMemberDto
import ru.vnutrset.android.data.DepartmentDto
import ru.vnutrset.android.data.GlobalSearchHitDto
import ru.vnutrset.android.data.KanbanCardDetailsDto
import ru.vnutrset.android.data.KanbanCardDto
import ru.vnutrset.android.data.MessageDto
import ru.vnutrset.android.data.MessageFileDto
import ru.vnutrset.android.data.PendingUploadDto
import ru.vnutrset.android.data.PollDto
import ru.vnutrset.android.data.PresentationKind
import ru.vnutrset.android.data.RealtimeWsClient
import ru.vnutrset.android.data.ScheduledMessageDto
import ru.vnutrset.android.data.ServerEvent
import ru.vnutrset.android.data.SessionStore
import ru.vnutrset.android.data.ThreadDto
import ru.vnutrset.android.data.UpdateChatPermissionsRequest
import ru.vnutrset.android.data.UserSummaryDto
import ru.vnutrset.android.media.CallAudioEngine
import ru.vnutrset.android.media.MessengerService
import ru.vnutrset.android.media.ScreenFrame
import ru.vnutrset.android.media.ScreenShareReceiver
import ru.vnutrset.android.media.VoicePlayState
import ru.vnutrset.android.media.VoicePlayer
import ru.vnutrset.android.media.VoiceRecorder
import java.io.File

data class UiState(
    val initialized: Boolean = false,
    val loading: Boolean = false,
    val wsConnected: Boolean = false,
    val serverUrl: String = SessionStore.DEFAULT_SERVER_URL,
    val username: String = "",
    val themeMode: String = "dark",
    val currentUser: UserSummaryDto? = null,
    val users: Map<Long, UserSummaryDto> = emptyMap(),
    val chats: List<ChatDto> = emptyList(),
    val selectedChatId: Long? = null,
    val messagesByChat: Map<Long, List<MessageDto>> = emptyMap(),
    val hasOlderByChat: Map<Long, Boolean> = emptyMap(),
    val imageCache: Map<String, Bitmap> = emptyMap(),
    val pendingUploadsByChat: Map<Long, List<PendingUploadDto>> = emptyMap(),
    val uploadingFile: Boolean = false,
    val recordingVoice: Boolean = false,
    val recordingElapsedMs: Int = 0,
    val voicePlay: VoicePlayState = VoicePlayState(),
    val typingByChat: Map<Long, Set<Long>> = emptyMap(),
    val searchResultsByChat: Map<Long, List<MessageDto>?> = emptyMap(),
    val globalSearchResults: List<GlobalSearchHitDto> = emptyList(),
    val pinnedByChat: Map<Long, List<MessageDto>> = emptyMap(),
    val membersByChat: Map<Long, List<ChatMemberDto>> = emptyMap(),
    val filesByChat: Map<Long, List<MessageFileDto>> = emptyMap(),
    val scheduledByChat: Map<Long, List<ScheduledMessageDto>> = emptyMap(),
    val draftsByChat: Map<Long, String> = emptyMap(),
    val folders: List<ChatFolderDto> = emptyList(),
    val archivedChatIds: Set<Long> = emptySet(),
    val manualUnreadChatIds: Set<Long> = emptySet(),
    val activeSessions: List<ActiveSessionDto> = emptyList(),
    val activeThread: ThreadDto? = null,
    val cacheSizeBytes: Long = 0L,
    val callHistory: List<CallHistoryItemDto> = emptyList(),
    val callChatMessages: List<CallChatMessageDto> = emptyList(),
    val activeCallChat: CallStateDto? = null,
    val incomingCall: CallStateDto? = null,
    val activeCall: CallStateDto? = null,
    val presentation: CallPresentationDto? = null,
    val boardElements: List<BoardElementDto> = emptyList(),
    val kanbanCards: List<KanbanCardDto> = emptyList(),
    val departments: List<DepartmentDto> = emptyList(),
    val selectedDepartmentId: Long? = null,
    val deptKanbanCards: List<KanbanCardDto> = emptyList(),
    val activeKanbanDetails: KanbanCardDetailsDto? = null,
    val protocolWarning: String? = null,
    val screenFrame: ScreenFrame? = null,
    val callMuted: Boolean = false,
    val callSpeaker: Boolean = true,
    val speakingUsers: Set<Long> = emptySet(),
    val availableUpdate: AppUpdateManifest? = null,
    val updatingApp: Boolean = false,
    val error: String? = null,
)

class MessengerViewModel(app: Application) : AndroidViewModel(app) {
    private val sessionStore = SessionStore(app)
    val api = ApiClient(sessionStore)
    private val wsClient = RealtimeWsClient(api, viewModelScope)
    private val audioEngine = CallAudioEngine(app, api, viewModelScope) { speaking ->
        val callId = _state.value.activeCall?.callId ?: return@CallAudioEngine
        wsClient.sendMediaState(callId, _state.value.callMuted, speaking)
        val myId = _state.value.currentUser?.id ?: return@CallAudioEngine
        _state.update { st ->
            val next = if (speaking) st.speakingUsers + myId else st.speakingUsers - myId
            st.copy(speakingUsers = next)
        }
    }
    private val screenReceiver = ScreenShareReceiver(api, viewModelScope)
    private val voicePlayer = VoicePlayer(app, api, viewModelScope)
    private val voiceRecorder = VoiceRecorder(app)
    private var recordingTicker: Job? = null
    private var ringtone: Ringtone? = null
    private var pendingDeepLinkChatId: Long? = null
    private var lastTypingSentMs: Long = 0L
    private val typingExpiryJobs = mutableMapOf<Pair<Long, Long>, Job>()
    private val draftSyncJobs = mutableMapOf<Long, Job>()
    private val inFlightOrFailedImages = mutableSetOf<String>()

    private val _state = MutableStateFlow(
        UiState(
            serverUrl = sessionStore.serverUrl,
            username = sessionStore.lastUsername,
            themeMode = sessionStore.themeMode,
            draftsByChat = sessionStore.loadAllDrafts(),
        ),
    )
    val state: StateFlow<UiState> = _state

    init {
        viewModelScope.launch {
            wsClient.events.collect { handleServerEvent(it) }
        }
        viewModelScope.launch {
            screenReceiver.frame.collect { frame ->
                _state.update { it.copy(screenFrame = frame) }
            }
        }
        viewModelScope.launch {
            voicePlayer.state.collect { vp ->
                _state.update { it.copy(voicePlay = vp) }
            }
        }
        MessengerService.onQuickReply = { chatId, text ->
            sendMessage(chatId, text)
        }
        tryRestoreSession()
        checkForUpdates(silent = true)
        refreshCacheSize()
    }

    fun handleDeepLinkChat(chatId: Long) {
        if (chatId <= 0L) return
        if (_state.value.currentUser != null) {
            openChat(chatId)
        } else {
            pendingDeepLinkChatId = chatId
        }
    }

    private fun startRingtone() {
        stopRingtone()
        runCatching {
            val uri = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
            ringtone = RingtoneManager.getRingtone(getApplication(), uri)?.apply {
                play()
            }
        }
    }

    private fun stopRingtone() {
        runCatching { ringtone?.stop() }
        ringtone = null
    }

    fun checkForUpdates(silent: Boolean = false) {
        viewModelScope.launch {
            runCatching { AppUpdater.checkForUpdate() }
                .onSuccess { manifest ->
                    _state.update { it.copy(availableUpdate = manifest) }
                    if (!silent && manifest == null) {
                        _state.update { it.copy(error = "Установлена актуальная версия") }
                    }
                }
                .onFailure {
                    if (!silent) {
                        _state.update { it.copy(error = "Не удалось проверить обновления") }
                    }
                }
        }
    }

    fun installAvailableUpdate() {
        val manifest = _state.value.availableUpdate ?: return
        if (_state.value.updatingApp) return
        viewModelScope.launch {
            _state.update { it.copy(updatingApp = true, error = null) }
            val res = AppUpdater.downloadAndInstall(getApplication(), manifest)
            _state.update {
                it.copy(
                    updatingApp = false,
                    error = res.exceptionOrNull()?.message,
                )
            }
        }
    }

    private fun tryRestoreSession() {
        if (sessionStore.refreshToken.isNullOrBlank()) {
            _state.update { it.copy(initialized = true) }
            return
        }
        viewModelScope.launch {
            _state.update { it.copy(loading = true, error = null) }
            runCatching { api.refreshSession() }
                .onSuccess { auth ->
                    onAuthenticated(auth.user)
                }
                .onFailure {
                    _state.update { it.copy(initialized = true, loading = false) }
                }
        }
    }

    fun login(serverUrl: String, username: String, password: String) {
        api.baseUrl = serverUrl
        viewModelScope.launch {
            _state.update {
                it.copy(loading = true, error = null, serverUrl = api.baseUrl, username = username)
            }
            runCatching { api.login(username, password) }
                .onSuccess { auth -> onAuthenticated(auth.user) }
                .onFailure { err ->
                    _state.update { it.copy(loading = false, error = err.message ?: "Ошибка входа") }
                }
        }
    }

    private suspend fun onAuthenticated(user: UserSummaryDto) {
        _state.update { it.copy(initialized = true, loading = false, currentUser = user, error = null) }
        MessengerService.update(getApplication(), "В сети (${user.displayName()})", inCall = false)
        wsClient.start()
        checkProtocolCompatibility()
        refreshWorkspace()
        pendingDeepLinkChatId?.let { cid ->
            pendingDeepLinkChatId = null
            openChat(cid)
        }
    }

    fun refreshWorkspace() {
        inFlightOrFailedImages.clear()
        viewModelScope.launch {
            runCatching { api.listDepartments() }
                .onSuccess { depts ->
                    _state.update { st ->
                        val picked = st.selectedDepartmentId
                            ?: st.currentUser?.departmentId
                            ?: depts.firstOrNull()?.id
                        st.copy(departments = depts, selectedDepartmentId = picked)
                    }
                    _state.value.selectedDepartmentId?.let { loadDeptKanban(it) }
                }
        }
        viewModelScope.launch {
            runCatching {
                val users = api.listUsers().associateBy { it.id }
                val chats = api.listChats()
                val history = runCatching { api.listCallHistory() }.getOrDefault(emptyList())
                val wsState = runCatching { api.getWorkspaceState() }.getOrNull()
                listOf(users, chats, history, wsState)
            }.onSuccess { res ->
                @Suppress("UNCHECKED_CAST")
                val users = res[0] as Map<Long, UserSummaryDto>
                @Suppress("UNCHECKED_CAST")
                val chats = res[1] as List<ChatDto>
                @Suppress("UNCHECKED_CAST")
                val history = res[2] as List<CallHistoryItemDto>
                val wsState = res[3] as? ru.vnutrset.android.data.WorkspaceStateDto
                _state.update { st ->
                    val mergedDrafts = st.draftsByChat.toMutableMap()
                    wsState?.drafts?.forEach { (k, v) ->
                        val cid = k.toLongOrNull() ?: return@forEach
                        if (v.isNotBlank() && mergedDrafts[cid].isNullOrBlank()) {
                            mergedDrafts[cid] = v
                            sessionStore.setDraft(cid, v)
                        }
                    }
                    st.copy(
                        users = users,
                        chats = chats,
                        callHistory = history,
                        folders = wsState?.folders ?: st.folders,
                        archivedChatIds = wsState?.archivedChatIds?.toSet() ?: st.archivedChatIds,
                        manualUnreadChatIds = wsState?.manualUnreadChatIds?.toSet() ?: st.manualUnreadChatIds,
                        draftsByChat = mergedDrafts,
                        error = null,
                    )
                }
            }.onFailure { err ->
                _state.update { it.copy(error = err.message) }
            }
        }
    }

    fun refreshCallHistory(filter: String = "all") {
        viewModelScope.launch {
            runCatching { api.listCallHistory(filter) }
                .onSuccess { list -> _state.update { it.copy(callHistory = list) } }
        }
    }

    fun openChat(chatId: Long) {
        _state.update { it.copy(selectedChatId = chatId, activeCallChat = null, activeThread = null) }
        MessengerService.clearChatNotifications(getApplication(), chatId)
        loadChatMembers(chatId)
        viewModelScope.launch {
            runCatching {
                val page = api.listMessages(chatId, limit = 40)
                val call = runCatching { api.getActiveCall(chatId) }.getOrNull()
                val pinned = runCatching { api.listPinned(chatId) }.getOrDefault(emptyList())
                listOf(page.items, page.hasOlder, call, pinned)
            }.onSuccess { res ->
                @Suppress("UNCHECKED_CAST")
                val items = res[0] as List<MessageDto>
                val hasOlder = res[1] as Boolean
                val call = res[2] as CallStateDto?
                @Suppress("UNCHECKED_CAST")
                val pinned = res[3] as List<MessageDto>
                val sorted = items.sortedBy { it.id }
                _state.update { st ->
                    st.copy(
                        messagesByChat = st.messagesByChat + (chatId to sorted),
                        hasOlderByChat = st.hasOlderByChat + (chatId to hasOlder),
                        pinnedByChat = st.pinnedByChat + (chatId to pinned),
                        activeCallChat = call,
                        chats = st.chats.map { if (it.id == chatId) it.copy(unreadCount = 0) else it },
                    )
                }
                sorted.lastOrNull()?.let { last ->
                    viewModelScope.launch { api.markRead(chatId, last.id) }
                }
            }.onFailure { err ->
                _state.update { it.copy(error = err.message) }
            }
        }
    }

    fun closeChat() {
        _state.update { it.copy(selectedChatId = null, activeCallChat = null) }
    }

    fun loadOlderMessages(chatId: Long) {
        val current = _state.value.messagesByChat[chatId].orEmpty()
        val firstId = current.firstOrNull()?.id ?: return
        viewModelScope.launch {
            runCatching { api.listMessages(chatId, beforeId = firstId, limit = 40) }
                .onSuccess { page ->
                    val merged = (page.items + current).distinctBy { it.id }.sortedBy { it.id }
                    _state.update { st ->
                        st.copy(
                            messagesByChat = st.messagesByChat + (chatId to merged),
                            hasOlderByChat = st.hasOlderByChat + (chatId to page.hasOlder),
                        )
                    }
                }
        }
    }

    fun sendMessage(chatId: Long, text: String, replyToId: Long? = null, isSilent: Boolean = false) {
        val pending = _state.value.pendingUploadsByChat[chatId].orEmpty()
        val trimmed = text.trim()
        if (trimmed.isEmpty() && pending.isEmpty()) return
        val tokens = pending.map { it.uploadToken }
        viewModelScope.launch {
            runCatching { api.sendMessage(chatId, trimmed, replyToId, tokens, isSilent = isSilent) }
                .onSuccess { msg ->
                    if (pending.isNotEmpty()) {
                        _state.update { st ->
                            st.copy(pendingUploadsByChat = st.pendingUploadsByChat - chatId)
                        }
                    }
                    upsertMessage(msg)
                }
                .onFailure { err -> _state.update { it.copy(error = err.message) } }
        }
    }

    fun openSavedMessages() {
        viewModelScope.launch {
            runCatching { api.openSavedChat() }
                .onSuccess { chat ->
                    _state.update { st ->
                        val next = if (st.chats.any { it.id == chat.id }) st.chats else listOf(chat) + st.chats
                        st.copy(chats = next)
                    }
                    openChat(chat.id)
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось открыть Избранное") }
                }
        }
    }

    fun loadScheduled(chatId: Long) {
        viewModelScope.launch {
            runCatching { api.listScheduled(chatId) }
                .onSuccess { list ->
                    _state.update { st ->
                        st.copy(scheduledByChat = st.scheduledByChat + (chatId to list))
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось загрузить отложенные") }
                }
        }
    }

    fun scheduleMessage(
        chatId: Long,
        text: String,
        scheduledForIso: String,
        replyToId: Long? = null,
        isSilent: Boolean = false,
    ) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.createScheduled(chatId, trimmed, scheduledForIso, replyToId, isSilent) }
                .onSuccess {
                    loadScheduled(chatId)
                    _state.update { it.copy(error = "Сообщение запланировано") }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось запланировать") }
                }
        }
    }

    fun cancelScheduled(chatId: Long, scheduledId: Long) {
        viewModelScope.launch {
            runCatching { api.cancelScheduled(chatId, scheduledId) }
                .onSuccess {
                    _state.update { st ->
                        val next = st.scheduledByChat[chatId]?.filterNot { it.id == scheduledId }.orEmpty()
                        st.copy(scheduledByChat = st.scheduledByChat + (chatId to next))
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось отменить") }
                }
        }
    }

    fun sendScheduledNow(chatId: Long, scheduledId: Long) {
        viewModelScope.launch {
            runCatching { api.sendScheduledNow(chatId, scheduledId) }
                .onSuccess { msg ->
                    upsertMessage(msg)
                    _state.update { st ->
                        val next = st.scheduledByChat[chatId]?.filterNot { it.id == scheduledId }.orEmpty()
                        st.copy(scheduledByChat = st.scheduledByChat + (chatId to next))
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось отправить сейчас") }
                }
        }
    }

    fun forwardMessage(targetChatId: Long, sourceMessageId: Long) {
        viewModelScope.launch {
            runCatching { api.sendMessage(targetChatId, "", forwardedFromId = sourceMessageId) }
                .onSuccess { msg ->
                    upsertMessage(msg)
                    _state.update { it.copy(error = "Сообщение переслано") }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось переслать") }
                }
        }
    }

    fun createGroupChat(name: String, memberIds: List<Long>) {
        val clean = name.trim()
        if (clean.isEmpty() || memberIds.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.createGroupChat(clean, memberIds) }
                .onSuccess { chat ->
                    _state.update { st ->
                        val next = if (st.chats.any { it.id == chat.id }) st.chats else listOf(chat) + st.chats
                        st.copy(chats = next)
                    }
                    openChat(chat.id)
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось создать группу") }
                }
        }
    }

    fun createPoll(
        chatId: Long,
        question: String,
        options: List<String>,
        isAnonymous: Boolean,
        allowsMultiple: Boolean,
    ) {
        val cleanQ = question.trim()
        val cleanOpts = options.map { it.trim() }.filter { it.isNotEmpty() }
        if (cleanQ.isEmpty() || cleanOpts.size < 2) {
            _state.update { it.copy(error = "Укажите вопрос и минимум 2 варианта") }
            return
        }
        viewModelScope.launch {
            runCatching { api.createPoll(chatId, cleanQ, cleanOpts, isAnonymous, allowsMultiple) }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось создать опрос") }
                }
        }
    }

    fun openOrCreateDirectChat(peerUserId: Long) {
        val existing = _state.value.chats.find { it.chatType == "direct" && it.peerUserId == peerUserId }
        if (existing != null) {
            openChat(existing.id)
            return
        }
        viewModelScope.launch {
            runCatching { api.createDirectChat(peerUserId) }
                .onSuccess { chat ->
                    _state.update { st ->
                        val next = if (st.chats.any { it.id == chat.id }) st.chats else listOf(chat) + st.chats
                        st.copy(chats = next)
                    }
                    openChat(chat.id)
                }
                .onFailure { err -> _state.update { it.copy(error = err.message ?: "Не удалось открыть чат") } }
        }
    }

    fun attachDocument(chatId: Long, uri: Uri) {
        viewModelScope.launch {
            _state.update { it.copy(uploadingFile = true, error = null) }
            val res = withContext(Dispatchers.IO) {
                runCatching {
                    val cr = getApplication<Application>().contentResolver
                    var displayName = "file.bin"
                    cr.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                        if (c.moveToFirst()) {
                            c.getString(0)?.takeIf { it.isNotBlank() }?.let { displayName = it }
                        }
                    }
                    val mime = cr.getType(uri) ?: "application/octet-stream"
                    val bytes = cr.openInputStream(uri)?.use { it.readBytes() }
                        ?: error("Не удалось прочитать файл")
                    api.uploadFile(chatId, displayName, mime, bytes)
                }
            }
            res.onSuccess { uploaded ->
                _state.update { st ->
                    val list = st.pendingUploadsByChat[chatId].orEmpty() + uploaded
                    st.copy(
                        uploadingFile = false,
                        pendingUploadsByChat = st.pendingUploadsByChat + (chatId to list),
                    )
                }
            }.onFailure { err ->
                _state.update { it.copy(uploadingFile = false, error = err.message ?: "Ошибка загрузки файла") }
            }
        }
    }

    fun removePendingUpload(chatId: Long, token: String) {
        _state.update { st ->
            val next = st.pendingUploadsByChat[chatId].orEmpty().filterNot { it.uploadToken == token }
            st.copy(pendingUploadsByChat = st.pendingUploadsByChat + (chatId to next))
        }
    }

    fun downloadAndOpenFile(file: MessageFileDto) {
        viewModelScope.launch {
            runCatching {
                val bytes = api.downloadAuthorized(file.downloadUrl)
                val ctx = getApplication<Application>()
                val dir = File(ctx.cacheDir, "downloads").apply { mkdirs() }
                val safeName = file.fileName.replace(Regex("""[\\/:*?"<>|]"""), "_")
                val dest = File(dir, "${file.id}_$safeName")
                dest.writeBytes(bytes)
                val uri = FileProvider.getUriForFile(ctx, "${ctx.packageName}.fileprovider", dest)
                val intent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, file.contentType.ifBlank { "*/*" })
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                ctx.startActivity(intent)
            }.onFailure { err ->
                _state.update { it.copy(error = err.message ?: "Не удалось открыть файл") }
            }
        }
    }

    fun toggleVoicePlayback(messageId: Long, downloadUrl: String, durationMs: Int) {
        voicePlayer.toggle(messageId, downloadUrl, durationMs)
    }

    fun cycleVoiceSpeed() {
        voicePlayer.cycleSpeed()
    }

    fun seekVoice(messageId: Long, fraction: Float) {
        voicePlayer.seekToFraction(messageId, fraction)
    }

    fun loadChatMembers(chatId: Long) {
        viewModelScope.launch {
            runCatching { api.listChatMembers(chatId) }
                .onSuccess { members ->
                    _state.update { st ->
                        st.copy(membersByChat = st.membersByChat + (chatId to members))
                    }
                }
        }
    }

    fun addChatMember(chatId: Long, userId: Long) {
        viewModelScope.launch {
            runCatching { api.addChatMember(chatId, userId) }
                .onSuccess {
                    loadChatMembers(chatId)
                    _state.update { it.copy(error = "Участник добавлен") }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось добавить участника") }
                }
        }
    }

    fun removeChatMember(chatId: Long, userId: Long) {
        viewModelScope.launch {
            runCatching { api.removeChatMember(chatId, userId) }
                .onSuccess {
                    val myId = _state.value.currentUser?.id
                    if (userId == myId) {
                        _state.update { st ->
                            st.copy(
                                chats = st.chats.filterNot { it.id == chatId },
                                membersByChat = st.membersByChat - chatId,
                                selectedChatId = if (st.selectedChatId == chatId) null else st.selectedChatId,
                                error = "Вы покинули группу",
                            )
                        }
                    } else {
                        loadChatMembers(chatId)
                        _state.update { it.copy(error = "Участник исключён") }
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось удалить участника") }
                }
        }
    }

    fun setChatMemberRole(chatId: Long, userId: Long, role: String) {
        viewModelScope.launch {
            runCatching { api.setChatMemberRole(chatId, userId, role) }
                .onSuccess {
                    loadChatMembers(chatId)
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось сменить роль") }
                }
        }
    }

    fun deleteGroupChat(chatId: Long) {
        viewModelScope.launch {
            runCatching { api.deleteChat(chatId) }
                .onSuccess {
                    _state.update { st ->
                        st.copy(
                            chats = st.chats.filterNot { it.id == chatId },
                            membersByChat = st.membersByChat - chatId,
                            selectedChatId = if (st.selectedChatId == chatId) null else st.selectedChatId,
                            error = "Группа удалена",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось удалить группу") }
                }
        }
    }

    fun updateGroupChat(
        chatId: Long,
        name: String,
        showHistory: Boolean,
        permissions: UpdateChatPermissionsRequest,
    ) {
        viewModelScope.launch {
            runCatching { api.updateChat(chatId, name, showHistory, permissions) }
                .onSuccess { updated ->
                    _state.update { st ->
                        st.copy(
                            chats = st.chats.map { if (it.id == updated.id) updated else it },
                            error = "Настройки группы сохранены",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось обновить группу") }
                }
        }
    }

    private suspend fun readImageUri(uri: Uri): Triple<String, String, ByteArray> =
        withContext(Dispatchers.IO) {
            val cr = getApplication<Application>().contentResolver
            var displayName = "avatar.jpg"
            cr.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) {
                    c.getString(0)?.takeIf { it.isNotBlank() }?.let { displayName = it }
                }
            }
            val mime = cr.getType(uri) ?: "image/jpeg"
            val bytes = cr.openInputStream(uri)?.use { it.readBytes() }
                ?: error("Не удалось прочитать изображение")
            Triple(displayName, mime, bytes)
        }

    fun uploadMyAvatar(uri: Uri) {
        viewModelScope.launch {
            runCatching {
                val (name, mime, bytes) = readImageUri(uri)
                val resp = api.uploadMyAvatar(name, mime, bytes)
                resp.avatarUrl to BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
            }.onSuccess { (url, bmp) ->
                if (url != null) {
                    inFlightOrFailedImages.remove(url)
                    _state.update { st ->
                        val me = st.currentUser?.copy(avatarUrl = url)
                        val nextUsers = if (me != null) st.users + (me.id to me) else st.users
                        val nextCache = if (bmp != null) st.imageCache + (url to bmp) else st.imageCache - url
                        st.copy(
                            currentUser = me,
                            users = nextUsers,
                            imageCache = nextCache,
                            error = "Аватар обновлён",
                        )
                    }
                    if (bmp == null) ensureImageLoaded(url)
                }
            }.onFailure { err ->
                _state.update { it.copy(error = err.message ?: "Не удалось загрузить аватар") }
            }
        }
    }

    fun deleteMyAvatar() {
        viewModelScope.launch {
            val prevUrl = _state.value.currentUser?.avatarUrl
            runCatching { api.deleteMyAvatar() }
                .onSuccess {
                    if (prevUrl != null) inFlightOrFailedImages.remove(prevUrl)
                    _state.update { st ->
                        val me = st.currentUser?.copy(avatarUrl = null)
                        val nextUsers = if (me != null) st.users + (me.id to me) else st.users
                        val nextCache = if (prevUrl != null) st.imageCache - prevUrl else st.imageCache
                        st.copy(
                            currentUser = me,
                            users = nextUsers,
                            imageCache = nextCache,
                            error = "Аватар удалён",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось удалить аватар") }
                }
        }
    }

    fun uploadChatAvatar(chatId: Long, uri: Uri) {
        viewModelScope.launch {
            runCatching {
                val (name, mime, bytes) = readImageUri(uri)
                val resp = api.uploadChatAvatar(chatId, name, mime, bytes)
                resp.avatarUrl to BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
            }.onSuccess { (url, bmp) ->
                if (url != null) {
                    inFlightOrFailedImages.remove(url)
                    _state.update { st ->
                        val nextCache = if (bmp != null) st.imageCache + (url to bmp) else st.imageCache - url
                        st.copy(
                            chats = st.chats.map { if (it.id == chatId) it.copy(avatarUrl = url) else it },
                            imageCache = nextCache,
                            error = "Аватар группы обновлён",
                        )
                    }
                    if (bmp == null) ensureImageLoaded(url)
                }
            }.onFailure { err ->
                _state.update { it.copy(error = err.message ?: "Не удалось загрузить аватар группы") }
            }
        }
    }

    fun deleteChatAvatar(chatId: Long) {
        viewModelScope.launch {
            val prevUrl = _state.value.chats.find { it.id == chatId }?.avatarUrl
            runCatching { api.deleteChatAvatar(chatId) }
                .onSuccess {
                    if (prevUrl != null) inFlightOrFailedImages.remove(prevUrl)
                    _state.update { st ->
                        val nextCache = if (prevUrl != null) st.imageCache - prevUrl else st.imageCache
                        st.copy(
                            chats = st.chats.map { if (it.id == chatId) it.copy(avatarUrl = null) else it },
                            imageCache = nextCache,
                            error = "Аватар группы удалён",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось удалить аватар группы") }
                }
        }
    }

    fun startVoiceRecording() {
        voicePlayer.stop()
        voiceRecorder.start()
            .onSuccess {
                _state.update { it.copy(recordingVoice = true, recordingElapsedMs = 0, error = null) }
                recordingTicker?.cancel()
                recordingTicker = viewModelScope.launch {
                    while (isActive) {
                        voiceRecorder.sampleAmplitude()
                        _state.update { it.copy(recordingElapsedMs = voiceRecorder.elapsedMs()) }
                        delay(150L)
                    }
                }
            }
            .onFailure { err ->
                _state.update { it.copy(error = err.message ?: "Не удалось начать запись") }
            }
    }

    fun cancelVoiceRecording() {
        recordingTicker?.cancel()
        recordingTicker = null
        voiceRecorder.cancel()
        _state.update { it.copy(recordingVoice = false, recordingElapsedMs = 0) }
    }

    fun stopAndSendVoice(chatId: Long, replyToId: Long? = null) {
        recordingTicker?.cancel()
        recordingTicker = null
        _state.update { it.copy(recordingVoice = false, recordingElapsedMs = 0) }
        val recorded = voiceRecorder.stopAndRead().getOrElse { err ->
            _state.update { it.copy(error = err.message ?: "Ошибка записи голосового") }
            return
        }
        viewModelScope.launch {
            runCatching { api.uploadVoice(chatId, recorded.bytes, recorded.durationMs, recorded.waveform, replyToId) }
                .onSuccess { msg -> upsertMessage(msg) }
                .onFailure { err -> _state.update { it.copy(error = err.message ?: "Не удалось отправить голосовое") } }
        }
    }

    fun sendTimerToggle() {
        val callId = _state.value.activeCall?.callId ?: return
        viewModelScope.launch {
            runCatching { api.sendActivityAction(callId, """{"action":"timer_toggle"}""") }
                .onSuccess { pres -> if (pres != null) _state.update { it.copy(presentation = pres) } }
                .onFailure { err -> _state.update { it.copy(error = err.message) } }
        }
    }

    fun sendPokerVote(card: String) {
        val callId = _state.value.activeCall?.callId ?: return
        viewModelScope.launch {
            runCatching { api.sendActivityAction(callId, """{"action":"poker_vote","card":"$card"}""") }
                .onSuccess { pres -> if (pres != null) _state.update { it.copy(presentation = pres) } }
                .onFailure { err -> _state.update { it.copy(error = err.message) } }
        }
    }

    fun sendPokerReveal() {
        val callId = _state.value.activeCall?.callId ?: return
        viewModelScope.launch {
            runCatching { api.sendActivityAction(callId, """{"action":"poker_reveal"}""") }
                .onSuccess { pres -> if (pres != null) _state.update { it.copy(presentation = pres) } }
                .onFailure { err -> _state.update { it.copy(error = err.message) } }
        }
    }

    fun startPresentation(kindJson: String, force: Boolean = false) {
        val callId = _state.value.activeCall?.callId ?: return
        viewModelScope.launch {
            val body = """{"kind":$kindJson,"force":$force}"""
            runCatching { api.setPresentation(callId, body) }
                .onSuccess { pres ->
                    _state.update { it.copy(presentation = pres) }
                    if (pres?.kind is PresentationKind.Whiteboard) {
                        val els = runCatching { api.listCallBoard(callId) }.getOrDefault(emptyList())
                        _state.update { it.copy(boardElements = els) }
                    } else if (pres?.kind is PresentationKind.Kanban) {
                        val cards = runCatching { api.listKanbanCards(pres.kind.departmentId) }.getOrDefault(emptyList())
                        _state.update { it.copy(kanbanCards = cards) }
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось запустить показ") }
                }
        }
    }

    fun stopPresentation() {
        val callId = _state.value.activeCall?.callId ?: return
        viewModelScope.launch {
            runCatching { api.stopPresentation(callId) }
                .onSuccess {
                    _state.update {
                        it.copy(
                            presentation = null,
                            boardElements = emptyList(),
                            kanbanCards = emptyList(),
                            activeKanbanDetails = null,
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось остановить показ") }
                }
        }
    }

    fun addBoardStroke(colorHex: String, points: List<BoardPointDto>) {
        val callId = _state.value.activeCall?.callId ?: return
        val myId = _state.value.currentUser?.id ?: return
        if (points.size < 2) return
        val id = java.util.UUID.randomUUID().toString()
        val ptsJson = points.joinToString(",") { """{"x":${it.x},"y":${it.y}}""" }
        val opJson = """{"op":"upsert","element":{"id":"$id","author_id":$myId,"version":1,"color":"$colorHex","stroke_width":3.5,"z_index":${_state.value.boardElements.size},"kind":{"shape":"stroke","points":[$ptsJson]}}}"""
        val localEl = BoardElementDto(
            id = id,
            color = colorHex,
            strokeWidth = 3.5f,
            zIndex = _state.value.boardElements.size,
            shape = "stroke",
            points = points,
        )
        _state.update { it.copy(boardElements = it.boardElements + localEl) }
        viewModelScope.launch {
            runCatching { api.applyBoardOp(callId, opJson) }
                .onFailure { err -> _state.update { it.copy(error = err.message ?: "Ошибка рисования") } }
        }
    }

    fun clearBoard() {
        val callId = _state.value.activeCall?.callId ?: return
        _state.update { it.copy(boardElements = emptyList()) }
        viewModelScope.launch {
            runCatching { api.applyBoardOp(callId, """{"op":"clear"}""") }
                .onFailure { err -> _state.update { it.copy(error = err.message ?: "Ошибка очистки доски") } }
        }
    }

    fun kickCallParticipant(userId: Long) {
        val callId = _state.value.activeCall?.callId ?: return
        viewModelScope.launch {
            runCatching { api.kickParticipant(callId, userId) }
                .onSuccess { _state.update { it.copy(error = "Участник исключён из звонка") } }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось исключить участника") }
                }
        }
    }

    fun toggleReaction(chatId: Long, messageId: Long, emoji: String) {
        viewModelScope.launch {
            runCatching { api.toggleReaction(chatId, messageId, emoji) }
        }
    }

    fun editMessage(chatId: Long, messageId: Long, newContent: String) {
        val trimmed = newContent.trim()
        if (trimmed.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.editMessage(chatId, messageId, trimmed) }
                .onSuccess { updated -> upsertMessage(updated) }
                .onFailure { err -> _state.update { it.copy(error = err.message ?: "Не удалось изменить сообщение") } }
        }
    }

    fun deleteMessage(chatId: Long, messageId: Long) {
        viewModelScope.launch {
            runCatching { api.deleteMessage(chatId, messageId) }
                .onSuccess {
                    _state.update { st ->
                        val list = st.messagesByChat[chatId]?.filterNot { it.id == messageId } ?: return@update st
                        st.copy(messagesByChat = st.messagesByChat + (chatId to list))
                    }
                }
                .onFailure { err -> _state.update { it.copy(error = err.message ?: "Не удалось удалить сообщение") } }
        }
    }

    fun notifyTyping(chatId: Long) {
        val now = System.currentTimeMillis()
        if (now - lastTypingSentMs < 2_500L) return
        lastTypingSentMs = now
        wsClient.sendTyping(chatId, true)
    }

    fun searchInChat(chatId: Long, query: String) {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) {
            clearChatSearch(chatId)
            return
        }
        viewModelScope.launch {
            runCatching { api.searchInChat(chatId, trimmed) }
                .onSuccess { items ->
                    _state.update { st ->
                        st.copy(searchResultsByChat = st.searchResultsByChat + (chatId to items))
                    }
                }
                .onFailure { err -> _state.update { it.copy(error = err.message ?: "Ошибка поиска") } }
        }
    }

    fun clearChatSearch(chatId: Long) {
        _state.update { st ->
            st.copy(searchResultsByChat = st.searchResultsByChat - chatId)
        }
    }

    fun searchGlobal(query: String) {
        val trimmed = query.trim()
        if (trimmed.length < 2) {
            _state.update { it.copy(globalSearchResults = emptyList()) }
            return
        }
        viewModelScope.launch {
            runCatching { api.searchGlobal(trimmed) }
                .onSuccess { hits -> _state.update { it.copy(globalSearchResults = hits) } }
        }
    }

    fun togglePin(chatId: Long, messageId: Long, currentlyPinned: Boolean) {
        viewModelScope.launch {
            runCatching {
                if (currentlyPinned) api.unpinMessage(chatId, messageId) else api.pinMessage(chatId, messageId)
            }.onSuccess {
                refreshPinned(chatId)
            }.onFailure { err ->
                _state.update { it.copy(error = err.message ?: "Не удалось изменить закреп") }
            }
        }
    }

    private fun refreshPinned(chatId: Long) {
        viewModelScope.launch {
            runCatching { api.listPinned(chatId) }
                .onSuccess { pinned ->
                    _state.update { st ->
                        st.copy(pinnedByChat = st.pinnedByChat + (chatId to pinned))
                    }
                }
        }
    }

    fun votePollOption(chatId: Long, messageId: Long, poll: PollDto, optionId: Long) {
        viewModelScope.launch {
            val nextOptions = if (poll.allowsMultipleAnswers) {
                val cur = poll.myOptionIds.toMutableSet()
                if (!cur.add(optionId)) cur.remove(optionId)
                cur.toList()
            } else {
                if (poll.myOptionIds.contains(optionId)) emptyList() else listOf(optionId)
            }
            runCatching {
                if (nextOptions.isEmpty()) api.retractPollVote(poll.id) else api.votePoll(poll.id, nextOptions)
            }.onSuccess { updated ->
                applyPollUpdate(chatId, messageId, updated)
            }.onFailure { err ->
                _state.update { it.copy(error = err.message ?: "Ошибка голосования") }
            }
        }
    }

    private fun applyPollUpdate(chatId: Long, messageId: Long, poll: PollDto) {
        _state.update { st ->
            val list = st.messagesByChat[chatId]?.map { m ->
                if (m.id == messageId) m.copy(poll = poll) else m
            } ?: return@update st
            st.copy(messagesByChat = st.messagesByChat + (chatId to list))
        }
    }

    fun setMyStatus(statusType: String) {
        viewModelScope.launch {
            runCatching { api.setMyStatus(statusType) }
                .onSuccess {
                    _state.update { st ->
                        val me = st.currentUser?.copy(statusType = statusType)
                        val nextUsers = if (me != null) st.users + (me.id to me) else st.users
                        st.copy(currentUser = me, users = nextUsers)
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось сменить статус") }
                }
        }
    }

    fun sendCallChatMessage(text: String) {
        val callId = _state.value.activeCall?.callId ?: return
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.sendCallChat(callId, trimmed) }
                .onSuccess { msg ->
                    _state.update { st ->
                        val next = if (st.callChatMessages.any { it.id == msg.id }) {
                            st.callChatMessages
                        } else {
                            st.callChatMessages + msg
                        }
                        st.copy(callChatMessages = next)
                    }
                }
                .onFailure { err -> _state.update { it.copy(error = err.message) } }
        }
    }

    fun ensureImageLoaded(url: String) {
        if (url.isBlank() || _state.value.imageCache.containsKey(url) || !inFlightOrFailedImages.add(url)) return
        viewModelScope.launch {
            runCatching {
                val bytes = api.downloadAuthorized(url)
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
            }.onSuccess { bmp ->
                if (bmp != null) {
                    inFlightOrFailedImages.remove(url)
                    _state.update { st ->
                        val next = if (st.imageCache.size > 64) {
                            st.imageCache.entries.drop(16).associate { it.key to it.value }
                        } else {
                            st.imageCache
                        }
                        st.copy(imageCache = next + (url to bmp))
                    }
                }
            }
        }
    }

    fun startOrJoinChatCall(chatId: Long) {
        viewModelScope.launch {
            runCatching {
                val existing = api.getActiveCall(chatId)
                if (existing != null) {
                    api.joinCall(existing.callId)
                    existing
                } else {
                    val creds = api.startCall(chatId)
                    CallStateDto(
                        callId = creds.callId,
                        chatId = chatId,
                        initiatorId = _state.value.currentUser?.id ?: 0L,
                        participantIds = listOfNotNull(_state.value.currentUser?.id),
                    )
                }
            }.onSuccess { call ->
                enterCall(call)
            }.onFailure { err ->
                _state.update { it.copy(error = err.message ?: "Не удалось начать звонок") }
            }
        }
    }

    fun acceptIncomingCall() {
        val inc = _state.value.incomingCall ?: return
        stopRingtone()
        MessengerService.cancelIncomingCall(getApplication())
        viewModelScope.launch {
            runCatching {
                api.joinCall(inc.callId)
                inc
            }.onSuccess { call -> enterCall(call) }
                .onFailure { err ->
                    _state.update { it.copy(incomingCall = null, error = err.message) }
                }
        }
    }

    fun declineIncomingCall() {
        stopRingtone()
        MessengerService.cancelIncomingCall(getApplication())
        _state.update { it.copy(incomingCall = null) }
    }

    private suspend fun enterCall(call: CallStateDto) {
        stopRingtone()
        val pres = runCatching { api.getPresentation(call.callId) }.getOrNull()
        val callChat = runCatching { api.listCallChat(call.callId) }.getOrDefault(emptyList())
        val board = if (pres?.kind is PresentationKind.Whiteboard) {
            runCatching { api.listCallBoard(call.callId) }.getOrDefault(emptyList())
        } else {
            emptyList()
        }
        val kanban = if (pres?.kind is PresentationKind.Kanban) {
            runCatching { api.listKanbanCards(pres.kind.departmentId) }.getOrDefault(emptyList())
        } else {
            emptyList()
        }
        _state.update {
            it.copy(
                incomingCall = null,
                activeCall = call,
                presentation = pres,
                callChatMessages = callChat,
                boardElements = board,
                kanbanCards = kanban,
                callMuted = false,
                callSpeaker = true,
            )
        }
        audioEngine.start(call.callId, initialMuted = false, speakerOn = true)
        wsClient.sendMediaState(call.callId, isMuted = false, isSpeaking = false)
        if (pres?.kind is PresentationKind.Screen) {
            screenReceiver.start(call.callId)
        }
        MessengerService.update(getApplication(), "Идёт голосовой звонок", inCall = true)
    }

    fun toggleMute() {
        val next = !_state.value.callMuted
        _state.update { it.copy(callMuted = next) }
        audioEngine.setMuted(next)
        _state.value.activeCall?.let { call ->
            wsClient.sendMediaState(call.callId, next, false)
        }
    }

    fun toggleSpeaker() {
        val next = !_state.value.callSpeaker
        _state.update { it.copy(callSpeaker = next) }
        audioEngine.setSpeakerphone(next)
    }

    fun leaveCall(endForAll: Boolean = false) {
        val call = _state.value.activeCall ?: return
        audioEngine.stop()
        screenReceiver.stop()
        _state.update {
            it.copy(
                activeCall = null,
                presentation = null,
                callChatMessages = emptyList(),
                boardElements = emptyList(),
                kanbanCards = emptyList(),
                activeKanbanDetails = null,
                screenFrame = null,
                speakingUsers = emptySet(),
            )
        }
        MessengerService.update(getApplication(), "В сети", inCall = false)
        viewModelScope.launch {
            if (endForAll) api.endCall(call.callId) else api.leaveCall(call.callId)
        }
    }

    fun setThemeMode(mode: String) {
        val clean = if (mode == "light" || mode == "system") mode else "dark"
        sessionStore.themeMode = clean
        _state.update { it.copy(themeMode = clean) }
    }

    fun updateDraft(chatId: Long, text: String) {
        sessionStore.setDraft(chatId, text)
        _state.update { st ->
            val next = if (text.isBlank()) st.draftsByChat - chatId else st.draftsByChat + (chatId to text)
            st.copy(draftsByChat = next)
        }
        draftSyncJobs.remove(chatId)?.cancel()
        if (text.isBlank()) {
            viewModelScope.launch { api.saveChatDraft(chatId, "") }
        } else {
            draftSyncJobs[chatId] = viewModelScope.launch {
                delay(900L)
                api.saveChatDraft(chatId, text)
            }
        }
    }

    fun refreshWorkspaceState() {
        viewModelScope.launch {
            runCatching { api.getWorkspaceState() }
                .onSuccess { wsState ->
                    _state.update { st ->
                        val mergedDrafts = st.draftsByChat.toMutableMap()
                        wsState.drafts.forEach { (k, v) ->
                            val cid = k.toLongOrNull() ?: return@forEach
                            if (v.isNotBlank() && mergedDrafts[cid].isNullOrBlank()) {
                                mergedDrafts[cid] = v
                                sessionStore.setDraft(cid, v)
                            }
                        }
                        st.copy(
                            folders = wsState.folders,
                            archivedChatIds = wsState.archivedChatIds.toSet(),
                            manualUnreadChatIds = wsState.manualUnreadChatIds.toSet(),
                            draftsByChat = mergedDrafts,
                        )
                    }
                }
        }
    }

    fun toggleChatArchived(chatId: Long) {
        val next = !_state.value.archivedChatIds.contains(chatId)
        viewModelScope.launch {
            runCatching { api.updateChatState(chatId, isArchived = next) }
                .onSuccess {
                    _state.update { st ->
                        val set = if (next) st.archivedChatIds + chatId else st.archivedChatIds - chatId
                        st.copy(
                            archivedChatIds = set,
                            error = if (next) "Чат в архиве" else "Чат возвращён из архива",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось обновить архив") }
                }
        }
    }

    fun toggleChatManualUnread(chatId: Long) {
        val next = !_state.value.manualUnreadChatIds.contains(chatId)
        viewModelScope.launch {
            runCatching { api.updateChatState(chatId, isManualUnread = next) }
                .onSuccess {
                    _state.update { st ->
                        val set = if (next) st.manualUnreadChatIds + chatId else st.manualUnreadChatIds - chatId
                        st.copy(manualUnreadChatIds = set)
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось обновить отметку") }
                }
        }
    }

    fun createFolder(name: String) {
        val clean = name.trim()
        if (clean.isEmpty()) return
        val nextFolders = _state.value.folders + ChatFolderDto(id = 0, name = clean, chatIds = emptyList())
        viewModelScope.launch {
            runCatching { api.replaceFolders(nextFolders) }
                .onSuccess { saved ->
                    _state.update { it.copy(folders = saved, error = "Папка создана") }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось создать папку") }
                }
        }
    }

    fun deleteFolder(folderId: Long) {
        val nextFolders = _state.value.folders.filterNot { it.id == folderId }
        viewModelScope.launch {
            runCatching { api.replaceFolders(nextFolders) }
                .onSuccess { saved ->
                    _state.update { it.copy(folders = saved, error = "Папка удалена") }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось удалить папку") }
                }
        }
    }

    fun toggleChatInFolder(chatId: Long, folderId: Long) {
        val nextFolders = _state.value.folders.map { f ->
            if (f.id == folderId) {
                val ids = if (f.chatIds.contains(chatId)) f.chatIds - chatId else f.chatIds + chatId
                f.copy(chatIds = ids)
            } else {
                f
            }
        }
        viewModelScope.launch {
            runCatching { api.replaceFolders(nextFolders) }
                .onSuccess { saved -> _state.update { it.copy(folders = saved) } }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось обновить папку") }
                }
        }
    }

    fun loadActiveSessions() {
        viewModelScope.launch {
            runCatching { api.listSessions() }
                .onSuccess { list -> _state.update { it.copy(activeSessions = list) } }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось загрузить сессии") }
                }
        }
    }

    fun revokeSession(familyId: String) {
        viewModelScope.launch {
            runCatching { api.revokeSession(familyId) }
                .onSuccess {
                    _state.update { st ->
                        st.copy(
                            activeSessions = st.activeSessions.filterNot { it.familyId == familyId },
                            error = "Сессия завершена",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось завершить сессию") }
                }
        }
    }

    fun revokeOtherSessions() {
        viewModelScope.launch {
            runCatching { api.revokeOtherSessions() }
                .onSuccess { count ->
                    loadActiveSessions()
                    _state.update { it.copy(error = "Завершено сессий: $count") }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось завершить остальные сессии") }
                }
        }
    }

    fun toggleChatNotifications(chatId: Long) {
        val cur = _state.value.chats.find { it.id == chatId } ?: return
        val nextEnabled = !cur.notificationsEnabled
        viewModelScope.launch {
            runCatching { api.setChatNotifications(chatId, nextEnabled) }
                .onSuccess {
                    _state.update { st ->
                        st.copy(
                            chats = st.chats.map {
                                if (it.id == chatId) it.copy(notificationsEnabled = nextEnabled) else it
                            },
                            error = if (nextEnabled) "Уведомления включены" else "Уведомления отключены",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось изменить уведомления") }
                }
        }
    }

    fun loadChatFiles(chatId: Long) {
        viewModelScope.launch {
            runCatching { api.listChatFiles(chatId, limit = 60) }
                .onSuccess { files ->
                    _state.update { st ->
                        st.copy(filesByChat = st.filesByChat + (chatId to files))
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось загрузить файлы") }
                }
        }
    }

    fun openThread(chatId: Long, messageId: Long) {
        viewModelScope.launch {
            runCatching { api.getThread(chatId, messageId) }
                .onSuccess { thread -> _state.update { it.copy(activeThread = thread) } }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось открыть тред") }
                }
        }
    }

    fun closeThread() {
        _state.update { it.copy(activeThread = null) }
    }

    fun sendThreadReply(chatId: Long, rootMessageId: Long, text: String) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.sendMessage(chatId, trimmed, replyToId = rootMessageId) }
                .onSuccess { msg ->
                    upsertMessage(msg)
                    _state.update { st ->
                        val thr = st.activeThread
                        val nextThr = if (thr != null && thr.root.id == rootMessageId) {
                            val nextReplies = if (thr.replies.any { it.id == msg.id }) {
                                thr.replies
                            } else {
                                (thr.replies + msg).sortedBy { it.id }
                            }
                            thr.copy(root = thr.root.copy(replyCount = nextReplies.size), replies = nextReplies)
                        } else {
                            thr
                        }
                        val nextMsgs = st.messagesByChat[chatId]?.map { m ->
                            if (m.id == rootMessageId) m.copy(replyCount = maxOf(m.replyCount, nextThr?.replies?.size ?: (m.replyCount + 1))) else m
                        }
                        st.copy(
                            activeThread = nextThr,
                            messagesByChat = if (nextMsgs != null) st.messagesByChat + (chatId to nextMsgs) else st.messagesByChat,
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось отправить ответ") }
                }
        }
    }

    fun refreshCacheSize() {
        viewModelScope.launch(Dispatchers.IO) {
            val cacheDir = getApplication<Application>().cacheDir
            val diskBytes = listOf("voice", "downloads").sumOf { sub ->
                val dir = File(cacheDir, sub)
                if (dir.exists()) dir.walkTopDown().filter { it.isFile }.sumOf { it.length() } else 0L
            }
            val memBytes = _state.value.imageCache.values.sumOf { it.allocationByteCount.toLong() }
            _state.update { it.copy(cacheSizeBytes = diskBytes + memBytes) }
        }
    }

    fun clearCache() {
        viewModelScope.launch(Dispatchers.IO) {
            val cacheDir = getApplication<Application>().cacheDir
            listOf("voice", "downloads").forEach { sub ->
                File(cacheDir, sub).deleteRecursively()
            }
            inFlightOrFailedImages.clear()
            _state.update { it.copy(imageCache = emptyMap(), cacheSizeBytes = 0L, error = "Кэш очищен") }
        }
    }

    private fun checkProtocolCompatibility() {
        viewModelScope.launch {
            runCatching { api.fetchMeta() }
                .onSuccess { meta ->
                    val warning = if (meta.protocolVersion != ApiClient.EXPECTED_PROTOCOL_VERSION) {
                        "Версия протокола сервера (${meta.protocolVersion}) отличается от клиента (${ApiClient.EXPECTED_PROTOCOL_VERSION}). Обновите приложение."
                    } else {
                        null
                    }
                    _state.update { it.copy(protocolWarning = warning) }
                }
        }
    }

    fun closePoll(chatId: Long, messageId: Long, pollId: Long) {
        viewModelScope.launch {
            runCatching { api.closePoll(pollId) }
                .onSuccess { updated ->
                    applyPollUpdate(chatId, messageId, updated)
                    _state.update { it.copy(error = "Опрос закрыт") }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось закрыть опрос") }
                }
        }
    }

    fun openKanbanCard(deptId: Long, cardId: Long) {
        viewModelScope.launch {
            runCatching { api.getKanbanCardDetails(deptId, cardId) }
                .onSuccess { details -> _state.update { it.copy(activeKanbanDetails = details) } }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось загрузить задачу") }
                }
        }
    }

    fun closeKanbanCard() {
        _state.update { it.copy(activeKanbanDetails = null) }
    }

    fun selectDepartment(deptId: Long) {
        _state.update { it.copy(selectedDepartmentId = deptId) }
        loadDeptKanban(deptId)
    }

    fun loadDeptKanban(deptId: Long) {
        viewModelScope.launch {
            runCatching { api.listKanbanCards(deptId) }
                .onSuccess { cards ->
                    _state.update { st ->
                        if (st.selectedDepartmentId == deptId) st.copy(deptKanbanCards = cards) else st
                    }
                }
        }
    }

    fun createKanbanCard(deptId: Long, title: String, description: String, priority: String) {
        val clean = title.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.createKanbanCard(deptId, clean, description, priority, "todo") }
                .onSuccess { card ->
                    _state.update { st ->
                        val next = if (st.selectedDepartmentId == deptId) st.deptKanbanCards + card else st.deptKanbanCards
                        st.copy(deptKanbanCards = next, error = "Задача создана")
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось создать задачу") }
                }
        }
    }

    fun updateMyProfile(surname: String, name: String, midname: String) {
        viewModelScope.launch {
            runCatching { api.updateMyProfile(surname, name, midname) }
                .onSuccess { updated ->
                    _state.update { st ->
                        st.copy(
                            currentUser = updated,
                            users = st.users + (updated.id to updated),
                            error = "Профиль обновлён",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось обновить профиль") }
                }
        }
    }

    fun changePassword(currentPassword: String, newPassword: String) {
        if (currentPassword.isBlank() || newPassword.length < 6) {
            _state.update { it.copy(error = "Новый пароль должен быть не короче 6 символов") }
            return
        }
        viewModelScope.launch {
            runCatching { api.changePassword(currentPassword, newPassword) }
                .onSuccess { _state.update { it.copy(error = "Пароль изменён") } }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось сменить пароль") }
                }
        }
    }

    fun moveKanbanCard(deptId: Long, cardId: Long, column: String) {
        viewModelScope.launch {
            runCatching { api.moveKanbanCard(deptId, cardId, column, 0) }
                .onSuccess { updated ->
                    _state.update { st ->
                        val nextCards = st.kanbanCards.map { if (it.id == updated.id) updated else it }
                        val nextDept = st.deptKanbanCards.map { if (it.id == updated.id) updated else it }
                        val nextDet = st.activeKanbanDetails?.let { d ->
                            if (d.card.id == updated.id) d.copy(card = updated) else d
                        }
                        st.copy(kanbanCards = nextCards, deptKanbanCards = nextDept, activeKanbanDetails = nextDet)
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось переместить задачу") }
                }
        }
    }

    fun toggleKanbanChecklist(deptId: Long, cardId: Long, itemId: Long, isDone: Boolean) {
        viewModelScope.launch {
            runCatching { api.toggleKanbanChecklist(deptId, cardId, itemId, isDone) }
                .onSuccess { updated ->
                    _state.update { st ->
                        val nextDet = st.activeKanbanDetails?.let { d ->
                            if (d.card.id == cardId) {
                                d.copy(checklist = d.checklist.map { if (it.id == itemId) updated else it })
                            } else {
                                d
                            }
                        }
                        st.copy(activeKanbanDetails = nextDet)
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось обновить чеклист") }
                }
        }
    }

    fun addKanbanComment(deptId: Long, cardId: Long, body: String) {
        val clean = body.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.addKanbanComment(deptId, cardId, clean) }
                .onSuccess { comment ->
                    _state.update { st ->
                        val nextDet = st.activeKanbanDetails?.let { d ->
                            if (d.card.id == cardId) d.copy(comments = d.comments + comment) else d
                        }
                        st.copy(activeKanbanDetails = nextDet)
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось добавить комментарий") }
                }
        }
    }

    fun addKanbanChecklistItem(deptId: Long, cardId: Long, text: String) {
        val clean = text.trim()
        if (clean.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.addKanbanChecklistItem(deptId, cardId, clean) }
                .onSuccess { item ->
                    _state.update { st ->
                        val nextDet = st.activeKanbanDetails?.let { d ->
                            if (d.card.id == cardId) d.copy(checklist = d.checklist + item) else d
                        }
                        st.copy(activeKanbanDetails = nextDet)
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось добавить пункт чеклиста") }
                }
        }
    }

    fun archiveKanbanCard(deptId: Long, cardId: Long) {
        viewModelScope.launch {
            runCatching { api.archiveKanbanCard(deptId, cardId, true) }
                .onSuccess {
                    _state.update { st ->
                        st.copy(
                            kanbanCards = st.kanbanCards.filterNot { it.id == cardId },
                            deptKanbanCards = st.deptKanbanCards.filterNot { it.id == cardId },
                            activeKanbanDetails = if (st.activeKanbanDetails?.card?.id == cardId) null else st.activeKanbanDetails,
                            error = "Задача отправлена в архив",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось архивировать задачу") }
                }
        }
    }

    fun deleteKanbanCard(deptId: Long, cardId: Long) {
        viewModelScope.launch {
            runCatching { api.deleteKanbanCard(deptId, cardId) }
                .onSuccess {
                    _state.update { st ->
                        st.copy(
                            kanbanCards = st.kanbanCards.filterNot { it.id == cardId },
                            deptKanbanCards = st.deptKanbanCards.filterNot { it.id == cardId },
                            activeKanbanDetails = if (st.activeKanbanDetails?.card?.id == cardId) null else st.activeKanbanDetails,
                            error = "Задача удалена",
                        )
                    }
                }
                .onFailure { err ->
                    _state.update { it.copy(error = err.message ?: "Не удалось удалить задачу") }
                }
        }
    }

    fun clearError() {
        _state.update { it.copy(error = null) }
    }

    fun logout() {
        stopRingtone()
        cancelVoiceRecording()
        voicePlayer.stop()
        audioEngine.stop()
        screenReceiver.stop()
        wsClient.stop()
        inFlightOrFailedImages.clear()
        draftSyncJobs.values.forEach { it.cancel() }
        draftSyncJobs.clear()
        sessionStore.clearDrafts()
        MessengerService.clearAllMessageNotifications(getApplication())
        MessengerService.stop(getApplication())
        viewModelScope.launch {
            api.logout()
            _state.value = UiState(
                initialized = true,
                serverUrl = sessionStore.serverUrl,
                username = sessionStore.lastUsername,
                themeMode = sessionStore.themeMode,
            )
        }
    }

    private fun handleServerEvent(ev: ServerEvent) {
        when (ev) {
            ServerEvent.Connected -> {
                _state.update { it.copy(wsConnected = true) }
                refreshWorkspace()
            }
            ServerEvent.Disconnected -> _state.update { it.copy(wsConnected = false) }
            is ServerEvent.Hello -> Unit
            is ServerEvent.MessageCreated -> {
                upsertMessage(ev.message)
                val st = _state.value
                val thr = st.activeThread
                if (thr != null && ev.message.chatId == thr.root.chatId && ev.message.replyTo?.id == thr.root.id) {
                    _state.update { cur ->
                        val active = cur.activeThread ?: return@update cur
                        if (active.replies.any { it.id == ev.message.id }) return@update cur
                        val nextReplies = (active.replies + ev.message).sortedBy { it.id }
                        val nextMsgs = cur.messagesByChat[ev.message.chatId]?.map { m ->
                            if (m.id == active.root.id) m.copy(replyCount = nextReplies.size) else m
                        }
                        cur.copy(
                            activeThread = active.copy(root = active.root.copy(replyCount = nextReplies.size), replies = nextReplies),
                            messagesByChat = if (nextMsgs != null) cur.messagesByChat + (ev.message.chatId to nextMsgs) else cur.messagesByChat,
                        )
                    }
                }
                val fromOther = ev.message.senderId != st.currentUser?.id
                if (fromOther && st.selectedChatId != ev.message.chatId) {
                    val chat = st.chats.find { it.id == ev.message.chatId }
                    if (chat?.notificationsEnabled != false) {
                        val title = chat?.title(st.users) ?: "Новое сообщение"
                        val body = ev.message.content ?: "Вложение"
                        MessengerService.notifyMessage(getApplication(), ev.message.chatId, title, body)
                    }
                } else if (st.selectedChatId == ev.message.chatId) {
                    viewModelScope.launch { api.markRead(ev.message.chatId, ev.message.id) }
                }
            }
            is ServerEvent.MessageUpdated -> upsertMessage(ev.message)
            is ServerEvent.MessageDeleted -> _state.update { st ->
                val list = st.messagesByChat[ev.chatId]?.filterNot { it.id == ev.messageId } ?: return@update st
                st.copy(messagesByChat = st.messagesByChat + (ev.chatId to list))
            }
            is ServerEvent.MessageReactionsUpdated -> _state.update { st ->
                val list = st.messagesByChat[ev.chatId]?.map { m ->
                    if (m.id == ev.messageId) m.copy(reactions = ev.reactions) else m
                } ?: return@update st
                st.copy(messagesByChat = st.messagesByChat + (ev.chatId to list))
            }
            is ServerEvent.UserTyping -> {
                if (ev.userId == _state.value.currentUser?.id) return
                val key = ev.chatId to ev.userId
                typingExpiryJobs.remove(key)?.cancel()
                _state.update { st ->
                    val cur = st.typingByChat[ev.chatId].orEmpty()
                    val next = if (ev.isTyping) cur + ev.userId else cur - ev.userId
                    st.copy(typingByChat = st.typingByChat + (ev.chatId to next))
                }
                if (ev.isTyping) {
                    typingExpiryJobs[key] = viewModelScope.launch {
                        delay(5_000L)
                        _state.update { st ->
                            val cur = st.typingByChat[ev.chatId].orEmpty()
                            st.copy(typingByChat = st.typingByChat + (ev.chatId to (cur - ev.userId)))
                        }
                    }
                }
            }
            is ServerEvent.CallChatMessage -> {
                if (_state.value.activeCall?.callId != ev.message.callId) return
                _state.update { st ->
                    if (st.callChatMessages.any { it.id == ev.message.id }) {
                        st
                    } else {
                        st.copy(callChatMessages = st.callChatMessages + ev.message)
                    }
                }
            }
            is ServerEvent.UnreadCountUpdated -> _state.update { st ->
                st.copy(chats = st.chats.map { if (it.id == ev.chatId) it.copy(unreadCount = ev.unreadCount) else it })
            }
            is ServerEvent.ReadPointerUpdated -> _state.update { st ->
                val list = st.membersByChat[ev.chatId].orEmpty()
                val next = if (list.any { it.userId == ev.userId }) {
                    list.map { m ->
                        if (m.userId == ev.userId) {
                            m.copy(
                                lastReadMessageId = maxOf(m.lastReadMessageId ?: 0L, ev.lastReadMessageId),
                                lastReadAt = ev.lastReadAt,
                            )
                        } else {
                            m
                        }
                    }
                } else {
                    list + ChatMemberDto(
                        userId = ev.userId,
                        lastReadMessageId = ev.lastReadMessageId,
                        lastReadAt = ev.lastReadAt,
                    )
                }
                st.copy(membersByChat = st.membersByChat + (ev.chatId to next))
            }
            is ServerEvent.PresenceChanged -> _state.update { st ->
                val u = st.users[ev.userId] ?: return@update st
                st.copy(users = st.users + (ev.userId to u.copy(isOnline = ev.isOnline)))
            }
            is ServerEvent.StatusChanged -> _state.update { st ->
                val u = st.users[ev.userId]?.copy(statusType = ev.statusType)
                val me = if (st.currentUser?.id == ev.userId) {
                    st.currentUser.copy(statusType = ev.statusType)
                } else {
                    st.currentUser
                }
                st.copy(
                    users = if (u != null) st.users + (ev.userId to u) else st.users,
                    currentUser = me,
                )
            }
            is ServerEvent.MessagePinned -> {
                _state.update { st ->
                    val list = st.messagesByChat[ev.chatId]?.map { m ->
                        if (m.id == ev.messageId) m.copy(pinnedAt = ev.pinnedAt) else m
                    }
                    if (list != null) st.copy(messagesByChat = st.messagesByChat + (ev.chatId to list)) else st
                }
                if (_state.value.selectedChatId == ev.chatId) refreshPinned(ev.chatId)
            }
            is ServerEvent.MessageUnpinned -> {
                _state.update { st ->
                    val list = st.messagesByChat[ev.chatId]?.map { m ->
                        if (m.id == ev.messageId) m.copy(pinnedAt = null) else m
                    }
                    val pinned = st.pinnedByChat[ev.chatId]?.filterNot { it.id == ev.messageId }
                    st.copy(
                        messagesByChat = if (list != null) st.messagesByChat + (ev.chatId to list) else st.messagesByChat,
                        pinnedByChat = if (pinned != null) st.pinnedByChat + (ev.chatId to pinned) else st.pinnedByChat,
                    )
                }
            }
            is ServerEvent.PollUpdated -> {
                val inlinePoll = ev.poll
                if (inlinePoll != null) {
                    applyPollUpdate(ev.chatId, ev.messageId, inlinePoll)
                } else {
                    val pollId = _state.value.messagesByChat[ev.chatId]
                        ?.find { it.id == ev.messageId }?.poll?.id
                    if (pollId != null) {
                        viewModelScope.launch {
                            runCatching { api.getPoll(pollId) }
                                .onSuccess { applyPollUpdate(ev.chatId, ev.messageId, it) }
                        }
                    }
                }
            }
            is ServerEvent.ChatUpdated -> _state.update { st ->
                val exists = st.chats.any { it.id == ev.chat.id }
                val next = if (exists) st.chats.map { if (it.id == ev.chat.id) ev.chat else it } else listOf(ev.chat) + st.chats
                st.copy(chats = next)
            }
            is ServerEvent.ChatRemoved -> _state.update { st ->
                st.copy(
                    chats = st.chats.filterNot { it.id == ev.chatId },
                    selectedChatId = if (st.selectedChatId == ev.chatId) null else st.selectedChatId,
                )
            }
            ServerEvent.WorkspaceStateUpdated -> refreshWorkspaceState()
            is ServerEvent.CallInvited -> {
                val st = _state.value
                if (st.activeCall == null && ev.state.initiatorId != st.currentUser?.id) {
                    val chatTitle = st.chats.find { it.id == ev.state.chatId }?.title(st.users) ?: "Звонок"
                    MessengerService.notifyIncomingCall(getApplication(), chatTitle)
                    startRingtone()
                    _state.update { it.copy(incomingCall = ev.state) }
                }
            }
            is ServerEvent.CallStateUpdated -> _state.update { st ->
                st.copy(
                    activeCall = if (st.activeCall?.callId == ev.state.callId) ev.state else st.activeCall,
                    activeCallChat = if (st.selectedChatId == ev.state.chatId) ev.state else st.activeCallChat,
                )
            }
            is ServerEvent.CallEnded -> {
                val st = _state.value
                if (st.activeCall?.callId == ev.ended.callId) {
                    audioEngine.stop()
                    screenReceiver.stop()
                    MessengerService.update(getApplication(), "В сети", inCall = false)
                }
                if (st.incomingCall?.callId == ev.ended.callId) {
                    stopRingtone()
                    MessengerService.cancelIncomingCall(getApplication())
                }
                _state.update { cur ->
                    cur.copy(
                        activeCall = if (cur.activeCall?.callId == ev.ended.callId) null else cur.activeCall,
                        incomingCall = if (cur.incomingCall?.callId == ev.ended.callId) null else cur.incomingCall,
                        activeCallChat = if (cur.activeCallChat?.callId == ev.ended.callId) null else cur.activeCallChat,
                        presentation = if (cur.activeCall?.callId == ev.ended.callId) null else cur.presentation,
                        callChatMessages = if (cur.activeCall?.callId == ev.ended.callId) emptyList() else cur.callChatMessages,
                        boardElements = if (cur.activeCall?.callId == ev.ended.callId) emptyList() else cur.boardElements,
                        kanbanCards = if (cur.activeCall?.callId == ev.ended.callId) emptyList() else cur.kanbanCards,
                        activeKanbanDetails = if (cur.activeCall?.callId == ev.ended.callId) null else cur.activeKanbanDetails,
                        screenFrame = if (cur.activeCall?.callId == ev.ended.callId) null else cur.screenFrame,
                    )
                }
                refreshCallHistory()
            }
            is ServerEvent.CallParticipantState -> _state.update { st ->
                if (st.activeCall?.callId != ev.callId) return@update st
                val nextSpeaking = if (ev.isSpeaking) st.speakingUsers + ev.userId else st.speakingUsers - ev.userId
                val curMuted = st.activeCall.mutedUserIds.toMutableSet()
                if (ev.isMuted) curMuted.add(ev.userId) else curMuted.remove(ev.userId)
                st.copy(
                    speakingUsers = nextSpeaking,
                    activeCall = st.activeCall.copy(mutedUserIds = curMuted.toList()),
                )
            }
            is ServerEvent.CallPresentationUpdated -> {
                val active = _state.value.activeCall ?: return
                if (active.callId != ev.callId) return
                _state.update { it.copy(presentation = ev.presentation) }
                if (ev.presentation?.kind is PresentationKind.Screen) {
                    screenReceiver.start(active.callId)
                } else {
                    screenReceiver.stop()
                }
                if (ev.presentation?.kind is PresentationKind.Whiteboard) {
                    viewModelScope.launch {
                        val els = runCatching { api.listCallBoard(active.callId) }.getOrDefault(emptyList())
                        _state.update { it.copy(boardElements = els) }
                    }
                } else {
                    _state.update { it.copy(boardElements = emptyList()) }
                }
                if (ev.presentation?.kind is PresentationKind.Kanban) {
                    val deptId = ev.presentation.kind.departmentId
                    viewModelScope.launch {
                        val cards = runCatching { api.listKanbanCards(deptId) }.getOrDefault(emptyList())
                        _state.update { it.copy(kanbanCards = cards) }
                    }
                } else {
                    _state.update { it.copy(kanbanCards = emptyList(), activeKanbanDetails = null) }
                }
            }
            is ServerEvent.KanbanUpdated -> {
                val kind = _state.value.presentation?.kind
                if (kind is PresentationKind.Kanban && kind.departmentId == ev.departmentId) {
                    viewModelScope.launch {
                        val cards = runCatching { api.listKanbanCards(ev.departmentId) }.getOrDefault(emptyList())
                        _state.update { it.copy(kanbanCards = cards) }
                    }
                }
                if (_state.value.selectedDepartmentId == ev.departmentId) {
                    loadDeptKanban(ev.departmentId)
                }
            }
            is ServerEvent.CallBoardUpdated -> {
                val active = _state.value.activeCall ?: return
                if (active.callId != ev.callId) return
                _state.update { st ->
                    val next = when (val op = ev.op) {
                        BoardOpEvent.Clear -> emptyList()
                        is BoardOpEvent.Delete -> st.boardElements.filterNot { it.id == op.elementId }
                        is BoardOpEvent.Upsert -> {
                            val exists = st.boardElements.any { it.id == op.element.id }
                            if (exists) {
                                st.boardElements.map { if (it.id == op.element.id) op.element else it }
                            } else {
                                st.boardElements + op.element
                            }
                        }
                    }
                    st.copy(boardElements = next)
                }
            }
        }
    }

    private fun upsertMessage(msg: MessageDto) {
        _state.update { st ->
            val current = st.messagesByChat[msg.chatId]
            val updatedMessages = if (current != null) {
                val replaced = if (current.any { it.id == msg.id }) {
                    current.map { if (it.id == msg.id) msg else it }
                } else {
                    (current + msg).sortedBy { it.id }
                }
                st.messagesByChat + (msg.chatId to replaced)
            } else {
                st.messagesByChat
            }
            st.copy(messagesByChat = updatedMessages)
        }
    }

    override fun onCleared() {
        MessengerService.onQuickReply = null
        stopRingtone()
        cancelVoiceRecording()
        voicePlayer.stop()
        audioEngine.stop()
        screenReceiver.stop()
        wsClient.stop()
        super.onCleared()
    }
}
