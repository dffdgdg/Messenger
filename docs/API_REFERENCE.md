# API & WebSocket Reference — messenger-rs (v1)

Complete route index lives in [MAP.md](MAP.md). This document covers protocol conventions, error mapping, query contracts, binary framing, and Prometheus metrics.

## Base Conventions
- **Version:** `PROTOCOL_VERSION = 1` (`GET /api/v1/meta` returns `{ service, version, protocol_version }`).
- **Auth header:** `Authorization: Bearer <access_jwt>` on all `/api/v1/*` routes except `/meta`, `/auth/login`, `/auth/refresh`.
- **Serialization:** JSON, `snake_case` enum tags (e.g. `"department_heads"`, `"mark_read"`), tuple IDs serialized transparently as JSON integers (`ChatId(42)` → `42`).
- **Tri-state PATCH:** optional fields wrapped in `Option<Option<T>>` distinguish omitted field (no change) from explicit `null` (clear value).

## Error Format (`ProblemDetails`)
`crates/server-api/src/error.rs` maps `DomainError` → RFC-9457-style JSON `{ code, message, field_errors, request_id }`:

| `DomainError` / Trigger | HTTP Status | `ApiErrorCode` | `client-core` `ClientError` |
|---|---|---|---|
| `Validation` | `400 Bad Request` | `Validation` | `Api { status: 400, .. }` |
| `Unauthorized` | `401 Unauthorized` | `Unauthorized` | `Unauthorized` (triggers single-flight refresh) |
| `Forbidden` | `403 Forbidden` | `Forbidden` | **`Forbidden`** (not `Api { status: 403 }`) |
| `NotFound` | `404 Not Found` | `NotFound` | `Api { status: 404, .. }` |
| `Conflict` | `409 Conflict` | `Conflict` | `Api { status: 409, .. }` |
| Rate limiter | `429 Too Many Requests` | `RateLimited` (+ `Retry-After`) | `Api { status: 429, .. }` |
| `Internal` | `500 Internal Server Error` | `Internal` (generic msg) | `Api { status: 500, .. }` |

## Key Query Parameters & Pagination
- **Message history** (`GET /api/v1/chats/{chat_id}/messages`):
  - `before: Option<i64>` — load older messages strictly before ID.
  - `after: Option<i64>` — load newer messages strictly after ID.
  - `around: Option<i64>` — load centered window around ID (search jump / date jump).
  - `limit: Option<u32>` — clamped via `clamp_page_size` (default `30`).
- **Audit logs** (`GET /api/v1/admin/audit-logs` & `/export`, admin only):
  - `target_type`: `"user"` | `"department"` | `"kanban_card"`
  - `action`: exact code (e.g. `"kanban.move"`) or trailing-dot prefix (e.g. `"user."`, `"department."`, `"kanban."`)
  - `actor_id`, `department_id`, `target_id`: `Option<i64>`
  - `date_from`, `date_to`: ISO date `YYYY-MM-DD` (UTC inclusive bounds: `>= date_from` and `< date_to + 1`)
  - `query`: substring matched case-insensitively (`ILIKE ... ESCAPE '\'`) against `summary`, `action`, `actor_username`
  - `before_id`: keyset cursor (list endpoint, limit clamped `1..=100`, default `50`)
  - `format`: `"csv"` (default, UTF-8 BOM + formula guard) | `"json"` (export endpoint, default `limit = 5_000`, clamped `1..=10_000`)
  - CSV header: `id,created_at,actor_id,actor_username,action,target_type,target_id,department_id,summary`
- **Kanban** (`/api/v1/departments/{dept_id}/kanban`):
  - `GET /`: `include_archived: bool` (default `false`)
  - `GET /export`: `format` (`"csv"` | `"json"`), `include_archived: bool`
  - `PATCH /{card_id}`: `title`, `description`, `priority`, `assignee_id` (tri-state), `due_date`, `labels`
  - `POST /{card_id}/move`: `column`, `position` (enforces WIP limit `1..=100` & `allow_members_move_to_done`)
  - `POST /{card_id}/archive`: `{ archived: bool }`
- **Voice streaming** (`GET /api/v1/voice/{message_id}`): supports HTTP `Range` requests for seeking; `POST /{message_id}/transcribe` requires `STT_API_URL`.
- **Link preview** (`GET /api/v1/link-preview?url=...`): authenticated, SSRF-safe, returns `{ url, site_name, title, description }` or empty when unavailable.
- **Health & Readiness:**
  - `GET /health` → `200 { "status": "ok" }`
  - `GET /readyz` → `200 { "status": "ready", "postgres": "ok", "redis": "ok" }` or `503 degraded`

