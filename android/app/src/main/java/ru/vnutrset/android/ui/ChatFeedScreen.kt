package ru.vnutrset.android.ui

import android.graphics.Bitmap
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.AttachFile
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import ru.vnutrset.android.data.MessageDto
import ru.vnutrset.android.data.MessageFileDto

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatFeedScreen(
    state: UiState,
    chatId: Long,
    onBack: () -> Unit,
    onLoadOlder: () -> Unit,
    onSend: (String, Long?) -> Unit,
    onToggleReaction: (Long, String) -> Unit,
    onRequestImage: (String) -> Unit,
    onAttachDocument: (Uri) -> Unit,
    onRemovePendingUpload: (String) -> Unit,
    onOpenFile: (MessageFileDto) -> Unit,
    onToggleVoicePlay: (Long, String, Int) -> Unit,
    onCycleVoiceSpeed: () -> Unit,
    onStartVoiceRecord: () -> Unit,
    onStopAndSendVoice: (Long?) -> Unit,
    onCancelVoiceRecord: () -> Unit,
    onStartOrJoinCall: () -> Unit,
) {
    val chat = state.chats.find { it.id == chatId }
    val title = chat?.title(state.users) ?: "Чат #$chatId"
    val messages = state.messagesByChat[chatId].orEmpty()
    val pendingUploads = state.pendingUploadsByChat[chatId].orEmpty()
    val hasOlder = state.hasOlderByChat[chatId] ?: false
    val listState = rememberLazyListState()
    var draft by remember(chatId) { mutableStateOf("") }
    var replyTo by remember(chatId) { mutableStateOf<MessageDto?>(null) }
    var lightboxBmp by remember { mutableStateOf<Bitmap?>(null) }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) onAttachDocument(uri)
    }

    LaunchedEffect(messages.size) {
        if (messages.isNotEmpty()) {
            listState.animateScrollToItem(messages.lastIndex)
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
                title = { Text(title, fontWeight = FontWeight.SemiBold) },
                actions = {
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
                replyTo?.let { r ->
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
                        OutlinedTextField(
                            value = draft,
                            onValueChange = { draft = it },
                            placeholder = { Text("Сообщение…") },
                            maxLines = 4,
                            modifier = Modifier.weight(1f),
                        )
                        Spacer(Modifier.width(4.dp))
                        if (draft.isNotBlank() || pendingUploads.isNotEmpty()) {
                            IconButton(
                                onClick = {
                                    onSend(draft, replyTo?.id)
                                    draft = ""
                                    replyTo = null
                                },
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
                items(messages, key = { it.id }) { msg ->
                    val isMine = msg.senderId == state.currentUser?.id
                    MessageBubble(
                        msg = msg,
                        isMine = isMine,
                        state = state,
                        onReply = { replyTo = msg },
                        onToggleReaction = { emoji -> onToggleReaction(msg.id, emoji) },
                        onRequestImage = onRequestImage,
                        onOpenLightbox = { lightboxBmp = it },
                        onOpenFile = onOpenFile,
                        onToggleVoicePlay = onToggleVoicePlay,
                        onCycleVoiceSpeed = onCycleVoiceSpeed,
                    )
                }
                item(key = "bottom_pad") { Spacer(Modifier.height(8.dp)) }
            }
        }
    }

    lightboxBmp?.let { bmp ->
        ZoomImageDialog(bitmap = bmp, onDismiss = { lightboxBmp = null })
    }
}

@Composable
private fun MessageBubble(
    msg: MessageDto,
    isMine: Boolean,
    state: UiState,
    onReply: () -> Unit,
    onToggleReaction: (String) -> Unit,
    onRequestImage: (String) -> Unit,
    onOpenLightbox: (Bitmap) -> Unit,
    onOpenFile: (MessageFileDto) -> Unit,
    onToggleVoicePlay: (Long, String, Int) -> Unit,
    onCycleVoiceSpeed: () -> Unit,
) {
    val senderName = msg.senderId?.let { state.users[it]?.displayName() } ?: "Система"
    val bg = if (isMine) BrandBlue else SurfaceAlt
    val align = if (isMine) Alignment.End else Alignment.Start

    Column(
        modifier = Modifier.fillMaxWidth(),
        horizontalAlignment = align,
    ) {
        Surface(
            color = bg,
            shape = RoundedCornerShape(14.dp),
            modifier = Modifier
                .widthIn(max = 310.dp)
                .clickable(onClick = onReply),
        ) {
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
                            .background(Color.Black.copy(alpha = 0.18f))
                            .padding(horizontal = 8.dp, vertical = 4.dp),
                    ) {
                        Text(
                            text = r.content?.take(64) ?: "Вложение",
                            style = MaterialTheme.typography.labelSmall,
                            color = Color.White.copy(alpha = 0.85f),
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
                                .background(Color.Black.copy(alpha = 0.18f))
                                .clickable { onOpenFile(f) }
                                .padding(horizontal = 8.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = "📎 ${f.fileName}",
                                style = MaterialTheme.typography.bodySmall,
                                color = Color.White,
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
                                .background(Color.White.copy(alpha = 0.22f)),
                        ) {
                            Icon(
                                if (isThis && vp.playing) Icons.Default.Pause else Icons.Default.PlayArrow,
                                contentDescription = "Воспроизвести",
                                tint = Color.White,
                            )
                        }
                        Spacer(Modifier.width(8.dp))
                        Column(modifier = Modifier.weight(1f)) {
                            LinearProgressIndicator(
                                progress = { progress },
                                modifier = Modifier.fillMaxWidth(),
                                color = Color.White,
                                trackColor = Color.White.copy(alpha = 0.3f),
                            )
                            Spacer(Modifier.height(2.dp))
                            val durSec = v.durationMs / 1000
                            Text(
                                text = "${durSec / 60}:${(durSec % 60).toString().padStart(2, '0')}",
                                style = MaterialTheme.typography.labelSmall,
                                color = Color.White.copy(alpha = 0.85f),
                            )
                        }
                        Spacer(Modifier.width(6.dp))
                        TextButton(onClick = onCycleVoiceSpeed) {
                            val sp = if (vp.speed == 1f) "1×" else if (vp.speed == 1.5f) "1.5×" else "2×"
                            Text(sp, color = Color.White, style = MaterialTheme.typography.labelSmall)
                        }
                    }
                }
                if (msg.isDeleted) {
                    Text("Сообщение удалено", style = MaterialTheme.typography.bodySmall, color = TextSecondary)
                } else if (!msg.content.isNullOrBlank()) {
                    Text(
                        text = msg.content,
                        style = MaterialTheme.typography.bodyMedium,
                        color = Color.White,
                    )
                }
                val time = msg.createdAt.substringAfter("T").take(5)
                if (time.isNotEmpty()) {
                    Text(
                        text = time + if (msg.editedAt != null) " · ред." else "",
                        style = MaterialTheme.typography.labelSmall,
                        color = Color.White.copy(alpha = 0.72f),
                        modifier = Modifier.align(Alignment.End),
                    )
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
