-- Persistent call history with per-user participation tracking for incoming/outgoing/missed views.

CREATE TABLE IF NOT EXISTS call_history (
    id               UUID PRIMARY KEY,
    chat_id          BIGINT NOT NULL REFERENCES chats(id) ON DELETE CASCADE,
    initiator_id     BIGINT REFERENCES users(id) ON DELETE SET NULL,
    started_at       TIMESTAMPTZ NOT NULL,
    answered_at      TIMESTAMPTZ,
    ended_at         TIMESTAMPTZ,
    duration_seconds INTEGER NOT NULL DEFAULT 0,
    end_reason       TEXT,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_call_history_chat_started
    ON call_history (chat_id, started_at DESC);

CREATE INDEX IF NOT EXISTS idx_call_history_started
    ON call_history (started_at DESC);

CREATE TABLE IF NOT EXISTS call_history_participants (
    call_id   UUID NOT NULL REFERENCES call_history(id) ON DELETE CASCADE,
    user_id   BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    joined_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (call_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_call_history_participants_user
    ON call_history_participants (user_id, call_id);
