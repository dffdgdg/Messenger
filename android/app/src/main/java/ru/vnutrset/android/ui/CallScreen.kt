package ru.vnutrset.android.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Chat
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.CallEnd
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MicOff
import androidx.compose.material.icons.filled.PresentToAll
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.delay
import ru.vnutrset.android.data.BoardPointDto
import ru.vnutrset.android.data.KanbanCardDetailsDto
import ru.vnutrset.android.data.KanbanCardDto
import ru.vnutrset.android.data.PresentationKind
import ru.vnutrset.android.data.UserSummaryDto
import java.time.Instant

private val POKER_CARDS = listOf("1", "2", "3", "5", "8", "13", "21", "?")

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CallScreen(
    state: UiState,
    onToggleMute: () -> Unit,
    onToggleSpeaker: () -> Unit,
    onTimerToggle: () -> Unit,
    onPokerVote: (String) -> Unit,
    onPokerReveal: () -> Unit,
    onSendCallChat: (String) -> Unit,
    onOpenKanbanCard: (Long, Long) -> Unit,
    onCloseKanbanCard: () -> Unit,
    onMoveKanbanCard: (Long, Long, String) -> Unit,
    onToggleKanbanChecklist: (Long, Long, Long, Boolean) -> Unit,
    onAddKanbanChecklist: (Long, Long, String) -> Unit,
    onAddKanbanComment: (Long, Long, String) -> Unit,
    onArchiveKanbanCard: (Long, Long) -> Unit,
    onDeleteKanbanCard: (Long, Long) -> Unit,
    onStartPresentation: (String, Boolean) -> Unit,
    onStopPresentation: () -> Unit,
    onAddBoardStroke: (String, List<BoardPointDto>) -> Unit,
    onClearBoard: () -> Unit,
    onKickParticipant: (Long) -> Unit,
    onRequestImage: (String) -> Unit,
    onLeave: () -> Unit,
    onEndForAll: () -> Unit,
) {
    val call = state.activeCall ?: return
    val chatTitle = state.chats.find { it.id == call.chatId }?.title(state.users) ?: "Звонок"
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    var chatOpen by remember { mutableStateOf(false) }
    var presentMenuOpen by remember { mutableStateOf(false) }
    var pokerPromptOpen by remember { mutableStateOf(false) }
    var kickTargetId by remember { mutableStateOf<Long?>(null) }
    var chatDraft by remember { mutableStateOf("") }
    var callElapsedSecs by remember(call.callId) { mutableLongStateOf(0L) }
    val canModerate = call.initiatorId == state.currentUser?.id || state.currentUser?.roles?.isAdmin == true

    LaunchedEffect(call.callId, call.startedAt) {
        val startedMs = runCatching { Instant.parse(call.startedAt).toEpochMilli() }.getOrNull()
            ?: System.currentTimeMillis()
        while (true) {
            callElapsedSecs = ((System.currentTimeMillis() - startedMs) / 1000L).coerceAtLeast(0L)
            delay(1000L)
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(BgDark)
            .padding(16.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.fillMaxWidth()) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = chatTitle,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                )
                Text(
                    text = "Участников: ${call.participantIds.size} · ${callElapsedSecs / 60}:${(callElapsedSecs % 60).toString().padStart(2, '0')}",
                    style = MaterialTheme.typography.bodySmall,
                    color = TextSecondary,
                )
            }
            TextButton(onClick = { presentMenuOpen = true }) {
                Icon(Icons.Default.PresentToAll, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(4.dp))
                Text("Показать")
            }
        }
        Spacer(Modifier.height(12.dp))

        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .clip(RoundedCornerShape(16.dp))
                .background(Color.Black),
            contentAlignment = Alignment.Center,
        ) {
            val frame = state.screenFrame
            when (val kind = state.presentation?.kind) {
                PresentationKind.Screen -> {
                    if (frame != null) {
                        Image(
                            bitmap = frame.bitmap.asImageBitmap(),
                            contentDescription = "Демонстрация экрана",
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
                        Box(
                            modifier = Modifier
                                .align(Alignment.TopStart)
                                .padding(10.dp)
                                .clip(RoundedCornerShape(999.dp))
                                .background(Color.Black.copy(alpha = 0.65f))
                                .padding(horizontal = 10.dp, vertical = 4.dp),
                        ) {
                            val presenterName = state.users[frame.presenterId]?.displayName() ?: "Экран"
                            Text(
                                text = "$presenterName · ${frame.width}×${frame.height} · ${frame.fps} FPS",
                                style = MaterialTheme.typography.labelSmall,
                                color = Color.White,
                            )
                        }
                    } else {
                        Text("Ожидание кадров демонстрации экрана…", color = TextSecondary)
                    }
                }
                PresentationKind.Whiteboard -> {
                    WhiteboardViewer(
                        elements = state.boardElements,
                        onAddStroke = onAddBoardStroke,
                        onClearBoard = onClearBoard,
                    )
                }
                is PresentationKind.Timer -> {
                    TimerStage(kind = kind, onToggle = onTimerToggle)
                }
                is PresentationKind.Poker -> {
                    PokerStage(
                        kind = kind,
                        state = state,
                        onVote = onPokerVote,
                        onReveal = onPokerReveal,
                    )
                }
                is PresentationKind.Kanban -> {
                    KanbanStage(
                        cards = state.kanbanCards,
                        users = state.users,
                        onOpenCard = onOpenKanbanCard,
                    )
                }
                is PresentationKind.Other -> {
                    Text("Активность: ${kind.raw}", color = TextSecondary)
                }
                null -> {
                    Text(
                        text = "Голосовой звонок (ожидание трансляции экрана)",
                        style = MaterialTheme.typography.bodyMedium,
                        color = TextSecondary,
                        modifier = Modifier.padding(24.dp),
                    )
                }
            }
        }

        Spacer(Modifier.height(12.dp))
        LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            items(call.participantIds, key = { it }) { uid ->
                val user = state.users[uid]
                val speaking = state.speakingUsers.contains(uid)
                val muted = call.mutedUserIds.contains(uid)
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = if (canModerate && uid != state.currentUser?.id) {
                        Modifier.clickable { kickTargetId = uid }
                    } else {
                        Modifier
                    },
                ) {
                    AvatarBadge(
                        initials = user?.initials() ?: "#$uid",
                        avatarUrl = user?.avatarUrl,
                        imageCache = state.imageCache,
                        onRequestImage = onRequestImage,
                        size = 48.dp,
                        borderColor = if (speaking) BrandGreen else null,
                    )
                    Text(
                        text = (user?.name ?: user?.username ?: "#$uid") + if (muted) " 🔇" else "",
                        style = MaterialTheme.typography.labelSmall,
                        color = if (speaking) BrandGreen else TextSecondary,
                    )
                }
            }
        }

        Spacer(Modifier.height(16.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceEvenly,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            IconButton(
                onClick = onToggleMute,
                modifier = Modifier
                    .size(56.dp)
                    .clip(CircleShape)
                    .background(if (state.callMuted) DangerRed else SurfaceAlt),
            ) {
                Icon(
                    if (state.callMuted) Icons.Default.MicOff else Icons.Default.Mic,
                    contentDescription = "Микрофон",
                    tint = if (state.callMuted) Color.White else TextPrimary,
                )
            }
            IconButton(
                onClick = onToggleSpeaker,
                modifier = Modifier
                    .size(56.dp)
                    .clip(CircleShape)
                    .background(if (state.callSpeaker) BrandBlue else SurfaceAlt),
            ) {
                Icon(
                    Icons.Default.VolumeUp,
                    contentDescription = "Динамик",
                    tint = if (state.callSpeaker) Color.White else TextPrimary,
                )
            }
            IconButton(
                onClick = { chatOpen = true },
                modifier = Modifier
                    .size(56.dp)
                    .clip(CircleShape)
                    .background(SurfaceAlt),
            ) {
                Icon(Icons.AutoMirrored.Filled.Chat, contentDescription = "Чат звонка", tint = TextPrimary)
            }
            IconButton(
                onClick = onLeave,
                modifier = Modifier
                    .size(56.dp)
                    .clip(CircleShape)
                    .background(DangerRed),
            ) {
                Icon(Icons.Default.CallEnd, contentDescription = "Выйти из звонка", tint = Color.White)
            }
        }
        if (call.initiatorId == state.currentUser?.id) {
            Spacer(Modifier.height(6.dp))
            TextButton(
                onClick = onEndForAll,
                modifier = Modifier.align(Alignment.CenterHorizontally),
            ) {
                Text("Завершить для всех", color = DangerRed)
            }
        }
    }

    if (chatOpen) {
        ModalBottomSheet(onDismissRequest = { chatOpen = false }) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 8.dp),
            ) {
                Text("Чат звонка", style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(8.dp))
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(260.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    if (state.callChatMessages.isEmpty()) {
                        item("empty") { Text("Сообщений пока нет", color = TextSecondary) }
                    }
                    items(state.callChatMessages, key = { it.id }) { m ->
                        val name = state.users[m.senderId]?.displayName() ?: "#${m.senderId}"
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(SurfaceAlt)
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                        ) {
                            Text(name, style = MaterialTheme.typography.labelSmall, color = BrandGreen)
                            Text(m.content, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
                Spacer(Modifier.height(8.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(bottom = 20.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = chatDraft,
                        onValueChange = { chatDraft = it },
                        placeholder = { Text("Сообщение в звонок…") },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    Spacer(Modifier.width(8.dp))
                    IconButton(
                        onClick = {
                            if (chatDraft.isNotBlank()) {
                                onSendCallChat(chatDraft)
                                chatDraft = ""
                            }
                        },
                    ) {
                        Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Отправить", tint = BrandBlue)
                    }
                }
            }
        }
    }

    state.activeKanbanDetails?.let { details ->
        KanbanCardDetailsSheet(
            details = details,
            users = state.users,
            onDismiss = onCloseKanbanCard,
            onMove = onMoveKanbanCard,
            onToggleChecklist = onToggleKanbanChecklist,
            onAddChecklist = onAddKanbanChecklist,
            onAddComment = onAddKanbanComment,
            onArchive = onArchiveKanbanCard,
            onDelete = onDeleteKanbanCard,
        )
    }

    if (presentMenuOpen) {
        ModalBottomSheet(onDismissRequest = { presentMenuOpen = false }) {
            Column(modifier = Modifier.padding(bottom = 24.dp)) {
                Text(
                    text = "Показать в звонке",
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                )
                ListItem(
                    headlineContent = { Text("Интерактивная доска") },
                    modifier = Modifier.clickable {
                        onStartPresentation("""{"kind":"whiteboard"}""", false)
                        presentMenuOpen = false
                    },
                )
                ListItem(
                    headlineContent = { Text("Таймер · 5 минут") },
                    modifier = Modifier.clickable {
                        val now = System.currentTimeMillis()
                        onStartPresentation("""{"kind":"timer","duration_secs":300,"remaining_secs":300,"running":true,"updated_at_ms":$now}""", false)
                        presentMenuOpen = false
                    },
                )
                ListItem(
                    headlineContent = { Text("Таймер · 15 минут") },
                    modifier = Modifier.clickable {
                        val now = System.currentTimeMillis()
                        onStartPresentation("""{"kind":"timer","duration_secs":900,"remaining_secs":900,"running":true,"updated_at_ms":$now}""", false)
                        presentMenuOpen = false
                    },
                )
                ListItem(
                    headlineContent = { Text("Planning Poker") },
                    modifier = Modifier.clickable {
                        presentMenuOpen = false
                        pokerPromptOpen = true
                    },
                )
                for (d in state.departments) {
                    ListItem(
                        headlineContent = { Text("Канбан: ${d.name}") },
                        modifier = Modifier.clickable {
                            onStartPresentation("""{"kind":"kanban","department_id":${d.id}}""", false)
                            presentMenuOpen = false
                        },
                    )
                }
                if (state.presentation != null) {
                    ListItem(
                        headlineContent = { Text("Остановить показ", color = DangerRed) },
                        modifier = Modifier.clickable {
                            onStopPresentation()
                            presentMenuOpen = false
                        },
                    )
                }
            }
        }
    }

    if (pokerPromptOpen) {
        var topic by remember { mutableStateOf("Оценка задачи") }
        AlertDialog(
            onDismissRequest = { pokerPromptOpen = false },
            title = { Text("Planning Poker") },
            text = {
                OutlinedTextField(
                    value = topic,
                    onValueChange = { topic = it },
                    label = { Text("Тема") },
                    singleLine = true,
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        val safe = topic.trim().replace("\\", "\\\\").replace("\"", "\\\"")
                        onStartPresentation("""{"kind":"poker","topic":"$safe","revealed":false,"voted_user_ids":[],"revealed_votes":{}}""", false)
                        pokerPromptOpen = false
                    },
                    enabled = topic.isNotBlank(),
                ) { Text("Запустить") }
            },
            dismissButton = { TextButton(onClick = { pokerPromptOpen = false }) { Text("Отмена") } },
        )
    }

    kickTargetId?.let { uid ->
        val name = state.users[uid]?.displayName() ?: "#$uid"
        AlertDialog(
            onDismissRequest = { kickTargetId = null },
            title = { Text("Исключить из звонка?") },
            text = { Text("Отключить «$name» от текущего звонка?") },
            confirmButton = {
                Button(
                    onClick = {
                        onKickParticipant(uid)
                        kickTargetId = null
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = DangerRed),
                ) { Text("Исключить") }
            },
            dismissButton = { TextButton(onClick = { kickTargetId = null }) { Text("Отмена") } },
        )
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun KanbanCardDetailsSheet(
    details: KanbanCardDetailsDto,
    users: Map<Long, UserSummaryDto>,
    onDismiss: () -> Unit,
    onMove: (Long, Long, String) -> Unit,
    onToggleChecklist: (Long, Long, Long, Boolean) -> Unit,
    onAddChecklist: (Long, Long, String) -> Unit,
    onAddComment: (Long, Long, String) -> Unit,
    onArchive: (Long, Long) -> Unit,
    onDelete: (Long, Long) -> Unit,
) {
    var commentDraft by remember(details.card.id) { mutableStateOf("") }
    var checkDraft by remember(details.card.id) { mutableStateOf("") }
    var confirmDelete by remember(details.card.id) { mutableStateOf(false) }
    val card = details.card
    val colOptions = listOf(
        "todo" to "К вып.",
        "in_progress" to "В работе",
        "review" to "Проверка",
        "done" to "Готово",
    )
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp)
                .padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(card.title, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.Bold)
            if (card.description.isNotBlank()) {
                Text(card.description, style = MaterialTheme.typography.bodySmall, color = TextSecondary)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                TextButton(onClick = { onArchive(card.departmentId, card.id) }) { Text("В архив") }
                TextButton(onClick = { confirmDelete = true }) { Text("Удалить", color = DangerRed) }
            }
            LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                items(colOptions, key = { it.first }) { (key, label) ->
                    FilterChip(
                        selected = card.column == key,
                        onClick = { onMove(card.departmentId, card.id, key) },
                        label = { Text(label) },
                    )
                }
            }
            Text("ЧЕКЛИСТ (${details.checklist.count { it.isDone }}/${details.checklist.size})", style = MaterialTheme.typography.labelSmall, color = TextSecondary, fontWeight = FontWeight.Bold)
            if (details.checklist.isNotEmpty()) {
                LazyColumn(modifier = Modifier.heightIn(max = 130.dp)) {
                    items(details.checklist.sortedBy { it.position }, key = { it.id }) { item ->
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable {
                                    onToggleChecklist(card.departmentId, card.id, item.id, !item.isDone)
                                },
                        ) {
                            Checkbox(
                                checked = item.isDone,
                                onCheckedChange = {
                                    onToggleChecklist(card.departmentId, card.id, item.id, it)
                                },
                            )
                            Text(item.text, style = MaterialTheme.typography.bodySmall)
                        }
                    }
                }
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                OutlinedTextField(
                    value = checkDraft,
                    onValueChange = { checkDraft = it },
                    placeholder = { Text("Добавить пункт чеклиста…") },
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
                IconButton(
                    onClick = {
                        onAddChecklist(card.departmentId, card.id, checkDraft)
                        checkDraft = ""
                    },
                    enabled = checkDraft.isNotBlank(),
                ) {
                    Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Добавить", tint = BrandGreen)
                }
            }
            Text("КОММЕНТАРИИ (${details.comments.size})", style = MaterialTheme.typography.labelSmall, color = TextSecondary, fontWeight = FontWeight.Bold)
            LazyColumn(
                modifier = Modifier.heightIn(max = 140.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                items(details.comments, key = { it.id }) { c ->
                    val author = c.authorId?.let { users[it]?.displayName() } ?: "Система"
                    Column(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(RoundedCornerShape(8.dp))
                            .background(SurfaceAlt)
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                    ) {
                        Text(author, style = MaterialTheme.typography.labelSmall, color = BrandBlue)
                        Text(c.body, style = MaterialTheme.typography.bodySmall)
                    }
                }
            }
            Row(
                verticalAlignment = Alignment.CenterVertically,
                modifier = Modifier.fillMaxWidth(),
            ) {
                OutlinedTextField(
                    value = commentDraft,
                    onValueChange = { commentDraft = it },
                    placeholder = { Text("Комментарий…") },
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
                IconButton(
                    onClick = {
                        onAddComment(card.departmentId, card.id, commentDraft)
                        commentDraft = ""
                    },
                    enabled = commentDraft.isNotBlank(),
                ) {
                    Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Отправить", tint = BrandBlue)
                }
            }
        }
    }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Удалить задачу?") },
            text = { Text("«${card.title}» будет удалена без возможности восстановления.") },
            confirmButton = {
                Button(
                    onClick = {
                        confirmDelete = false
                        onDelete(card.departmentId, card.id)
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = DangerRed),
                ) { Text("Удалить") }
            },
            dismissButton = {
                TextButton(onClick = { confirmDelete = false }) { Text("Отмена") }
            },
        )
    }
}
@Composable
private fun TimerStage(kind: PresentationKind.Timer, onToggle: () -> Unit) {
    var nowMs by remember { mutableLongStateOf(System.currentTimeMillis()) }
    LaunchedEffect(kind.running, kind.updatedAtMs) {
        while (kind.running) {
            nowMs = System.currentTimeMillis()
            delay(500L)
        }
    }
    val elapsed = if (kind.running && kind.updatedAtMs > 0L) {
        ((nowMs - kind.updatedAtMs).coerceAtLeast(0L) / 1000L).toInt()
    } else {
        0
    }
    val left = (kind.remainingSecs - elapsed).coerceAtLeast(0)
    Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Общий таймер", style = MaterialTheme.typography.titleMedium, color = TextSecondary)
        Text(
            text = "${left / 60}:${(left % 60).toString().padStart(2, '0')}",
            style = MaterialTheme.typography.displayLarge,
            fontWeight = FontWeight.Bold,
            color = if (kind.running) BrandGreen else TextPrimary,
        )
        Button(onClick = onToggle) {
            Text(if (kind.running) "Пауза" else "Старт")
        }
    }
}
@Composable
private fun PokerStage(
    kind: PresentationKind.Poker,
    state: UiState,
    onVote: (String) -> Unit,
    onReveal: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(20.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Planning Poker", style = MaterialTheme.typography.titleMedium, color = BrandBlue)
        if (kind.topic.isNotBlank()) {
            Text(kind.topic, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.SemiBold)
        }
        Text(
            text = "Проголосовало: ${kind.votedUserIds.size}",
            style = MaterialTheme.typography.bodySmall,
            color = TextSecondary,
        )
        LazyRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            items(POKER_CARDS) { card ->
                val myVote = state.currentUser?.id?.let { kind.revealedVotes[it] } == card
                Box(
                    modifier = Modifier
                        .size(width = 44.dp, height = 58.dp)
                        .clip(RoundedCornerShape(10.dp))
                        .background(if (myVote) BrandBlue else SurfaceAlt)
                        .clickable { onVote(card) },
                    contentAlignment = Alignment.Center,
                ) {
                    Text(card, fontWeight = FontWeight.Bold, color = Color.White)
                }
            }
        }
        if (!kind.revealed && kind.votedUserIds.isNotEmpty()) {
            Button(onClick = onReveal) { Text("Показать карты") }
        }
        if (kind.revealed && kind.revealedVotes.isNotEmpty()) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                for ((uid, card) in kind.revealedVotes) {
                    val name = state.users[uid]?.displayName() ?: "#$uid"
                    Text("$name — $card", style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
    }

}

@Composable
fun KanbanStage(
    cards: List<KanbanCardDto>,
    users: Map<Long, UserSummaryDto>,
    onOpenCard: (Long, Long) -> Unit,
) {
    val columns = listOf(
        "todo" to "К выполнению",
        "in_progress" to "В работе",
        "review" to "На проверке",
        "done" to "Готово",
    )
    LazyRow(
        modifier = Modifier
            .fillMaxSize()
            .padding(12.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        items(columns, key = { it.first }) { (colKey, colTitle) ->
            val colCards = cards.filter { it.column == colKey }.sortedBy { it.position }
            Column(
                modifier = Modifier
                    .width(236.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(SurfaceDark)
                    .padding(10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = "$colTitle (${colCards.size})",
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                    color = TextPrimary,
                )
                if (colCards.isEmpty()) {
                    Text("Пусто", style = MaterialTheme.typography.labelSmall, color = TextSecondary)
                } else {
                    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        items(colCards, key = { it.id }) { card ->
                            val prioColor = when (card.priority) {
                                "urgent" -> DangerRed
                                "high" -> Color(0xFFF59E0B)
                                "low" -> TextSecondary
                                else -> BrandBlue
                            }
                            Column(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clip(RoundedCornerShape(8.dp))
                                    .background(SurfaceAlt)
                                    .clickable { onOpenCard(card.departmentId, card.id) }
                                    .padding(8.dp),
                                verticalArrangement = Arrangement.spacedBy(3.dp),
                            ) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    Box(
                                        modifier = Modifier
                                            .size(8.dp)
                                            .clip(CircleShape)
                                            .background(prioColor),
                                    )
                                    Spacer(Modifier.width(6.dp))
                                    Text(
                                        text = card.title,
                                        style = MaterialTheme.typography.bodySmall,
                                        fontWeight = FontWeight.SemiBold,
                                        color = TextPrimary,
                                    )
                                }
                                val assignee = card.assigneeId?.let { users[it]?.displayName() }
                                val meta = listOfNotNull(assignee, card.dueDate).joinToString(" · ")
                                if (meta.isNotEmpty()) {
                                    Text(meta, style = MaterialTheme.typography.labelSmall, color = TextSecondary)
                                }
                                if (card.labels.isNotEmpty()) {
                                    Text(
                                        text = card.labels.joinToString(", "),
                                        style = MaterialTheme.typography.labelSmall,
                                        color = BrandGreen,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun IncomingCallDialog(
    state: UiState,
    onAccept: () -> Unit,
    onDecline: () -> Unit,
) {
    val inc = state.incomingCall ?: return
    val title = state.chats.find { it.id == inc.chatId }?.title(state.users) ?: "Входящий звонок"
    AlertDialog(
        onDismissRequest = onDecline,
        title = { Text("Входящий звонок") },
        text = { Text(title) },
        confirmButton = {
            Button(
                onClick = onAccept,
                colors = ButtonDefaults.buttonColors(containerColor = BrandGreen),
            ) {
                Text("Ответить")
            }
        },
        dismissButton = {
            TextButton(onClick = onDecline) { Text("Отклонить", color = DangerRed) }
        },
    )
}
