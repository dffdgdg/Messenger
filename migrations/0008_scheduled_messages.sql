-- Silent messages flag and private per-sender scheduled messages queue.

ALTER TABLE messages
    ADD COLUMN IF NOT EXISTS is_silent BOOLEAN NOT NULL DEFAULT FALSE;

CREATE TABLE IF NOT EXISTS scheduled_messages (
    id                  BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    chat_id             BIGINT      NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
    sender_id           BIGINT      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    content             TEXT        NOT NULL CHECK (length(btrim(content)) > 0),
    reply_to_message_id BIGINT      REFERENCES messages (id) ON DELETE SET NULL,
    is_silent           BOOLEAN     NOT NULL DEFAULT FALSE,
    scheduled_for       TIMESTAMPTZ NOT NULL,
    status              TEXT        NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'processing', 'sent', 'cancelled', 'failed')),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    sent_message_id     BIGINT      REFERENCES messages (id) ON DELETE SET NULL,
    error_text          TEXT
);

CREATE INDEX IF NOT EXISTS idx_scheduled_messages_due
    ON scheduled_messages (scheduled_for, id)
    WHERE status = 'pending';

CREATE INDEX IF NOT EXISTS idx_scheduled_messages_user_chat
    ON scheduled_messages (sender_id, chat_id, scheduled_for, id)
    WHERE status = 'pending';
