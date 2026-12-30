package ru.vnutrset.android.ui

import android.graphics.Bitmap
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.spring
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Forward
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.automirrored.filled.Reply
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.AdminPanelSettings
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.ContentCopy
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.DeleteForever
import androidx.compose.material.icons.filled.Description
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Forum
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.Mood
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.NotificationsOff
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PersonAdd
import androidx.compose.material.icons.filled.PersonRemove
import androidx.compose.material.icons.filled.PhotoLibrary
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Poll
import androidx.compose.material.icons.filled.PushPin
import androidx.compose.material.icons.filled.Schedule
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Shield
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import kotlinx.coroutines.launch
import ru.vnutrset.android.data.MessageDto
import ru.vnutrset.android.data.MessageFileDto
import ru.vnutrset.android.data.PollDto
import ru.vnutrset.android.data.UpdateChatPermissionsRequest
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.temporal.ChronoUnit
import java.util.Locale
import kotlin.math.abs
import kotlin.math.roundToInt

private val QUICK_REACTIONS = listOf("👍", "❤️", "😂", "😮", "🔥", "🎉")
private val EMOJI_GROUPS = listOf(
    "Смайлы" to listOf("😀", "😂", "😊", "😉", "😍", "🤔", "😎", "🥳", "😅", "😢", "😡", "😴", "🤯", "🤩", "😇", "🙏"),
    "Жесты" to listOf("👍", "👎", "👌", "✌️", "👏", "🤝", "💪", "🙌", "👋", "☝️", "🤞", "🫶"),
    "Работа" to listOf("✅", "❌", "⚠️", "🚀", "🔥", "💡", "📌", "📎", "📝", "📅", "⏰", "📊", "🎯", "🛠️", "🔒", "🎉"),
    "Символы" to listOf("❤️", "💙", "💚", "💛", "💜", "⭐", "✨", "⚡", "💯", "❓", "❗", "➡️"),
)

