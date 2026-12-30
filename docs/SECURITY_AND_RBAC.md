# Security, RBAC & Invariants — messenger-rs

Verified directly from `crates/domain/src/permissions.rs`, `crates/server-app/src/kanban.rs`, `crates/server-api/src/{rate_limit,lib,auth_extractor}.rs`, and `crates/server-infra/src/{security,link_preview}.rs`.

## RBAC & Roles Matrix
| Capability | Source of Truth | Rules |
|---|---|---|
| Global Admin (`is_admin`) | Belonging to a department with `departments.is_admin_department = true` (`0002`) | Computed into JWT `roles.is_admin` claim; can manage all users, departments, audit logs, chats, and kanban boards. |
| Department Head (`is_department_head`) | `departments.head_id = user.id` | A user may head **multiple** departments simultaneously (`Actor::can_manage_department`). |
| Chat Role (`ChatRole`) | `chat_members.role` | `Owner` > `Admin` > `Member`. |
| Add chat member | `ensure_can_add_member` | Never allowed in `Direct`. Allowed for global admin or chat `Admin`/`Owner` (and gated by `allow_members_add` where configured). |
| Remove chat member | `ensure_can_remove_member` | Never in `Direct`. Self-leave allowed for any non-direct member. `Owner` removes `Admin`/`Member`; `Admin` removes `Member`; global admin removes any. |
| Forward message | `ensure_can_forward_from_source` | Requires membership in the **source** chat (prevents IDOR leaks). |
| Edit message | `ensure_can_edit_message` | Message author only (`sender_id == Some(actor_id)`). |
| Delete message | `ensure_can_delete_message` | Author, chat `Admin`/`Owner`, or global admin. |
| Pin / unpin message | `ensure_can_pin_message` | Chat `Admin`/`Owner` or global admin (plus chat permission `allow_members_pin` override where enforced). |
| Chat granular permissions (`0005`) | `chats.allow_members_{send,poll,pin,add}` | Live-synced via `ServerEvent::ChatPermissionsUpdated`. |
| Polls | `validate_poll_vote` | Blocks voting when closed (`409 Conflict`), deduplicates options, validates option belongs to poll, enforces `allows_multiple_answers`. Shared WS broadcasts omit private `poll` payload so votes never leak. |
| Saved Messages (`0006`) | `chats.is_saved_messages` | Private to owner; partial unique index enforces 1 per user. |
| Scheduled messages (`0008`) | `scheduled_messages.sender_id` | Strictly private to author; never visible to other chat members before dispatch. |
| Kanban manager | `is_dept_manager` (`kanban.rs`) | Global admin or `dept.head_id == Some(actor.user_id)`. Always allowed to edit settings/WIP limits, bypass member restrictions, delete/archive any card. |
| Kanban member policies (`0012`) | `kanban_board_settings` | `allow_members_create`, `allow_members_edit_others`, `allow_members_move_to_done`, `allow_members_delete_own`, `require_due_date`, column WIP limits (`1..=100` or `NULL`). |

## Authentication & Sessions
- Passwords hashed with **Argon2id** (`Argon2PasswordHasher`).
- Access tokens: signed **JWT** (`JWT_SECRET`, validated `>= 32` chars via `validate_secret`), default TTL `900s`.
- Refresh tokens: opaque random value, stored as 32-byte SHA-256 `token_hash` in `refresh_tokens`, sent in `HttpOnly` cookie (`COOKIE_SECURE=true` by default; disable only for local HTTP).
- **Rotation & reuse detection:** each `/refresh` marks old token `used_at` and links `replaced_by_token_id`; presenting a reused token revokes the entire `family_id`.
- **Sessions UI:** `/api/v1/auth/sessions`, `DELETE /sessions/{family_id}`, `POST /sessions/revoke-others`.
- **WebSockets:** `/ws/v1` and `/ws/v1/calls/{call_id}/audio` consume single-use Redis tickets issued via `POST /api/v1/auth/ws-ticket` (JWT never travels in query strings).
- **Call audio sender integrity:** server always prepends `sender_user_id` (`u64 BE`) from the consumed Redis ticket, never trusting client bytes.

## Rate Limiting & Network Boundaries
- **Post-auth limiter (`rate_limit.rs`):** fixes legacy .NET ordering bug — `check_user` runs strictly **after** `CurrentUser` JWT extraction (`API_RATE_LIMIT_PER_MIN`, default `300/min`).
- **Unauthenticated auth endpoints:** `check_ip` (`AUTH_RATE_LIMIT_PER_MIN`, default `30/min`), returning `429` + `Retry-After` + `ProblemDetails` (`RateLimited`). Table capped at `MAX_TRACKED_KEYS = 16_384`.
- **`TRUSTED_PROXIES`:** `X-Forwarded-For` is honored only when peer IP is listed in `TRUSTED_PROXIES`.
- **CORS:** empty `ALLOWED_ORIGINS` = no cross-origin allowlist; wildcard `*` is explicitly **rejected** at startup. When configured, allows credentials only for explicit origins and `Authorization`/`Content-Type`.
- **Security headers:** `X-Content-Type-Options: nosniff` and `X-Request-Id` propagation (`build_router`).

## Input, File & Export Hardening
- **Uploads:** magic-byte MIME sniffing (`infer`), `MAX_UPLOAD_BYTES` (100 MiB) / `MAX_AVATAR_BYTES` (10 MiB), atomic consumption of `pending_uploads` (`token_hash` SHA-256), avatars normalized to WebP.
- **Path traversal guard:** `resolve_under_root(root, relative_key)` (`crates/server-infra/src/security.rs`) guards file downloads, voice streams, STT reads, and `file_deletion_outbox` deletions.
- **SSRF protection (`link_preview.rs`):**
  - Allows only `http`/`https` without embedded credentials, `<= 2048` chars.
  - Blocks `localhost`, `.localhost`, `.local`, loopback, RFC 1918 private, link-local (`169.254.0.0/16`, `fe80::/10`), CGNAT (`100.64.0.0/10`), benchmark (`198.18.0.0/15`), multicast, broadcast, unspecified, reserved (`>= 240.0.0.0`), IPv6 ULA (`fc00::/7`), doc ranges (`2001:db8::/32`), and IPv4-mapped IPv6 wrappers.
  - Pins resolved `SocketAddr` into `reqwest::Client::resolve` (blocks DNS rebinding).
  - Disables auto-redirects; manually validates up to `3` hops; accepts only `text/html` / `application/xhtml+xml`; `256 KiB` body cap; `4s` timeout; Redis cache (`6h` positive / `10m` negative).
- **SQL & search escaping:** parameterized `sqlx` queries everywhere; `ILIKE` in `audit_repo.rs` escapes `\`, `%`, `_` with `ESCAPE '\'`.
- **CSV export guard:** both audit log and kanban exports emit UTF-8 BOM (Excel Cyrillic support), RFC 4180 quoting, and prefix formula-leading characters (`=`, `+`, `-`, `@`, `\t`, `\r`) with `'`.
- **Secrets handling:** real `.env` is never bundled in `dist\` or `.zip` and never printed in logs/docs.
- **Desktop credential storage:** `keyring` v3 OS credential vault instead of reversible hardcoded keys.
- **Static safety:** `#![forbid(unsafe_code)]`, `unwrap_used = "deny"`, `clippy::pedantic`.
