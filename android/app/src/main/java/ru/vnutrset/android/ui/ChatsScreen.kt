package ru.vnutrset.android.ui

import android.graphics.Bitmap
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.CallMade
import androidx.compose.material.icons.automirrored.filled.CallMissed
import androidx.compose.material.icons.automirrored.filled.CallReceived
import androidx.compose.material.icons.automirrored.filled.Chat
import androidx.compose.material.icons.automirrored.filled.Logout
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Archive
import androidx.compose.material.icons.filled.Bookmark
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.CreateNewFolder
import androidx.compose.material.icons.filled.Dashboard
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Download
import androidx.compose.material.icons.filled.MarkChatRead
import androidx.compose.material.icons.filled.MarkChatUnread
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.NotificationsOff
import androidx.compose.material.icons.filled.People
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Unarchive
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Checkbox
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.LaunchedEffect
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
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import ru.vnutrset.android.BuildConfig
import ru.vnutrset.android.data.CallHistoryItemDto
import ru.vnutrset.android.data.ChatDto
import ru.vnutrset.android.data.GlobalSearchHitDto
import ru.vnutrset.android.data.UserSummaryDto

private fun statusLabel(status: String): String = when (status) {
    "away" -> "Отошёл"
    "busy" -> "Занят"
    "do_not_disturb" -> "Не беспокоить"
    else -> "В сети"
}