private fun formatDateDivider(iso: String): String {
    val dateStr = iso.take(10)
    val parsed = runCatching { LocalDate.parse(dateStr) }.getOrNull() ?: return dateStr
    val today = LocalDate.now(ZoneId.systemDefault())
    return when (parsed) {
        today -> "Сегодня"
        today.minusDays(1) -> "Вчера"
        else -> parsed.format(DateTimeFormatter.ofPattern("d MMMM", Locale("ru")))
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalFoundationApi::class)
@Composable
fun ChatFeedScreen(
    state: UiState,
    chatId: Long,
    onBack: () -> Unit,
    onLoadOlder: () -> Unit,
    onSend: (String, Long?, Boolean) -> Unit,
    onSchedule: (String, String, Long?, Boolean) -> Unit,
    onLoadScheduled: () -> Unit,
    onCancelScheduled: (Long) -> Unit,
    onSendScheduledNow: (Long) -> Unit,
    onDraftChange: (String) -> Unit,
    onToggleNotifications: () -> Unit,
    onLoadFiles: () -> Unit,
    onOpenThread: (Long) -> Unit,
    onCloseThread: () -> Unit,
    onSendThreadReply: (Long, String) -> Unit,
    onEditMessage: (Long, String) -> Unit,
    onDeleteMessage: (Long) -> Unit,
    onTyping: () -> Unit,
    onSearch: (String) -> Unit,
    onClearSearch: () -> Unit,
    onToggleReaction: (Long, String) -> Unit,
    onTogglePin: (Long, Boolean) -> Unit,
    onForwardMessage: (Long, Long) -> Unit,
    onCreatePoll: (String, List<String>, Boolean, Boolean) -> Unit,
    onVotePoll: (Long, PollDto, Long) -> Unit,
    onClosePoll: (Long, Long) -> Unit,
    onRequestImage: (String) -> Unit,
    onAttachDocument: (Uri) -> Unit,
    onRemovePendingUpload: (String) -> Unit,
    onOpenFile: (MessageFileDto) -> Unit,
    onToggleVoicePlay: (Long, String, Int) -> Unit,
    onCycleVoiceSpeed: () -> Unit,
    onSeekVoice: (Long, Float) -> Unit,
    onLoadMembers: () -> Unit,
    onAddMember: (Long) -> Unit,
    onRemoveMember: (Long) -> Unit,
    onSetMemberRole: (Long, String) -> Unit,
    onUpdateGroupSettings: (String, Boolean, UpdateChatPermissionsRequest) -> Unit,
    onUploadChatAvatar: (Uri) -> Unit,
    onDeleteChatAvatar: () -> Unit,
    onDeleteGroup: () -> Unit,
    onStartVoiceRecord: () -> Unit,
    onStopAndSendVoice: (Long?) -> Unit,
    onCancelVoiceRecord: () -> Unit,
    onStartOrJoinCall: () -> Unit,
) {
    val chat = state.chats.find { it.id == chatId }
    val title = chat?.title(state.users) ?: "Чат #$chatId"
    val isGroup = chat != null && chat.chatType != "direct" && !chat.isSavedMessages
    val peer = chat?.peerUserId?.let { state.users[it] }
    val headerAvatarUrl = chat?.avatarUrl ?: peer?.avatarUrl
    val members = state.membersByChat[chatId].orEmpty()
    val maxOtherReadId = remember(members, state.currentUser?.id) {
        val myId = state.currentUser?.id
        members.filter { it.userId != myId }.maxOfOrNull { it.lastReadMessageId ?: 0L } ?: 0L
    }
    val typingUsers = state.typingByChat[chatId].orEmpty()
    val typingSubtitle = when {
        typingUsers.isEmpty() -> null
        typingUsers.size == 1 -> "${state.users[typingUsers.first()]?.name ?: "Собеседник"} печатает…"
        else -> "Печатают (${typingUsers.size})…"
    }

    val searchResults = state.searchResultsByChat[chatId]
    val displayedMessages = searchResults ?: state.messagesByChat[chatId].orEmpty()
    val pendingUploads = state.pendingUploadsByChat[chatId].orEmpty()
    val hasOlder = searchResults == null && (state.hasOlderByChat[chatId] ?: false)
    val listState = rememberLazyListState()
    val clipboard = LocalClipboardManager.current

    var draft by remember(chatId) { mutableStateOf(state.draftsByChat[chatId].orEmpty()) }
    var replyTo by remember(chatId) { mutableStateOf<MessageDto?>(null) }
    var editingMsg by remember(chatId) { mutableStateOf<MessageDto?>(null) }
    var menuMsg by remember { mutableStateOf<MessageDto?>(null) }
    var lightboxBmp by remember { mutableStateOf<Bitmap?>(null) }
    var searchOpen by remember(chatId) { mutableStateOf(false) }
    var searchQuery by remember(chatId) { mutableStateOf("") }
    var pinnedIdx by remember(chatId) { mutableStateOf(0) }
    var forwardMsg by remember { mutableStateOf<MessageDto?>(null) }
    var createPollOpen by remember { mutableStateOf(false) }
    var membersSheetOpen by remember(chatId) { mutableStateOf(false) }
    var filesSheetOpen by remember(chatId) { mutableStateOf(false) }
    var scheduledSheetOpen by remember(chatId) { mutableStateOf(false) }
    var sendOptionsOpen by remember { mutableStateOf(false) }
    var emojiPickerOpen by remember { mutableStateOf(false) }
    var groupSettingsOpen by remember { mutableStateOf(false) }
    var addMemberOpen by remember { mutableStateOf(false) }
    var confirmLeaveOpen by remember { mutableStateOf(false) }
    var confirmDeleteOpen by remember { mutableStateOf(false) }
    val pinnedList = state.pinnedByChat[chatId].orEmpty()

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) onAttachDocument(uri)
    }
    val groupAvatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) onUploadChatAvatar(uri)
    }

    LaunchedEffect(displayedMessages.size, searchResults == null) {
        if (searchResults == null && displayedMessages.isNotEmpty()) {
            listState.animateScrollToItem(displayedMessages.lastIndex)
        }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                navigationIcon = {
                    IconButton(onClick = onBack) {
                        Icon(Icons.AutoMirrored.Filled.ArrowBack, contentDescription = "Назад")
                    }
                },
                title = {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.clickable {
                            membersSheetOpen = true
                            if (isGroup) onLoadMembers()
                        },
                    ) {
                        AvatarBadge(
                            initials = title.take(2).uppercase(),
                            online = peer?.isOnline == true,
                            avatarUrl = headerAvatarUrl,
                            imageCache = state.imageCache,
                            onRequestImage = onRequestImage,
                            size = 34.dp,
                        )
                        Spacer(Modifier.width(10.dp))
                        Column {
                            Text(
                                text = title,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                            val sub = typingSubtitle ?: when {
                                isGroup && members.isNotEmpty() -> "${members.size} участн. · нажмите"
                                isGroup -> "Участники и настройки"
                                else -> "Файлы и уведомления"
                            }
                            if (sub != null) {
                                Text(
                                    text = sub,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = if (typingSubtitle != null) BrandGreen else TextSecondary,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                },
                actions = {
                    if (chat?.chatType != "direct") {
                        IconButton(onClick = { createPollOpen = true }) {
                            Icon(Icons.Default.Poll, contentDescription = "Создать опрос")
                        }
                    }
                    IconButton(
                        onClick = {
                            if (searchOpen) {
                                searchOpen = false
                                searchQuery = ""
                                onClearSearch()
                            } else {
                                searchOpen = true
                            }
                        },
                    ) {
                        Icon(
                            if (searchOpen) Icons.Default.Close else Icons.Default.Search,
                            contentDescription = "Поиск в чате",
                        )
                    }
                    IconButton(onClick = onStartOrJoinCall) {
                        Icon(
                            Icons.Default.Call,
                            contentDescription = "Позвонить",
                            tint = if (state.activeCallChat != null) BrandGreen else TextPrimary,
                        )
                    }
                },
            )
        },
        bottomBar = {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .background(SurfaceDark)
                    .padding(horizontal = 10.dp, vertical = 8.dp),
            ) {
                editingMsg?.let { em ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Редактирование: ${em.content?.take(48).orEmpty()}",
                            style = MaterialTheme.typography.labelSmall,
                            color = BrandGreen,
                            modifier = Modifier.weight(1f),
                        )
                        TextButton(
                            onClick = {
                                editingMsg = null
                                draft = state.draftsByChat[chatId].orEmpty()
                            },
                        ) { Text("×") }
                    }
                } ?: replyTo?.let { r ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Ответ: ${r.content?.take(48) ?: "вложение"}",
                            style = MaterialTheme.typography.labelSmall,
                            color = BrandBlue,
                            modifier = Modifier.weight(1f),
                        )
                        TextButton(onClick = { replyTo = null }) { Text("×") }
                    }
                }
                if (pendingUploads.isNotEmpty() || state.uploadingFile) {
                    LazyRow(
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        modifier = Modifier.padding(bottom = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        if (state.uploadingFile) {
                            item("uploading") {
                                CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                            }
                        }
                        items(pendingUploads, key = { it.uploadToken }) { up ->
                            Row(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(SurfaceAlt)
                                    .padding(horizontal = 10.dp, vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text("📎 ${up.fileName}", style = MaterialTheme.typography.labelSmall)
                                Spacer(Modifier.width(4.dp))
                                Icon(
                                    Icons.Default.Close,
                                    contentDescription = "Убрать",
                                    modifier = Modifier
                                        .size(14.dp)
                                        .clickable { onRemovePendingUpload(up.uploadToken) },
                                )
                            }
                        }
                    }
                }

                if (state.recordingVoice) {
                    val secs = state.recordingElapsedMs / 1000
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 4.dp),
                    ) {
                        IconButton(onClick = onCancelVoiceRecord) {
                            Icon(Icons.Default.Delete, contentDescription = "Отменить", tint = DangerRed)
                        }
                        Text(
                            text = "● Запись ${secs / 60}:${(secs % 60).toString().padStart(2, '0')}",
                            color = DangerRed,
                            fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.weight(1f),
                        )
                        IconButton(
                            onClick = {
                                onStopAndSendVoice(replyTo?.id)
                                replyTo = null
                            },
                        ) {
                            Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Отправить", tint = BrandGreen)
                        }
                    }
                } else {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        IconButton(onClick = { picker.launch(arrayOf("*/*")) }) {
                            Icon(Icons.Default.AttachFile, contentDescription = "Прикрепить", tint = TextSecondary)
                        }
                        IconButton(onClick = { emojiPickerOpen = true }) {
                            Icon(Icons.Default.Mood, contentDescription = "Эмодзи", tint = TextSecondary)
                        }
                        OutlinedTextField(
                            value = draft,
                            onValueChange = {
                                draft = it
                                if (editingMsg == null) onDraftChange(it)
                                if (it.isNotBlank()) onTyping()
                            },
                            placeholder = { Text(if (editingMsg != null) "Новый текст…" else "Сообщение…") },
                            maxLines = 4,
                            modifier = Modifier.weight(1f),
                        )
                        Spacer(Modifier.width(4.dp))
                        if (draft.isNotBlank() || pendingUploads.isNotEmpty() || editingMsg != null) {
                            Box(
                                modifier = Modifier
                                    .size(48.dp)
                                    .clip(CircleShape)
                                    .combinedClickable(
                                        onClick = {
                                            val em = editingMsg
                                            if (em != null) {
                                                onEditMessage(em.id, draft)
                                                editingMsg = null
                                                draft = state.draftsByChat[chatId].orEmpty()
                                            } else {
                                                onSend(draft, replyTo?.id, false)
                                                replyTo = null
                                                draft = ""
                                                onDraftChange("")
                                            }
                                        },
                                        onLongClick = {
                                            if (editingMsg == null && draft.isNotBlank()) {
                                                sendOptionsOpen = true
                                            }
                                        },
                                    ),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Отправить", tint = BrandBlue)
                            }
                        } else {
                            IconButton(onClick = onStartVoiceRecord) {
                                Icon(Icons.Default.Mic, contentDescription = "Голосовое", tint = BrandBlue)
                            }
                        }
                    }
                }
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding),
        ) {
            if (searchOpen) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(SurfaceDark)
                        .padding(horizontal = 12.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = searchQuery,
                        onValueChange = {
                            searchQuery = it
                            onSearch(it)
                        },
                        placeholder = { Text("Поиск по сообщениям…") },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    if (searchResults != null) {
                        Spacer(Modifier.width(8.dp))
                        Text(
                            text = "${searchResults.size}",
                            style = MaterialTheme.typography.labelSmall,
                            color = TextSecondary,
                        )
                    }
                }
            }
            if (pinnedList.isNotEmpty() && !searchOpen) {
                val safeIdx = pinnedIdx % pinnedList.size
                val pinMsg = pinnedList[safeIdx]
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(SurfaceAlt)
                        .clickable { pinnedIdx = (safeIdx + 1) % pinnedList.size }
                        .padding(horizontal = 14.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        Icons.Default.PushPin,
                        contentDescription = null,
                        tint = BrandBlue,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(Modifier.width(8.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = if (pinnedList.size > 1) "Закреплённое (${safeIdx + 1}/${pinnedList.size})" else "Закреплённое",
                            style = MaterialTheme.typography.labelSmall,
                            color = BrandBlue,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = pinMsg.content ?: "Вложение",
                            style = MaterialTheme.typography.bodySmall,
                            maxLines = 1,
                        )
                    }
                }
            }
            if (state.activeCallChat != null) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(BrandGreen.copy(alpha = 0.2f))
                        .clickable(onClick = onStartOrJoinCall)
                        .padding(horizontal = 16.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(Icons.Default.Call, contentDescription = null, tint = BrandGreen)
                    Spacer(Modifier.width(8.dp))
                    Text(
                        text = "В этом чате идёт звонок — нажмите, чтобы подключиться",
                        style = MaterialTheme.typography.bodySmall,
                        color = BrandGreen,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }

            LazyColumn(
                state = listState,
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 12.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (hasOlder) {
                    item(key = "load_older") {
                        Box(modifier = Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                            TextButton(onClick = onLoadOlder) { Text("Загрузить ранние") }
                        }
                    }
                }
                if (searchResults != null && searchResults.isEmpty()) {
                    item(key = "search_empty") {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(24.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text("Ничего не найдено", color = TextSecondary)
                        }
                    }
                }
                itemsIndexed(displayedMessages, key = { _, it -> it.id }) { idx, msg ->
                    val prevDate = displayedMessages.getOrNull(idx - 1)?.createdAt?.take(10)
                    val curDate = msg.createdAt.take(10)
                    if (curDate.isNotEmpty() && curDate != prevDate) {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(vertical = 4.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = formatDateDivider(msg.createdAt),
                                style = MaterialTheme.typography.labelSmall,
                                color = TextSecondary,
                                modifier = Modifier
                                    .clip(RoundedCornerShape(999.dp))
                                    .background(SurfaceDark)
                                    .padding(horizontal = 10.dp, vertical = 3.dp),
                            )
                        }
                    }
                    val isMine = msg.senderId == state.currentUser?.id
                    MessageBubble(
                        msg = msg,
                        isMine = isMine,
                        isRead = isMine && msg.id <= maxOtherReadId,
                        isGroup = isGroup,
                        state = state,
                        onReply = { replyTo = msg },
                        onOpenThread = { onOpenThread(msg.id) },
                        onOpenMenu = { if (!msg.isDeleted) menuMsg = msg },
                        onToggleReaction = { emoji -> onToggleReaction(msg.id, emoji) },
                        onRequestImage = onRequestImage,
                        onOpenLightbox = { lightboxBmp = it },
                        onOpenFile = onOpenFile,
                        onVotePoll = { poll, optId -> onVotePoll(msg.id, poll, optId) },
                        onToggleVoicePlay = onToggleVoicePlay,
                        onCycleVoiceSpeed = onCycleVoiceSpeed,
                        onSeekVoice = onSeekVoice,
                    )
                }
                item(key = "bottom_pad") { Spacer(Modifier.height(8.dp)) }
            }
        }
    }

    menuMsg?.let { msg ->
        val isMine = msg.senderId == state.currentUser?.id
        ModalBottomSheet(onDismissRequest = { menuMsg = null }) {
            Column(modifier = Modifier.padding(bottom = 24.dp)) {
                LazyRow(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                    horizontalArrangement = Arrangement.SpaceEvenly,
                ) {
                    items(QUICK_REACTIONS) { emoji ->
                        Text(
                            text = emoji,
                            style = MaterialTheme.typography.headlineSmall,
                            modifier = Modifier
                                .clip(CircleShape)
                                .clickable {
                                    onToggleReaction(msg.id, emoji)
                                    menuMsg = null
                                }
                                .padding(8.dp),
                        )
                    }
                }
                ListItem(
                    headlineContent = { Text("Ответить") },
                    leadingContent = { Icon(Icons.AutoMirrored.Filled.Reply, contentDescription = null) },
                    modifier = Modifier.clickable {
                        editingMsg = null
                        replyTo = msg
                        menuMsg = null
                    },
                )
                ListItem(
                    headlineContent = { Text("Обсудить в треде") },
                    leadingContent = { Icon(Icons.Default.Forum, contentDescription = null) },
                    modifier = Modifier.clickable {
                        onOpenThread(msg.id)
                        menuMsg = null
                    },
                )
                ListItem(
                    headlineContent = { Text(if (msg.pinnedAt != null) "Открепить" else "Закрепить") },
                    leadingContent = { Icon(Icons.Default.PushPin, contentDescription = null) },
                    modifier = Modifier.clickable {
                        onTogglePin(msg.id, msg.pinnedAt != null)
                        menuMsg = null
                    },
                )
                ListItem(
                    headlineContent = { Text("Переслать") },
                    leadingContent = { Icon(Icons.AutoMirrored.Filled.Forward, contentDescription = null) },
                    modifier = Modifier.clickable {
                        forwardMsg = msg
                        menuMsg = null
                    },
                )
                if (!msg.content.isNullOrBlank()) {
                    ListItem(
                        headlineContent = { Text("Копировать текст") },
                        leadingContent = { Icon(Icons.Default.ContentCopy, contentDescription = null) },
                        modifier = Modifier.clickable {
                            clipboard.setText(AnnotatedString(msg.content))
                            menuMsg = null
                        },
                    )
                }
                if (isMine && !msg.content.isNullOrBlank() && msg.voice == null) {
                    ListItem(
                        headlineContent = { Text("Редактировать") },
                        leadingContent = { Icon(Icons.Default.Edit, contentDescription = null) },
                        modifier = Modifier.clickable {
                            replyTo = null
                            editingMsg = msg
                            draft = msg.content
                            menuMsg = null
                        },
                    )
                }
                val canClosePoll = msg.poll != null && msg.poll.closesAt == null &&
                    (isMine || state.currentUser?.roles?.isAdmin == true || chat?.myRole == "owner" || chat?.myRole == "admin")
                if (canClosePoll && msg.poll != null) {
                    ListItem(
                        headlineContent = { Text("Закрыть опрос") },
                        leadingContent = { Icon(Icons.Default.Poll, contentDescription = null) },
                        modifier = Modifier.clickable {
                            onClosePoll(msg.id, msg.poll.id)
                            menuMsg = null
                        },
                    )
                }
                if (isMine) {
                    ListItem(
                        headlineContent = { Text("Удалить", color = DangerRed) },
                        leadingContent = { Icon(Icons.Default.Delete, contentDescription = null, tint = DangerRed) },
                        modifier = Modifier.clickable {
                            onDeleteMessage(msg.id)
                            menuMsg = null
                        },
                    )
                }
            }
        }
    }

    forwardMsg?.let { fm ->
        AlertDialog(
            onDismissRequest = { forwardMsg = null },
            title = { Text("Переслать в чат") },
            text = {
                LazyColumn(modifier = Modifier.heightIn(max = 260.dp)) {
                    items(state.chats, key = { it.id }) { target ->
                        ListItem(
                            headlineContent = { Text(target.title(state.users)) },
                            modifier = Modifier.clickable {
                                onForwardMessage(target.id, fm.id)
                                forwardMsg = null
                            },
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { forwardMsg = null }) { Text("Отмена") }
            },
        )
    }

    if (createPollOpen) {
        var question by remember { mutableStateOf("") }
        var optsText by remember { mutableStateOf("") }
        var isAnon by remember { mutableStateOf(false) }
        var allowMulti by remember { mutableStateOf(false) }
        val optsList = optsText.lines().map { it.trim() }.filter { it.isNotEmpty() }
        AlertDialog(
            onDismissRequest = { createPollOpen = false },
            title = { Text("Новый опрос") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = question,
                        onValueChange = { question = it },
                        label = { Text("Вопрос") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    OutlinedTextField(
                        value = optsText,
                        onValueChange = { optsText = it },
                        label = { Text("Варианты (по одному на строку)") },
                        minLines = 3,
                        maxLines = 6,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = isAnon, onCheckedChange = { isAnon = it })
                        Text("Анонимный")
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = allowMulti, onCheckedChange = { allowMulti = it })
                        Text("Несколько ответов")
                    }
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        onCreatePoll(question, optsList, isAnon, allowMulti)
                        createPollOpen = false
                    },
                    enabled = question.isNotBlank() && optsList.size >= 2,
                ) {
                    Text("Создать")
                }
            },
            dismissButton = {
                TextButton(onClick = { createPollOpen = false }) { Text("Отмена") }
            },
        )
    }

    if (membersSheetOpen && chat != null) {
        val myId = state.currentUser?.id
        val sysAdmin = state.currentUser?.roles?.isAdmin == true
        val canManageOwner = isGroup && (chat.myRole == "owner" || sysAdmin)
        val canAddMembers = isGroup && (canManageOwner || chat.myRole == "admin" || chat.permissions.allowMembersAdd)
        val typeLabel = when (chat.chatType) {
            "department" -> "Чат отдела"
            "department_heads" -> "Чат руководителей"
            "group" -> "Группа"
            else -> if (chat.isSavedMessages) "Избранное" else "Личный чат"
        }
        ModalBottomSheet(onDismissRequest = { membersSheetOpen = false }) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 24.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.padding(bottom = 12.dp),
                ) {
                    Box(
                        modifier = if (canManageOwner) {
                            Modifier.clickable { groupAvatarPicker.launch(arrayOf("image/*")) }
                        } else {
                            Modifier
                        },
                    ) {
                        AvatarBadge(
                            initials = title.take(2).uppercase(),
                            avatarUrl = headerAvatarUrl,
                            imageCache = state.imageCache,
                            onRequestImage = onRequestImage,
                            size = 56.dp,
                        )
                    }
                    Spacer(Modifier.width(12.dp))
                    Column(modifier = Modifier.weight(1f)) {
                        Text(title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                        Text(
                            text = if (isGroup) "$typeLabel · ${members.size} участн." else typeLabel,
                            style = MaterialTheme.typography.bodySmall,
                            color = TextSecondary,
                        )
                        if (canManageOwner) {
                            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                Text(
                                    text = "Сменить фото",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = BrandBlue,
                                    modifier = Modifier
                                        .clickable { groupAvatarPicker.launch(arrayOf("image/*")) }
                                        .padding(top = 4.dp),
                                )
                                if (chat.avatarUrl != null) {
                                    Text(
                                        text = "Удалить",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = DangerRed,
                                        modifier = Modifier
                                            .clickable { onDeleteChatAvatar() }
                                            .padding(top = 4.dp),
                                    )
                                }
                            }
                        }
                    }
                    if (isGroup && (canManageOwner || chat.myRole == "admin")) {
                        IconButton(onClick = { groupSettingsOpen = true }) {
                            Icon(Icons.Default.Settings, contentDescription = "Настройки группы")
                        }
                    }
                }
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 10.dp),
                ) {
                    OutlinedButton(
                        onClick = onToggleNotifications,
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(
                            if (chat.notificationsEnabled) Icons.Default.Notifications else Icons.Default.NotificationsOff,
                            contentDescription = null,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(if (chat.notificationsEnabled) "Звук вкл" else "Без звука")
                    }
                    OutlinedButton(
                        onClick = {
                            membersSheetOpen = false
                            filesSheetOpen = true
                            onLoadFiles()
                        },
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(Icons.Default.PhotoLibrary, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Файлы")
                    }
                }
                OutlinedButton(
                    onClick = {
                        membersSheetOpen = false
                        scheduledSheetOpen = true
                        onLoadScheduled()
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 10.dp),
                ) {
                    Icon(Icons.Default.Schedule, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(Modifier.width(6.dp))
                    Text("Отложенные сообщения")
                }
                if (isGroup) {
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 12.dp),
                    ) {
                        if (canAddMembers) {
                            Button(
                                onClick = { addMemberOpen = true },
                                modifier = Modifier.weight(1f),
                            ) {
                                Icon(Icons.Default.PersonAdd, contentDescription = null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(6.dp))
                                Text("Добавить")
                            }
                        }
                        if (chat.chatType == "group") {
                            OutlinedButton(
                                onClick = { confirmLeaveOpen = true },
                                modifier = Modifier.weight(1f),
                            ) {
                                Icon(Icons.AutoMirrored.Filled.Logout, contentDescription = null, modifier = Modifier.size(18.dp))
                                Spacer(Modifier.width(6.dp))
                                Text("Выйти")
                            }
                        }
                    }
                }
                if (chat.chatType == "group" && canManageOwner) {
                    TextButton(
                        onClick = { confirmDeleteOpen = true },
                        modifier = Modifier.align(Alignment.End),
                    ) {
                        Icon(
                            Icons.Default.DeleteForever,
                            contentDescription = null,
                            tint = DangerRed,
                            modifier = Modifier.size(18.dp),
                        )
                        Spacer(Modifier.width(4.dp))
                        Text("Удалить группу", color = DangerRed)
                    }
                }
                if (isGroup) LazyColumn(modifier = Modifier.heightIn(max = 320.dp)) {
                    items(members.sortedWith(compareBy({ roleRank(it.role) }, { it.userId })), key = { it.userId }) { m ->
                        val u = state.users[m.userId]
                        val roleText = when (m.role) {
                            "owner" -> "Владелец"
                            "admin" -> "Админ"
                            else -> "Участник"
                        }
                        val isMe = m.userId == myId
                        val canRemove = !isMe && m.role != "owner" && (canManageOwner || (chat.myRole == "admin" && m.role == "member"))
                        val canChangeRole = !isMe && m.role != "owner" && canManageOwner
                        ListItem(
                            leadingContent = {
                                AvatarBadge(
                                    initials = u?.initials() ?: "#${m.userId}",
                                    online = u?.isOnline == true,
                                    avatarUrl = u?.avatarUrl,
                                    imageCache = state.imageCache,
                                    onRequestImage = onRequestImage,
                                    size = 38.dp,
                                )
                            },
                            headlineContent = {
                                Text(
                                    text = (u?.displayName() ?: "Пользователь #${m.userId}") + if (isMe) " (вы)" else "",
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            },
                            supportingContent = {
                                Text(
                                    text = roleText,
                                    color = if (m.role == "owner" || m.role == "admin") BrandGreen else TextSecondary,
                                )
                            },
                            trailingContent = {
                                if (canChangeRole || canRemove) {
                                    Row {
                                        if (canChangeRole) {
                                            val promote = m.role != "admin"
                                            IconButton(onClick = { onSetMemberRole(m.userId, if (promote) "admin" else "member") }) {
                                                Icon(
                                                    if (promote) Icons.Default.AdminPanelSettings else Icons.Default.Shield,
                                                    contentDescription = if (promote) "Сделать админом" else "Снять админа",
                                                    tint = if (promote) TextSecondary else BrandGreen,
                                                )
                                            }
                                        }
                                        if (canRemove) {
                                            IconButton(onClick = { onRemoveMember(m.userId) }) {
                                                Icon(
                                                    Icons.Default.PersonRemove,
                                                    contentDescription = "Исключить",
                                                    tint = DangerRed,
                                                )
                                            }
                                        }
                                    }
                                }
                            },
                        )
                    }
                }
            }
        }
    }

    if (addMemberOpen) {
        val existingIds = members.map { it.userId }.toSet()
        val candidates = remember(state.users, existingIds) {
            state.users.values
                .filter { !it.isBanned && !existingIds.contains(it.id) }
                .sortedBy { it.displayName() }
        }
        AlertDialog(
            onDismissRequest = { addMemberOpen = false },
            title = { Text("Добавить участника") },
            text = {
                if (candidates.isEmpty()) {
                    Text("Все пользователи уже состоят в этом чате.", color = TextSecondary)
                } else {
                    LazyColumn(modifier = Modifier.heightIn(max = 280.dp)) {
                        items(candidates, key = { it.id }) { u ->
                            ListItem(
                                leadingContent = {
                                    AvatarBadge(
                                        initials = u.initials(),
                                        online = u.isOnline,
                                        avatarUrl = u.avatarUrl,
                                        imageCache = state.imageCache,
                                        onRequestImage = onRequestImage,
                                        size = 36.dp,
                                    )
                                },
                                headlineContent = { Text(u.displayName(), maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                supportingContent = { Text("@${u.username}") },
                                modifier = Modifier.clickable {
                                    onAddMember(u.id)
                                    addMemberOpen = false
                                },
                            )
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { addMemberOpen = false }) { Text("Закрыть") }
            },
        )
    }

    if (confirmLeaveOpen) {
        val myId = state.currentUser?.id
        AlertDialog(
            onDismissRequest = { confirmLeaveOpen = false },
            title = { Text("Покинуть группу?") },
            text = { Text("Вы перестанете получать сообщения из «$title».") },
            confirmButton = {
                Button(
                    onClick = {
                        confirmLeaveOpen = false
                        membersSheetOpen = false
                        if (myId != null) onRemoveMember(myId)
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = DangerRed),
                ) { Text("Выйти") }
            },
            dismissButton = {
                TextButton(onClick = { confirmLeaveOpen = false }) { Text("Отмена") }
            },
        )
    }

    if (groupSettingsOpen && chat != null) {
        var nameDraft by remember(chat.id, chat.name) { mutableStateOf(chat.name.orEmpty()) }
        var allowSend by remember(chat.id, chat.permissions) { mutableStateOf(chat.permissions.allowMembersSend) }
        var allowPoll by remember(chat.id, chat.permissions) { mutableStateOf(chat.permissions.allowMembersPoll) }
        var allowPin by remember(chat.id, chat.permissions) { mutableStateOf(chat.permissions.allowMembersPin) }
        var allowAdd by remember(chat.id, chat.permissions) { mutableStateOf(chat.permissions.allowMembersAdd) }
        var showHistory by remember(chat.id, chat.showHistoryForNewMembers) { mutableStateOf(chat.showHistoryForNewMembers) }
        AlertDialog(
            onDismissRequest = { groupSettingsOpen = false },
            title = { Text("Настройки группы") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    OutlinedTextField(
                        value = nameDraft,
                        onValueChange = { nameDraft = it },
                        label = { Text("Название") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = allowSend, onCheckedChange = { allowSend = it })
                        Text("Участники могут писать")
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = allowPoll, onCheckedChange = { allowPoll = it })
                        Text("Могут создавать опросы")
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = allowPin, onCheckedChange = { allowPin = it })
                        Text("Могут закреплять сообщения")
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = allowAdd, onCheckedChange = { allowAdd = it })
                        Text("Могут добавлять участников")
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(checked = showHistory, onCheckedChange = { showHistory = it })
                        Text("История для новых участников")
                    }
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        onUpdateGroupSettings(
                            nameDraft,
                            showHistory,
                            UpdateChatPermissionsRequest(
                                allowMembersSend = allowSend,
                                allowMembersPoll = allowPoll,
                                allowMembersPin = allowPin,
                                allowMembersAdd = allowAdd,
                            ),
                        )
                        groupSettingsOpen = false
                    },
                    enabled = nameDraft.isNotBlank(),
                ) {
                    Text("Сохранить")
                }
            },
            dismissButton = {
                TextButton(onClick = { groupSettingsOpen = false }) { Text("Отмена") }
            },
        )
    }

    if (confirmDeleteOpen) {
        AlertDialog(
            onDismissRequest = { confirmDeleteOpen = false },
            title = { Text("Удалить группу?") },
            text = { Text("Группа «$title» и её переписка будут удалены для всех участников.") },
            confirmButton = {
                Button(
                    onClick = {
                        confirmDeleteOpen = false
                        membersSheetOpen = false
                        onDeleteGroup()
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = DangerRed),
                ) { Text("Удалить") }
            },
            dismissButton = {
                TextButton(onClick = { confirmDeleteOpen = false }) { Text("Отмена") }
            },
        )
    }

    if (filesSheetOpen) {
        var showPhotos by remember { mutableStateOf(true) }
        val allFiles = state.filesByChat[chatId].orEmpty()
        val shown = allFiles.filter { if (showPhotos) it.isImage else !it.isImage }
        ModalBottomSheet(onDismissRequest = { filesSheetOpen = false }) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 24.dp),
            ) {
                Text("Файлы и фото", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(8.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    FilterChip(selected = showPhotos, onClick = { showPhotos = true }, label = { Text("Фото") })
                    FilterChip(selected = !showPhotos, onClick = { showPhotos = false }, label = { Text("Файлы") })
                }
                Spacer(Modifier.height(8.dp))
                if (shown.isEmpty()) {
                    Text(
                        text = if (showPhotos) "В чате пока нет фото" else "В чате пока нет файлов",
                        color = TextSecondary,
                        modifier = Modifier.padding(vertical = 20.dp),
                    )
                } else {
                    LazyColumn(
                        modifier = Modifier.heightIn(max = 380.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        items(shown, key = { it.id }) { f ->
                            if (f.isImage) {
                                val bmp = state.imageCache[f.downloadUrl]
                                LaunchedEffect(f.downloadUrl) { onRequestImage(f.downloadUrl) }
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .clip(RoundedCornerShape(10.dp))
                                        .clickable { if (bmp != null) lightboxBmp = bmp else onOpenFile(f) }
                                        .padding(4.dp),
                                ) {
                                    if (bmp != null) {
                                        Image(
                                            bitmap = bmp.asImageBitmap(),
                                            contentDescription = f.fileName,
                                            contentScale = ContentScale.Crop,
                                            modifier = Modifier
                                                .size(56.dp)
                                                .clip(RoundedCornerShape(8.dp)),
                                        )
                                    } else {
                                        Box(
                                            modifier = Modifier
                                                .size(56.dp)
                                                .clip(RoundedCornerShape(8.dp))
                                                .background(SurfaceAlt),
                                            contentAlignment = Alignment.Center,
                                        ) {
                                            Icon(Icons.Default.PhotoLibrary, contentDescription = null, tint = TextSecondary)
                                        }
                                    }
                                    Spacer(Modifier.width(12.dp))
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(f.fileName, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                        Text(
                                            text = "${(f.sizeBytes / 1024L).coerceAtLeast(1)} КБ",
                                            style = MaterialTheme.typography.labelSmall,
                                            color = TextSecondary,
                                        )
                                    }
                                }
                            } else {
                                ListItem(
                                    leadingContent = {
                                        Icon(Icons.Default.Description, contentDescription = null, tint = BrandBlue)
                                    },
                                    headlineContent = { Text(f.fileName, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                                    supportingContent = { Text("${(f.sizeBytes / 1024L).coerceAtLeast(1)} КБ") },
                                    modifier = Modifier.clickable { onOpenFile(f) },
                                )
                            }
                        }
                    }
                }
            }
        }
    }

    state.activeThread?.takeIf { it.root.chatId == chatId }?.let { thread ->
        var threadDraft by remember(thread.root.id) { mutableStateOf("") }
        ModalBottomSheet(onDismissRequest = onCloseThread) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 20.dp),
            ) {
                Text(
                    text = "Тред (${thread.replies.size})",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                )
                Spacer(Modifier.height(6.dp))
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(10.dp))
                        .background(SurfaceAlt)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                ) {
                    val rootSender = thread.root.senderId?.let { state.users[it]?.displayName() } ?: "Система"
                    Text(rootSender, style = MaterialTheme.typography.labelSmall, color = BrandGreen, fontWeight = FontWeight.SemiBold)
                    Text(thread.root.content ?: "Вложение", style = MaterialTheme.typography.bodySmall)
                }
                Spacer(Modifier.height(8.dp))
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 280.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    if (thread.replies.isEmpty()) {
                        item("empty_thread") {
                            Text("Ответов пока нет", color = TextSecondary, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                    items(thread.replies, key = { it.id }) { rep ->
                        val name = rep.senderId?.let { state.users[it]?.displayName() } ?: "Система"
                        val time = rep.createdAt.substringAfter("T").take(5)
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(SurfaceDark)
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                        ) {
                            Row(modifier = Modifier.fillMaxWidth()) {
                                Text(name, style = MaterialTheme.typography.labelSmall, color = BrandBlue, modifier = Modifier.weight(1f))
                                Text(time, style = MaterialTheme.typography.labelSmall, color = TextSecondary)
                            }
                            Text(rep.content ?: "Вложение", style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
                Spacer(Modifier.height(8.dp))
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    OutlinedTextField(
                        value = threadDraft,
                        onValueChange = { threadDraft = it },
                        placeholder = { Text("Ответить в тред…") },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    IconButton(
                        onClick = {
                            onSendThreadReply(thread.root.id, threadDraft)
                            threadDraft = ""
                        },
                        enabled = threadDraft.isNotBlank(),
                    ) {
                        Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Отправить", tint = BrandBlue)
                    }
                }
            }
        }
    }

    if (sendOptionsOpen) {
        val now = Instant.now()
        val tomorrow9 = LocalDate.now(ZoneId.systemDefault())
            .plusDays(1)
            .atTime(LocalTime.of(9, 0))
            .atZone(ZoneId.systemDefault())
            .toInstant()
        AlertDialog(
            onDismissRequest = { sendOptionsOpen = false },
            title = { Text("Параметры отправки") },
            text = {
                Column {
                    ListItem(
                        headlineContent = { Text("Отправить тихо (без звука)") },
                        modifier = Modifier.clickable {
                            onSend(draft, replyTo?.id, true)
                            replyTo = null
                            draft = ""
                            onDraftChange("")
                            sendOptionsOpen = false
                        },
                    )
                    listOf(
                        "Через 15 минут" to now.plus(15, ChronoUnit.MINUTES),
                        "Через 1 час" to now.plus(1, ChronoUnit.HOURS),
                        "Через 3 часа" to now.plus(3, ChronoUnit.HOURS),
                        "Завтра в 09:00" to tomorrow9,
                    ).forEach { (label, instant) ->
                        ListItem(
                            headlineContent = { Text(label) },
                            leadingContent = { Icon(Icons.Default.Schedule, contentDescription = null) },
                            modifier = Modifier.clickable {
                                onSchedule(draft, instant.toString(), replyTo?.id, false)
                                replyTo = null
                                draft = ""
                                onDraftChange("")
                                sendOptionsOpen = false
                            },
                        )
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { sendOptionsOpen = false }) { Text("Отмена") }
            },
        )
    }

    if (emojiPickerOpen) {
        var groupIdx by remember { mutableStateOf(0) }
        val (_, emojis) = EMOJI_GROUPS[groupIdx.coerceIn(0, EMOJI_GROUPS.lastIndex)]
        ModalBottomSheet(onDismissRequest = { emojiPickerOpen = false }) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 24.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    itemsIndexed(EMOJI_GROUPS) { i, (label, _) ->
                        FilterChip(selected = groupIdx == i, onClick = { groupIdx = i }, label = { Text(label) })
                    }
                }
                emojis.chunked(8).forEach { rowItems ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceEvenly,
                    ) {
                        rowItems.forEach { em ->
                            Text(
                                text = em,
                                style = MaterialTheme.typography.headlineSmall,
                                modifier = Modifier
                                    .clip(CircleShape)
                                    .clickable {
                                        val next = draft + em
                                        draft = next
                                        if (editingMsg == null) onDraftChange(next)
                                    }
                                    .padding(6.dp),
                            )
                        }
                    }
                }
            }
        }
    }

    if (scheduledSheetOpen) {
        val scheduledList = state.scheduledByChat[chatId].orEmpty()
        ModalBottomSheet(onDismissRequest = { scheduledSheetOpen = false }) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 24.dp),
            ) {
                Text("Отложенные сообщения", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(8.dp))
                if (scheduledList.isEmpty()) {
                    Text("Нет запланированных сообщений", color = TextSecondary, modifier = Modifier.padding(vertical = 16.dp))
                } else {
                    LazyColumn(modifier = Modifier.heightIn(max = 320.dp)) {
                        items(scheduledList, key = { it.id }) { s ->
                            val whenText = s.scheduledFor.replace("T", " ").take(16)
                            ListItem(
                                headlineContent = { Text(s.content, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                                supportingContent = { Text("Отправка: $whenText" + if (s.isSilent) " · тихо" else "") },
                                trailingContent = {
                                    Row {
                                        IconButton(onClick = { onSendScheduledNow(s.id) }) {
                                            Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Отправить сейчас", tint = BrandGreen)
                                        }
                                        IconButton(onClick = { onCancelScheduled(s.id) }) {
                                            Icon(Icons.Default.Delete, contentDescription = "Удалить", tint = DangerRed)
                                        }
                                    }
                                },
                            )
                        }
                    }
                }
            }
        }
    }

    lightboxBmp?.let { bmp ->
        ZoomImageDialog(bitmap = bmp, onDismiss = { lightboxBmp = null })
    }
}

