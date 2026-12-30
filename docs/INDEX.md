# Documentation Index — messenger-rs («ВнутрьСеть»)

All project documentation is split into compact, topic-focused files so humans and agents only load what they need.

| Document | Audience | Contents |
|---|---|---|
| [../README.md](../README.md) | Overview | Project summary, features, quick start (Windows `.bat`), build & check commands |
| [../AGENTS.md](../AGENTS.md) | Agents | Hard constraints, PowerShell/Docker rules, key gotchas, where to edit |
| [MAP.md](MAP.md) | Devs / Agents | Workspace crates, migrations `0001..0013` + sentinels, full HTTP/WS route list, desktop modules, audit action codes, test summary |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Devs / Architects | Topology & sequence Mermaid diagrams, layer rules, startup/shutdown, auth/WS/messaging/calls/kanban flows |
| [SECURITY_AND_RBAC.md](SECURITY_AND_RBAC.md) | Security / Devs | Roles & ACL matrix, JWT/refresh rotation, WS tickets, post-auth rate limiter, SSRF/path-traversal/CSV/upload guards |
| [API_REFERENCE.md](API_REFERENCE.md) | Devs / Integrators | Protocol v1 conventions, `ProblemDetails` mapping, pagination/export params, binary call-audio frames, Prometheus metrics |
| [SCHEMA.md](SCHEMA.md) | Devs / DBAs | PostgreSQL 17 tables, PK/FK/constraints/indexes across `0001..0013`, audit SQL filter semantics |
| [CLIENT_CORE.md](CLIENT_CORE.md) | Client Devs | `client-core` budgets/HTTP/WS/SQLite WAL/keyring + `media-engine` Ogg/Opus/RNNoise/mixer |
| [DESKTOP_STATE.md](DESKTOP_STATE.md) | UI Devs | `Iced` enums, linked filter invariants, `ui_state_*.json`, hotkeys, large-file line anchors |
| [CONFIG_AND_OPS.md](CONFIG_AND_OPS.md) | Ops / Devs | Env vars (defaults only, no secrets), CLI bins, Docker profiles, workers, health/readyz, packaging checklist |
| [TESTING.md](TESTING.md) | QA / Devs | All `96` tests (`64` unit + `32` integration), deterministic worker helpers, manual GUI smoke checklist |
| [USER_GUIDE.md](USER_GUIDE.md) | End Users (RU) | Chats, Markdown, media/voice, search, Kanban, calls/whiteboard hotkeys, Admin/audit filters, settings/tray |
| [ROADMAP.md](ROADMAP.md) | Planning | Completed milestones and prioritized Stage 1–5 backlog (no AI) |

## Maintenance Rule
Update the matching file(s) whenever you add migrations, env vars, routes, WS events, roles, hotkeys, or tests. Keep each file terse and factual — never put real secrets from `deploy/.env` into docs.
