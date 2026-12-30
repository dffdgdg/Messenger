# Client Core & Media Engine — messenger-rs

Technical reference for `crates/client-core` and `crates/media-engine` (zero GUI dependencies).

## `crates/client-core` Modules
| File | Responsibility |
|---|---|
| `lib.rs` | `ClientConfig` budgets & module exports |
| `http.rs` | Separate `reqwest::Client` instances: API client (`15s` timeout) vs downloads client (no total cutoff, `60s` read timeout, `5s` connect timeout) |
| `auth.rs` | `AuthSessionManager`: login, logout, single-flight token refresh (concurrent 401s coalesce into one `/refresh`), session listing/revocation, password change, WS ticket issuance |
| `api.rs` | Core REST helpers (chats, messages, pagination, read receipts, members) |
| `features_api.rs` | Extended REST API (search, polls, departments, admin users, audit log filtered list & export, kanban v1/v2 CRUD/checklists/comments/settings/export, scheduled messages, folders, link preview, voice, calls, board ops) |
| `ws.rs` | `spawn_ws_loop` with single-use tickets, `25s` heartbeat ping/watchdog, exponential reconnect backoff (`1s..30s`), emits `WsConnectionEvent` |
| `cache.rs` | Single-writer SQLite WAL cache (`chats`, `messages` + FTS5, `outbox`, `downloaded_files`) with multi-statement transactions |
| `storage.rs` | OS credential vault (`keyring` v3) for refresh/session secrets |
| `error.rs` | `ClientError::{InvalidUrl, Unauthorized, Forbidden, Api { .. }, Network, Serialization, Storage, WebSocket}` |

### Default `ClientConfig` Budgets (`lib.rs`)
- `api_timeout`: `15s`
- `connect_timeout`: `5s`
- `download_read_timeout`: `60s`
- `max_concurrent_downloads`: `3`
- `image_mem_cache_bytes`: `64 MiB`
- `image_disk_cache_bytes`: `256 MiB`
- `ws_heartbeat_interval`: `25s`
- `ws_reconnect_min_backoff` / `max_backoff`: `1s` / `30s`

### Local SQLite Cache Tables (`cache.rs`)
- `chats` — cached chat summaries & last message metadata.
- `messages` — local message history window & search index (FTS5).
- `outbox` — persistent offline outbound message queue (`OutboxItem`).
- `downloaded_files` — remembered local file paths so re-opening doesn't re-download.

## `crates/media-engine` Modules
Constants (`lib.rs`): `SAMPLE_RATE_HZ = 48_000`, `FRAME_DURATION_MS = 20`, `FRAME_SAMPLES = 960`, `VOICE_MESSAGE_BITRATE_BPS = 24_000`.

| File | Responsibility |
|---|---|
| `ogg_opus.rs` | Streaming Ogg/Opus (RFC 7845) encode/decode for voice messages |
| `waveform.rs` | Quantized RMS peak extraction (`0..=255` `BYTEA` stored in `voice_messages.waveform`) |
| `dsp.rs` | `nnnoiseless` RNNoise denoising + VAD |
| `ringbuf.rs` | Lock-free SPSC ring buffers (`rtrb`) — zero heap allocations in audio callbacks |
| `mixer.rs` | `MultiPeerAudioMixer` — one independent Opus decoder per remote participant with PLC |

## Desktop Integration (`crates/desktop`)
- `audio.rs` wraps `media-engine` for recording/playback with speed scaling (`1× / 1.5× / 2×`) and auto-next.
- `call_audio.rs` handles pack/unpack + mixing over `/ws/v1/calls/{call_id}/audio` and LiveKit device switching.
- `gif_anim.rs` decodes GIF magic headers and frames for feed and pinned-message drawer playback.
- `whiteboard.rs` & `whiteboard_export.rs` implement Excalidraw-style canvas, hit-testing, versioned diff ops, SVG and PNG export.
