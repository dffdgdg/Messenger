# AGENTS.md — messenger-rs («ВнутрьСеть»)

Compact onboarding guide for coding agents. Keep changes minimal, verified, and free of AI features.
For full repo index and deep references see [docs/INDEX.md](docs/INDEX.md):
- [docs/MAP.md](docs/MAP.md) — crates, migrations `0001..0013`, HTTP/WS routes, test summary
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) — topology, Mermaid flows, startup/shutdown
- [docs/SECURITY_AND_RBAC.md](docs/SECURITY_AND_RBAC.md) — ACL matrix, auth, SSRF/CSV/path/rate-limit guards
- [docs/API_REFERENCE.md](docs/API_REFERENCE.md) — v1 contracts, errors, pagination, audio frames, metrics
- [docs/SCHEMA.md](docs/SCHEMA.md) — PostgreSQL 17 tables, FKs, audit SQL semantics
- [docs/CLIENT_CORE.md](docs/CLIENT_CORE.md) — `client-core` & `media-engine` internals
- [docs/DESKTOP_STATE.md](docs/DESKTOP_STATE.md) — Iced enums, `ui_state_*.json`, hotkeys, hotspots
- [docs/CONFIG_AND_OPS.md](docs/CONFIG_AND_OPS.md) — env vars (defaults only), CLI bins, Docker, packaging
- [docs/TESTING.md](docs/TESTING.md) — all `89` tests & manual GUI smoke checklist
- [docs/USER_GUIDE.md](docs/USER_GUIDE.md) — Russian end-user guide
- [docs/ROADMAP.md](docs/ROADMAP.md) — completed milestones & backlog (no AI)

## Hard Constraints
- **Active repo:** `C:\Users\dsasa\Downloads\messenger-rs` (`edition = "2024"`, `resolver = "3"`).
- **Legacy .NET app** `C:\Users\dsasa\Downloads\Messenger`: strictly **read-only**, never edit.
- **No AI features** — do not add LLM/AI integrations.
- **Secrets:** never print values from `deploy\.env` and never include a real `.env` in `dist\` or `.zip`.
- **Processes & data:** never force-kill running `messenger-desktop.exe` / `messenger-server-api.exe`; never wipe Postgres data.
- **Lints (workspace `Cargo.toml`):** `unsafe_code = "forbid"`, `missing_debug_implementations = "warn"`, `clippy::all` + `clippy::pedantic` = `warn`, `unwrap_used = "deny"`, `expect_used = "warn"`.
- **User language:** respond concisely in Russian with `file:///` links (forward slashes).

## Environment & Shell
- Windows PowerShell 5.1: no `&&` / `||` — chain with `;` and check `$LASTEXITCODE`.
- Check running binaries without failing on empty match:
  ```powershell
  $p = @(Get-Process -Name 'messenger-desktop','messenger-server-api' -ErrorAction SilentlyContinue)
  ```
- Docker containers: `messenger-rs-db` (PostgreSQL 17 on `127.0.0.1:5432`), `messenger-rs-redis` (Redis 7.4 on `127.0.0.1:6379`).
- Integration tests need `TEST_DATABASE_URL` and `TEST_REDIS_URL` built from `deploy\.env` (escape password with `[uri]::EscapeDataString` in PowerShell, never echo values).

## Essential Commands
```powershell
# Fast desktop check
cargo fmt --all; cargo clippy -p messenger-desktop --all-targets -- -D warnings; cargo test -p messenger-desktop -- --test-threads=1

# Full workspace check (with TEST_DATABASE_URL / TEST_REDIS_URL set)
cargo fmt --all -- --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace -- --test-threads=1

# Release builds (only when matching .exe is NOT running)
cargo build --release -p messenger-server-api -p messenger-desktop

# Installer (requires Inno Setup ISCC.exe)
powershell -ExecutionPolicy Bypass -File packaging\build_installer.ps1
```

## Key Architecture Rules & Gotchas
1. **Token efficiency:** read targeted ranges (`StartLine`/`EndLine`) or grep first — `whiteboard.rs` (2.5k) and `feed.rs` (2.4k) are the largest remaining single files (`app_update/`, `app_tasks/`, and `view_pages/modals/` are already split by domain).
2. **Migrations:** add SQL file `migrations/00XX_name.sql` **and** add its adoption sentinel in `crates/server-api/src/migrations.rs` (`adopt_existing_schema`). Server applies embedded `sqlx::migrate!` on startup.
3. **Admin RBAC:** `is_admin` JWT claim comes from belonging to a department with `is_admin_department = true` (`0002_admin_department.sql`), not only `users.is_admin = true`.
4. **Audit log `target_type` & linking:**
   - `user.*` → `"user"`
   - `department.*` and **`kanban.settings`** → `"department"` (`kanban.settings` intentionally sits under `Отделы`, not `Канбан`, to match server SQL `WHERE l.target_type = 'kanban_card'`).
   - `kanban.{create,update,move,archive,unarchive,delete}` → `"kanban_card"`
   - Keep `AUDIT_ACTION_OPTIONS` in `crates/desktop/src/types.rs` aligned with server `routes/{admin,departments,kanban}.rs`.
   - In `view_pages/picker.rs`, always call `.enumerate()` **before** `.filter(...)` on `AUDIT_ACTION_OPTIONS` so `PickerItemId::AuditAction(idx)` stays stable.
5. **CSV export safety:** UTF-8 BOM + RFC 4180 + formula-injection `'` guard (see audit and kanban export routes).
6. **Client errors:** HTTP 403 maps to `ClientError::Forbidden(_)`, not `ClientError::Api { status: 403, .. }`.
7. **IDs in `messenger-protocol`:** tuple newtypes like `UserId(i64)` / `DepartmentId(i64)` with `.get()` (no `::new`).
8. **Iced overlays:** context menus that must escape a bubble's bounds belong in a feed-level `stack!` (see `render_message_context_menu_overlay` in `view_chat/feed.rs`).
9. **Test DB cleanup:** `admin_audit_logs` uses column `actor_id` (not `actor_user_id`).

## Where to Edit Common Features
- **Protocol contracts:** `crates/protocol/src/{user,chat,message,department,kanban,call,ws,enums,ids}.rs`
- **Domain rules / ACL / IDs:** `crates/domain/src/`
- **Server use-cases & ports:** `crates/server-app/src/` (especially `ports.rs`, `kanban.rs`)
- **DB repositories / Redis / LiveKit:** `crates/server-infra/src/` (`audit_repo.rs`, `kanban_repo.rs`, etc.)
- **HTTP / WS routes:** `crates/server-api/src/lib.rs` + `crates/server-api/src/routes/`
- **Headless client API / WS / SQLite cache:** `crates/client-core/src/` (`features_api.rs`, `auth.rs`, `cache.rs`)
- **Desktop state & actions:** `crates/desktop/src/{types,actions,app_ws}.rs` + `crates/desktop/src/app_update/` + `crates/desktop/src/app_tasks/`
- **Desktop views:** `crates/desktop/src/view_chat/` and `crates/desktop/src/view_pages/`

## Verification Notes
- Never claim manual GUI testing or clean-machine `.zip` testing when only automated checks/builds ran.
- Keep `dist\messenger-rs-windows-x64\` and `dist\messenger-rs-windows-x64.zip` in sync when updating release binaries or `README.md`; verify `0013_audit_log_department.sql` is present and no real `.env` is bundled.
- Update this file and the matching `docs/*.md` whenever you add migrations, env vars, routes, WS events, or change key invariants.