## WebSocket Protocols

### Control & Realtime (`GET /ws/v1?ticket=<single_use_ticket>`)
- Tagged JSON (`"type": "<snake_case>"`).
- **Client → Server:** `hello`, `ping`, `typing`, `mark_read`, `call_media_state`, `call_board_cursor`.
- **Server → Client:** `hello`, `pong`, `error`, `message_created`, `message_updated`, `message_deleted`, `message_pinned`, `message_unpinned`, `message_reactions_updated`, `user_typing`, `read_pointer_updated`, `unread_count_updated`, `presence_changed`, `status_changed`, `poll_updated` (private `poll` omitted in shared broadcasts), `chat_updated`, `chat_permissions_updated`, `chat_removed`, `workspace_state_updated`, `user_roles_changed`, `call_invited`, `call_state_updated`, `call_ended`, `call_chat_message`, `call_participant_state`, `call_board_updated`, `call_board_cursor`, `kanban_updated`.

### Call Audio Binary Relay (`GET /ws/v1/calls/{call_id}/audio?ticket=<single_use_ticket>`)
- Requires valid single-use Redis ticket + `verify_audio_member(call_id, user_id)`.
- **Client → Server:** `[seq: u32 BE][opus_bytes (1..=1500)]` (`5..=1504` bytes total; out-of-range frames dropped).
- **Server → Peers:** `[sender_user_id: u64 BE][seq: u32 BE][opus_bytes]` (outbound queue cap `24` packets per peer).
- Supports standard WS `Ping`/`Pong`/`Close`.

### Call Screen-Share Binary Relay (`GET /ws/v1/calls/{call_id}/screen?ticket=<single_use_ticket>`)
- Requires valid single-use Redis ticket + `verify_audio_member(call_id, user_id)`.
- Only the authoritative active `CallPresentationKind::Screen` presenter may publish frames (cached `350ms` in `CallScreenHub`, invalidated on stop/switch); frames are rejected once server-stamped `expires_at` has elapsed.
- **Client → Server:** `[seq: u32 BE][width: u16 BE][height: u16 BE][jpeg_bytes]` (`9..=1 MiB`).
- **Server → Peers:** `[presenter_user_id: u64 BE][seq: u32 BE][width: u16 BE][height: u16 BE][jpeg_bytes]` (queue cap `2` dropping stale frames; caches latest frame for late joiners).

### Call Presentation Stage (`GET/PUT/DELETE /api/v1/calls/{call_id}/presentation`, `POST .../presentation/action`)
- Mutually exclusive `CallPresentationKind`: `whiteboard`, `kanban { department_id }`, `screen`, `timer { duration_secs, remaining_secs, running, updated_at_ms }`, or `poker { topic, revealed, voted_user_ids, revealed_votes }`.
- `poker.revealed_votes` uses stringified `UserId` keys on the wire (for `serde` internal-tag compatibility) and stays empty server-side until `revealed == true`.
- `PUT` accepts `{ kind, force, max_duration_secs? }`: returns `409 Conflict` if another participant is presenting and `force == false`. For `screen`, `max_duration_secs` (`60..=14400`) stamps `expires_at: Option<DateTime<Utc>>`.
- `POST /api/v1/calls/{call_id}/presentation/action` accepts `CallActivityAction` (`timer_toggle`, `timer_reset`, `poker_vote`, `poker_reveal`, `poker_reset`) from call participants and broadcasts `CallPresentationUpdated`.
- `DELETE` allowed for presenter, call initiator, chat admin/owner, or global admin; auto-clears on presenter leave/kick or call end.
- Broadcasts `ServerEvent::CallPresentationUpdated { call_id, presentation }` (Redis key `call:{call_id}:presentation`).

## Prometheus Metrics (`GET /metrics`)
Content-Type: `text/plain; version=0.0.4; charset=utf-8`. Excludes `/ws/`, `/metrics`, `/health`, `/readyz` from HTTP request counters.
- `messenger_process_uptime_seconds` (gauge)
- `messenger_ws_active_connections` (gauge)
- `messenger_ws_connections_total` (counter)
- `messenger_calls_active_total` (gauge, from `call_history` started within 12h with `ended_at IS NULL`)
- `messenger_calls_audio_rooms` / `messenger_calls_audio_peers` (gauges)
- `messenger_http_requests_total{status_class="2xx|3xx|4xx|5xx|other"}` (counter)
- `messenger_http_errors_total` (counter, `4xx + 5xx`)
- `messenger_http_request_duration_seconds` (histogram: buckets, `_sum`, `_count`)
