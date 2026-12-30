package ru.vnutrset.android.media

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import androidx.core.app.RemoteInput

/**
 * Handles inline quick replies submitted directly from Android notification shade
 * (`RemoteInput`) and delegates sending to the active [MessengerService.onQuickReply] handler.
 */
class NotificationReplyReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val chatId = intent.getLongExtra(MessengerService.EXTRA_CHAT_ID, -1L)
        if (chatId <= 0L) return
        val replyText = RemoteInput.getResultsFromIntent(intent)
            ?.getCharSequence(MessengerService.KEY_QUICK_REPLY)
            ?.toString()
            ?.trim()
            .orEmpty()
        if (replyText.isEmpty()) return

        MessengerService.onQuickReply?.invoke(chatId, replyText)
        MessengerService.clearChatNotifications(context, chatId)
    }
}
