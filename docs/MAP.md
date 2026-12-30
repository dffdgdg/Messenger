# Repository Map — messenger-rs

Compact factual index of crates, migrations, routes, WS events, desktop modules, and tests.
Snapshot date: **2026-12-30** (`~80k+` Rust lines; `96` tests: `64` unit + `32` integration).
Related docs: [SCHEMA.md](SCHEMA.md) · [CONFIG_AND_OPS.md](CONFIG_AND_OPS.md) · [DESKTOP_STATE.md](DESKTOP_STATE.md) · [ROADMAP.md](ROADMAP.md)

## Workspace Crates (`Cargo.toml`)
| Crate | Purpose |
|---|---|
| `crates/protocol` | Shared HTTP/WS DTOs v1, tuple IDs (`UserId`, `ChatId`, `MessageId`, `DepartmentId`, `PollId`, `PollOptionId`, `FileId`, `KanbanCardId`), enums. No I/O or UI. |
| `crates/domain` | Pure domain model, ACL, validation, Ogg/Opus helpers (zero external deps). |
| `crates/server-app` | Use-cases and repository/service ports (`ports.rs`, `kanban.rs`, etc.). |
| `crates/server-infra` | PostgreSQL (`sqlx`), Redis, `argon2`, `jsonwebtoken`, `image` WebP thumbnails, `audit_repo.rs`, `kanban_repo.rs`, LiveKit Twirp, `coturn`. |
| `crates/server-api` | `axum` HTTP/WS server, `migrations.rs`, `/health`, `/readyz`, `/metrics`, rate limiter, background workers, CLI bins (`create_admin`, `seed_dev`). |
| `crates/media-engine` | Pure-Rust audio pipeline (Ogg RFC 7845, waveform RMS, RNNoise + VAD, `rtrb`, `MultiPeerAudioMixer`). |
| `crates/client-core` | Headless client (`features_api.rs`, `auth.rs` single-flight refresh, WS tickets/backoff, SQLite WAL + FTS5 + offline outbox, `keyring`). |
| `crates/desktop` | `Iced 0.14` GUI client using `client-core`, bundled Fluent UI System Icons (`Regular` + `Filled`). |

## PostgreSQL Migrations (`migrations/` + `crates/server-api/src/migrations.rs`)
| # | File | Adoption Sentinel |
|---|---|---|
| 0001 | `0001_initial_schema.sql` | table `departments` |
| 0002 | `0002_admin_department.sql` | column `departments.is_admin_department` |
| 0003 | `0003_message_reactions.sql` | table `message_reactions` |
| 0004 | `0004_audit_log.sql` | table `admin_audit_logs` |
| 0005 | `0005_chat_permissions.sql` | column `chats.allow_members_send` |
| 0006 | `0006_saved_messages.sql` | column `chats.is_saved_messages` |
| 0007 | `0007_user_chat_org.sql` | table `user_chat_folders` |
| 0008 | `0008_scheduled_messages.sql` | table `scheduled_messages` |
| 0009 | `0009_thread_index.sql` | index `idx_messages_thread_root` |
| 0010 | `0010_call_history.sql` | table `call_history` |
| 0011 | `0011_department_kanban.sql` | table `kanban_cards` |
| 0012 | `0012_kanban_v2.sql` | table `kanban_board_settings` |
| 0013 | `0013_audit_log_department.sql` | column `admin_audit_logs.department_id` |
| 0014 | `0014_audit_log_historical_department.sql` | FK dropped on `admin_audit_logs.department_id` |

## HTTP & WebSocket Endpoints (`crates/server-api/src/lib.rs`)
- **System:** `GET /health`, `GET /readyz`, `GET /metrics`, `GET /api/v1/meta`
- **WebSocket:** `GET /ws/v1`, `GET /ws/v1/calls/{call_id}/audio`, `GET /ws/v1/calls/{call_id}/screen`
- **Auth (`/api/v1/auth`):** `POST /login`, `/refresh`, `/logout`, `/password`, `/ws-ticket`, `/sessions/revoke-others`; `GET /me`, `/sessions`; `DELETE /sessions/{family_id}`
- **Admin (`/api/v1/admin`):**
  - Users: `POST /users`, `PATCH /users/{user_id}`, `POST /users/{user_id}/ban`, `/unban`, `/reset-password`, `PUT /users/{user_id}/role`
  - Audit: `GET /audit-logs`, `GET /audit-logs/export` (filtered CSV/JSON)