private fun statusColor(status: String): Color = when (status) {
    "away" -> Color(0xFFF59E0B)
    "busy" -> DangerRed
    "do_not_disturb" -> Color(0xFFA855F7)
    else -> BrandGreen
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatsScreen(
    state: UiState,
    onOpenChat: (Long) -> Unit,
    onOpenDirectUser: (Long) -> Unit,
    onCreateGroup: (String, List<Long>) -> Unit,
    onCallChat: (Long) -> Unit,
    onGlobalSearch: (String) -> Unit,
    onSetStatus: (String) -> Unit,
    onRefresh: () -> Unit,
    onCheckUpdates: () -> Unit,
    onInstallUpdate: () -> Unit,
    onRequestImage: (String) -> Unit,
    onUploadMyAvatar: (Uri) -> Unit,
    onDeleteMyAvatar: () -> Unit,
    onSetTheme: (String) -> Unit,
    onRefreshCacheSize: () -> Unit,
    onClearCache: () -> Unit,
    onLoadSessions: () -> Unit,
    onRevokeSession: (String) -> Unit,
    onRevokeOtherSessions: () -> Unit,
    onToggleArchive: (Long) -> Unit,
    onToggleManualUnread: (Long) -> Unit,
    onToggleChatNotifications: (Long) -> Unit,
    onToggleChatInFolder: (Long, Long) -> Unit,
    onCreateFolder: (String) -> Unit,
    onDeleteFolder: (Long) -> Unit,
    onOpenSaved: () -> Unit,
    onFilterCallHistory: (String) -> Unit,
    onSelectDepartment: (Long) -> Unit,
    onCreateKanbanCard: (Long, String, String, String) -> Unit,
    onOpenKanbanCard: (Long, Long) -> Unit,
    onCloseKanbanCard: () -> Unit,
    onMoveKanbanCard: (Long, Long, String) -> Unit,
    onToggleKanbanChecklist: (Long, Long, Long, Boolean) -> Unit,
    onAddKanbanChecklist: (Long, Long, String) -> Unit,
    onAddKanbanComment: (Long, Long, String) -> Unit,
    onArchiveKanbanCard: (Long, Long) -> Unit,
    onDeleteKanbanCard: (Long, Long) -> Unit,
    onUpdateProfile: (String, String, String) -> Unit,
    onChangePassword: (String, String) -> Unit,
    onLogout: () -> Unit,
) {
    var tab by remember { mutableIntStateOf(0) }
    var query by remember { mutableStateOf("") }
    var chatFilter by remember { mutableStateOf("all") }
    var callFilter by remember { mutableStateOf("all") }
    var kanbanFilter by remember { mutableStateOf("all") }
    var statusDialogOpen by remember { mutableStateOf(false) }
    var editProfileOpen by remember { mutableStateOf(false) }
    var changePassOpen by remember { mutableStateOf(false) }
    var createCardOpen by remember { mutableStateOf(false) }
    var sessionsDialogOpen by remember { mutableStateOf(false) }
    var foldersDialogOpen by remember { mutableStateOf(false) }
    var menuChat by remember { mutableStateOf<ChatDto?>(null) }
    var createGroupOpen by remember { mutableStateOf(false) }
    val avatarPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) onUploadMyAvatar(uri)
    }

    val filteredChats = remember(
        state.chats,
        state.users,
        query,
        chatFilter,
        state.archivedChatIds,
        state.manualUnreadChatIds,
        state.folders,
    ) {
        val q = query.trim().lowercase()
        state.chats.filter { chat ->
            val matchesQuery = q.isEmpty() || chat.title(state.users).lowercase().contains(q)
            val isArchived = state.archivedChatIds.contains(chat.id)
            val matchesFilter = when {
                chatFilter == "all" -> !isArchived
                chatFilter == "unread" -> !isArchived && (chat.unreadCount > 0 || state.manualUnreadChatIds.contains(chat.id))
                chatFilter == "groups" -> chat.chatType == "group"
                chatFilter == "depts" -> chat.chatType == "department" || chat.chatType == "department_heads"
                chatFilter == "archive" -> isArchived
                chatFilter.startsWith("folder_") -> {
                    val fid = chatFilter.removePrefix("folder_").toLongOrNull()
                    val folder = state.folders.find { it.id == fid }
                    folder?.chatIds?.contains(chat.id) == true
                }
                else -> true
            }
            matchesQuery && matchesFilter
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
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.clickable { statusDialogOpen = true },
                    ) {
                        val me = state.currentUser
                        if (me != null) {
                            AvatarBadge(
                                initials = me.initials(),
                                online = state.wsConnected,
                                avatarUrl = me.avatarUrl,
                                imageCache = state.imageCache,
                                onRequestImage = onRequestImage,
                                size = 34.dp,
                            )
                            Spacer(Modifier.width(10.dp))
                        }
                        Column {
                            Text(
                                when (tab) {
                                    0 -> "Чаты"
                                    1 -> "Контакты"
                                    2 -> "Звонки"
                                    else -> "Отдел"
                                },
                                fontWeight = FontWeight.Bold,
                            )
                            Text(
                                text = if (state.wsConnected) {
                                    "${statusLabel(state.currentUser?.statusType ?: "online")} · v${BuildConfig.VERSION_NAME}"
                                } else {
                                    "Подключение… · v${BuildConfig.VERSION_NAME}"
                                },
                                style = MaterialTheme.typography.labelSmall,
                                color = if (state.wsConnected) statusColor(state.currentUser?.statusType ?: "online") else TextSecondary,
                            )
                        }
                    }
                },
                actions = {
                    IconButton(onClick = onOpenSaved) {
                        Icon(Icons.Default.Bookmark, contentDescription = "Избранное")
                    }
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
                NavigationBarItem(
                    selected = tab == 3,
                    onClick = { tab = 3 },
                    icon = { Icon(Icons.Default.Dashboard, contentDescription = null) },
                    label = { Text("Отдел") },
                )
            }
        },
        floatingActionButton = {
            if (tab == 0) {
                FloatingActionButton(
                    onClick = { createGroupOpen = true },
                    containerColor = BrandBlue,
                    contentColor = Color.White,
                ) {
                    Icon(Icons.Default.Add, contentDescription = "Создать группу")
                }
            } else if (tab == 3 && state.selectedDepartmentId != null) {
                FloatingActionButton(
                    onClick = { createCardOpen = true },
                    containerColor = BrandBlue,
                    contentColor = Color.White,
                ) {
                    Icon(Icons.Default.Add, contentDescription = "Новая задача")
                }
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
            state.protocolWarning?.let { warn ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(DangerRed.copy(alpha = 0.16f))
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = warn,
                        style = MaterialTheme.typography.bodySmall,
                        color = DangerRed,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }
            if (tab == 0 || tab == 1) {
                OutlinedTextField(
                    value = query,
                    onValueChange = {
                        query = it
                        if (tab == 0) onGlobalSearch(it)
                    },
                    leadingIcon = { Icon(Icons.Default.Search, contentDescription = null) },
                    placeholder = { Text(if (tab == 0) "Поиск чатов и сообщений…" else "Поиск сотрудника…") },
                    singleLine = true,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                )
            }
            if (tab == 0) {
                LazyRow(
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp)
                        .padding(bottom = 6.dp),
                ) {
                    val baseFilters = mutableListOf(
                        "all" to "Все",
                        "unread" to "Непроч.",
                        "groups" to "Группы",
                        "depts" to "Отделы",
                    )
                    if (state.archivedChatIds.isNotEmpty()) {
                        baseFilters += "archive" to "Архив"
                    }
                    state.folders.forEach { folder ->
                        baseFilters += "folder_${folder.id}" to folder.name
                    }
                    items(baseFilters, key = { it.first }) { (key, label) ->
                        FilterChip(
                            selected = chatFilter == key,
                            onClick = { chatFilter = key },
                            label = { Text(label) },
                        )
                    }
                    item("manage_folders") {
                        FilterChip(
                            selected = false,
                            onClick = { foldersDialogOpen = true },
                            label = { Text("Папки") },
                            leadingIcon = {
                                Icon(Icons.Default.CreateNewFolder, contentDescription = null, modifier = Modifier.size(16.dp))
                            },
                        )
                    }
                }
            }

            when (tab) {
                0 -> LazyColumn(modifier = Modifier.fillMaxSize()) {
                    items(filteredChats, key = { it.id }) { chat ->
                        ChatRow(
                            chat = chat,
                            state = state,
                            onRequestImage = onRequestImage,
                            onClick = { onOpenChat(chat.id) },
                            onLongClick = { menuChat = chat },
                        )
                    }
                    if (query.trim().length >= 2 && state.globalSearchResults.isNotEmpty()) {
                        item("gs_header") {
                            Text(
                                text = "СООБЩЕНИЯ",
                                style = MaterialTheme.typography.labelSmall,
                                color = TextSecondary,
                                fontWeight = FontWeight.Bold,
                                modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                            )
                        }
                        items(state.globalSearchResults, key = { "gs_${it.message.id}" }) { hit ->
                            GlobalHitRow(hit = hit, state = state, onClick = { onOpenChat(hit.chatId) })
                        }
                    }
                }
                1 -> LazyColumn(modifier = Modifier.fillMaxSize()) {
                    items(filteredUsers, key = { it.id }) { user ->
                        ContactRow(
                            user = user,
                            imageCache = state.imageCache,
                            onRequestImage = onRequestImage,
                            onClick = { onOpenDirectUser(user.id) },
                        )
                    }
                }
                2 -> {
                    Column(modifier = Modifier.fillMaxSize()) {
                        LazyRow(
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 16.dp, vertical = 6.dp),
                        ) {
                            items(
                                listOf("all" to "Все", "missed" to "Пропущенные", "incoming" to "Входящие", "outgoing" to "Исходящие"),
                                key = { it.first },
                            ) { (code, label) ->
                                FilterChip(
                                    selected = callFilter == code,
                                    onClick = {
                                        callFilter = code
                                        onFilterCallHistory(code)
                                    },
                                    label = { Text(label) },
                                )
                            }
                        }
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
                else -> {
                    Column(modifier = Modifier.fillMaxSize()) {
                        if (state.departments.size > 1) {
                            LazyRow(
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp, vertical = 6.dp),
                            ) {
                                items(state.departments, key = { it.id }) { d ->
                                    FilterChip(
                                        selected = state.selectedDepartmentId == d.id,
                                        onClick = { onSelectDepartment(d.id) },
                                        label = { Text(d.name) },
                                    )
                                }
                            }
                        }
                        if (state.selectedDepartmentId == null) {
                            Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                Text("Нет доступных отделов", color = TextSecondary)
                            }
                        } else {
                            LazyRow(
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 16.dp, vertical = 4.dp),
                            ) {
                                items(
                                    listOf("all" to "Все", "mine" to "Мои", "urgent" to "Срочные"),
                                    key = { it.first },
                                ) { (code, label) ->
                                    FilterChip(
                                        selected = kanbanFilter == code,
                                        onClick = { kanbanFilter = code },
                                        label = { Text(label) },
                                    )
                                }
                            }
                            val shownCards = remember(state.deptKanbanCards, kanbanFilter, state.currentUser?.id) {
                                when (kanbanFilter) {
                                    "mine" -> state.deptKanbanCards.filter { it.assigneeId == state.currentUser?.id }
                                    "urgent" -> state.deptKanbanCards.filter { it.priority == "urgent" || it.priority == "high" }
                                    else -> state.deptKanbanCards
                                }
                            }
                            KanbanStage(
                                cards = shownCards,
                                users = state.users,
                                onOpenCard = onOpenKanbanCard,
                            )
                        }
                    }
                }
            }
        }
    }

    if (createGroupOpen) {
        var groupName by remember { mutableStateOf("") }
        var selectedIds by remember { mutableStateOf(setOf<Long>()) }
        val candidates = remember(state.users, state.currentUser) {
            state.users.values
                .filter { !it.isBanned && it.id != state.currentUser?.id }
                .sortedBy { it.displayName() }
        }
        AlertDialog(
            onDismissRequest = { createGroupOpen = false },
            title = { Text("Новая группа") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = groupName,
                        onValueChange = { groupName = it },
                        label = { Text("Название группы") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Text(
                        text = "Участники (${selectedIds.size})",
                        style = MaterialTheme.typography.labelSmall,
                        color = TextSecondary,
                    )
                    LazyColumn(modifier = Modifier.size(width = 320.dp, height = 210.dp)) {
                        items(candidates, key = { it.id }) { u ->
                            val checked = selectedIds.contains(u.id)
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .clickable {
                                        selectedIds = if (checked) selectedIds - u.id else selectedIds + u.id
                                    }
                                    .padding(vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Checkbox(
                                    checked = checked,
                                    onCheckedChange = {
                                        selectedIds = if (checked) selectedIds - u.id else selectedIds + u.id
                                    },
                                )
                                Text(u.displayName(), maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                        }
                    }
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        onCreateGroup(groupName, selectedIds.toList())
                        createGroupOpen = false
                    },
                    enabled = groupName.isNotBlank() && selectedIds.isNotEmpty(),
                ) {
                    Text("Создать")
                }
            },
            dismissButton = {
                TextButton(onClick = { createGroupOpen = false }) { Text("Отмена") }
            },
        )
    }

    menuChat?.let { target ->
        val archived = state.archivedChatIds.contains(target.id)
        val manualUnread = state.manualUnreadChatIds.contains(target.id)
        val targetTitle = target.title(state.users)
        ModalBottomSheet(onDismissRequest = { menuChat = null }) {
            Column(modifier = Modifier.padding(bottom = 24.dp)) {
                Text(
                    text = targetTitle,
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                )
                ListItem(
                    headlineContent = { Text(if (archived) "Убрать из архива" else "В архив") },
                    leadingContent = {
                        Icon(if (archived) Icons.Default.Unarchive else Icons.Default.Archive, contentDescription = null)
                    },
                    modifier = Modifier.clickable {
                        onToggleArchive(target.id)
                        menuChat = null
                    },
                )
                ListItem(
                    headlineContent = { Text(if (manualUnread) "Снять отметку непрочитанного" else "Пометить непрочитанным") },
                    leadingContent = {
                        Icon(
                            if (manualUnread) Icons.Default.MarkChatRead else Icons.Default.MarkChatUnread,
                            contentDescription = null,
                        )
                    },
                    modifier = Modifier.clickable {
                        onToggleManualUnread(target.id)
                        menuChat = null
                    },
                )
                ListItem(
                    headlineContent = { Text(if (target.notificationsEnabled) "Выключить звук" else "Включить звук") },
                    leadingContent = {
                        Icon(
                            if (target.notificationsEnabled) Icons.Default.NotificationsOff else Icons.Default.Notifications,
                            contentDescription = null,
                        )
                    },
                    modifier = Modifier.clickable {
                        onToggleChatNotifications(target.id)
                        menuChat = null
                    },
                )
                if (state.folders.isNotEmpty()) {
                    Text(
                        text = "ПАПКИ",
                        style = MaterialTheme.typography.labelSmall,
                        color = TextSecondary,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp),
                    )
                    state.folders.forEach { f ->
                        val inFolder = f.chatIds.contains(target.id)
                        ListItem(
                            headlineContent = { Text(f.name) },
                            trailingContent = {
                                Checkbox(
                                    checked = inFolder,
                                    onCheckedChange = { onToggleChatInFolder(target.id, f.id) },
                                )
                            },
                            modifier = Modifier.clickable { onToggleChatInFolder(target.id, f.id) },
                        )
                    }
                }
            }
        }
    }

    if (foldersDialogOpen) {
        var newFolderName by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { foldersDialogOpen = false },
            title = { Text("Папки чатов") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        OutlinedTextField(
                            value = newFolderName,
                            onValueChange = { newFolderName = it },
                            label = { Text("Новая папка") },
                            singleLine = true,
                            modifier = Modifier.weight(1f),
                        )
                        IconButton(
                            onClick = {
                                onCreateFolder(newFolderName)
                                newFolderName = ""
                            },
                            enabled = newFolderName.isNotBlank(),
                        ) {
                            Icon(Icons.Default.Add, contentDescription = "Добавить", tint = BrandBlue)
                        }
                    }
                    if (state.folders.isEmpty()) {
                        Text("Папок пока нет", color = TextSecondary, style = MaterialTheme.typography.bodySmall)
                    } else {
                        LazyColumn(modifier = Modifier.heightIn(max = 220.dp)) {
                            items(state.folders, key = { it.id }) { f ->
                                ListItem(
                                    headlineContent = { Text(f.name) },
                                    supportingContent = { Text("Чатов: ${f.chatIds.size}") },
                                    trailingContent = {
                                        IconButton(
                                            onClick = {
                                                if (chatFilter == "folder_${f.id}") chatFilter = "all"
                                                onDeleteFolder(f.id)
                                            },
                                        ) {
                                            Icon(Icons.Default.Delete, contentDescription = "Удалить", tint = DangerRed)
                                        }
                                    },
                                )
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { foldersDialogOpen = false }) { Text("Готово") }
            },
        )
    }

    if (statusDialogOpen) {
        LaunchedEffect(Unit) { onRefreshCacheSize() }
        val me = state.currentUser
        val cacheLabel = if (state.cacheSizeBytes >= 1024L * 1024L) {
            "%.1f МБ".format(state.cacheSizeBytes / (1024.0 * 1024.0))
        } else {
            "${state.cacheSizeBytes / 1024L} КБ"
        }
        val options = listOf("online", "away", "busy", "do_not_disturb")
        AlertDialog(
            onDismissRequest = { statusDialogOpen = false },
            title = { Text("Профиль и статус") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (me != null) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            AvatarBadge(
                                initials = me.initials(),
                                online = state.wsConnected,
                                avatarUrl = me.avatarUrl,
                                imageCache = state.imageCache,
                                onRequestImage = onRequestImage,
                                size = 56.dp,
                            )
                            Column {
                                Text(me.displayName(), fontWeight = FontWeight.Bold)
                                Text("@${me.username}", style = MaterialTheme.typography.bodySmall, color = TextSecondary)
                            }
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            OutlinedButton(onClick = { avatarPicker.launch(arrayOf("image/*")) }) {
                                Text("Сменить фото")
                            }
                            if (me.avatarUrl != null) {
                                TextButton(onClick = onDeleteMyAvatar) {
                                    Text("Удалить", color = DangerRed)
                                }
                            }
                        }
                    }
                    Text("Тема", style = MaterialTheme.typography.labelSmall, color = TextSecondary)
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        listOf("dark" to "Тёмная", "light" to "Светлая", "system" to "Система").forEach { (code, label) ->
                            FilterChip(
                                selected = state.themeMode == code,
                                onClick = { onSetTheme(code) },
                                label = { Text(label) },
                            )
                        }
                    }
                    Column {
                        for (code in options) {
                            ListItem(
                                headlineContent = { Text(statusLabel(code)) },
                                leadingContent = {
                                    Box(
                                        modifier = Modifier
                                            .size(12.dp)
                                            .clip(CircleShape)
                                            .background(statusColor(code)),
                                    )
                                },
                                modifier = Modifier.clickable {
                                    onSetStatus(code)
                                    statusDialogOpen = false
                                },
                            )
                        }
                    }
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = "Кэш: $cacheLabel",
                            style = MaterialTheme.typography.bodySmall,
                            color = TextSecondary,
                            modifier = Modifier.weight(1f),
                        )
                        TextButton(onClick = onClearCache) {
                            Text("Очистить")
                        }
                    }
                    OutlinedButton(
                        onClick = {
                            sessionsDialogOpen = true
                            onLoadSessions()
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text("Активные сессии")
                    }
                    Row(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        OutlinedButton(
                            onClick = { editProfileOpen = true },
                            modifier = Modifier.weight(1f),
                        ) { Text("ФИО") }
                        OutlinedButton(
                            onClick = { changePassOpen = true },
                            modifier = Modifier.weight(1f),
                        ) { Text("Пароль") }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { statusDialogOpen = false }) { Text("Закрыть") }
            },
        )
    }

    if (editProfileOpen) {
        val me = state.currentUser
        var surname by remember { mutableStateOf(me?.surname.orEmpty()) }
        var firstName by remember { mutableStateOf(me?.name.orEmpty()) }
        var midname by remember { mutableStateOf(me?.midname.orEmpty()) }
        AlertDialog(
            onDismissRequest = { editProfileOpen = false },
            title = { Text("Изменить ФИО") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(value = surname, onValueChange = { surname = it }, label = { Text("Фамилия") }, singleLine = true)
                    OutlinedTextField(value = firstName, onValueChange = { firstName = it }, label = { Text("Имя") }, singleLine = true)
                    OutlinedTextField(value = midname, onValueChange = { midname = it }, label = { Text("Отчество") }, singleLine = true)
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        onUpdateProfile(surname, firstName, midname)
                        editProfileOpen = false
                    },
                ) { Text("Сохранить") }
            },
            dismissButton = { TextButton(onClick = { editProfileOpen = false }) { Text("Отмена") } },
        )
    }

    if (changePassOpen) {
        var curPass by remember { mutableStateOf("") }
        var newPass by remember { mutableStateOf("") }
        AlertDialog(
            onDismissRequest = { changePassOpen = false },
            title = { Text("Сменить пароль") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = curPass,
                        onValueChange = { curPass = it },
                        label = { Text("Текущий пароль") },
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                    )
                    OutlinedTextField(
                        value = newPass,
                        onValueChange = { newPass = it },
                        label = { Text("Новый пароль (от 6 симв.)") },
                        singleLine = true,
                        visualTransformation = PasswordVisualTransformation(),
                    )
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        onChangePassword(curPass, newPass)
                        changePassOpen = false
                    },
                    enabled = curPass.isNotBlank() && newPass.length >= 6,
                ) { Text("Изменить") }
            },
            dismissButton = { TextButton(onClick = { changePassOpen = false }) { Text("Отмена") } },
        )
    }

    if (createCardOpen && state.selectedDepartmentId != null) {
        var cardTitle by remember { mutableStateOf("") }
        var cardDesc by remember { mutableStateOf("") }
        var prio by remember { mutableStateOf("medium") }
        AlertDialog(
            onDismissRequest = { createCardOpen = false },
            title = { Text("Новая задача") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(value = cardTitle, onValueChange = { cardTitle = it }, label = { Text("Заголовок") }, singleLine = true)
                    OutlinedTextField(value = cardDesc, onValueChange = { cardDesc = it }, label = { Text("Описание") }, maxLines = 4)
                    LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        items(
                            listOf("low" to "Низк.", "medium" to "Сред.", "high" to "Выс.", "urgent" to "Срочно"),
                            key = { it.first },
                        ) { (code, label) ->
                            FilterChip(selected = prio == code, onClick = { prio = code }, label = { Text(label) })
                        }
                    }
                }
            },
            confirmButton = {
                Button(
                    onClick = {
                        onCreateKanbanCard(state.selectedDepartmentId, cardTitle, cardDesc, prio)
                        createCardOpen = false
                    },
                    enabled = cardTitle.isNotBlank(),
                ) { Text("Создать") }
            },
            dismissButton = { TextButton(onClick = { createCardOpen = false }) { Text("Отмена") } },
        )
    }

    if (tab == 3) {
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
    }

    if (sessionsDialogOpen) {
        AlertDialog(
            onDismissRequest = { sessionsDialogOpen = false },
            title = { Text("Активные сессии") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (state.activeSessions.isEmpty()) {
                        Text("Сессии загружаются…", color = TextSecondary)
                    } else {
                        LazyColumn(modifier = Modifier.heightIn(max = 260.dp)) {
                            items(state.activeSessions, key = { it.familyId }) { sess ->
                                val lastSeen = sess.lastActiveAt.replace("T", " ").take(16)
                                ListItem(
                                    headlineContent = {
                                        Text(
                                            text = if (sess.isCurrent) "Это устройство" else "Устройство #${sess.familyId.take(6)}",
                                            fontWeight = if (sess.isCurrent) FontWeight.Bold else FontWeight.Normal,
                                            color = if (sess.isCurrent) BrandGreen else TextPrimary,
                                        )
                                    },
                                    supportingContent = { Text("Активность: $lastSeen") },
                                    trailingContent = {
                                        if (!sess.isCurrent) {
                                            IconButton(onClick = { onRevokeSession(sess.familyId) }) {
                                                Icon(Icons.Default.Delete, contentDescription = "Отозвать", tint = DangerRed)
                                            }
                                        }
                                    },
                                )
                            }
                        }
                        if (state.activeSessions.size > 1) {
                            Button(
                                onClick = onRevokeOtherSessions,
                                modifier = Modifier.fillMaxWidth(),
                            ) {
                                Text("Завершить остальные")
                            }
                        }
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = { sessionsDialogOpen = false }) { Text("Закрыть") }
            },
        )
    }
}

