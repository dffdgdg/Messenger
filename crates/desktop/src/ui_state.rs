//! Per-account persisted UI layout, active tabs, drafts, and per-chat scroll positions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use messenger_protocol::ids::UserId;
use serde::{Deserialize, Serialize};

use crate::{AdminSection, DrawerMode, NavSection};

pub const DEFAULT_WINDOW_WIDTH: f32 = 1280.0;
pub const DEFAULT_WINDOW_HEIGHT: f32 = 780.0;
const MIN_WINDOW_WIDTH: f32 = 360.0;
const MAX_WINDOW_WIDTH: f32 = 3840.0;
const MIN_WINDOW_HEIGHT: f32 = 480.0;
const MAX_WINDOW_HEIGHT: f32 = 2160.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    #[serde(default = "default_win_w")]
    pub width: f32,
    #[serde(default = "default_win_h")]
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
            maximized: false,
        }
    }
}

impl WindowState {
    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            width: sanitize_f32(
                self.width,
                MIN_WINDOW_WIDTH,
                MAX_WINDOW_WIDTH,
                DEFAULT_WINDOW_WIDTH,
            ),
            height: sanitize_f32(
                self.height,
                MIN_WINDOW_HEIGHT,
                MAX_WINDOW_HEIGHT,
                DEFAULT_WINDOW_HEIGHT,
            ),
            maximized: self.maximized,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChatScrollState {
    pub rel_y: f32,
    pub at_bottom: bool,
    #[serde(default)]
    pub anchor_message_id: Option<i64>,
    #[serde(default)]
    pub last_message_id: Option<i64>,
}

impl ChatScrollState {
    #[must_use]
    pub fn bottom(last_message_id: Option<i64>) -> Self {
        Self {
            rel_y: 1.0,
            at_bottom: true,
            anchor_message_id: None,
            last_message_id,
        }
    }