- **Users (`/api/v1/users`):** `GET /`, `/{user_id}`, `/{user_id}/avatar`, `/me/workspace-state`; `GET/PUT /me/settings`; `PUT /me/profile`, `/me/folders`, `/me/chats/{chat_id}/state`; `PUT/DELETE /me/avatar`; `POST /me/status`
- **Chats (`/api/v1/chats`):** `GET/POST /`, `POST /saved`, `GET/PATCH/DELETE /{chat_id}`, `PUT /{chat_id}/notifications`, `GET/POST /{chat_id}/members`, `DELETE /{chat_id}/members/{user_id}`, `PUT /{chat_id}/members/{user_id}/role`, `GET /{chat_id}/counts`, `/pinned`, `/files`, `/polls`, `GET/PUT/DELETE /{chat_id}/avatar`
- **Messages (`/api/v1/chats/{chat_id}`):** `GET/POST /messages`, `PUT/DELETE /messages/{message_id}`, `POST/DELETE /messages/{message_id}/pin`, `POST /messages/{message_id}/reactions`, `GET /messages/{message_id}/thread`, `GET/POST /scheduled`, `DELETE /scheduled/{scheduled_id}`, `POST /scheduled/{scheduled_id}/send-now`, `POST /read`
- **Files (`/api/v1`):** `POST /chats/{chat_id}/uploads`, `GET /files/{file_id}`, `GET /files/{file_id}/thumbnail`
- **Voice (`/api/v1`):** `POST /chats/{chat_id}/voice`, `GET /chats/{chat_id}/voices`, `GET /voice/{message_id}` (Range), `POST /voice/{message_id}/transcribe`
- **Polls (`/api/v1`):** `POST /chats/{chat_id}/polls`, `GET /polls/{poll_id}`, `POST/DELETE /polls/{poll_id}/vote`, `POST /polls/{poll_id}/close`
- **Search & Links:** `POST /api/v1/chats/{chat_id}/search`, `POST /api/v1/search`, `GET /api/v1/link-preview?url=...`
- **Calls (`/api/v1`):** `POST /chats/{chat_id}/calls`, `GET /chats/{chat_id}/calls/active`, `GET /calls/history`, `POST /calls/{call_id}/{join,leave,end}`, `POST /calls/{call_id}/kick/{user_id}`, `GET/POST /calls/{call_id}/chat`, `GET /calls/{call_id}/board`, `POST /calls/{call_id}/board/op`, `GET/PUT/DELETE /calls/{call_id}/presentation`, `POST /calls/{call_id}/presentation/action`
- **Departments (`/api/v1/departments`):** `GET/POST /`, `GET/PATCH/DELETE /{dept_id}`, `POST /{dept_id}/members`, `DELETE /{dept_id}/members/{user_id}`
- **Kanban (`/api/v1/departments/{dept_id}/kanban`):** `GET/POST /`, `GET/PUT /settings`, `GET /export`, `PATCH/DELETE /{card_id}`, `GET /{card_id}/details`, `POST /{card_id}/move`, `POST /{card_id}/archive`, `POST /{card_id}/checklist`, `PATCH/DELETE /{card_id}/checklist/{item_id}`, `POST /{card_id}/comments`, `DELETE /{card_id}/comments/{comment_id}`

