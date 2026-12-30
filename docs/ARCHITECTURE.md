# Architecture — messenger-rs («ВнутрьСеть»)

Full architectural overview of the Rust workspace (`edition = "2024"`, `resolver = "3"`, `#![forbid(unsafe_code)]`).

## System Topology
```mermaid
flowchart LR
    Desktop["messenger-desktop (Iced 0.14)"] --> Core["messenger-client-core"]
    Core --> Media["messenger-media-engine"]
    Core -->|"REST /api/v1 (TLS/HTTP)"| API["messenger-server-api (axum 0.8)"]
    Core -->|"WS /ws/v1 (single-use ticket)"| API
    Core -->|"Binary WS /ws/v1/calls/{id}/audio"| API
    Core --> SQLite["SQLite WAL + FTS5 + outbox"]
    Core --> Keyring["OS Keyring (keyring v3)"]
    API --> App["messenger-server-app (use-cases & ports)"]
    App --> Domain["messenger-domain (pure ACL & invariants)"]
    App --> Infra["messenger-server-infra (adapters)"]
    Infra --> PG["PostgreSQL 17"]
    Infra --> Redis["Redis 7.4"]
    Infra --> FS["uploads/ (files, avatars, voices)"]
    Infra --> LK["LiveKit SFU + coturn"]
    API -.->|"optional STT_API_URL"| STT["OpenAI-compatible STT"]
```

## Crate Layering Rules
- **`messenger-protocol`**: wire DTOs, `PROTOCOL_VERSION`, enums (`snake_case`), tuple IDs (`UserId(i64)` etc.). Zero I/O or UI deps.
- **`messenger-domain`**: pure entities, validation, ACL (`permissions.rs`), `DomainError`. Zero external deps.
- **`messenger-server-app`**: use-case services and repository/realtime traits (`ports.rs`). Never talks to SQL/Redis directly.
- **`messenger-server-infra`**: concrete adapters (`sqlx` Postgres repos, Redis presence/tickets/pub-sub/board/link-preview cache, `argon2`, `jsonwebtoken`, `image` WebP thumbnails, `LiveKit` Twirp client, HMAC-SHA1 `coturn`).
- **`messenger-server-api`**: HTTP/WS router (`build_router`), `CurrentUser` JWT extractor, `ApiError` → `ProblemDetails`, post-auth `RateLimiter`, `ServerMetrics`, embedded `migrations.rs`, background workers, CLI binaries (`create_admin`, `seed_dev`).
- **`messenger-media-engine`**: pure-Rust 48 kHz / 20 ms (`960` samples) Ogg/Opus framing, RMS waveform, `nnnoiseless` RNNoise + VAD, lock-free `rtrb` ring buffers, `MultiPeerAudioMixer` with PLC.
- **`messenger-client-core`**: headless client library with separate `api` and `downloads` HTTP clients, single-flight refresh, WS reconnect loop, SQLite WAL cache & offline outbox, OS keyring.
- **`messenger-desktop`**: thin `Iced 0.14` shell consuming `client-core` and `media-engine`.

## Startup & Shutdown Sequence (`crates/server-api/src/main.rs`)
1. Initialize `tracing_subscriber` (`RUST_LOG`, default `info`).
2. Load and validate `ServerConfig::from_env()` (requires `DATABASE_URL`, `REDIS_URL`, `JWT_SECRET`).
3. Ensure `uploads_dir` exists.
4. Connect PostgreSQL pool (`max_connections = 32`, `acquire_timeout = 5s`).
5. Run `migrations::run_startup_migrations(&pool)` (auto-adopts pre-tracker DBs via `adopt_existing_schema`, then runs `MIGRATOR`).
6. Connect Redis `ConnectionManager` and wire `AppState` (`Argon2PasswordHasher`, `JwtTokenIssuer`, `LiveKitConfig`, `RateLimitConfig`, `ServerMetrics`).
7. Spawn background workers:
   - `spawn_file_maintenance` (`30s`): reaps expired `pending_uploads`, deletes due `file_deletion_outbox` files (batch `50`), expires temporary user statuses.
   - `spawn_scheduled_dispatcher` (`5s`): claims up to `20` due rows (`FOR UPDATE SKIP LOCKED`), sends via `send_message_with_silent`.
8. Bind `0.0.0.0:<API_PORT>` and serve `build_router(state, &cfg.allowed_origins)` with `ConnectInfo<SocketAddr>`.
9. On `Ctrl+C`, broadcast `shutdown_tx` so workers exit cleanly.

## Key Runtime Flows

### Auth, Refresh & WS Ticket
```mermaid
sequenceDiagram
    participant C as Client (client-core)
    participant A as Server API
    participant R as Redis
    participant P as PostgreSQL
    C->>A: POST /api/v1/auth/login
    A->>P: verify Argon2id + create refresh_tokens row
    A-->>C: access JWT + HttpOnly refresh cookie
    C->>A: POST /api/v1/auth/ws-ticket (Bearer JWT)
    A->>R: store single-use ticket (short TTL)
    A-->>C: ticket
    C->>A: GET /ws/v1?ticket=...
    A->>R: consume_ticket (atomic GETDEL)
    A-->>C: ServerEvent::Hello
```
- Concurrent `401` responses in `client-core` trigger **exactly one** `/api/v1/auth/refresh` (double-checked single-flight lock).
- Reusing a rotated refresh token triggers family revocation in PostgreSQL.
- Access JWT is never placed in WebSocket query strings.

### Message Send, Live Fan-Out & Offline Outbox
1. REST `POST /api/v1/chats/{chat_id}/messages` validates membership, chat permissions (`allow_members_send`), optional `reply_to_message_id` / `forwarded_from_id` (source-chat membership check), and attaches `pending_uploads` atomically.
2. Persisted in PostgreSQL; `chats.last_message_id`/`last_message_at` updated.
3. Published via Redis Pub/Sub → WS dispatcher fans out `ServerEvent::MessageCreated` (and `UnreadCountUpdated`).
4. Desktop updates feed window (virtualized bidirectional window up to `240` messages); when offline, `client-core` persists pending entries in SQLite `outbox`.

### Calls & Whiteboard
- **Signaling & history:** REST `/api/v1/chats/{chat_id}/calls` and `/api/v1/calls/{call_id}/*` manage `call_history`, participants, and `CallInvited`/`CallStateUpdated`/`CallEnded` WS broadcasts.
- **Media:** LiveKit SFU tracks with HMAC-SHA1 `coturn` fallback; secondary authenticated binary WS relay `/ws/v1/calls/{call_id}/audio` forwards `[sender_user_id: u64 BE][seq: u32 BE][opus_bytes]`.
- **Whiteboard:** operations (`POST /api/v1/calls/{call_id}/board/op`) persist LWW state in Redis (auto-cleaned after call) and broadcast `CallBoardUpdated`; ephemeral cursors travel over `/ws/v1` (`CallBoardCursor`).
- **Call chat:** temporary per-call chat (`/api/v1/calls/{call_id}/chat`), cleared after call ends.

### Department Kanban Sync
- All mutations go through `KanbanService` (`crates/server-app/src/kanban.rs`) enforcing department access, head/admin policy checks, WIP limits `1..=100`, and `require_due_date`.
- Mutations record `admin_audit_logs` with explicit `department_id` (`kanban.settings` uses `target_type = "department"`; card events use `target_type = "kanban_card"`) and emit `ServerEvent::KanbanUpdated { department_id }`.
