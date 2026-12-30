package ru.vnutrset.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.CallMade
import androidx.compose.material.icons.automirrored.filled.CallMissed
import androidx.compose.material.icons.automirrored.filled.CallReceived
import androidx.compose.material.icons.automirrored.filled.Chat
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.People
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import ru.vnutrset.android.BuildConfig
import ru.vnutrset.android.data.CallHistoryItemDto
import ru.vnutrset.android.data.ChatDto
import ru.vnutrset.android.data.UserSummaryDto

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatsScreen(
    state: UiState,
    onOpenChat: (Long) -> Unit,
    onOpenDirectUser: (Long) -> Unit,
    onCallChat: (Long) -> Unit,
    onRefresh: () -> Unit,
    onCheckUpdates: () -> Unit,
    onInstallUpdate: () -> Unit,
    onLogout: () -> Unit,
) {
    var tab by remember { mutableIntStateOf(0) }
    var query by remember { mutableStateOf("") }

    val filteredChats = remember(state.chats, state.users, query) {
        val q = query.trim().lowercase()
        if (q.isEmpty()) {
            state.chats
        } else {
            state.chats.filter { it.title(state.users).lowercase().contains(q) }
        }
    }
    val filteredUsers = remember(state.users, state.currentUser, query) {
        val q = query.trim().lowercase()
        state.users.values
            .filter { !it.isBanned && it.id != state.currentUser?.id }
            .filter {
                q.isEmpty() ||
                    it.displayName().lowercase().contains(q) ||
                    it.username.lowercase().contains(q)
            }
            .sortedBy { it.displayName() }
    }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(
                            when (tab) {
                                0 -> "Чаты"
                                1 -> "Контакты"
                                else -> "Звонки"
                            },
                            fontWeight = FontWeight.Bold,
                        )
                        Text(
                            text = if (state.wsConnected) {
                                "В сети · v${BuildConfig.VERSION_NAME}"
                            } else {
                                "Подключение… · v${BuildConfig.VERSION_NAME}"
                            },
                            style = MaterialTheme.typography.labelSmall,
                            color = if (state.wsConnected) BrandGreen else TextSecondary,
                        )
                    }
                },
                actions = {
                    IconButton(onClick = onCheckUpdates) {
                        Icon(
                            Icons.Default.Download,
                            contentDescription = "Проверить обновления",
                            tint = if (state.availableUpdate != null) BrandGreen else TextPrimary,
                        )
                    }
                    IconButton(onClick = onRefresh) {
                        Icon(Icons.Default.Refresh, contentDescription = "Обновить")
                    }
                    IconButton(onClick = onLogout) {
                        Icon(Icons.AutoMirrored.Filled.Logout, contentDescription = "Выйти")
                    }
                },
            )
        },
        bottomBar = {
            NavigationBar {
                NavigationBarItem(
                    selected = tab == 0,
                    onClick = { tab = 0 },
                    icon = { Icon(Icons.AutoMirrored.Filled.Chat, contentDescription = null) },
                    label = { Text("Чаты") },
                )
                NavigationBarItem(
                    selected = tab == 1,
                    onClick = { tab = 1 },
                    icon = { Icon(Icons.Default.People, contentDescription = null) },
                    label = { Text("Контакты") },
                )
                NavigationBarItem(
                    selected = tab == 2,
                    onClick = { tab = 2 },
                    icon = { Icon(Icons.Default.Call, contentDescription = null) },
                    label = { Text("Звонки") },
                )
            }
        },
    ) { padding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(padding),
        ) {
            state.availableUpdate?.let { upd ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(BrandGreen.copy(alpha = 0.16f))
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "Доступна версия v${upd.versionName}",
                        style = MaterialTheme.typography.bodySmall,
                        color = BrandGreen,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier.weight(1f),
                    )
                    Button(
                        onClick = onInstallUpdate,
                        enabled = !state.updatingApp,
                    ) {
                        Text(if (state.updatingApp) "Загрузка…" else "Обновить")
                    }
                }
            }
            if (tab != 2) {
                OutlinedTextField(
                    value = query,
                    onValueChange = { query = it },
                    leadingIcon = { Icon(Icons.Default.Search, contentDescription = null) },
                    placeholder = { Text(if (tab == 0) "Поиск чата…" else "Поиск сотрудника…") },
                    singleLine = true,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                )
            }

            when (tab) {
                0 -> LazyColumn(modifier = Modifier.fillMaxSize()) {
                    items(filteredChats, key = { it.id }) { chat ->
                        ChatRow(chat = chat, state = state, onClick = { onOpenChat(chat.id) })
                    }
                }
                1 -> LazyColumn(modifier = Modifier.fillMaxSize()) {
                    items(filteredUsers, key = { it.id }) { user ->
                        ContactRow(user = user, onClick = { onOpenDirectUser(user.id) })
                    }
                }
                else -> {
                    if (state.callHistory.isEmpty()) {
                        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            Text("История звонков пуста", color = TextSecondary)
                        }
                    } else {
                        LazyColumn(modifier = Modifier.fillMaxSize()) {
                            items(state.callHistory, key = { it.callId }) { item ->
                                CallHistoryRow(
                                    item = item,
                                    state = state,
                                    onRedial = { onCallChat(item.chatId) },
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ChatRow(
    chat: ChatDto,
    state: UiState,
    onClick: () -> Unit,
) {
    val title = chat.title(state.users)
    val peerOnline = chat.peerUserId?.let { state.users[it]?.isOnline } ?: false
    val preview = when {
        chat.lastMessage == null -> "Нет сообщений"
        chat.lastMessage.isDeleted -> "Сообщение удалено"
        !chat.lastMessage.content.isNullOrBlank() -> chat.lastMessage.content
        else -> "Вложение"
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AvatarBadge(initials = title.take(2).uppercase(), online = peerOnline)
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(
                text = title,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = preview,
                style = MaterialTheme.typography.bodySmall,
                color = TextSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (chat.unreadCount > 0) {
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(BrandBlue)
                    .padding(horizontal = 8.dp, vertical = 3.dp),
            ) {
                Text(
                    text = if (chat.unreadCount > 99) "99+" else chat.unreadCount.toString(),
                    style = MaterialTheme.typography.labelSmall,
                    color = Color.White,
                    fontWeight = FontWeight.Bold,
                )
            }
        }
    }
}

@Composable
private fun ContactRow(
    user: UserSummaryDto,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AvatarBadge(initials = user.initials(), online = user.isOnline)
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(user.displayName(), fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                text = "@${user.username} · " + if (user.isOnline) "В сети" else "Не в сети",
                style = MaterialTheme.typography.bodySmall,
                color = if (user.isOnline) BrandGreen else TextSecondary,
            )
        }
    }
}

@Composable
private fun CallHistoryRow(
    item: CallHistoryItemDto,
    state: UiState,
    onRedial: () -> Unit,
) {
    val title = state.chats.find { it.id == item.chatId }?.title(state.users) ?: "Чат #${item.chatId}"
    val (dirIcon, dirColor, dirText) = when (item.direction) {
        "missed" -> Triple(Icons.AutoMirrored.Filled.CallMissed, DangerRed, "Пропущенный")
        "incoming" -> Triple(Icons.AutoMirrored.Filled.CallReceived, BrandGreen, "Входящий")
        else -> Triple(Icons.AutoMirrored.Filled.CallMade, BrandBlue, "Исходящий")
    }
    val whenStr = item.startedAt.replace("T", " ").take(16)
    val durStr = if (item.durationSeconds > 0) {
        " · ${item.durationSeconds / 60}:${(item.durationSeconds % 60).toString().padStart(2, '0')}"
    } else {
        ""
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onRedial)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(dirIcon, contentDescription = null, tint = dirColor, modifier = Modifier.size(22.dp))
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                text = "$dirText$durStr · $whenStr",
                style = MaterialTheme.typography.bodySmall,
                color = if (item.direction == "missed") DangerRed else TextSecondary,
            )
        }
        IconButton(onClick = onRedial) {
            Icon(
                Icons.Default.Call,
                contentDescription = "Перезвонить",
                tint = if (item.isActive) BrandGreen else BrandBlue,
            )
        }
    }
}

@Composable
private fun AvatarBadge(initials: String, online: Boolean) {
    Box(modifier = Modifier.size(46.dp)) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .clip(CircleShape)
                .background(SurfaceAlt),
            contentAlignment = Alignment.Center,
        ) {
            Text(initials, fontWeight = FontWeight.Bold, color = TextPrimary)
        }
        if (online) {
            Box(
                modifier = Modifier
                    .size(12.dp)
                    .align(Alignment.BottomEnd)
                    .clip(CircleShape)
                    .background(BrandGreen),
            )
        }
    }
}
