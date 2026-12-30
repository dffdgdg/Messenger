package ru.vnutrset.android.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.CallEnd
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.MicOff
import androidx.compose.material.icons.filled.VolumeUp
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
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
import ru.vnutrset.android.data.PresentationKind

@Composable
fun CallScreen(
    state: UiState,
    onToggleMute: () -> Unit,
    onToggleSpeaker: () -> Unit,
    onLeave: () -> Unit,
    onEndForAll: () -> Unit,
) {
    val call = state.activeCall ?: return
    val chatTitle = state.chats.find { it.id == call.chatId }?.title(state.users) ?: "Звонок"
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(BgDark)
            .padding(16.dp),
    ) {
        Text(
            text = chatTitle,
            style = MaterialTheme.typography.titleLarge,
            fontWeight = FontWeight.Bold,
        )
        Text(
            text = "Участников: ${call.participantIds.size}",
            style = MaterialTheme.typography.bodySmall,
            color = TextSecondary,
        )
        Spacer(Modifier.height(12.dp))

        // Main stage: live Screen Share viewer with pinch-to-zoom, or presentation banner.
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .clip(RoundedCornerShape(16.dp))
                .background(Color.Black),
            contentAlignment = Alignment.Center,
        ) {
            val frame = state.screenFrame
            if (state.presentation?.kind is PresentationKind.Screen && frame != null) {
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
                val hint = when (val kind = state.presentation?.kind) {
                    PresentationKind.Screen -> "Ожидание кадров демонстрации экрана…"
                    PresentationKind.Whiteboard -> "На ПК сейчас открыта интерактивная доска"
                    is PresentationKind.Kanban -> "На ПК сейчас открыта канбан-доска отдела"
                    is PresentationKind.Timer -> "Общий таймер: ${kind.remainingSecs / 60}:${(kind.remainingSecs % 60).toString().padStart(2, '0')}"
                    is PresentationKind.Poker -> "Планирование (покер): ${kind.topic}"
                    is PresentationKind.Other -> "Активность: ${kind.raw}"
                    null -> "Голосовой звонок (ожидание трансляции экрана)"
                }
                Text(
                    text = hint,
                    style = MaterialTheme.typography.bodyMedium,
                    color = TextSecondary,
                    modifier = Modifier.padding(24.dp),
                )
            }
        }

        Spacer(Modifier.height(12.dp))
        LazyRow(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            items(call.participantIds, key = { it }) { uid ->
                val user = state.users[uid]
                val speaking = state.speakingUsers.contains(uid)
                val muted = call.mutedUserIds.contains(uid)
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(
                        modifier = Modifier
                            .size(48.dp)
                            .clip(CircleShape)
                            .background(if (speaking) BrandGreen else SurfaceAlt),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(user?.initials() ?: "#$uid", fontWeight = FontWeight.Bold)
                    }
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
                    tint = Color.White,
                )
            }
            IconButton(
                onClick = onToggleSpeaker,
                modifier = Modifier
                    .size(56.dp)
                    .clip(CircleShape)
                    .background(if (state.callSpeaker) BrandBlue else SurfaceAlt),
            ) {
                Icon(Icons.Default.VolumeUp, contentDescription = "Динамик", tint = Color.White)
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
