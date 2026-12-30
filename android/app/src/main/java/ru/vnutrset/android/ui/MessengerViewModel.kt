package ru.vnutrset.android.ui

import android.app.Application
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import ru.vnutrset.android.data.ApiClient
import ru.vnutrset.android.data.AppUpdateManifest
import ru.vnutrset.android.data.AppUpdater
import ru.vnutrset.android.data.CallPresentationDto
import ru.vnutrset.android.data.CallStateDto
import ru.vnutrset.android.data.ChatDto
import ru.vnutrset.android.data.MessageDto
import ru.vnutrset.android.data.PresentationKind
import ru.vnutrset.android.data.RealtimeWsClient
import ru.vnutrset.android.data.ServerEvent
import ru.vnutrset.android.data.SessionStore
import ru.vnutrset.android.data.UserSummaryDto
import ru.vnutrset.android.media.CallAudioEngine
import ru.vnutrset.android.media.MessengerService
import ru.vnutrset.android.media.ScreenFrame
import ru.vnutrset.android.media.ScreenShareReceiver

data class UiState(
    val initialized: Boolean = false,
    val loading: Boolean = false,
    val wsConnected: Boolean = false,
    val serverUrl: String = SessionStore.DEFAULT_SERVER_URL,
    val username: String = "",
    val currentUser: UserSummaryDto? = null,
    val users: Map<Long, UserSummaryDto> = emptyMap(),
    val chats: List<ChatDto> = emptyList(),
    val selectedChatId: Long? = null,
    val messagesByChat: Map<Long, List<MessageDto>> = emptyMap(),
    val hasOlderByChat: Map<Long, Boolean> = emptyMap(),
    val imageCache: Map<String, Bitmap> = emptyMap(),
    val activeCallChat: CallStateDto? = null,
    val incomingCall: CallStateDto? = null,
    val activeCall: CallStateDto? = null,
    val presentation: CallPresentationDto? = null,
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

    private val _state = MutableStateFlow(
        UiState(
            serverUrl = sessionStore.serverUrl,
            username = sessionStore.lastUsername,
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
        tryRestoreSession()
        checkForUpdates(silent = true)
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
        refreshWorkspace()
    }

    fun refreshWorkspace() {
        viewModelScope.launch {
            runCatching {
                val users = api.listUsers().associateBy { it.id }
                val chats = api.listChats()
                users to chats
            }.onSuccess { (users, chats) ->
                _state.update { it.copy(users = users, chats = chats, error = null) }
            }.onFailure { err ->
                _state.update { it.copy(error = err.message) }
            }
        }
    }

    fun openChat(chatId: Long) {
        _state.update { it.copy(selectedChatId = chatId, activeCallChat = null) }
        viewModelScope.launch {
            runCatching {
                val page = api.listMessages(chatId, limit = 40)
                val call = runCatching { api.getActiveCall(chatId) }.getOrNull()
                Triple(page.items, page.hasOlder, call)
            }.onSuccess { (items, hasOlder, call) ->
                val sorted = items.sortedBy { it.id }
                _state.update { st ->
                    st.copy(
                        messagesByChat = st.messagesByChat + (chatId to sorted),
                        hasOlderByChat = st.hasOlderByChat + (chatId to hasOlder),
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

    fun sendMessage(chatId: Long, text: String, replyToId: Long? = null) {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return
        viewModelScope.launch {
            runCatching { api.sendMessage(chatId, trimmed, replyToId) }
                .onSuccess { msg -> upsertMessage(msg) }
                .onFailure { err -> _state.update { it.copy(error = err.message) } }
        }
    }

    fun toggleReaction(chatId: Long, messageId: Long, emoji: String) {
        viewModelScope.launch {
            runCatching { api.toggleReaction(chatId, messageId, emoji) }
        }
    }

    fun ensureImageLoaded(url: String) {
        if (_state.value.imageCache.containsKey(url)) return
        viewModelScope.launch {
            runCatching {
                val bytes = api.downloadAuthorized(url)
                BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
            }.onSuccess { bmp ->
                if (bmp != null) {
                    _state.update { st ->
                        val next = if (st.imageCache.size > 40) {
                            st.imageCache.entries.drop(10).associate { it.key to it.value }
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
        MessengerService.cancelIncomingCall(getApplication())
        _state.update { it.copy(incomingCall = null) }
    }

    private suspend fun enterCall(call: CallStateDto) {
        val pres = runCatching { api.getPresentation(call.callId) }.getOrNull()
        _state.update {
            it.copy(
                incomingCall = null,
                activeCall = call,
                presentation = pres,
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
                screenFrame = null,
                speakingUsers = emptySet(),
            )
        }
        MessengerService.update(getApplication(), "В сети", inCall = false)
        viewModelScope.launch {
            if (endForAll) api.endCall(call.callId) else api.leaveCall(call.callId)
        }
    }

    fun clearError() {
        _state.update { it.copy(error = null) }
    }

    fun logout() {
        audioEngine.stop()
        screenReceiver.stop()
        wsClient.stop()
        MessengerService.stop(getApplication())
        viewModelScope.launch {
            api.logout()
            _state.value = UiState(
                initialized = true,
                serverUrl = sessionStore.serverUrl,
                username = sessionStore.lastUsername,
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
                val fromOther = ev.message.senderId != st.currentUser?.id
                if (fromOther && st.selectedChatId != ev.message.chatId) {
                    val chat = st.chats.find { it.id == ev.message.chatId }
                    val title = chat?.title(st.users) ?: "Новое сообщение"
                    val body = ev.message.content ?: "Вложение"
                    MessengerService.notifyMessage(getApplication(), ev.message.chatId, title, body)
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
            is ServerEvent.UnreadCountUpdated -> _state.update { st ->
                st.copy(chats = st.chats.map { if (it.id == ev.chatId) it.copy(unreadCount = ev.unreadCount) else it })
            }
            is ServerEvent.PresenceChanged -> _state.update { st ->
                val u = st.users[ev.userId] ?: return@update st
                st.copy(users = st.users + (ev.userId to u.copy(isOnline = ev.isOnline)))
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
            is ServerEvent.CallInvited -> {
                val st = _state.value
                if (st.activeCall == null && ev.state.initiatorId != st.currentUser?.id) {
                    val chatTitle = st.chats.find { it.id == ev.state.chatId }?.title(st.users) ?: "Звонок"
                    MessengerService.notifyIncomingCall(getApplication(), chatTitle)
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
                    MessengerService.cancelIncomingCall(getApplication())
                }
                _state.update { cur ->
                    cur.copy(
                        activeCall = if (cur.activeCall?.callId == ev.ended.callId) null else cur.activeCall,
                        incomingCall = if (cur.incomingCall?.callId == ev.ended.callId) null else cur.incomingCall,
                        activeCallChat = if (cur.activeCallChat?.callId == ev.ended.callId) null else cur.activeCallChat,
                        presentation = if (cur.activeCall?.callId == ev.ended.callId) null else cur.presentation,
                        screenFrame = if (cur.activeCall?.callId == ev.ended.callId) null else cur.screenFrame,
                    )
                }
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
        audioEngine.stop()
        screenReceiver.stop()
        wsClient.stop()
        super.onCleared()
    }
}
