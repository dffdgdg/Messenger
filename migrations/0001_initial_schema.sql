-- Initial clean schema for messenger-rs (PostgreSQL 17)
-- Fixes relative to legacy .NET init.sql:
--   * TIMESTAMPTZ everywhere (no naive timestamps / stripped UTC)
--   * BIGINT GENERATED ALWAYS AS IDENTITY primary keys
--   * NOT NULL enforced on enums and boolean flags
--   * 'Offline' removed from user_status_type (presence lives in Redis + last_online_at)
--   * message_type bool replaced by message_kind enum with CHECK invariants
--   * ON DELETE SET NULL on messages.sender_id and chats.created_by_id
--   * contact_pairs table replaces trg_check_contact_uniqueness (no race / group overhead)
--   * No redundant update_chat_last_message_time trigger (app updates with GREATEST in tx)
--   * departments.head_id is NOT UNIQUE (one head can lead multiple departments)
--   * pending_uploads and file_deletion_outbox persisted in Postgres (restart-safe, atomic)
--   * Partial covering indexes for history, unread counts, pins, status expiry, and active tokens

CREATE EXTENSION IF NOT EXISTS pg_trgm;

CREATE TYPE chat_type AS ENUM ('direct', 'group', 'department', 'department_heads');
CREATE TYPE chat_role AS ENUM ('member', 'admin', 'owner');
CREATE TYPE message_kind AS ENUM ('user', 'system');
CREATE TYPE system_event_type AS ENUM (
    'chat_created',
    'member_added',
    'member_removed',
    'member_left',
    'role_changed',
    'call_started',
    'call_ended',
    'message_pinned',
    'message_unpinned',
    'chat_avatar_updated'
);
CREATE TYPE user_status_type AS ENUM ('online', 'away', 'busy', 'do_not_disturb');
CREATE TYPE ui_theme AS ENUM ('light', 'dark', 'system', 'colored');

