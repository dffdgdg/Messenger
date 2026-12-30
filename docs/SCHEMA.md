# Database Schema — messenger-rs (PostgreSQL 17)

Compact summary of all tables created across `migrations/0001..0014`. See [MAP.md](MAP.md) for adoption sentinels in `crates/server-api/src/migrations.rs`.

## Core Identity & Org
- **`departments`** (`0001`, `0002`): `id` PK, `name` (100, non-blank), `parent_department_id` FK→`departments` (SET NULL), `chat_id` UNIQUE, `head_id`, `is_admin_department` BOOL (drives `is_admin` JWT claim!), `created_at`.
- **`users`** (`0001`): `id` PK, `username` (32, unique `lower(username)`), `surname`/`name`/`midname`, `password_hash`, `department_id` FK→`departments`, `avatar_key`, `is_admin` BOOL, `is_banned` BOOL, `role_version` INT, `status_type` enum, `status_expires_at`, `last_online_at`, `created_at`.
- **`user_settings`** (`0001`): `user_id` PK/FK→`users` (CASCADE), `theme` enum (`system`), `notifications_enabled` BOOL.
- **`refresh_tokens`** (`0001`): `id` PK, `user_id` FK, `token_hash` (32B UNIQUE), `jwt_id` UUID, `family_id` UUID, `expires_at`, `used_at`, `revoked_at`, `replaced_by_token_id` (reuse detection).
- **`system_settings`** (`0001`): `key` PK (50), `value`.

## Chats, Messages & Organization
- **`chats`** (`0001`, `0005`, `0006`): `id` PK, `type` enum (`direct`/`group`/`department`/`department_heads`), `name`, `avatar_key`, `created_by_id`, `show_history_for_new_members`, `last_message_id` FK→`messages`, `last_message_at`, `allow_members_{send,poll,pin,add}`, `is_saved_messages` (partial unique owner index).
- **`contact_pairs`** (`0001`): PK `(user_low, user_high)` with `user_low < user_high`, `chat_id` UNIQUE FK.
- **`chat_members`** (`0001`): PK `(chat_id, user_id)`, `role` enum (`member`/`admin`/`owner`), `notifications_enabled`, `last_read_message_id` FK→`messages`, `last_read_at`, `joined_at`.
- **`messages`** (`0001`, `0008`, `0009`): `id` PK, `chat_id` FK, `kind` enum (`user`/`system`), `sender_id`, `target_user_id`, `system_event_type`, `content`, `reply_to_message_id`, `forwarded_from_id`, `root_forwarded_from_id`, `is_deleted`, `is_silent` (`0008`), `created_at`, `edited_at`, `pinned_at`, `pinned_by_user_id`, generated `search_vector` (`russian` + `simple` GIN), `gin_trgm_ops` on `content`, partial thread index `idx_messages_thread_root` (`0009`).
- **`message_reactions`** (`0003`): PK `(message_id, user_id, emoji)` (`char_length(emoji) 1..=16`).
- **`user_chat_folders`** (`0007`): `id` PK, `user_id` FK, `name` (40), `sort_order`.
- **`user_chat_folder_items`** (`0007`): PK `(folder_id, chat_id)`.
- **`user_chat_state`** (`0007`): PK `(user_id, chat_id)`, `is_archived`, `is_manual_unread`, `draft_text`, `updated_at`.
- **`scheduled_messages`** (`0008`): `id` PK, `chat_id` FK, `sender_id` FK, `content`, `reply_to_message_id`, `is_silent`, `scheduled_for`, `status` (`pending`/`processing`/`sent`/`cancelled`/`failed`), `sent_message_id`, `error_text`.

## Media, Voice & Polls
- **`message_files`** (`0001`): `id` PK, `message_id` FK, `storage_key`, `file_name`, `content_type`, `size_bytes`, `sha256` (32B), `width`, `height`.
- **`pending_uploads`** (`0001`): `token_hash` PK (32B), `user_id`, `chat_id`, file metadata, `expires_at`.
- **`file_deletion_outbox`** (`0001`): `id` PK, `storage_key`, `attempts`, `next_run_at`.
- **`voice_messages`** (`0001`): `message_id` PK/FK, `storage_key`, `mime_type` (`audio/ogg; codecs=opus`), `duration_ms`, `size_bytes`, `waveform` BYTEA (0..=255).
- **`polls`** (`0001`): `id` PK, `message_id` UNIQUE FK, `is_anonymous`, `allows_multiple_answers`, `closes_at`.
- **`poll_options`** (`0001`): `id` PK, `poll_id` FK, `option_text` (200), `position`, UNIQUE `(id, poll_id)`, UNIQUE `(poll_id, position)`.
- **`poll_votes`** (`0001`): PK `(poll_id, option_id, user_id)`, FK `(option_id, poll_id)`→`poll_options`.

## Calls, Kanban & Audit
- **`call_history`** (`0010`): `id` UUID PK, `chat_id` FK, `initiator_id`, `started_at`, `answered_at`, `ended_at`, `duration_seconds`, `end_reason`.
- **`call_history_participants`** (`0010`): PK `(call_id, user_id)`, `joined_at`.
- **`kanban_cards`** (`0011`, `0012`): `id` PK, `department_id` FK (CASCADE), `title` (120), `description`, `column_key` (`todo`/`in_progress`/`review`/`done`), `priority` (`low`/`medium`/`high`/`urgent`), `position`, `assignee_id`, `created_by_id`, `due_date` DATE, `labels` TEXT[], `is_archived`, `archived_at`, `source_message_id` FK→`messages` (SET NULL).
- **`kanban_board_settings`** (`0012`): `department_id` PK/FK (CASCADE), `wip_{todo,in_progress,review,done}` (`NULL` or `1..=100`), `allow_members_{create,edit_others,move_to_done,delete_own}`, `require_due_date`.
- **`kanban_checklist_items`** (`0012`): `id` PK, `card_id` FK (CASCADE), `text` (200), `is_done`, `position`.
- **`kanban_comments`** (`0012`): `id` PK, `card_id` FK (CASCADE), `author_id` FK (SET NULL), `body`.
- **`admin_audit_logs`** (`0004`, `0013`, `0014`): `id` BIGSERIAL PK, `actor_id` FK→`users` (SET NULL — **not** `actor_user_id`), `action`, `target_type`, `target_id`, `department_id` BIGINT (historical — FK dropped in `0014` so `department.delete` and prior rows keep `department_id`), `summary`, `created_at`. Partial indexes on `department_id`, `actor_id`, plus index on `(action, id DESC)`.

## Key Query Nuance (`crates/server-infra/src/audit_repo.rs`)
- `department_id` filter matches: `l.department_id = $4`, `target_type='department' AND target_id=$4`, `target_type='user'` whose current `users.department_id=$4`, `target_type='kanban_card'` whose `kanban_cards.department_id=$4`, or actor's current `u.department_id=$4`.
- `action` filter supports exact match or trailing-dot prefix (`user.`, `department.`, `kanban.`).
- Text search uses escaped `ILIKE` with `ESCAPE '\'` against `summary`, `action`, and `u.username`.
