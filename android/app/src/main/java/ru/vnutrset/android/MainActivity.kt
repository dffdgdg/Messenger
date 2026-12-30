package ru.vnutrset.android

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.Surface
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.core.content.ContextCompat
import ru.vnutrset.android.ui.CallScreen
import ru.vnutrset.android.ui.ChatFeedScreen
import ru.vnutrset.android.ui.ChatsScreen
import ru.vnutrset.android.ui.IncomingCallDialog
import ru.vnutrset.android.ui.LoginScreen
import ru.vnutrset.android.ui.MessengerViewModel
import ru.vnutrset.android.ui.VnutrSetTheme

class MainActivity : ComponentActivity() {
    private val vm: MessengerViewModel by viewModels()

    private val permissionsLauncher = registerForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) { /* handled lazily when calls/notifications run */ }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        requestRuntimePermissions()
        consumeChatIntent(intent)

        setContent {
            val state by vm.state.collectAsState()
            VnutrSetTheme(themeMode = state.themeMode) {
                val snackbar = remember { SnackbarHostState() }

                LaunchedEffect(state.activeCall != null) {
                    if (state.activeCall != null) {
                        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                    } else {
                        window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                    }
                }

                LaunchedEffect(state.incomingCall != null) {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
                        val incoming = state.incomingCall != null
                        setShowWhenLocked(incoming)
                        setTurnScreenOn(incoming)
                    }
                }

                LaunchedEffect(state.error) {
                    val err = state.error ?: return@LaunchedEffect
                    snackbar.showSnackbar(err)
                    vm.clearError()
                }

                Surface(modifier = Modifier.fillMaxSize()) {
                    Box(modifier = Modifier.fillMaxSize()) {
                        when {
                            !state.initialized -> {
                                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                    CircularProgressIndicator()
                                }
                            }
                            state.currentUser == null -> {
                                LoginScreen(state = state, onLogin = vm::login)
                            }
                            state.activeCall != null -> {
                                CallScreen(
                                    state = state,
                                    onToggleMute = vm::toggleMute,
                                    onToggleSpeaker = vm::toggleSpeaker,
                                    onTimerToggle = vm::sendTimerToggle,
                                    onPokerVote = vm::sendPokerVote,
                                    onPokerReveal = vm::sendPokerReveal,
                                    onSendCallChat = vm::sendCallChatMessage,
                                    onOpenKanbanCard = vm::openKanbanCard,
                                    onCloseKanbanCard = vm::closeKanbanCard,
                                    onMoveKanbanCard = vm::moveKanbanCard,
                                    onToggleKanbanChecklist = vm::toggleKanbanChecklist,
                                    onAddKanbanChecklist = vm::addKanbanChecklistItem,
                                    onAddKanbanComment = vm::addKanbanComment,
                                    onArchiveKanbanCard = vm::archiveKanbanCard,
                                    onDeleteKanbanCard = vm::deleteKanbanCard,
                                    onStartPresentation = vm::startPresentation,
                                    onStopPresentation = vm::stopPresentation,
                                    onAddBoardStroke = vm::addBoardStroke,
                                    onClearBoard = vm::clearBoard,
                                    onKickParticipant = vm::kickCallParticipant,
                                    onRequestImage = vm::ensureImageLoaded,
                                    onLeave = { vm.leaveCall(endForAll = false) },
                                    onEndForAll = { vm.leaveCall(endForAll = true) },
                                )
                            }
                            state.selectedChatId != null -> {
                                val cid = state.selectedChatId!!
                                ChatFeedScreen(
                                    state = state,
                                    chatId = cid,
                                    onBack = vm::closeChat,
                                    onLoadOlder = { vm.loadOlderMessages(cid) },
                                    onSend = { text, replyId, silent -> vm.sendMessage(cid, text, replyId, silent) },
                                    onSchedule = { text, iso, replyId, silent ->
                                        vm.scheduleMessage(cid, text, iso, replyId, silent)
                                    },
                                    onLoadScheduled = { vm.loadScheduled(cid) },
                                    onCancelScheduled = { sid -> vm.cancelScheduled(cid, sid) },
                                    onSendScheduledNow = { sid -> vm.sendScheduledNow(cid, sid) },
                                    onDraftChange = { text -> vm.updateDraft(cid, text) },
                                    onToggleNotifications = { vm.toggleChatNotifications(cid) },
                                    onLoadFiles = { vm.loadChatFiles(cid) },
                                    onOpenThread = { mid -> vm.openThread(cid, mid) },
                                    onCloseThread = vm::closeThread,
                                    onSendThreadReply = { rootMid, text -> vm.sendThreadReply(cid, rootMid, text) },
                                    onEditMessage = { mid, text -> vm.editMessage(cid, mid, text) },
                                    onDeleteMessage = { mid -> vm.deleteMessage(cid, mid) },
                                    onTyping = { vm.notifyTyping(cid) },
                                    onSearch = { q -> vm.searchInChat(cid, q) },
                                    onClearSearch = { vm.clearChatSearch(cid) },
                                    onToggleReaction = { mid, emoji -> vm.toggleReaction(cid, mid, emoji) },
                                    onTogglePin = { mid, pinned -> vm.togglePin(cid, mid, pinned) },
                                    onForwardMessage = { targetCid, sourceMid -> vm.forwardMessage(targetCid, sourceMid) },
                                    onCreatePoll = { q, opts, anon, multi -> vm.createPoll(cid, q, opts, anon, multi) },
                                    onVotePoll = { mid, poll, optId -> vm.votePollOption(cid, mid, poll, optId) },
                                    onClosePoll = { mid, pollId -> vm.closePoll(cid, mid, pollId) },
                                    onRequestImage = vm::ensureImageLoaded,
                                    onAttachDocument = { uri -> vm.attachDocument(cid, uri) },
                                    onRemovePendingUpload = { token -> vm.removePendingUpload(cid, token) },
                                    onOpenFile = vm::downloadAndOpenFile,
                                    onToggleVoicePlay = vm::toggleVoicePlayback,
                                    onCycleVoiceSpeed = vm::cycleVoiceSpeed,
                                    onSeekVoice = vm::seekVoice,
                                    onLoadMembers = { vm.loadChatMembers(cid) },
                                    onAddMember = { uid -> vm.addChatMember(cid, uid) },
                                    onRemoveMember = { uid -> vm.removeChatMember(cid, uid) },
                                    onSetMemberRole = { uid, role -> vm.setChatMemberRole(cid, uid, role) },
                                    onUpdateGroupSettings = { name, showHistory, perms ->
                                        vm.updateGroupChat(cid, name, showHistory, perms)
                                    },
                                    onUploadChatAvatar = { uri -> vm.uploadChatAvatar(cid, uri) },
                                    onDeleteChatAvatar = { vm.deleteChatAvatar(cid) },
                                    onDeleteGroup = { vm.deleteGroupChat(cid) },
                                    onStartVoiceRecord = vm::startVoiceRecording,
                                    onStopAndSendVoice = { replyId -> vm.stopAndSendVoice(cid, replyId) },
                                    onCancelVoiceRecord = vm::cancelVoiceRecording,
                                    onStartOrJoinCall = { vm.startOrJoinChatCall(cid) },
                                )
                            }
                            else -> {
                                ChatsScreen(
                                    state = state,
                                    onOpenChat = vm::openChat,
                                    onOpenDirectUser = vm::openOrCreateDirectChat,
                                    onCreateGroup = vm::createGroupChat,
                                    onCallChat = vm::startOrJoinChatCall,
                                    onGlobalSearch = vm::searchGlobal,
                                    onSetStatus = vm::setMyStatus,
                                    onRefresh = vm::refreshWorkspace,
                                    onCheckUpdates = { vm.checkForUpdates(silent = false) },
                                    onInstallUpdate = vm::installAvailableUpdate,
                                    onRequestImage = vm::ensureImageLoaded,
                                    onUploadMyAvatar = vm::uploadMyAvatar,
                                    onDeleteMyAvatar = vm::deleteMyAvatar,
                                    onSetTheme = vm::setThemeMode,
                                    onRefreshCacheSize = vm::refreshCacheSize,
                                    onClearCache = vm::clearCache,
                                    onLoadSessions = vm::loadActiveSessions,
                                    onRevokeSession = vm::revokeSession,
                                    onRevokeOtherSessions = vm::revokeOtherSessions,
                                    onToggleArchive = vm::toggleChatArchived,
                                    onToggleManualUnread = vm::toggleChatManualUnread,
                                    onToggleChatNotifications = vm::toggleChatNotifications,
                                    onToggleChatInFolder = vm::toggleChatInFolder,
                                    onCreateFolder = vm::createFolder,
                                    onDeleteFolder = vm::deleteFolder,
                                    onOpenSaved = vm::openSavedMessages,
                                    onFilterCallHistory = vm::refreshCallHistory,
                                    onSelectDepartment = vm::selectDepartment,
                                    onCreateKanbanCard = vm::createKanbanCard,
                                    onOpenKanbanCard = vm::openKanbanCard,
                                    onCloseKanbanCard = vm::closeKanbanCard,
                                    onMoveKanbanCard = vm::moveKanbanCard,
                                    onToggleKanbanChecklist = vm::toggleKanbanChecklist,
                                    onAddKanbanChecklist = vm::addKanbanChecklistItem,
                                    onAddKanbanComment = vm::addKanbanComment,
                                    onArchiveKanbanCard = vm::archiveKanbanCard,
                                    onDeleteKanbanCard = vm::deleteKanbanCard,
                                    onUpdateProfile = vm::updateMyProfile,
                                    onChangePassword = vm::changePassword,
                                    onLogout = vm::logout,
                                )
                            }
                        }

                        if (state.incomingCall != null) {
                            IncomingCallDialog(
                                state = state,
                                onAccept = vm::acceptIncomingCall,
                                onDecline = vm::declineIncomingCall,
                            )
                        }

                        SnackbarHost(
                            hostState = snackbar,
                            modifier = Modifier.align(Alignment.BottomCenter),
                        )
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        consumeChatIntent(intent)
    }

    private fun consumeChatIntent(intent: Intent?) {
        when (intent?.getStringExtra("call_action")) {
            "accept" -> vm.acceptIncomingCall()
            "decline" -> vm.declineIncomingCall()
        }
        val cid = intent?.getLongExtra("chat_id", -1L) ?: -1L
        if (cid > 0L) vm.handleDeepLinkChat(cid)
    }

    private fun requestRuntimePermissions() {
        val needed = mutableListOf<String>()
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            needed += Manifest.permission.RECORD_AUDIO
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
            ContextCompat.checkSelfPermission(this, Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) {
            needed += Manifest.permission.POST_NOTIFICATIONS
        }
        if (needed.isNotEmpty()) {
            permissionsLauncher.launch(needed.toTypedArray())
        }
    }
}
