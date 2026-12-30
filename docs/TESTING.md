# Testing Guide — messenger-rs

Current verified suite: **`96` tests (`64` unit + `32` real PostgreSQL 17 / Redis 7.4 integration)**.

## Running Tests (Windows PowerShell 5.1)
```powershell
# Desktop unit tests only (no Docker needed)
cargo fmt --all; cargo clippy -p messenger-desktop --all-targets -- -D warnings; cargo test -p messenger-desktop -- --test-threads=1

# Full workspace with live PostgreSQL 17 & Redis 7.4 (never print secret values!)
# Build $env:TEST_DATABASE_URL and $env:TEST_REDIS_URL from deploy\.env using [uri]::EscapeDataString
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace -- --test-threads=1
```
Always pass `--test-threads=1` for integration suites sharing PostgreSQL/Redis. Integration tests skip gracefully when `TEST_DATABASE_URL` / `TEST_REDIS_URL` are unset.

## Unit Tests (`64` total)
| Crate | Count | Highlights |
|---|---:|---|
| `desktop` | 29 | audio speed scaling & Ogg/Opus roundtrip, call audio pack/unpack/mix, procedural UI sound synthesis & category filter, screen share frame pack/unpack, presets/limits/countdown format, opaque bilinear downscale & RGB packing, emoji search & `:shortcode`, GIF anim, responsive layout, quiet hours, virtual feed window, rich text/mentions/markdown, tray icon RGBA, audit action category mapping & symmetric actor/dept relation, `ui_state` clamp/scroll restore, kanban date/label/WIP parsing, whiteboard diff/hit-test/SVG/PNG |
| `domain` | 15 | ACL (`permissions.rs`), direct/member/forward/poll invariants, multi-dept head, validation |
| `media-engine` | 7 | 20 ms frame sizing (`960` samples @ 48 kHz), Ogg/Opus, DSP, waveform, mixer (incl. mute gap & `seq` restart resync) |
| `server-infra` | 5 | SSRF blocking & Open Graph extraction (`link_preview.rs`), security helpers |
| `protocol` | 4 | `snake_case` WS/enum tags, `ServerEvent::Hello` roundtrip, `CallPresentationDto` roundtrip (all kinds incl. non-empty `revealed_votes`) |
| `client-core` | 3 | client core unit checks |
| `server-api` | 1 | Prometheus metrics collector (`metrics.rs`) |
| `server-app` | 0 | covered via integration tests |

## Integration Tests (`32` total, `crates/server-api/tests/`)
| File | Count | Test Functions |
|---|---:|---|
| `audit_filter_integration.rs` | 1 | `audit_log_advanced_filters_and_export` (category, exact/prefix action, actor, smart dept, target ID, UTC dates, escaped `ILIKE`, CSV/JSON export) |
| `auth_integration.rs` | 2 | `login_refresh_reuse_detection_and_multi_dept_head_role`, `session_limit_password_change_ban_and_ws_ticket` |
| `client_e2e.rs` | 1 | `client_core_login_coalesced_refresh_ws_and_logout` |
| `kanban_integration.rs` | 1 | `department_kanban_crud_acl_reorder_and_ws` |
| `messaging_integration.rs` | 4 | `direct_uniqueness_acl_idor_keyset_and_read_receipts`, `redis_pubsub_ws_fanout_and_kick_revocation`, `bidirectional_history_after_around_and_deleted_boundaries`, `group_chat_delete_enforces_owner_and_cleans_up` |
| `slice3a_integration.rs` | 4 | `users_profile_settings_and_status_peer_broadcast`, `search_fts_escape_cutoff_and_keyset`, `polls_anonymity_voting_rules_ws_and_close`, `departments_multi_head_rename_cycle_and_membership` |
| `slice3b_integration.rs` | 3 | `streaming_upload_magic_bytes_atomic_consume_and_range_download`, `avatar_webp_conversion_and_deletion_outbox_reaper`, `post_auth_rate_limiter_runs_after_jwt` |
| `slice3c_integration.rs` | 3 | `admin_user_provisioning_ban_role_and_password_reset`, `chat_management_mute_idor_roles_tabs_and_chat_avatar`, `status_expiry_worker_resets_and_broadcasts_to_peers` |
| `slice4a_integration.rs` | 1 | `voice_ogg_opus_upload_ws_range_and_cutoff` |
| `slice4b_integration.rs` | 1 | `livekit_sfu_calls_signaling_turn_kick_and_auto_end` (LiveKit Twirp mocks, whiteboard LWW/WS, call presentation stage `409`/force/WS/auto-clear on kick, screen `expires_at`, Poker vote privacy & reveal) |
| `slice5_integration.rs` | 11 | `reactions_toggle_persistence_validation_and_acl`, `image_thumbnail_webp_cache_and_acl`, `active_sessions_list_revoke_and_idor`, `admin_audit_log_records_and_enforces_rbac`, `chat_permissions_enforce_send_poll_pin_add`, `saved_messages_is_idempotent_and_private`, `workspace_state_syncs_folders_archive_unread_and_enforces_acl`, `scheduled_and_silent_messages_dispatch_and_enforce_privacy`, `link_preview_requires_auth_and_blocks_ssrf`, `thread_replies_and_counts_enforce_acl`, `ops_readyz_metrics_and_audit_export` |

## Deterministic Worker Helpers
Tests invoke single passes directly instead of sleeping on timers (`crates/server-api/src/workers.rs`):
- `run_file_maintenance_tick(&state)` → `(reaped_pending, deleted_outbox)` + expires temporary statuses.
- `run_scheduled_dispatch_tick(&state)` → `sent_count` (batch up to `20` due rows).

## Manual GUI Smoke Checklist (Before Release)
Automated tests do not cover Iced rendering or live OS integrations. Verify manually on a fresh build:
1. Window resize down to `360×480` and back up — side panels collapse and restore saved state.
2. Message context menu on short text, voice bubble, and tall media message — fits cleanly without clipping.
3. GIF playback in both chat feed and right-hand Pinned drawer; image zoom in lightbox (`0` resets).
4. Voice message playback at `1× / 1.5× / 2×` — progress bar scales with speed.
5. Kanban full-card drag-and-drop, WIP limit rejection, checklist/comment save, CSV/JSON export.
6. Admin Audit Log linked pickers (`Канбан` ↔ kanban card actions, `Отдел` ↔ `Сотрудник`, toast on conflict reset).
7. Clean-machine launch from `dist\messenger-rs-windows-x64.zip` (verify no `.env` bundled) and Inno Setup installer.