private val MSG_FORMAT_REGEX = Regex("""(\*\*[^*\n]+\*\*|\*[^*\n]+\*|`[^`\n]+`|https?://[^\s<>"']+)""")

private fun formatMessageText(raw: String, codeBg: Color, linkColor: Color): AnnotatedString =
    buildAnnotatedString {
        var cursor = 0
        for (match in MSG_FORMAT_REGEX.findAll(raw)) {
            if (match.range.first > cursor) {
                append(raw.substring(cursor, match.range.first))
            }
            val token = match.value
            when {
                token.startsWith("**") && token.endsWith("**") && token.length > 4 -> {
                    pushStyle(SpanStyle(fontWeight = FontWeight.Bold))
                    append(token.substring(2, token.length - 2))
                    pop()
                }
                token.startsWith("*") && token.endsWith("*") && token.length > 2 -> {
                    pushStyle(SpanStyle(fontStyle = FontStyle.Italic))
                    append(token.substring(1, token.length - 1))
                    pop()
                }
                token.startsWith("`") && token.endsWith("`") && token.length > 2 -> {
                    pushStyle(SpanStyle(fontFamily = FontFamily.Monospace, background = codeBg))
                    append(token.substring(1, token.length - 1))
                    pop()
                }
                else -> {
                    pushLink(
                        LinkAnnotation.Url(
                            url = token,
                            styles = TextLinkStyles(
                                style = SpanStyle(color = linkColor, textDecoration = TextDecoration.Underline),
                            ),
                        ),
                    )
                    append(token)
                    pop()
                }
            }
            cursor = match.range.last + 1
        }
        if (cursor < raw.length) {
            append(raw.substring(cursor))
        }
    }