    #[must_use]
    pub fn clamped(self) -> Self {
        Self {
            rel_y: sanitize_f32(self.rel_y, 0.0, 1.0, 1.0),
            at_bottom: self.at_bottom,
            anchor_message_id: self.anchor_message_id,
            last_message_id: self.last_message_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedChatFolder {
    pub id: u64,
    pub name: String,
    #[serde(default)]
    pub chat_ids: Vec<i64>,
}

pub const MAX_AUDIT_PRESETS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedAuditPreset {
    pub id: u64,
    pub name: String,
    #[serde(default = "default_audit_category")]
    pub category: String,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub actor_id: Option<i64>,
    #[serde(default)]
    pub department_id: Option<i64>,
    #[serde(default)]
    pub target_id_input: String,
    #[serde(default)]
    pub date_from_input: String,
    #[serde(default)]
    pub date_to_input: String,
    #[serde(default)]
    pub query: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "persisted independent UI toggle states serialized to JSON"
)]
pub struct PersistedUiState {
    #[serde(default)]
    pub window: WindowState,
    #[serde(default = "default_section")]
    pub section: String,
    #[serde(default = "default_admin_section")]
    pub admin_section: String,
    #[serde(default)]
    pub selected_chat_id: Option<i64>,
    #[serde(default)]
    pub last_group_chat_id: Option<i64>,
    #[serde(default)]
    pub last_direct_chat_id: Option<i64>,
    #[serde(default)]
    pub selected_dept_id: Option<i64>,
    #[serde(default)]
    pub narrow_show_list: bool,
    #[serde(default)]
    pub unread_only: bool,
    #[serde(default)]
    pub send_with_ctrl_enter: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default)]
    pub quiet_hours_enabled: bool,
    #[serde(default = "default_quiet_start")]
    pub quiet_hours_start: u8,
    #[serde(default = "default_quiet_end")]
    pub quiet_hours_end: u8,
    #[serde(default = "default_true")]
    pub in_app_popups_enabled: bool,
    #[serde(default = "default_true")]
    pub sounds_enabled: bool,
    #[serde(default = "default_true")]
    pub sound_messages: bool,
    #[serde(default = "default_true")]
    pub sound_calls: bool,
    #[serde(default)]
    pub sound_sent: bool,
    #[serde(default = "default_sound_volume")]
    pub sound_volume: f32,
    #[serde(default)]
    pub list_collapsed: bool,
    #[serde(default = "default_list_width")]
    pub list_width: f32,
    #[serde(default)]
    pub admin_sidebar_collapsed: bool,
    #[serde(default = "default_admin_sidebar_width")]
    pub admin_sidebar_width: f32,
    #[serde(default)]
    pub drawer_open: bool,
    #[serde(default = "default_drawer_mode")]
    pub drawer_mode: String,
    #[serde(default)]
    pub collapsed_depts: Vec<i64>,
    #[serde(default)]
    pub pinned_chat_ids: Vec<i64>,
    #[serde(default)]
    pub mentioned_chat_ids: Vec<i64>,
    #[serde(default)]
    pub manual_unread_chat_ids: Vec<i64>,
    #[serde(default)]
    pub archived_chat_ids: Vec<i64>,
    #[serde(default)]
    pub chat_folders: Vec<PersistedChatFolder>,
    #[serde(default)]
    pub chat_drafts: BTreeMap<i64, String>,
    #[serde(default)]
    pub chat_scroll: BTreeMap<i64, ChatScrollState>,
    #[serde(default)]
    pub call_volumes: BTreeMap<i64, f32>,
    #[serde(default)]
    pub audit_presets: Vec<PersistedAuditPreset>,
}

impl Default for PersistedUiState {
    fn default() -> Self {
        Self {
            window: WindowState::default(),
            section: default_section(),
            admin_section: default_admin_section(),
            selected_chat_id: None,
            last_group_chat_id: None,
            last_direct_chat_id: None,
            selected_dept_id: None,
            narrow_show_list: false,
            unread_only: false,
            send_with_ctrl_enter: false,
            minimize_to_tray: true,
            quiet_hours_enabled: false,
            quiet_hours_start: default_quiet_start(),
            quiet_hours_end: default_quiet_end(),
            in_app_popups_enabled: true,
            sounds_enabled: true,
            sound_messages: true,
            sound_calls: true,
            sound_sent: false,
            sound_volume: default_sound_volume(),
            list_collapsed: false,
            list_width: default_list_width(),
            admin_sidebar_collapsed: false,
            admin_sidebar_width: default_admin_sidebar_width(),
            drawer_open: false,
            drawer_mode: default_drawer_mode(),
            collapsed_depts: Vec::new(),
            pinned_chat_ids: Vec::new(),
            mentioned_chat_ids: Vec::new(),
            manual_unread_chat_ids: Vec::new(),
            archived_chat_ids: Vec::new(),
            chat_folders: Vec::new(),
            chat_drafts: BTreeMap::new(),
            chat_scroll: BTreeMap::new(),
            call_volumes: BTreeMap::new(),
            audit_presets: Vec::new(),
        }
    }
}

impl PersistedUiState {
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        self.window = self.window.clamped();
        self.quiet_hours_start %= 24;
        self.quiet_hours_end %= 24;
        self.sound_volume = sanitize_f32(self.sound_volume, 0.0, 1.0, default_sound_volume());
        self.list_width = sanitize_f32(self.list_width, 180.0, 440.0, default_list_width());
        self.admin_sidebar_width = sanitize_f32(
            self.admin_sidebar_width,
            160.0,
            360.0,
            default_admin_sidebar_width(),
        );
        self.chat_drafts.retain(|_, v| !v.trim().is_empty());
        for scroll in self.chat_scroll.values_mut() {
            *scroll = scroll.clamped();
        }
        self.call_volumes.retain(|_, v| {
            if !v.is_finite() {
                return false;
            }
            *v = v.clamp(0.0, 1.5);
            (*v - 1.0).abs() > 0.01
        });
        let mut seen_folder_ids = std::collections::BTreeSet::new();
        self.chat_folders.retain_mut(|f| {
            f.name = f.name.trim().to_owned();
            if f.name.is_empty() || !seen_folder_ids.insert(f.id) {
                return false;
            }
            let mut seen_chats = std::collections::BTreeSet::new();
            f.chat_ids.retain(|id| seen_chats.insert(*id));
            true
        });
        let mut seen_preset_ids = std::collections::BTreeSet::new();
        self.audit_presets.retain_mut(|p| {
            p.name = p.name.trim().chars().take(48).collect();
            p.action = p
                .action
                .take()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
            p.target_id_input = p.target_id_input.trim().to_owned();
            p.date_from_input = p.date_from_input.trim().to_owned();
            p.date_to_input = p.date_to_input.trim().to_owned();
            p.query = p.query.trim().to_owned();
            !p.name.is_empty() && seen_preset_ids.insert(p.id)
        });
        self.audit_presets.truncate(MAX_AUDIT_PRESETS);
        self
    }

