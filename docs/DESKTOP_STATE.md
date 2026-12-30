# Desktop State & Navigation Map — crates/desktop

Quick reference for Iced 0.14 state, persistence, pickers, shortcuts, and large-file hotspots.

## Top-Level State (`crates/desktop/src/types.rs`)
- **`Screen`**: login vs `Workspace` (holds chat, contacts, department/kanban, calls, whiteboard, admin, modals, picker, cache, tray, WS channels).
- **`NavSection`**: `Chats`, `Contacts`, `Department`, `Calls`, `Profile`, `Settings`, `Admin`, `Call`.
- **`AdminSection`**: `Employees`, `Departments`, `AuditLog`.
- **`AuditLogFilter`**: `All`, `Users` (`"user"`), `Departments` (`"department"`), `Kanban` (`"kanban_card"`).
- **`AuditFilterField`**: `Action`, `Actor`, `Department`, `TargetId`, `DateFrom`, `DateTo`, `Query`.
- **`DeptViewMode`**: composition (`Состав`) vs Kanban (`Канбан-доска`), plus `KanbanFilterMode` and `KanbanPolicyField`.
- **`DrawerMode`**: `Info`, `Members`, `Photos`, `Files`, `Pinned`, `Polls`, `AddMember`, `Rename`, `Thread(MessageId)`.
- **`CallSidePanel`**: chat vs participants during active call.
- **`PickerTarget`** (single/multi searchable modal in `view_pages/picker.rs`): `CreateGroupMembers`, `AddEmployeeDepartment`, `EditEmployeeDepartment`, `CreateDeptParent`, `CreateDeptHead`, `EditDeptParent`, `EditDeptHead`, `AddDeptMembers`, `KanbanAssignee`, `SearchSender`, `SearchChat`, `SearchDepartment`, `AuditActor`, `AuditDepartment`, `AuditAction`.
- **`ActiveModal`**: `UserProfile`, `ConfirmDanger`, `CreateGroup`, `AddEmployee`, `EditEmployee`, `ColorPicker`, `CreateDepartment`, `EditDepartment`, `ResetPassword`, `ChangePassword`, `ForwardMessage`, `PollResults`, `MessageReactions`, `MessageReaders`, `ActiveSessions`, `TextPreview`, `CreatePoll`, `AudioDevicePicker`, `CallAudioSettings`, `ScreenSourcePicker`, `SearchFilters`, `JumpToDate`, `ManageFolders`, `SendOptions`, `ScheduledMessages`, `KanbanCard`, `KanbanSettings`.

## Linked Filter Rules (Do Not Break)
- **Search (`SearchSender` ↔ `SearchChat`)**: filtered via `known_chat_members` in `picker.rs`; conflicting peer selection resets with toast in `app_tasks.rs`.
- **Audit (`AuditLogFilter` ↔ `AuditAction`, `AuditDepartment` ↔ `AuditActor`)**:
  - Helpers live in `types.rs`: `audit_action_matches_category`, `category_for_audit_action`, `audit_user_matches_department`, `audit_department_matches_actor`.
  - Admins match all departments; non-admins match `user.department_id == dept.id || dept.head_id == user.id`.
  - `kanban.settings` belongs to `Departments` (`target_type = "department"`), never `Kanban`.
  - Always call `.enumerate()` before `.filter(...)` on `AUDIT_ACTION_OPTIONS` in `picker.rs`.

