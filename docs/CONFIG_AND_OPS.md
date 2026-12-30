# Config, Operations & Packaging — messenger-rs

Verified from `crates/server-api/src/{config,main,workers,metrics}.rs`, `deploy/{.env.example,docker-compose.yml}`, and `packaging/build_installer.ps1`. **Never record or print real secrets from `deploy/.env`.**

## Server Environment Variables
| Variable | Required | Default | Notes |
|---|---|---|---|
| `DATABASE_URL` | yes | — | PostgreSQL 17 connection URI |
| `REDIS_URL` | yes | — | Redis 7.4 connection URI |
| `JWT_SECRET` | yes | — | Validated (`>= 32` bytes recommended) |
| `API_PORT` | no | `8080` | Bind address `0.0.0.0:<port>` |
| `ACCESS_TOKEN_TTL_SECONDS` | no | `900` | JWT access TTL |
| `COOKIE_SECURE` | no | `true` | `false`/`0`/`no` disables (local HTTP) |
| `ALLOWED_ORIGINS` | no | empty | Comma-separated origins; `*` is rejected |
| `UPLOADS_DIR` | no | `uploads` | Root for uploads/avatars/voices |
| `MAX_UPLOAD_BYTES` | no | `104857600` (100 MiB) | Per-file upload cap |
| `MAX_AVATAR_BYTES` | no | `10485760` (10 MiB) | Avatar upload cap |
| `API_RATE_LIMIT_PER_MIN` | no | `300` | Per-user post-auth rate limit |
| `AUTH_RATE_LIMIT_PER_MIN` | no | `30` | Per-IP auth rate limit |
| `TRUSTED_PROXIES` | no | empty | Comma-separated `IpAddr` list for `X-Forwarded-For` |
| `LIVEKIT_URL` | no | empty | Client SFU WS URL (e.g. `ws://127.0.0.1:7880`) |
| `LIVEKIT_API_URL` | no | derived from `LIVEKIT_URL` | Replaces `ws(s)://` → `http(s)://` |
| `LIVEKIT_API_KEY` / `LIVEKIT_API_SECRET` | no | empty | Required for LiveKit calls |
| `TURN_URLS` | no | empty | Comma-separated TURN URIs |
| `TURN_SECRET` | no | `None` | HMAC-SHA1 `coturn` shared secret |
| `STT_API_URL` | no | `None` | Optional OpenAI-compatible `/v1/audio/transcriptions` (e.g. local `whisper.cpp`) |
| `STT_MODEL` | no | `whisper-1` | Sent in STT multipart form |
| `STT_API_KEY` | no | `None` | Optional bearer token for STT endpoint |

## CLI Binaries (`crates/server-api/src/bin/`)
- **`create_admin`**: requires `DATABASE_URL`, `ADMIN_USERNAME`, `ADMIN_PASSWORD` (`>= 8` chars).
- **`seed_dev`**: requires `DATABASE_URL`; optional `SEED_PASSWORD` (default `DevPass!123`), `UPLOADS_DIR` (default `uploads`). Creates demo department `Дирекция` with `is_admin_department = true`.

## Docker Compose (`deploy/docker-compose.yml`)
- Default: `postgres` (`messenger-rs-db`, `127.0.0.1:5432`, 1G RAM) + `redis` (`messenger-rs-redis`, `127.0.0.1:6379`, AOF, 512M RAM).
- Profile `calls`: `livekit` (`7880`, `7881`, `50000-50200/udp`) + `coturn` (`3478/tcp+udp`, `49160-49200/udp`).
- Profile `app`: `api` (`127.0.0.1:8080`, builds `deploy/Dockerfile.server`, volume `uploads`).
- Copy `deploy/.env.example` → `deploy/.env` before starting (`EXTERNAL_IP` required for `calls`).

## Runtime Background Workers & Observability
- `spawn_file_maintenance` (every `30s`, `workers.rs`): reaps expired `pending_uploads`, deletes due `file_deletion_outbox` items (batch `50`, path-traversal guarded via `resolve_under_root`), expires temporary user statuses.
- `spawn_scheduled_dispatcher` (every `5s`, `workers.rs`): claims up to `20` due rows (`FOR UPDATE SKIP LOCKED`), dispatches via `send_message_with_silent`, marks `sent` or `failed`.
- `GET /health` — liveness; `GET /readyz` — checks PG + Redis; `GET /metrics` — lock-free Prometheus exposition (`ws_active`, HTTP counts/errors/latency, excludes `/ws/`, `/metrics`, `/health`, `/readyz` from HTTP request counters).
- Postgres pool: `max_connections = 32`, `acquire_timeout = 5s`.

## Local Launch & Packaging Checklist
- `start_server.bat [debug]` — starts Docker PG/Redis if stopped, reads `deploy\.env`, auto-detects LiveKit, runs release (or debug) server.
- `start_clients.bat [debug] [profile]` — launches `alice` & `bob` by default (or a single profile).
- `packaging\build_installer.ps1 [-Build]` — compiles `packaging\installer.iss` via Inno Setup 6 (`ISCC.exe`) → `dist\VnutrSet-Setup-<ver>-x64.exe` with SHA256.
- Distribution zip `dist\messenger-rs-windows-x64.zip`: always verify `0013_audit_log_department.sql` is present and **no** real `.env` file is included.