CREATE TABLE departments (
    id                   BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name                 VARCHAR(100) NOT NULL CHECK (length(btrim(name)) > 0),
    parent_department_id BIGINT REFERENCES departments(id) ON DELETE SET NULL,
    chat_id              BIGINT UNIQUE,
    head_id              BIGINT,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_departments_parent ON departments(parent_department_id)
    WHERE parent_department_id IS NOT NULL;
CREATE INDEX idx_departments_head ON departments(head_id)
    WHERE head_id IS NOT NULL;

CREATE TABLE users (
    id                BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    username          VARCHAR(32) NOT NULL CHECK (length(btrim(username)) >= 3),
    surname           VARCHAR(50),
    name              VARCHAR(50),
    midname           VARCHAR(50),
    password_hash     TEXT NOT NULL,
    department_id     BIGINT REFERENCES departments(id) ON DELETE SET NULL,
    avatar_key        TEXT,
    is_admin          BOOLEAN NOT NULL DEFAULT false,
    is_banned         BOOLEAN NOT NULL DEFAULT false,
    role_version      INT NOT NULL DEFAULT 1,
    status_type       user_status_type NOT NULL DEFAULT 'online',
    status_expires_at TIMESTAMPTZ,
    last_online_at    TIMESTAMPTZ,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX uq_users_username_lower ON users(lower(username));
CREATE INDEX idx_users_department ON users(department_id)
    WHERE department_id IS NOT NULL;
CREATE INDEX idx_users_status_expires ON users(status_expires_at)
    WHERE status_expires_at IS NOT NULL;

ALTER TABLE departments
    ADD CONSTRAINT fk_departments_head
    FOREIGN KEY (head_id) REFERENCES users(id) ON DELETE SET NULL;

CREATE TABLE user_settings (
    user_id               BIGINT PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    theme                 ui_theme NOT NULL DEFAULT 'system',
    notifications_enabled BOOLEAN NOT NULL DEFAULT true
);

CREATE TABLE chats (
    id                           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    type                         chat_type NOT NULL,
    name                         VARCHAR(100),
    avatar_key                   TEXT,
    created_by_id                BIGINT REFERENCES users(id) ON DELETE SET NULL,
    show_history_for_new_members BOOLEAN NOT NULL DEFAULT true,
    last_message_id              BIGINT,
    last_message_at              TIMESTAMPTZ,
    created_at                   TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT chk_chat_name_not_blank CHECK (name IS NULL OR length(btrim(name)) > 0)
);
CREATE INDEX idx_chats_type ON chats(type);
CREATE INDEX idx_chats_created_by ON chats(created_by_id)
    WHERE created_by_id IS NOT NULL;
CREATE INDEX idx_chats_last_message_at ON chats(last_message_at DESC NULLS LAST);

ALTER TABLE departments
    ADD CONSTRAINT fk_departments_chat
    FOREIGN KEY (chat_id) REFERENCES chats(id) ON DELETE SET NULL;

-- Atomic uniqueness for 1:1 direct chats (eliminates legacy trigger and race condition)
CREATE TABLE contact_pairs (
    user_low  BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    user_high BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    chat_id   BIGINT NOT NULL UNIQUE REFERENCES chats(id) ON DELETE CASCADE,
    PRIMARY KEY (user_low, user_high),
    CHECK (user_low < user_high)
);

CREATE TABLE chat_members (
    chat_id               BIGINT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    user_id               BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    role                  chat_role NOT NULL DEFAULT 'member',
    notifications_enabled BOOLEAN NOT NULL DEFAULT true,
    last_read_message_id  BIGINT,
    last_read_at          TIMESTAMPTZ,
    joined_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (chat_id, user_id)
);
CREATE INDEX idx_chat_members_user ON chat_members(user_id, chat_id);

CREATE TABLE messages (
    id                     BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    chat_id                BIGINT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    kind                   message_kind NOT NULL,
    sender_id              BIGINT REFERENCES users(id) ON DELETE SET NULL,
    target_user_id         BIGINT REFERENCES users(id) ON DELETE SET NULL,
    system_event_type      system_event_type,
    content                TEXT,
    reply_to_message_id    BIGINT REFERENCES messages(id) ON DELETE SET NULL,
    forwarded_from_id      BIGINT REFERENCES messages(id) ON DELETE SET NULL,
    root_forwarded_from_id BIGINT REFERENCES messages(id) ON DELETE SET NULL,
    is_deleted             BOOLEAN NOT NULL DEFAULT false,
    created_at             TIMESTAMPTZ NOT NULL DEFAULT now(),
    edited_at              TIMESTAMPTZ,
    pinned_at              TIMESTAMPTZ,
    pinned_by_user_id      BIGINT REFERENCES users(id) ON DELETE SET NULL,
    search_vector          TSVECTOR GENERATED ALWAYS AS (
                               to_tsvector('russian', coalesce(content, '')) ||
                               to_tsvector('simple', coalesce(content, ''))
                           ) STORED,
    CONSTRAINT chk_message_kind_fields CHECK (
        (kind = 'user'
            AND system_event_type IS NULL
            AND target_user_id IS NULL)
        OR
        (kind = 'system'
            AND system_event_type IS NOT NULL
            AND reply_to_message_id IS NULL
            AND forwarded_from_id IS NULL
            AND root_forwarded_from_id IS NULL)
    )
);
-- Hot path: history pagination, latest messages, and unread counts
CREATE INDEX idx_messages_chat_active ON messages(chat_id, id DESC)
    WHERE is_deleted = false;
CREATE INDEX idx_messages_pinned ON messages(chat_id, pinned_at DESC, id DESC)
    WHERE pinned_at IS NOT NULL AND is_deleted = false;
CREATE INDEX idx_messages_search_fts ON messages USING GIN (search_vector)
    WHERE is_deleted = false AND kind = 'user';
CREATE INDEX idx_messages_content_trgm ON messages USING GIN (content gin_trgm_ops)
    WHERE is_deleted = false AND kind = 'user' AND content IS NOT NULL;
CREATE INDEX idx_messages_sender ON messages(sender_id)
    WHERE sender_id IS NOT NULL;
CREATE INDEX idx_messages_reply_to ON messages(reply_to_message_id)
    WHERE reply_to_message_id IS NOT NULL;
CREATE INDEX idx_messages_forwarded ON messages(forwarded_from_id)
    WHERE forwarded_from_id IS NOT NULL;
CREATE INDEX idx_messages_pinned_by ON messages(pinned_by_user_id)
    WHERE pinned_by_user_id IS NOT NULL;
CREATE INDEX idx_messages_target_user ON messages(target_user_id)
    WHERE target_user_id IS NOT NULL;

ALTER TABLE chats
    ADD CONSTRAINT fk_chats_last_message
    FOREIGN KEY (last_message_id) REFERENCES messages(id) ON DELETE SET NULL;
ALTER TABLE chat_members
    ADD CONSTRAINT fk_chat_members_last_read
    FOREIGN KEY (last_read_message_id) REFERENCES messages(id) ON DELETE SET NULL;

CREATE TABLE message_files (
    id           BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    message_id   BIGINT NOT NULL REFERENCES messages(id) ON DELETE CASCADE,
    storage_key  TEXT NOT NULL,
    file_name    VARCHAR(255) NOT NULL,
    content_type VARCHAR(100) NOT NULL,
    size_bytes   BIGINT NOT NULL CHECK (size_bytes >= 0),
    sha256       BYTEA CHECK (sha256 IS NULL OR octet_length(sha256) = 32),
    width        INT CHECK (width IS NULL OR width > 0),
    height       INT CHECK (height IS NULL OR height > 0),
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_message_files_message ON message_files(message_id);

CREATE TABLE voice_messages (
    message_id  BIGINT PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
    storage_key TEXT NOT NULL,
    mime_type   VARCHAR(64) NOT NULL DEFAULT 'audio/ogg; codecs=opus',
    duration_ms INT NOT NULL CHECK (duration_ms >= 0),
    size_bytes  BIGINT NOT NULL CHECK (size_bytes >= 0),
    waveform    BYTEA -- quantized peaks 0..=255
);

CREATE TABLE polls (
    id                      BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    message_id              BIGINT NOT NULL UNIQUE REFERENCES messages(id) ON DELETE CASCADE,
    is_anonymous            BOOLEAN NOT NULL DEFAULT true,
    allows_multiple_answers BOOLEAN NOT NULL DEFAULT false,
    closes_at               TIMESTAMPTZ
);

CREATE TABLE poll_options (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    poll_id     BIGINT NOT NULL REFERENCES polls(id) ON DELETE CASCADE,
    option_text VARCHAR(200) NOT NULL CHECK (length(btrim(option_text)) > 0),
    position    INT NOT NULL CHECK (position >= 0),
    UNIQUE (id, poll_id),
    UNIQUE (poll_id, position)
);

CREATE TABLE poll_votes (
    poll_id   BIGINT NOT NULL,
    option_id BIGINT NOT NULL,
    user_id   BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    voted_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (poll_id, option_id, user_id),
    FOREIGN KEY (option_id, poll_id) REFERENCES poll_options(id, poll_id) ON DELETE CASCADE
);
CREATE INDEX idx_poll_votes_option ON poll_votes(option_id);
CREATE INDEX idx_poll_votes_user ON poll_votes(user_id);

CREATE TABLE refresh_tokens (
    id                   BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    user_id              BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    token_hash           BYTEA NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    jwt_id               UUID NOT NULL,
    family_id            UUID NOT NULL,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT now(),
    expires_at           TIMESTAMPTZ NOT NULL,
    used_at              TIMESTAMPTZ,
    revoked_at           TIMESTAMPTZ,
    replaced_by_token_id BIGINT REFERENCES refresh_tokens(id) ON DELETE SET NULL
);
CREATE INDEX idx_refresh_tokens_active_user ON refresh_tokens(user_id, family_id)
    WHERE used_at IS NULL AND revoked_at IS NULL;
CREATE INDEX idx_refresh_tokens_expires ON refresh_tokens(expires_at);

CREATE TABLE pending_uploads (
    token_hash   BYTEA PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    user_id      BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    chat_id      BIGINT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    storage_key  TEXT NOT NULL,
    file_name    VARCHAR(255) NOT NULL,
    content_type VARCHAR(100) NOT NULL,
    size_bytes   BIGINT NOT NULL CHECK (size_bytes >= 0),
    sha256       BYTEA CHECK (sha256 IS NULL OR octet_length(sha256) = 32),
    width        INT CHECK (width IS NULL OR width > 0),
    height       INT CHECK (height IS NULL OR height > 0),
    expires_at   TIMESTAMPTZ NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_pending_uploads_user ON pending_uploads(user_id);
CREATE INDEX idx_pending_uploads_expires ON pending_uploads(expires_at);

-- Reliable file deletion strictly after DB transaction commit (processed via SKIP LOCKED)
CREATE TABLE file_deletion_outbox (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    storage_key TEXT NOT NULL,
    attempts    INT NOT NULL DEFAULT 0,
    next_run_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_file_deletion_due ON file_deletion_outbox(next_run_at);

CREATE TABLE system_settings (
    key   VARCHAR(50) PRIMARY KEY,
    value TEXT NOT NULL
);