    pub fn load(user_id: UserId, profile: Option<&str>) -> Self {
        let path = ui_state_path_for(user_id, profile);
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str::<Self>(&raw).map_or_default(Self::sanitized)
    }

    pub fn save(&self, user_id: UserId, profile: Option<&str>) {
        let clean = self.clone().sanitized();
        let path = ui_state_path_for(user_id, profile);
        if let Ok(json) = serde_json::to_string_pretty(&clean) {
            write_atomic(&path, json.as_bytes());
        }
        save_window_state(clean.window, profile);
    }
}

pub fn load_window_state(profile: Option<&str>) -> WindowState {
    let path = window_state_path_for(profile);
    let Ok(raw) = std::fs::read_to_string(path) else {
        return WindowState::default();
    };
    serde_json::from_str::<WindowState>(&raw).map_or_default(WindowState::clamped)
}

pub fn save_window_state(window: WindowState, profile: Option<&str>) {
    let path = window_state_path_for(profile);
    if let Ok(json) = serde_json::to_string(&window.clamped()) {
        write_atomic(&path, json.as_bytes());
    }
}

pub(crate) fn section_to_str(section: NavSection) -> &'static str {
    match section {
        NavSection::Chats | NavSection::Call => "chats",
        NavSection::Contacts => "contacts",
        NavSection::Department => "department",
        NavSection::Calls => "calls",
        NavSection::Profile => "profile",
        NavSection::Settings => "settings",
        NavSection::Admin => "admin",
    }
}

pub(crate) fn section_from_str(s: &str, is_admin: bool) -> NavSection {
    match s {
        "contacts" => NavSection::Contacts,
        "department" => NavSection::Department,
        "calls" => NavSection::Calls,
        "profile" => NavSection::Profile,
        "settings" => NavSection::Settings,
        "admin" if is_admin => NavSection::Admin,
        _ => NavSection::Chats,
    }
}

pub(crate) fn admin_section_to_str(section: AdminSection) -> &'static str {
    match section {
        AdminSection::Employees => "employees",
        AdminSection::Departments => "departments",
        AdminSection::AuditLog => "audit_log",
    }
}

pub(crate) fn admin_section_from_str(s: &str) -> AdminSection {
    match s {
        "departments" => AdminSection::Departments,
        "audit_log" => AdminSection::AuditLog,
        _ => AdminSection::Employees,
    }
}

pub(crate) fn drawer_mode_to_str(mode: DrawerMode) -> &'static str {
    match mode {
        DrawerMode::Info | DrawerMode::Thread(_) => "info",
        DrawerMode::Members => "members",
        DrawerMode::Photos => "photos",
        DrawerMode::Files => "files",
        DrawerMode::Pinned => "pinned",
        DrawerMode::Polls => "polls",
        DrawerMode::AddMember => "add_member",
        DrawerMode::Rename => "rename",
    }
}

