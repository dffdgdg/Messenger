-- Partial index for fast thread reply lookups and batched thread reply counts.

CREATE INDEX IF NOT EXISTS idx_messages_thread_root
    ON messages (chat_id, reply_to_message_id, id)
    WHERE is_deleted = FALSE AND reply_to_message_id IS NOT NULL;