private fun roleRank(role: String): Int = when (role) {
    "owner" -> 0
    "admin" -> 1
    else -> 2
}

private fun buildWaveformBars(messageId: Long, raw: List<Int>, count: Int): List<Float> {
    if (raw.isNotEmpty()) {
        return List(count) { idx ->
            val from = (idx * raw.size) / count
            val to = (((idx + 1) * raw.size) / count).coerceAtLeast(from + 1).coerceAtMost(raw.size)
            var peak = 0
            for (i in from until to) {
                peak = maxOf(peak, raw[i])
            }
            (peak / 255f).coerceIn(0.16f, 1f)
        }
    }
    var seed = abs(messageId * 2654435761L + 17L)
    return List(count) {
        seed = (seed * 1103515245L + 12345L) and 0x7fffffffL
        0.22f + ((seed % 78L) / 100f)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun MessageBubble(
    msg: MessageDto,
    isMine: Boolean,
    isRead: Boolean,
    isGroup: Boolean,
    state: UiState,
    onReply: () -> Unit,
    onOpenThread: () -> Unit,
    onOpenMenu: () -> Unit,
    onToggleReaction: (String) -> Unit,
    onRequestImage: (String) -> Unit,
    onOpenLightbox: (Bitmap) -> Unit,
    onOpenFile: (MessageFileDto) -> Unit,
    onVotePoll: (PollDto, Long) -> Unit,
    onToggleVoicePlay: (Long, String, Int) -> Unit,
    onCycleVoiceSpeed: () -> Unit,
    onSeekVoice: (Long, Float) -> Unit,
) {
    val sender = msg.senderId?.let { state.users[it] }
    val senderName = sender?.displayName() ?: "Система"
    val bg = if (isMine) BrandBlue else SurfaceAlt
    val align = if (isMine) Alignment.End else Alignment.Start
    val density = LocalDensity.current
    val haptic = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    val maxDragPx = with(density) { 72.dp.toPx() }
    val replyThresholdPx = with(density) { 48.dp.toPx() }
    val dragOffset = remember(msg.id) { Animatable(0f) }
    var hapticFired by remember(msg.id) { mutableStateOf(false) }

    Box(
        modifier = Modifier
            .fillMaxWidth()
            .draggable(
                orientation = Orientation.Horizontal,
                enabled = !msg.isDeleted,
                state = rememberDraggableState { delta ->
                    val next = (dragOffset.value + delta).coerceIn(0f, maxDragPx)
                    if (!hapticFired && next >= replyThresholdPx) {
                        hapticFired = true
                        haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    } else if (next < replyThresholdPx * 0.8f) {
                        hapticFired = false
                    }
                    scope.launch { dragOffset.snapTo(next) }
                },
                onDragStopped = {
                    val trigger = dragOffset.value >= replyThresholdPx
                    hapticFired = false
                    scope.launch { dragOffset.animateTo(0f, spring()) }
                    if (trigger) onReply()
                },
            ),
    ) {
        if (dragOffset.value > 2f) {
            val ratio = (dragOffset.value / replyThresholdPx).coerceIn(0f, 1f)
            Box(
                modifier = Modifier
                    .align(Alignment.CenterStart)
                    .padding(start = 6.dp)
                    .size(32.dp)
                    .alpha(ratio)
                    .clip(CircleShape)
                    .background(SurfaceAlt),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    Icons.AutoMirrored.Filled.Reply,
                    contentDescription = "Ответить",
                    tint = if (ratio >= 1f) BrandGreen else TextSecondary,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .offset { IntOffset(dragOffset.value.roundToInt(), 0) },
            horizontalAlignment = align,
        ) {
            Row(
                verticalAlignment = Alignment.Bottom,
                horizontalArrangement = if (isMine) Arrangement.End else Arrangement.Start,
            ) {
                if (!isMine && isGroup && msg.kind != "system") {
                    AvatarBadge(
                        initials = sender?.initials() ?: "?",
                        online = sender?.isOnline == true,
                        avatarUrl = sender?.avatarUrl,
                        imageCache = state.imageCache,
                        onRequestImage = onRequestImage,
                        size = 28.dp,
                    )
                    Spacer(Modifier.width(6.dp))
                }
                Surface(
                    color = bg,
                    shape = RoundedCornerShape(14.dp),
                    modifier = Modifier
                        .widthIn(max = if (!isMine && isGroup) 276.dp else 310.dp)
                        .combinedClickable(
                            onClick = onReply,
                            onLongClick = onOpenMenu,
                        ),
                ) {
    val fg = if (isMine) Color.White else MaterialTheme.colorScheme.onSurface
    val fgMuted = if (isMine) Color.White.copy(alpha = 0.78f) else MaterialTheme.colorScheme.onSurfaceVariant
    val chipBg = if (isMine) Color.Black.copy(alpha = 0.18f) else MaterialTheme.colorScheme.onSurface.copy(alpha = 0.08f)
    val trackBg = if (isMine) Color.White.copy(alpha = 0.30f) else MaterialTheme.colorScheme.onSurface.copy(alpha = 0.20f)
    val voteSelectedBg = if (isMine) Color.White.copy(alpha = 0.25f) else BrandBlue.copy(alpha = 0.18f)
    Column(modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp)) {
                if (!isMine && msg.kind != "system") {
                    Text(
                        text = senderName,
                        style = MaterialTheme.typography.labelSmall,
                        color = BrandGreen,
                        fontWeight = FontWeight.SemiBold,
                    )
                }
                msg.replyTo?.let { r ->
                    Box(
                        modifier = Modifier
                            .padding(vertical = 3.dp)
                            .clip(RoundedCornerShape(8.dp))
                            .background(chipBg)
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                    ) {
                        Text(
                            text = r.content?.take(64) ?: "Вложение",
                            style = MaterialTheme.typography.labelSmall,
                            color = fgMuted,
                        )
                    }
                }
                for (f in msg.files) {
                    if (f.isImage) {
                        val bmp = state.imageCache[f.downloadUrl]
                        LaunchedEffect(f.downloadUrl) { onRequestImage(f.downloadUrl) }
                        if (bmp != null) {
                            Image(
                                bitmap = bmp.asImageBitmap(),
                                contentDescription = f.fileName,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier
                                    .padding(vertical = 4.dp)
                                    .fillMaxWidth()
                                    .heightIn(max = 220.dp)
                                    .clip(RoundedCornerShape(10.dp))
                                    .clickable { onOpenLightbox(bmp) },
                            )
                        }
                    } else {
                        Row(
                            modifier = Modifier
                                .padding(vertical = 3.dp)
                                .clip(RoundedCornerShape(8.dp))
                                .background(chipBg)
                                .clickable { onOpenFile(f) }
                                .padding(horizontal = 8.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = "📎 ${f.fileName}",
                                style = MaterialTheme.typography.bodySmall,
                                color = fg,
                            )
                        }
                    }
                }
                msg.voice?.let { v ->
                    val vp = state.voicePlay
                    val isThis = vp.messageId == msg.id
                    val progress = if (isThis && vp.durationMs > 0) {
                        (vp.positionMs.toFloat() / vp.durationMs.toFloat()).coerceIn(0f, 1f)
                    } else {
                        0f
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 3.dp),
                    ) {
                        IconButton(
                            onClick = { onToggleVoicePlay(msg.id, v.downloadUrl, v.durationMs) },
                            modifier = Modifier
                                .size(36.dp)
                                .clip(CircleShape)
                                .background(chipBg),
                        ) {
                            Icon(
                                if (isThis && vp.playing) Icons.Default.Pause else Icons.Default.PlayArrow,
                                contentDescription = "Воспроизвести",
                                tint = fg,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        val bars = remember(msg.id, v.waveform) {
                            buildWaveformBars(msg.id, v.waveform, 32)
                        }
                        Column(modifier = Modifier.weight(1f)) {
                            Canvas(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .height(26.dp)
                                    .pointerInput(msg.id, isThis) {
                                        detectTapGestures { pos ->
                                            if (isThis && size.width > 0) {
                                                onSeekVoice(msg.id, (pos.x / size.width.toFloat()).coerceIn(0f, 1f))
                                            } else {
                                                onToggleVoicePlay(msg.id, v.downloadUrl, v.durationMs)
                                            }
                                        }
                                    },
                            ) {
                                val step = size.width / bars.size
                                val barW = (step * 0.58f).coerceAtLeast(2f)
                                val playedBars = (progress * bars.size).toInt()
                                bars.forEachIndexed { idx, amp ->
                                    val barH = (size.height * amp).coerceAtLeast(4f)
                                    val x = idx * step + (step - barW) / 2f
                                    val y = (size.height - barH) / 2f
                                    val played = isThis && (idx < playedBars || (idx == playedBars && progress > 0f))
                                    drawRoundRect(
                                        color = if (played) fg else trackBg,
                                        topLeft = Offset(x, y),
                                        size = Size(barW, barH),
                                        cornerRadius = CornerRadius(barW / 2f, barW / 2f),
                                    )
                                }
                            }
                            Spacer(Modifier.height(2.dp))
                            val shownMs = if (isThis && vp.playing) vp.positionMs else v.durationMs
                            val durSec = shownMs / 1000
                            Text(
                                text = "${durSec / 60}:${(durSec % 60).toString().padStart(2, '0')}",
                                style = MaterialTheme.typography.labelSmall,
                                color = fgMuted,
                            )
                        }
                        Spacer(Modifier.width(6.dp))
                        TextButton(onClick = onCycleVoiceSpeed) {
                            val sp = if (vp.speed == 1f) "1×" else if (vp.speed == 1.5f) "1.5×" else "2×"
                            Text(sp, color = fg, style = MaterialTheme.typography.labelSmall)
                        }
                    }
                }
                msg.poll?.let { poll ->
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 4.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        for (opt in poll.options.sortedBy { it.position }) {
                            val voted = poll.myOptionIds.contains(opt.id)
                            val pct = if (poll.totalVotes > 0) {
                                ((opt.votesCount * 100) / poll.totalVotes).toInt()
                            } else {
                                0
                            }
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(if (voted) voteSelectedBg else chipBg)
                                    .clickable { onVotePoll(poll, opt.id) }
                                    .padding(horizontal = 10.dp, vertical = 6.dp),
                            ) {
                                Row(modifier = Modifier.fillMaxWidth()) {
                                    Text(
                                        text = (if (voted) "✓ " else "") + opt.text,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = fg,
                                        modifier = Modifier.weight(1f),
                                    )
                                    Text(
                                        text = "$pct% (${opt.votesCount})",
                                        style = MaterialTheme.typography.labelSmall,
                                        color = fgMuted,
                                    )
                                }
                                Spacer(Modifier.height(3.dp))
                                LinearProgressIndicator(
                                    progress = { (pct / 100f).coerceIn(0f, 1f) },
                                    modifier = Modifier.fillMaxWidth(),
                                    color = fg,
                                    trackColor = trackBg,
                                )
                            }
                        }
                        Text(
                            text = "Голосов: ${poll.totalVotes}" +
                                (if (poll.isAnonymous) " · анонимный" else "") +
                                (if (poll.closesAt != null) " · закрыт" else ""),
                            style = MaterialTheme.typography.labelSmall,
                            color = fgMuted,
                        )
                    }
                }
                if (msg.isDeleted) {
                    Text("Сообщение удалено", style = MaterialTheme.typography.bodySmall, color = TextSecondary)
                } else if (!msg.content.isNullOrBlank()) {
                    val linkColor = if (isMine) Color.White else BrandBlue
                    val formatted = remember(msg.content, chipBg, linkColor) {
                        formatMessageText(msg.content, chipBg, linkColor)
                    }
                    Text(
                        text = formatted,
                        style = MaterialTheme.typography.bodyMedium,
                        color = fg,
                    )
                }
                val time = msg.createdAt.substringAfter("T").take(5)
                if (msg.replyCount > 0) {
                    Text(
                        text = "💬 ${msg.replyCount} отв.",
                        style = MaterialTheme.typography.labelSmall,
                        color = if (isMine) fg else BrandBlue,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier
                            .padding(top = 4.dp)
                            .clip(RoundedCornerShape(6.dp))
                            .background(chipBg)
                            .clickable(onClick = onOpenThread)
                            .padding(horizontal = 6.dp, vertical = 2.dp),
                    )
                }
                if (time.isNotEmpty()) {
                    val checks = if (isMine && !msg.isDeleted) (if (isRead) " ✓✓" else " ✓") else ""
                    Text(
                        text = time + (if (msg.editedAt != null) " · ред." else "") + checks,
                        style = MaterialTheme.typography.labelSmall,
                        color = fgMuted,
                        modifier = Modifier.align(Alignment.End),
                    )
                }
            }
        }
            }
        if (msg.reactions.isNotEmpty()) {
            Row(
                modifier = Modifier.padding(top = 3.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                for (r in msg.reactions) {
                    Box(
                        modifier = Modifier
                            .clip(RoundedCornerShape(999.dp))
                            .background(SurfaceDark)
                            .clickable { onToggleReaction(r.emoji) }
                            .padding(horizontal = 8.dp, vertical = 2.dp),
                    ) {
                        Text("${r.emoji} ${r.count}", style = MaterialTheme.typography.labelSmall)
                    }
                }
            }
        }
        }
    }
}

@Composable
private fun ZoomImageDialog(bitmap: Bitmap, onDismiss: () -> Unit) {
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }

    Dialog(
        onDismissRequest = onDismiss,
        properties = DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black),
        ) {
            Image(
                bitmap = bitmap.asImageBitmap(),
                contentDescription = "Просмотр фото",
                contentScale = ContentScale.Fit,
                modifier = Modifier
                    .fillMaxSize()
                    .pointerInput(Unit) {
                        detectTransformGestures { _, pan, zoom, _ ->
                            scale = (scale * zoom).coerceIn(1f, 4f)
                            offset = if (scale > 1f) offset + pan else Offset.Zero
                        }
                    }
                    .graphicsLayer(
                        scaleX = scale,
                        scaleY = scale,
                        translationX = offset.x,
                        translationY = offset.y,
                    ),
            )
            IconButton(
                onClick = onDismiss,
                modifier = Modifier
                    .align(Alignment.TopEnd)
                    .padding(16.dp)
                    .clip(CircleShape)
                    .background(Color.Black.copy(alpha = 0.6f)),
            ) {
                Icon(Icons.Default.Close, contentDescription = "Закрыть", tint = Color.White)
            }
        }
    }
}