pub(crate) fn drawer_mode_from_str(s: &str) -> DrawerMode {
    match s {
        "members" => DrawerMode::Members,
        "photos" => DrawerMode::Photos,
        "files" => DrawerMode::Files,
        "pinned" => DrawerMode::Pinned,
        "polls" => DrawerMode::Polls,
        "add_member" => DrawerMode::AddMember,
        "rename" => DrawerMode::Rename,
        _ => DrawerMode::Info,
    }
}

/// Resolves the scroll offset to restore when opening a chat.
/// Returns `None` when the chat should snap to the bottom.
pub fn resolve_restore_scroll_y(
    saved: Option<ChatScrollState>,
    current_last_id: Option<i64>,
    anchor_lookup: impl FnOnce(i64) -> Option<f32>,
) -> Option<f32> {
    let state = saved?;
    if state.at_bottom {
        return None;
    }
    if state.last_message_id.is_some() && state.last_message_id == current_last_id {
        return Some(state.rel_y.clamp(0.0, 1.0));
    }
    if let Some(anchor_id) = state.anchor_message_id
        && let Some(estimated) = anchor_lookup(anchor_id)
    {
        return Some(estimated.clamp(0.0, 1.0));
    }
    Some(state.rel_y.clamp(0.0, 1.0))
}

fn app_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("messenger-rs")
}

fn ui_state_path_for(user_id: UserId, profile: Option<&str>) -> PathBuf {
    let tag = profile.unwrap_or("default");
    app_data_dir().join(format!("ui_state_{tag}_{}.json", user_id.get()))
}

fn window_state_path_for(profile: Option<&str>) -> PathBuf {
    let file = profile.map_or_else(
        || "window_state.json".to_owned(),
        |p| format!("window_state_{p}.json"),
    );
    app_data_dir().join(file)
}

fn write_atomic(path: &Path, bytes: &[u8]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if std::fs::write(&tmp, bytes).is_ok() {
        if std::fs::rename(&tmp, path).is_err() {
            let _ = std::fs::remove_file(path);
            if std::fs::rename(&tmp, path).is_err() {
                let _ = std::fs::remove_file(&tmp);
                let _ = std::fs::write(path, bytes);
            }
        }
    } else {
        let _ = std::fs::write(path, bytes);
    }
}

fn sanitize_f32(val: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if val.is_finite() {
        val.clamp(min, max)
    } else {
        fallback
    }
}

const fn default_true() -> bool {
    true
}

const fn default_quiet_start() -> u8 {
    22
}

const fn default_quiet_end() -> u8 {
    8
}

const fn default_sound_volume() -> f32 {
    0.7
}

fn default_win_w() -> f32 {
    DEFAULT_WINDOW_WIDTH
}

fn default_win_h() -> f32 {
    DEFAULT_WINDOW_HEIGHT
}

fn default_list_width() -> f32 {
    276.0
}

fn default_admin_sidebar_width() -> f32 {
    228.0
}

fn default_section() -> String {
    "chats".to_owned()
}

fn default_admin_section() -> String {
    "employees".to_owned()
}

fn default_drawer_mode() -> String {
    "info".to_owned()
}

fn default_audit_category() -> String {
    "all".to_owned()
}

#[cfg(test)]
mod tests {
    use super::{ChatScrollState, PersistedUiState, resolve_restore_scroll_y};

