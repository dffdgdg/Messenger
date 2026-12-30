# Roadmap — messenger-rs (NO AI)

Living backlog and completed-milestone log. Keep entries terse so context stays light.

## Completed Milestones
- **Core Messaging & Org (`0001`–`0009`):** auth + refresh rotation + active sessions, chats/groups/departments/Saved Messages, reactions, granular chat permissions, folders/archive/manual-unread/drafts synced via WS, silent & scheduled messages, threads, virtualized bidirectional feed window, Markdown/mentions/link-previews, polls (view results, retract before close).
- **Search, Media & Voice:** Teams-style global search (`Ctrl+K`) + linked left search (`Ctrl+F`), date jump calendar + sticky date header, WebP thumbnails, lightbox zoom, GIF playback in feed & pinned drawer, text/code preview, full grouped emoji picker + `:shortcode`, Ogg/Opus voice with waveform/speed scaling/auto-next/STT hook.
- **Calls & Whiteboard (`0010`):** LiveKit SFU + coturn, call history tab (`Ctrl+7`), temporary call chat, participants panel, per-user volume, hot audio device switching, Excalidraw-style board (top icon toolbar with hotkeys, left properties panel, live cursors, SVG/PNG export, snapshot to chat).
- **Desktop UX & Ops:** frameless window, Fluent UI System Icons (`Regular` + `Filled`), 4 themes + accent picker, compact/responsive layout (`360×480`), persisted `ui_state_*.json`, Windows tray + quiet hours + Toasts, `/readyz`, `/metrics` (Prometheus), CSV/JSON audit export.
- **Department Kanban (`0011`, `0012`):** 4 columns, full-card drag-and-drop (no arrows), WIP limits `1..=100` & head policies, checklists, comments, archival, create task from department chat, CSV/JSON export, live WS `KanbanUpdated`.
- **Advanced Linked Audit Log (`0013`, `0014`):** multi-facet server filtering (`target_type`, exact/prefix `action`, `actor_id`, smart `department_id`, `target_id`, UTC date bounds, escaped `ILIKE`), historical `department_id` persisted on `user.*` (preserving prior dept on unassign) and `department.delete` (FK dropped in `0014`), banned actors allowed in `PickerTarget::AuditActor`, clickable department badge & entity `#ID` links in audit rows, saved filter presets (`PersistedAuditPreset` in `ui_state_*.json`), removable chips, row action click filter, linked pickers (`AuditLogFilter` ↔ `AuditAction`, `AuditDepartment` ↔ `AuditActor`) with conflict-reset toasts.
- **Agent & Project Docs:** `AGENTS.md`, `docs/{MAP,SCHEMA,CONFIG_AND_OPS,DESKTOP_STATE,ROADMAP}.md`, refreshed `README.md`.

- **Modularization Complete (`app_update`, `app_tasks`, `modals`, `whiteboard`, `view_chat/feed`, `view_shell`, `view_pages/call`):** split `app_update.rs` (`5.7k` → 8 files), `app_tasks.rs` (`3.9k` → 8 files), `view_pages/modals.rs` (`3.5k` → 6 files), `whiteboard.rs` (`2 485` → 5 files), `view_chat/feed.rs` (`2 438` → 5 files), `view_shell.rs` (`2 468` → 5 files), and `view_pages/call.rs` (`2 123` → 4 files) with zero behavior change. No `2k+` files remain in `crates/desktop/src/`.
- **Discord-style Call Stage & Screen Share v2:** unified `«Показать ▾»` menu (`CallPresentationKind::{Whiteboard, Kanban, Screen, Timer, Poker}`), single active presenter enforced in Redis (`GET/PUT/DELETE /api/v1/calls/{id}/presentation`, `POST .../presentation/action`, `409` conflict + takeover prompt, auto-clear on leave/kick), `xcap` **WGC** capture (`capture_image()` ~40–47 FPS with `WGC_CAPTURE_LOCK`), single-pass opaque (`alpha = 255`) bilinear downscale, decoupled JPEG encoder, **`iced::widget::image::allocate()`** GPU pre-allocation (zero blank-frame flashes), WASAPI loopback system audio (`cpal`, post-RNNoise, live toggle), presets (`720p · 15/24 FPS`, `1080p · 15 FPS`), server-enforced time limits (`expires_at`), Timer & Planning Poker (server-side vote privacy until reveal), draggable/resizable floating PiP overlay (`240×150..720×480`), mute-gap mixer resync (`mixer.rs`), graceful `leave_call` on close/tray-quit/logout + `12s` server audio-WS disconnect cleanup.
- **System Sounds & Polished Notifications:** procedural `rodio` sound engine (`sounds.rs`: message, mention/reply, send tick, looping call ringtone, join/leave, mic mute/unmute, screen share start/stop), stacked top-right in-app notification cards (grouped `+N`, badges, 1-click open, `6s` auto-dismiss), upgraded Windows Toast (`Tag`/`Group`, `attribution`, `silent` when own cue plays, `1.5s` cooldown, max `4` procs), Settings toggles + volume + preview buttons, dev auto-login in `start_clients.bat`.

