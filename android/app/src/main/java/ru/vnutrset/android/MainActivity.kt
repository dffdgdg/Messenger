package ru.vnutrset.android

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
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

        setContent {
            VnutrSetTheme {
                val state by vm.state.collectAsState()
                val snackbar = remember { SnackbarHostState() }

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
                                    onSend = { text, replyId -> vm.sendMessage(cid, text, replyId) },
                                    onToggleReaction = { mid, emoji -> vm.toggleReaction(cid, mid, emoji) },
                                    onRequestImage = vm::ensureImageLoaded,
                                    onStartOrJoinCall = { vm.startOrJoinChatCall(cid) },
                                )
                            }
                            else -> {
                                ChatsScreen(
                                    state = state,
                                    onOpenChat = vm::openChat,
                                    onRefresh = vm::refreshWorkspace,
                                    onCheckUpdates = { vm.checkForUpdates(silent = false) },
                                    onInstallUpdate = vm::installAvailableUpdate,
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