@Composable
private fun GlobalHitRow(
    hit: GlobalSearchHitDto,
    state: UiState,
    onClick: () -> Unit,
) {
    val chatTitle = state.chats.find { it.id == hit.chatId }?.title(state.users) ?: "Чат #${hit.chatId}"
    val sender = hit.message.senderId?.let { state.users[it]?.displayName() } ?: "Система"
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 8.dp),
    ) {
        Text(
            text = "$chatTitle · $sender",
            style = MaterialTheme.typography.labelSmall,
            color = BrandBlue,
            fontWeight = FontWeight.SemiBold,
        )
        Text(
            text = hit.message.content ?: "Вложение",
            style = MaterialTheme.typography.bodySmall,
            color = TextPrimary,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun ChatRow(
    chat: ChatDto,
    state: UiState,
    onRequestImage: (String) -> Unit,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
) {
    val title = chat.title(state.users)
    val peer = chat.peerUserId?.let { state.users[it] }
    val peerOnline = peer?.isOnline ?: false
    val avatarUrl = chat.avatarUrl ?: peer?.avatarUrl
    val draft = state.draftsByChat[chat.id]
    val preview = when {
        !draft.isNullOrBlank() -> "Черновик: ${draft.replace('\n', ' ')}"
        chat.lastMessage == null -> "Нет сообщений"
        chat.lastMessage.isDeleted -> "Сообщение удалено"
        !chat.lastMessage.content.isNullOrBlank() -> chat.lastMessage.content
        else -> "Вложение"
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .combinedClickable(
                onClick = onClick,
                onLongClick = onLongClick,
            )
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AvatarBadge(
            initials = title.take(2).uppercase(),
            online = peerOnline,
            avatarUrl = avatarUrl,
            imageCache = state.imageCache,
            onRequestImage = onRequestImage,
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = title,
                    fontWeight = FontWeight.SemiBold,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (!chat.notificationsEnabled) {
                    Spacer(Modifier.width(4.dp))
                    Icon(
                        Icons.Default.NotificationsOff,
                        contentDescription = "Без звука",
                        tint = TextSecondary,
                        modifier = Modifier.size(14.dp),
                    )
                }
            }
            Text(
                text = preview,
                style = MaterialTheme.typography.bodySmall,
                color = if (!draft.isNullOrBlank()) DangerRed else TextSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        val manualUnread = state.manualUnreadChatIds.contains(chat.id)
        if (chat.unreadCount > 0 || manualUnread) {
            Box(
                modifier = Modifier
                    .clip(RoundedCornerShape(999.dp))
                    .background(BrandBlue)
                    .padding(horizontal = 8.dp, vertical = 3.dp),
            ) {
                Text(
                    text = when {
                        chat.unreadCount > 99 -> "99+"
                        chat.unreadCount > 0 -> chat.unreadCount.toString()
                        else -> "•"
                    },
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
    imageCache: Map<String, Bitmap>,
    onRequestImage: (String) -> Unit,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AvatarBadge(
            initials = user.initials(),
            online = user.isOnline,
            avatarUrl = user.avatarUrl,
            imageCache = imageCache,
            onRequestImage = onRequestImage,
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(user.displayName(), fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                text = "@${user.username} · " + if (user.isOnline) statusLabel(user.statusType) else "Не в сети",
                style = MaterialTheme.typography.bodySmall,
                color = if (user.isOnline) statusColor(user.statusType) else TextSecondary,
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
fun AvatarBadge(
    initials: String,
    online: Boolean = false,
    avatarUrl: String? = null,
    imageCache: Map<String, Bitmap> = emptyMap(),
    onRequestImage: ((String) -> Unit)? = null,
    size: Dp = 46.dp,
    borderColor: Color? = null,
) {
    val bmp = avatarUrl?.let { imageCache[it] }
    if (avatarUrl != null && bmp == null && onRequestImage != null) {
        LaunchedEffect(avatarUrl) { onRequestImage(avatarUrl) }
    }
    Box(modifier = Modifier.size(size)) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .clip(CircleShape)
                .background(SurfaceAlt)
                .then(
                    if (borderColor != null) Modifier.border(2.dp, borderColor, CircleShape) else Modifier,
                ),
            contentAlignment = Alignment.Center,
        ) {
            if (bmp != null) {
                Image(
                    bitmap = bmp.asImageBitmap(),
                    contentDescription = initials,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxSize(),
                )
            } else {
                Text(
                    text = initials,
                    fontWeight = FontWeight.Bold,
                    color = TextPrimary,
                    style = if (size <= 32.dp) MaterialTheme.typography.labelSmall else MaterialTheme.typography.bodyMedium,
                )
            }
        }
        if (online) {
            val dotSize = (size * 0.26f).coerceAtLeast(8.dp)
            Box(
                modifier = Modifier
                    .size(dotSize)
                    .align(Alignment.BottomEnd)
                    .clip(CircleShape)
                    .background(BrandGreen)
                    .border(1.5.dp, BgDark, CircleShape),
            )
        }
    }
}
