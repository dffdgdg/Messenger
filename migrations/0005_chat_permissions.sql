-- Per-chat granular permissions controlling what regular members may do.
-- Defaults preserve legacy behavior: send & poll allowed, pin & add_member restricted to admins/owners.

ALTER TABLE chats
    ADD COLUMN IF NOT EXISTS allow_members_send BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS allow_members_poll BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS allow_members_pin  BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS allow_members_add  BOOLEAN NOT NULL DEFAULT FALSE;
