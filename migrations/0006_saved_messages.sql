-- Personal "Saved Messages" (Избранное) chat: one private single-member chat per user.

ALTER TABLE chats
    ADD COLUMN IF NOT EXISTS is_saved_messages BOOLEAN NOT NULL DEFAULT FALSE;

CREATE UNIQUE INDEX IF NOT EXISTS idx_chats_saved_messages_owner
    ON chats (created_by_id)
    WHERE is_saved_messages = TRUE;