## WebSocket Contract (`crates/protocol/src/ws.rs`)
- **ClientEvent:** `Hello`, `Ping`, `Typing`, `MarkRead`, `CallMediaState`, `CallBoardCursor`.
- **ServerEvent:** `Hello`, `Pong`, `Error`, `MessageCreated`, `MessageUpdated`, `MessageDeleted`, `MessagePinned`, `MessageUnpinned`, `MessageReactionsUpdated`, `UserTyping`, `ReadPointerUpdated`, `UnreadCountUpdated`, `PresenceChanged`, `StatusChanged`, `PollUpdated`, `ChatUpdated`, `ChatPermissionsUpdated`, `ChatRemoved`, `WorkspaceStateUpdated`, `UserRolesChanged`, `CallInvited`, `CallStateUpdated`, `CallEnded`, `CallChatMessage`, `CallParticipantState`, `CallBoardUpdated`, `CallBoardCursor`, `CallPresentationUpdated`, `KanbanUpdated`.

## Desktop Modules (`crates/desktop/src/`)
- **Core / State / IO:** `main.rs`, `types.rs`, `actions.rs`, `app_update/` (`mod` 686, `admin` 757, `call` 635+, `chat` 1059, `composer_media` 996, `kanban` 672, `search` 511, `whiteboard` 612), `app_tasks/` (`mod` 320, `admin_dept` 585, `call_board` 352+, `chat` 1314, `kanban` 359, `media_voice` 259, `picker` 441, `polls_search` 385), `app_ws.rs`, `helpers.rs`, `ui_state.rs`, `format.rs`, `rich_text.rs`, `emoji_picker.rs`, `icons.rs`, `style.rs`, `view_shell/` (`mod` 301, `auth` 326, `call_overlays` 607, `chrome` 720, `overlays` 557), `tray.rs`, `audio.rs`, `call_audio.rs`, `screen_share.rs`, `sounds.rs`, `gif_anim.rs`, `whiteboard/` (`mod` 328, `state` 270, `geometry` 277, `canvas_view` 887, `toolbar` 780), `whiteboard_export.rs`.
- **`view_chat/`:** `mod.rs`, `avatars.rs`, `cards.rs`, `composer.rs`, `drawer.rs`, `feed/` (`mod` 242, `header` 534, `overlays` 571, `message_list` 342, `message_row` 815), `list_panel.rs`.
- **`view_pages/`:** `mod.rs`, `admin.rs`, `call/` (`mod` 672, `activities` 344, `side_panel` 391, `stage` 742), `call_history.rs`, `departments.rs`, `kanban.rs`, `modals/` (`mod` 275, `admin_forms` 642, `calls_sessions` 526, `chat_info` 1008, `polls` 380, `search_date` 727), `picker.rs`, `profile.rs`, `settings.rs`.

## Audit Log Action Codes (`crates/desktop/src/types.rs` ↔ server routes)
- `target_type = "user"`: `user.*` (`create`, `update`, `ban`, `unban`, `role`, `reset_password`)
- `target_type = "department"`: `department.*` (`create`, `update`, `delete`, `member_add`, `member_remove`) and `kanban.settings`
- `target_type = "kanban_card"`: `kanban.*` (`create`, `update`, `move`, `archive`, `unarchive`, `delete`)

## Tests (`96` total)
- **Unit (`64`):** `desktop` 29, `domain` 15, `media-engine` 7, `server-infra` 5, `protocol` 4, `client-core` 3, `server-api` 1, `server-app` 0.
- **Integration (`32`, `crates/server-api/tests/`):** `slice5` 11, `messaging` 4, `slice3a` 4, `slice3b` 3, `slice3c` 3, `auth` 2, `audit_filter` 1, `client_e2e` 1, `kanban` 1, `slice4a` 1, `slice4b` 1.

## Packaging & Scripts
- `start_server.bat` (binds `0.0.0.0:8080`, prints Wi-Fi/LAN IP), `start_clients.bat`, `deploy/docker-compose.yml`, `deploy/.env.example`, `packaging/build_installer.ps1`, `packaging/installer.iss`.
- `android/` — native Kotlin + Jetpack Compose client (`ru.vnutrset.android`, Concentus pure-Java Opus, Screen Share viewer with pinch-to-zoom, Foreground Service for LAN Wi-Fi without FCM).
- Distribution output: `dist/messenger-rs-windows-x64/` and `dist/messenger-rs-windows-x64.zip` (never include real `.env`).