- **Android Wi-Fi MVP Scaffold (`android/`):** Kotlin + Jetpack Compose + Material 3 client (`ru.vnutrset.android`) — editable LAN server URL, Keystore refresh cookie persistence (`EncryptedSharedPreferences`), chats/search/unread/presence, feed with replies/reactions/image downloads, incoming & active Opus calls (`concentus` pure-Java + Android `AcousticEchoCanceler`/`NoiseSuppressor`), fullscreen JPEG screen-share viewer with pinch-to-zoom & FPS badge, `MessengerService` foreground service for LAN without FCM. `KeyringTokenStorage` gated for desktop targets in `client-core/src/storage.rs`; `start_server.bat` prints Wi-Fi/LAN URL. *(Requires Android Studio / SDK 35 to build APK.)*

## Planned Backlog (Priority Order)
1. **Stage 1 — Live QA & Call Quality Polish:**
   - End-to-end manual run on `alice`/`bob` (`start_clients.bat`): WGC flicker/FPS, WASAPI loopback audio, mute/unmute, auto-end call on exit, sounds/ringtone/in-app popups, Timer/Poker, PiP drag/resize.
   - Follow-ups: separate ringtone/call volume, switch screen source without stopping share, call quality pill (RTT / packet loss / jitter / bitrate), optional cursor overlay on screen share.
2. **Stage 2 — Audit & Kanban Polish:**
   - Date-picker calendar for audit log date bounds.
   - Kanban board search/filters (`Мои`, `Просроченные`, label, priority), drag drop-slot indicator + live WIP warning while dragging, jump to `source_message_id`, task timeline & notifications (respecting quiet hours).
3. **Stage 3 — Messaging & Media Reliability:**
   - Explicit `outbox` bubble states (`sending` / `retry`), unified chat media gallery (`←/→`, rotate, zoom, show in chat).
   - Search inside open thread, jump-to-next-unread hotkey, favorite GIFs, cache size limit/auto-cleanup, per-chat `"mentions only"` notification mode.
4. **Stage 4 — Whiteboard & Screen Streaming:**
   - Marquee multi-select, grouping, `Ctrl+A` / `Ctrl+C/V` / `Ctrl+D`, snap-to-grid & alignment, multi-page/frames, JSON board save/load.
   - Evaluate lower-bandwidth codec/diff tiles for multi-viewer `1080p` screen sharing.
5. **Stage 5 — Cleanup & Release Readiness:**
   - Client↔server `PROTOCOL_VERSION` mismatch banner (`/api/v1/meta`).
   - Pure unit tests for search picker linking, kanban filters, and toast cooldown logic; automated `dist\` smoke check (migrations present, no `.env`); rebuild & clean-machine test of Inno Setup installer (`packaging\build_installer.ps1`).
