package ru.vnutrset.android.media

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.RemoteInput
import ru.vnutrset.android.MainActivity

/**
 * Keeps the app alive in local Wi-Fi corporate networks without FCM (and preserves
 * call audio when the screen is locked).
 */
class MessengerService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        ensureChannels(this)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val text = intent?.getStringExtra(EXTRA_STATUS) ?: "Подключено к локальной сети"
        val inCall = intent?.getBooleanExtra(EXTRA_IN_CALL, false) ?: false
        val notif = buildForegroundNotification(text, inCall)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val type = if (inCall && Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC or
                    ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
            } else {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            }
            startForeground(FG_NOTIF_ID, notif, type)
        } else {
            startForeground(FG_NOTIF_ID, notif)
        }
        return START_STICKY
    }

    private fun buildForegroundNotification(text: String, inCall: Boolean): Notification {
        val openIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        return NotificationCompat.Builder(this, CHANNEL_STATUS)
            .setSmallIcon(android.R.drawable.stat_notify_chat)
            .setContentTitle(if (inCall) "ВнутрьСеть · Активный звонок" else "ВнутрьСеть")
            .setContentText(text)
            .setContentIntent(openIntent)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .build()
    }

    companion object {
        const val CHANNEL_STATUS = "vnutrset_status"
        const val CHANNEL_MESSAGES = "vnutrset_messages"
        const val CHANNEL_CALLS = "vnutrset_calls"
        const val KEY_QUICK_REPLY = "vnutrset_quick_reply"
        const val EXTRA_CHAT_ID = "chat_id"
        private const val GROUP_MESSAGES = "vnutrset_messages_group"
        private const val FG_NOTIF_ID = 1001
        private const val SUMMARY_NOTIF_ID = 2999
        private const val EXTRA_STATUS = "status"
        private const val EXTRA_IN_CALL = "in_call"

        private val recentByChat = linkedMapOf<Long, Pair<String, MutableList<String>>>()

        @Volatile
        var onQuickReply: ((Long, String) -> Unit)? = null

        fun ensureChannels(context: Context) {
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_STATUS, "Статус подключения", NotificationManager.IMPORTANCE_LOW),
            )
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_MESSAGES, "Сообщения", NotificationManager.IMPORTANCE_DEFAULT),
            )
            nm.createNotificationChannel(
                NotificationChannel(CHANNEL_CALLS, "Входящие звонки", NotificationManager.IMPORTANCE_HIGH),
            )
        }

        fun update(context: Context, status: String, inCall: Boolean) {
            val intent = Intent(context, MessengerService::class.java)
                .putExtra(EXTRA_STATUS, status)
                .putExtra(EXTRA_IN_CALL, inCall)
            runCatching { context.startForegroundService(intent) }
        }

        fun stop(context: Context) {
            runCatching { context.stopService(Intent(context, MessengerService::class.java)) }
        }

        fun notifyMessage(context: Context, chatId: Long, title: String, body: String) {
            ensureChannels(context)
            val lines = synchronized(recentByChat) {
                val entry = recentByChat.getOrPut(chatId) { title to mutableListOf() }
                val updatedList = entry.second
                updatedList.add(body)
                while (updatedList.size > 6) updatedList.removeAt(0)
                recentByChat[chatId] = title to updatedList
                updatedList.toList()
            }
            val open = PendingIntent.getActivity(
                context,
                chatId.toInt(),
                Intent(context, MainActivity::class.java).putExtra(EXTRA_CHAT_ID, chatId),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val replyFlags = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE
            } else {
                PendingIntent.FLAG_UPDATE_CURRENT
            }
            val replyPending = PendingIntent.getBroadcast(
                context,
                5000 + (chatId % 500).toInt(),
                Intent(context, NotificationReplyReceiver::class.java).putExtra(EXTRA_CHAT_ID, chatId),
                replyFlags,
            )
            val remoteInput = RemoteInput.Builder(KEY_QUICK_REPLY)
                .setLabel("Ответить…")
                .build()
            val replyAction = NotificationCompat.Action.Builder(
                android.R.drawable.ic_menu_send,
                "Ответить",
                replyPending,
            )
                .addRemoteInput(remoteInput)
                .setAllowGeneratedReplies(false)
                .build()

            val inbox = NotificationCompat.InboxStyle().setBigContentTitle(title)
            lines.forEach { inbox.addLine(it) }
            val notif = NotificationCompat.Builder(context, CHANNEL_MESSAGES)
                .setSmallIcon(android.R.drawable.stat_notify_chat)
                .setContentTitle(title)
                .setContentText(body)
                .setStyle(inbox)
                .setGroup(GROUP_MESSAGES)
                .setNumber(lines.size)
                .setAutoCancel(true)
                .setContentIntent(open)
                .addAction(replyAction)
                .build()
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            nm.notify(2000 + (chatId % 500).toInt(), notif)
            updateMessagesSummary(context, nm)
        }

        fun clearChatNotifications(context: Context, chatId: Long) {
            synchronized(recentByChat) {
                recentByChat.remove(chatId)
            }
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            nm.cancel(2000 + (chatId % 500).toInt())
            updateMessagesSummary(context, nm)
        }

        fun clearAllMessageNotifications(context: Context) {
            val ids = synchronized(recentByChat) {
                val keys = recentByChat.keys.toList()
                recentByChat.clear()
                keys
            }
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            ids.forEach { nm.cancel(2000 + (it % 500).toInt()) }
            nm.cancel(SUMMARY_NOTIF_ID)
        }

        private fun updateMessagesSummary(context: Context, nm: NotificationManager) {
            val snapshot = synchronized(recentByChat) {
                recentByChat.entries.map { (cid, pair) -> cid to (pair.first to pair.second.size) }
            }
            if (snapshot.size <= 1) {
                nm.cancel(SUMMARY_NOTIF_ID)
                return
            }
            val total = snapshot.sumOf { it.second.second }
            val style = NotificationCompat.InboxStyle()
                .setBigContentTitle("ВнутрьСеть · $total сообщений")
            for ((_, info) in snapshot.takeLast(6)) {
                style.addLine("${info.first} (${info.second})")
            }
            val open = PendingIntent.getActivity(
                context,
                998,
                Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val summary = NotificationCompat.Builder(context, CHANNEL_MESSAGES)
                .setSmallIcon(android.R.drawable.stat_notify_chat)
                .setContentTitle("ВнутрьСеть")
                .setContentText("Новых сообщений: $total (чатов: ${snapshot.size})")
                .setStyle(style)
                .setGroup(GROUP_MESSAGES)
                .setGroupSummary(true)
                .setOnlyAlertOnce(true)
                .setAutoCancel(true)
                .setContentIntent(open)
                .build()
            nm.notify(SUMMARY_NOTIF_ID, summary)
        }

        fun notifyIncomingCall(context: Context, callTitle: String) {
            ensureChannels(context)
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            val open = PendingIntent.getActivity(
                context,
                999,
                Intent(context, MainActivity::class.java),
                flags,
            )
            val accept = PendingIntent.getActivity(
                context,
                1000,
                Intent(context, MainActivity::class.java).putExtra("call_action", "accept"),
                flags,
            )
            val decline = PendingIntent.getActivity(
                context,
                1001,
                Intent(context, MainActivity::class.java).putExtra("call_action", "decline"),
                flags,
            )
            val notif = NotificationCompat.Builder(context, CHANNEL_CALLS)
                .setSmallIcon(android.R.drawable.stat_sys_phone_call)
                .setContentTitle("Входящий звонок")
                .setContentText(callTitle)
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setCategory(NotificationCompat.CATEGORY_CALL)
                .setOngoing(true)
                .setAutoCancel(true)
                .setContentIntent(open)
                .setFullScreenIntent(open, true)
                .addAction(android.R.drawable.sym_action_call, "Ответить", accept)
                .addAction(android.R.drawable.ic_menu_close_clear_cancel, "Отклонить", decline)
                .build()
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            nm.notify(3001, notif)
        }

        fun cancelIncomingCall(context: Context) {
            val nm = context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager
            nm.cancel(3001)
        }
    }
}