    #[test]
    fn roundtrips_and_clamps_invalid_values() -> Result<(), Box<dyn std::error::Error>> {
        let mut st = PersistedUiState::default();
        st.window.width = 50.0;
        st.window.height = 9999.0;
        st.list_width = 999.0;
        st.admin_sidebar_width = 10.0;
        st.chat_drafts.insert(1, "   ".to_owned());
        st.chat_drafts.insert(2, "Привет".to_owned());
        st.chat_scroll.insert(
            7,
            ChatScrollState {
                rel_y: 1.8,
                at_bottom: false,
                anchor_message_id: Some(42),
                last_message_id: Some(99),
            },
        );
        st.call_volumes.insert(10, 2.5);
        st.call_volumes.insert(11, 1.0);
        st.call_volumes.insert(12, 0.0);
        st.audit_presets.push(super::PersistedAuditPreset {
            id: 1,
            name: "  Баны отдела  ".to_owned(),
            category: "user".to_owned(),
            action: Some("user.ban".to_owned()),
            actor_id: Some(5),
            department_id: Some(2),
            target_id_input: String::new(),
            date_from_input: String::new(),
            date_to_input: String::new(),
            query: "  test ".to_owned(),
        });
        st.audit_presets.push(super::PersistedAuditPreset {
            id: 1,
            name: "dup".to_owned(),
            category: "all".to_owned(),
            action: None,
            actor_id: None,
            department_id: None,
            target_id_input: String::new(),
            date_from_input: String::new(),
            date_to_input: String::new(),
            query: String::new(),
        });
        st.audit_presets.push(super::PersistedAuditPreset {
            id: 2,
            name: "   ".to_owned(),
            category: "all".to_owned(),
            action: None,
            actor_id: None,
            department_id: None,
            target_id_input: String::new(),
            date_from_input: String::new(),
            date_to_input: String::new(),
            query: String::new(),
        });
        let json = serde_json::to_string(&st)?;
        let loaded = serde_json::from_str::<PersistedUiState>(&json)?.sanitized();

        assert_eq!(loaded.audit_presets.len(), 1);
        assert_eq!(loaded.audit_presets[0].name, "Баны отдела");
        assert_eq!(loaded.audit_presets[0].query, "test");

        assert!((loaded.window.width - 360.0).abs() < f32::EPSILON);
        assert!((loaded.window.height - 2160.0).abs() < f32::EPSILON);
        assert!((loaded.list_width - 440.0).abs() < f32::EPSILON);
        assert!((loaded.admin_sidebar_width - 160.0).abs() < f32::EPSILON);
        assert!(!loaded.chat_drafts.contains_key(&1));
        assert_eq!(
            loaded.chat_drafts.get(&2).map(String::as_str),
            Some("Привет")
        );
        assert!((loaded.call_volumes.get(&10).copied().unwrap_or(0.0) - 1.5).abs() < f32::EPSILON);
        assert!(!loaded.call_volumes.contains_key(&11));
        assert!(loaded.call_volumes.get(&12).copied().unwrap_or(1.0).abs() < f32::EPSILON);
        let sc = loaded
            .chat_scroll
            .get(&7)
            .copied()
            .ok_or("missing scroll entry")?;
        assert!((sc.rel_y - 1.0).abs() < f32::EPSILON);
        assert_eq!(sc.anchor_message_id, Some(42));
        Ok(())
    }

    #[test]
    fn resolves_scroll_exact_when_unchanged_and_anchor_when_new_messages_arrive() {
        let saved = ChatScrollState {
            rel_y: 0.42,
            at_bottom: false,
            anchor_message_id: Some(50),
            last_message_id: Some(100),
        };
        // Unchanged chat keeps exact rel_y without calling anchor estimator.
        let exact = resolve_restore_scroll_y(Some(saved), Some(100), |_| Some(0.11));
        assert_eq!(exact, Some(0.42));
        // New message arrived -> jumps to anchor message estimate.
        let anchored =
            resolve_restore_scroll_y(Some(saved), Some(105), |id| (id == 50).then_some(0.31));
        assert_eq!(anchored, Some(0.31));
        // Bottom state snaps to bottom.
        assert_eq!(
            resolve_restore_scroll_y(Some(ChatScrollState::bottom(Some(100))), Some(105), |_| {
                Some(0.2)
            }),
            None
        );
    }
}