## Persisted UI State (`crates/desktop/src/ui_state.rs`)
- Stored atomically under `%LOCALAPPDATA%\messenger-rs\` (fallback `XDG_DATA_HOME`/temp):
  - `ui_state_<profile>_<user_id>.json` (`PersistedUiState`)
  - `window_state.json` / `window_state_<profile>.json` (`WindowState`: clamped `360..=3840` × `480..=2160`, `maximized`)
- Saved fields: active `section`/`admin_section`, `selected_chat_id`, `last_group_chat_id`, `last_direct_chat_id`, `selected_dept_id`, `narrow_show_list`, `unread_only`, `send_with_ctrl_enter`, `minimize_to_tray` (default `true`), `quiet_hours_{enabled,start,end}` (default `22..8`), `list_collapsed` / `list_width` (`180..=440`), `admin_sidebar_collapsed` / `admin_sidebar_width` (`160..=360`), `drawer_open` / `drawer_mode`, `collapsed_depts`, `pinned_chat_ids`, `mentioned_chat_ids`, `manual_unread_chat_ids`, `archived_chat_ids`, `chat_folders`, `chat_drafts`, `chat_scroll` (rel_y + `anchor_message_id` + `last_message_id`), `call_volumes` (`0.0..=1.5`, omits `1.0`).
- Dirty state flushes every `500ms` via `Action::FlushUiState`; tray ticks every `200ms`.

## Call Stage, Screen Share & Floating PiP (`screen_share.rs`, `types.rs`, `view_shell/call_overlays.rs`)
- **`ScreenSharePreset`**: `Smooth720` (`720p · 15 FPS`), `Fast720` (`720p · 24 FPS`), `Sharp1080` (`1080p · 15 FPS`). Uses `xcap` with **`features = ["wgc"]`** (Windows Graphics Capture): mutex-serialized `capture_image()` on cached `Monitor`/`Window` handle (avoids `xcap 0.9.11`'s WGC `video_recorder_with_options`, which stalls its 2-slot frame pool after ~2 frames), single-pass fixed-point bilinear downscale forcing `alpha = 255`, decoupled JPEG encoder thread with 1-slot latest-frame mailbox + buffer recycling, sequential WS decode mailbox (`Notify`, monotonic `seq` with restart reset), and **`iced::widget::image::allocate()`** GPU pre-allocation (`ScreenFrameReady`, keeps `Allocation` alive so `iced_wgpu` never returns `None` / flashes blank for >2 MB RGBA frames).
- **`ScreenTimeLimit`**: `Min15`, `Min30` (default), `Min60`, `Unlimited` — sent as `max_duration_secs`, auto-stops with toast when server `expires_at` elapses.
- **`ScreenTick` (`33ms`)**: runs only during active `CallPresentationKind::Screen`, updates rolling 1s `screen_fps_actual` badge and checks limit countdown.
- **`StagePipState` + `PipDragMode`**: floating mini-player rendered in `view_shell/call_overlays.rs` above **all** Workspace tabs (`240×150..720×480`), drag header to move, drag bottom-right `◢` corner to resize (`PipDragMove`/`PipDragEnd`), expand/close actions.
- **Activities**: `Timer` and `Poker` mutations dispatch via `CallActivitySend` → `POST /api/v1/calls/{call_id}/presentation/action` → `CallActivityUpdated`; `PokerTopicDraftChanged` holds draft topic text.

## Global & Board Keyboard Shortcuts (`main.rs` + `whiteboard/state.rs`)
- **Navigation:** `Ctrl+1` Chats, `Ctrl+2` Contacts, `Ctrl+3` Department, `Ctrl+4` Profile, `Ctrl+5` Settings, `Ctrl+6` Admin, `Ctrl+7` Calls; `Ctrl+Tab` / `Ctrl+Shift+Tab` cycle chat; `Alt+←`/`Alt+→` history back/forward; `Esc` dismiss/close.
- **Search / Feed / Media:** `Ctrl+F` find in chat, `Ctrl+K` global search, `Ctrl+V` paste clipboard image, `↑` edit last / search nav, `↓` search nav, `←`/`→` lightbox step, `0` reset lightbox zoom.
- **Whiteboard** (only when `NavSection::Call`, board open, no modal/picker/text input/call chat):
  - `H` Hand, `V` Select, `R` Rect, `D` Diamond, `O` Ellipse, `A` Arrow, `L` Line, `P` Pencil, `T` Text, `E` Eraser (Cyrillic equivalents supported in `BoardTool::from_key_char`).
  - `Delete`/`Backspace` delete selected, `Ctrl+Z` undo, `Ctrl+Shift+Z` / `Ctrl+Y` redo.

## Modularized Subpackages (Complete)
- `app_update/` (`5.7k` → 8 files): `mod` (`686`), `kanban` (`672`), `admin` (`757`), `chat` (`1059`), `composer_media` (`996`), `search` (`511`), `call` (`635`), `whiteboard` (`612`).
- `app_tasks/` (`3.9k` → 8 files): `mod` (`320`), `admin_dept` (`585`), `call_board` (`352`), `chat` (`1314`), `kanban` (`359`), `media_voice` (`259`), `picker` (`441`), `polls_search` (`385`).
- `view_pages/modals/` (`3.5k` → 6 files): `mod` (`275`, router + shared field helpers), `admin_forms` (`642`), `calls_sessions` (`526`), `chat_info` (`1008`), `polls` (`380`), `search_date` (`727`).
- `whiteboard/` (`2 485` → 5 files): `mod` (`328`, re-exports + `render_whiteboard` + tests), `state` (`270`), `geometry` (`277`), `canvas_view` (`887`), `toolbar` (`780`).
- `view_chat/feed/` (`2 438` → 5 files): `mod` (`242`, re-exports + `render_chat_center`), `header` (`534`), `overlays` (`571`), `message_list` (`342`), `message_row` (`815`).
- `view_shell/` (`2 468` → 5 files): `mod` (`301`, `render_app` + `render_workspace`), `auth` (`326`), `chrome` (`720`, titlebar, resize edges, nav rail), `call_overlays` (`607`, PiP, mini-call, incoming), `overlays` (`557`, lightbox, notifications, toast).
- `view_pages/call/` (`2 123` → 4 files): `mod` (`672`, `render_call_page`), `stage` (`742`, presentation stage & share popover), `side_panel` (`391`, chat & participants), `activities` (`344`, timer & poker).

## Remaining Largest Files (No `2k+` Monoliths Left)
- `crates/desktop/src/view_pages/kanban.rs` (`1 764` lines)
- `crates/desktop/src/view_chat/list_panel.rs` (`1 627` lines)
- `crates/desktop/src/view_chat/drawer.rs` (`1 569` lines)
- `crates/desktop/src/main.rs` (`1 547` lines)
- `crates/desktop/src/types.rs` (`1 533` lines)
