-- Server-synced per-user chat organization: custom folders, archive, manual unread, and drafts.

CREATE TABLE IF NOT EXISTS user_chat_folders (
    id         BIGSERIAL PRIMARY KEY,
    user_id    BIGINT      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name       VARCHAR(40) NOT NULL,
    sort_order INTEGER     NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_user_chat_folders_user_order
    ON user_chat_folders (user_id, sort_order, id);

CREATE TABLE IF NOT EXISTS user_chat_folder_items (
    folder_id BIGINT NOT NULL REFERENCES user_chat_folders (id) ON DELETE CASCADE,
    chat_id   BIGINT NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
    PRIMARY KEY (folder_id, chat_id)
);

CREATE INDEX IF NOT EXISTS idx_user_chat_folder_items_chat
    ON user_chat_folder_items (chat_id);

CREATE TABLE IF NOT EXISTS user_chat_state (
    user_id          BIGINT      NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    chat_id          BIGINT      NOT NULL REFERENCES chats (id) ON DELETE CASCADE,
    is_archived      BOOLEAN     NOT NULL DEFAULT FALSE,
    is_manual_unread BOOLEAN     NOT NULL DEFAULT FALSE,
    draft_text       TEXT        NOT NULL DEFAULT '',
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (user_id, chat_id)
);

CREATE INDEX IF NOT EXISTS idx_user_chat_state_user_flags
    ON user_chat_state (user_id)
    WHERE is_archived OR is_manual_unread OR draft_text <> '';
