//! Desktop workspace state types, layout calculator, and animations.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use iced::window;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::cache::{LocalCache, OutboxItem};
use messenger_protocol::call::{CallChatMessageDto, CallStateDto};
use messenger_protocol::chat::{ChatCountsDto, ChatDto, ChatMemberDto};
use messenger_protocol::department::DepartmentDto;
use messenger_protocol::file::PendingUploadDto;
use messenger_protocol::ids::{ChatId, DepartmentId, MessageId, PollId, PollOptionId, UserId};
use messenger_protocol::message::{MessageDto, MessageFileDto};
use messenger_protocol::user::{UserSettingsDto, UserSummaryDto};
use messenger_protocol::ws::ClientEvent;
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::{audio, call_audio, emoji_picker, style, tray, ui_state};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NavSection {
    Chats,
    Contacts,
    Department,
    Calls,
    Profile,
    Settings,
    Admin,
    Call,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AdminSection {
    Employees,
    Departments,
    AuditLog,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum AuditLogFilter {
    #[default]
    All,
    Users,
    Departments,
    Kanban,
}

impl AuditLogFilter {
    pub const fn as_query_param(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Users => Some("user"),
            Self::Departments => Some("department"),
            Self::Kanban => Some("kanban_card"),
        }
    }

    pub const fn to_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Users => "user",
            Self::Departments => "department",
            Self::Kanban => "kanban_card",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw {
            "user" => Self::Users,
            "department" => Self::Departments,
            "kanban_card" => Self::Kanban,
            _ => Self::All,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AuditFilterField {
    Action,
    Actor,
    Department,
    TargetId,
    DateFrom,
    DateTo,
    Query,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AuditActionOption {
    pub code: &'static str,
    pub label: &'static str,
    pub hint: &'static str,
    /// Must match `admin_audit_logs.target_type` written by the server route.
    pub target_type: &'static str,
}

pub(crate) const AUDIT_ACTION_OPTIONS: &[AuditActionOption] = &[
    AuditActionOption {
        code: "user.",
        label: "Все действия с сотрудниками",
        hint: "user.*",
        target_type: "user",
    },
    AuditActionOption {
        code: "user.create",
        label: "Создание сотрудника",
        hint: "user.create",
        target_type: "user",
    },
    AuditActionOption {
        code: "user.update",
        label: "Обновление профиля",
        hint: "user.update",
        target_type: "user",
    },
    AuditActionOption {
        code: "user.ban",
        label: "Блокировка сотрудника",
        hint: "user.ban",
        target_type: "user",
    },
    AuditActionOption {
        code: "user.unban",
        label: "Разблокировка сотрудника",
        hint: "user.unban",
        target_type: "user",
    },
    AuditActionOption {
        code: "user.role",
        label: "Изменение роли",
        hint: "user.role",
        target_type: "user",
    },
    AuditActionOption {
        code: "user.reset_password",
        label: "Сброс пароля",
        hint: "user.reset_password",
        target_type: "user",
    },
    AuditActionOption {
        code: "department.",
        label: "Все действия с отделами",
        hint: "department.*",
        target_type: "department",
    },
    AuditActionOption {
        code: "department.create",
        label: "Создание отдела",
        hint: "department.create",
        target_type: "department",
    },
    AuditActionOption {
        code: "department.update",
        label: "Изменение отдела",
        hint: "department.update",
        target_type: "department",
    },
    AuditActionOption {
        code: "department.delete",
        label: "Удаление отдела",
        hint: "department.delete",
        target_type: "department",
    },
    AuditActionOption {
        code: "department.member_add",
        label: "Добавление в отдел",
        hint: "department.member_add",
        target_type: "department",
    },
    AuditActionOption {
        code: "department.member_remove",
        label: "Удаление из отдела",
        hint: "department.member_remove",
        target_type: "department",
    },
    AuditActionOption {
        code: "kanban.settings",
        label: "Лимиты и правила доски",
        hint: "kanban.settings · отдел",
        target_type: "department",
    },
    AuditActionOption {
        code: "kanban.",
        label: "Все действия в канбане",
        hint: "kanban.*",
        target_type: "kanban_card",
    },
    AuditActionOption {
        code: "kanban.create",
        label: "Создание задачи",
        hint: "kanban.create",
        target_type: "kanban_card",
    },
    AuditActionOption {
        code: "kanban.update",
        label: "Обновление задачи",
        hint: "kanban.update",
        target_type: "kanban_card",
    },
    AuditActionOption {
        code: "kanban.move",
        label: "Перенос задачи",
        hint: "kanban.move",
        target_type: "kanban_card",
    },
    AuditActionOption {
        code: "kanban.archive",
        label: "Архивация задачи",
        hint: "kanban.archive",
        target_type: "kanban_card",
    },
    AuditActionOption {
        code: "kanban.unarchive",
        label: "Восстановление задачи",
        hint: "kanban.unarchive",
        target_type: "kanban_card",
    },
    AuditActionOption {
        code: "kanban.delete",
        label: "Удаление задачи",
        hint: "kanban.delete",
        target_type: "kanban_card",
    },
];

pub(crate) fn audit_action_label(code: &str) -> &str {
    AUDIT_ACTION_OPTIONS
        .iter()
        .find(|opt| opt.code == code)
        .map_or(code, |opt| opt.label)
}

pub(crate) fn category_for_audit_action(code: &str) -> Option<AuditLogFilter> {
    let target_type = AUDIT_ACTION_OPTIONS
        .iter()
        .find(|opt| opt.code == code)
        .map(|opt| opt.target_type)
        .or_else(|| {
            if code.starts_with("user.") {
                Some("user")
            } else if code.starts_with("department.") {
                Some("department")
            } else if code.starts_with("kanban.") {
                Some("kanban_card")
            } else {
                None
            }
        })?;
    match target_type {
        "user" => Some(AuditLogFilter::Users),
        "department" => Some(AuditLogFilter::Departments),
        "kanban_card" => Some(AuditLogFilter::Kanban),
        _ => None,
    }
}

pub(crate) fn audit_action_matches_category(code: &str, filter: AuditLogFilter) -> bool {
    if filter == AuditLogFilter::All {
        return true;
    }
    category_for_audit_action(code) == Some(filter)
}

/// Symmetric relation linking audit actor and department pickers.
/// Admins can act in any department; other users match their own department or one they head.
pub(crate) fn audit_user_matches_department(user: &UserSummaryDto, dept: &DepartmentDto) -> bool {
    user.roles.is_admin || user.department_id == Some(dept.id) || dept.head_id == Some(user.id)
}

pub(crate) fn audit_department_matches_actor(dept: &DepartmentDto, user: &UserSummaryDto) -> bool {
    audit_user_matches_department(user, dept)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AuditAdvFilterState {
    pub action: Option<String>,
    pub actor_id: Option<UserId>,
    pub department_id: Option<DepartmentId>,
    pub target_id_input: String,
    pub date_from_input: String,
    pub date_to_input: String,
    pub query: String,
    pub panel_open: bool,
    pub error: Option<String>,
}

impl AuditAdvFilterState {
    pub fn active_count(&self) -> usize {
        usize::from(self.action.is_some())
            + usize::from(self.actor_id.is_some())
            + usize::from(self.department_id.is_some())
            + usize::from(!self.target_id_input.trim().is_empty())
            + usize::from(!self.date_from_input.trim().is_empty())
            + usize::from(!self.date_to_input.trim().is_empty())
            + usize::from(!self.query.trim().is_empty())
    }

    pub fn reset(&mut self) {
        self.action = None;
        self.actor_id = None;
        self.department_id = None;
        self.target_id_input.clear();
        self.date_from_input.clear();
        self.date_to_input.clear();
        self.query.clear();
        self.error = None;
    }

    pub fn to_query_dto(
        &self,
        category: AuditLogFilter,
    ) -> Result<messenger_protocol::user::AuditLogQueryDto, String> {
        let target_id = if self.target_id_input.trim().is_empty() {
            None
        } else {
            let clean = self.target_id_input.trim().trim_start_matches('#');
            let parsed: i64 = clean
                .parse()
                .map_err(|_| "ID объекта должен быть числом".to_owned())?;
            if parsed <= 0 {
                return Err("ID объекта должен быть положительным числом".to_owned());
            }
            Some(parsed)
        };
        let date_from = crate::view_pages::kanban::parse_due_date_input(&self.date_from_input)
            .map_err(|_| "Дата «С»: формат ДД.ММ.ГГГГ".to_owned())?;
        let date_to = crate::view_pages::kanban::parse_due_date_input(&self.date_to_input)
            .map_err(|_| "Дата «По»: формат ДД.ММ.ГГГГ".to_owned())?;
        if let (Some(f), Some(t)) = (date_from, date_to)
            && f > t
        {
            return Err("Дата «С» не может быть позже даты «По»".to_owned());
        }
        let query = Some(self.query.trim().to_owned()).filter(|s| !s.is_empty());
        Ok(messenger_protocol::user::AuditLogQueryDto {
            target_type: category.as_query_param().map(str::to_owned),
            action: self.action.clone(),
            actor_id: self.actor_id,
            department_id: self.department_id,
            target_id,
            date_from,
            date_to,
            query,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawerMode {
    Info,
    Members,
    Photos,
    Files,
    Pinned,
    Polls,
    AddMember,
    Rename,
    Thread(MessageId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileEditSection {
    None,
    Status,
    Personal,
    Avatar,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum EmployeeField {
    Username,
    Password,
    Surname,
    Name,
    Midname,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizePanel {
    ChatsList,
    AdminSidebar,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct AddEmployeeDraft {
    pub username: String,
    pub password: String,
    pub show_password: bool,
    pub surname: String,
    pub name: String,
    pub midname: String,
    pub department_id: Option<DepartmentId>,
}

#[derive(Debug, Clone)]
pub(crate) struct EditEmployeeDraft {
    pub user_id: UserId,
    pub username: String,
    pub surname: String,
    pub name: String,
    pub midname: String,
    pub department_id: Option<DepartmentId>,
}

#[derive(Debug, Clone)]
pub(crate) struct ColorPickerDraft {
    pub hue: f32,
    pub sat: f32,
    pub lightness: f32,
    pub hex: String,
}

impl ColorPickerDraft {
    pub(crate) fn from_rgb(rgb: (u8, u8, u8)) -> Self {
        let (hue, sat, lightness) = style::rgb_to_hsl(rgb);
        Self {
            hue,
            sat,
            lightness,
            hex: style::format_hex(rgb),
        }
    }

    pub fn current_rgb(&self) -> (u8, u8, u8) {
        style::hsl_to_rgb(self.hue, self.sat, self.lightness)
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CreateDeptDraft {
    pub name: String,
    pub parent_department_id: Option<DepartmentId>,
    pub head_id: Option<UserId>,
}

#[derive(Debug, Clone)]
pub(crate) enum DangerOperation {
    DeleteGroup(ChatId),
    DeleteDepartment(DepartmentId),
    RemoveDeptMember {
        dept_id: DepartmentId,
        user_id: UserId,
    },
    BanUser {
        user_id: UserId,
    },
    LeaveGroup(ChatId),
    ClearCache,
}

#[derive(Debug, Clone)]
pub(crate) enum PickerTarget {
    CreateGroupMembers,
    AddEmployeeDepartment,
    EditEmployeeDepartment,
    CreateDeptParent,
    CreateDeptHead,
    EditDeptParent { exclude_dept_id: DepartmentId },
    EditDeptHead,
    AddDeptMembers { dept_id: DepartmentId },
    KanbanAssignee { dept_id: DepartmentId },
    SearchSender,
    SearchChat,
    SearchDepartment,
    AuditActor,
    AuditDepartment,
    AuditAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PickerItemId {
    NoneOpt,
    User(UserId),
    Dept(DepartmentId),
    Chat(ChatId),
    AuditAction(usize),
}

#[derive(Debug, Clone)]
pub(crate) struct PickerState {
    pub target: PickerTarget,
    pub title: String,
    pub multi: bool,
    pub search: String,
    pub selected: BTreeSet<PickerItemId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PasswordField {
    Current,
    New,
    Confirm,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent visibility toggles and busy state in change-password modal"
)]
#[derive(Debug, Clone, Default)]
pub(crate) struct ChangePasswordDraft {
    pub current: String,
    pub new_password: String,
    pub confirm_password: String,
    pub show_current: bool,
    pub show_new: bool,
    pub show_confirm: bool,
    pub error: Option<String>,
    pub submitting: bool,
}

#[derive(Debug, Clone)]
pub(crate) enum ActiveModal {
    None,
    UserProfile(UserId),
    ConfirmDanger {
        operation: DangerOperation,
        title: String,
        description: String,
        expected: String,
        confirm_label: String,
        confirm_input: String,
    },
    CreateGroup {
        name: String,
        selected_member_ids: Vec<UserId>,
    },
    AddEmployee(AddEmployeeDraft),
    EditEmployee(EditEmployeeDraft),
    ColorPicker(ColorPickerDraft),
    CreateDepartment(CreateDeptDraft),
    EditDepartment {
        dept_id: DepartmentId,
        name: String,
        parent_department_id: Option<DepartmentId>,
        head_id: Option<UserId>,
    },
    ResetPassword {
        user_id: UserId,
        label: String,
        new_password: String,
        show_password: bool,
    },
    ChangePassword(Box<ChangePasswordDraft>),
    ForwardMessage {
        message_id: MessageId,
        preview: String,
        comment: String,
        search: String,
    },
    PollResults {
        poll_id: PollId,
        question: String,
    },
    MessageReactions(MessageId),
    MessageReaders(MessageId),
    ActiveSessions,
    TextPreview {
        file_name: String,
        download_url: String,
        content: String,
        loading: bool,
        error: Option<String>,
        truncated: bool,
    },
    CreatePoll,
    AudioDevicePicker {
        is_input: bool,
    },
    CallAudioSettings,
    ScreenSourcePicker,
    SearchFilters,
    JumpToDate {
        year: i32,
        month: u32,
    },
    ManageFolders,
    SendOptions {
        date_time_input: String,
        is_silent: bool,
        error: Option<String>,
    },
    ScheduledMessages,
    KanbanCard(KanbanCardDraft),
    KanbanSettings(KanbanSettingsDraft),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DeptViewMode {
    #[default]
    Members,
    Kanban,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum KanbanFilterMode {
    #[default]
    All,
    Mine,
    Urgent,
    Overdue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KanbanPolicyField {
    AllowCreate,
    AllowEditOthers,
    AllowMoveToDone,
    AllowDeleteOwn,
    RequireDueDate,
}

#[derive(Debug, Clone)]
pub(crate) struct KanbanDragState {
    pub card_id: messenger_protocol::ids::KanbanCardId,
    pub dept_id: DepartmentId,
    pub source_col: messenger_protocol::kanban::KanbanColumn,
    pub title: String,
    pub target_col: messenger_protocol::kanban::KanbanColumn,
    pub target_pos: i32,
    pub origin: Option<(f32, f32)>,
    pub started: bool,
    pub cursor_x: f32,
    pub cursor_y: f32,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "five independent Kanban policy toggles plus submitting state in settings modal"
)]
#[derive(Debug, Clone)]
pub(crate) struct KanbanSettingsDraft {
    pub dept_id: DepartmentId,
    pub wip_todo: String,
    pub wip_in_progress: String,
    pub wip_review: String,
    pub wip_done: String,
    pub allow_members_create: bool,
    pub allow_members_edit_others: bool,
    pub allow_members_move_to_done: bool,
    pub allow_members_delete_own: bool,
    pub require_due_date: bool,
    pub error: Option<String>,
    pub submitting: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct KanbanCardDraft {
    pub card_id: Option<messenger_protocol::ids::KanbanCardId>,
    pub dept_id: DepartmentId,
    pub title: String,
    pub description: String,
    pub column: messenger_protocol::kanban::KanbanColumn,
    pub priority: messenger_protocol::kanban::KanbanPriority,
    pub assignee_id: Option<UserId>,
    pub created_by_id: Option<UserId>,
    pub due_date_input: String,
    pub labels_input: String,
    pub source_message_id: Option<MessageId>,
    pub is_archived: bool,
    pub checklist: Vec<messenger_protocol::kanban::KanbanChecklistItemDto>,
    pub comments: Vec<messenger_protocol::kanban::KanbanCommentDto>,
    pub details_loading: bool,
    pub new_checklist_text: String,
    pub new_comment_text: String,
    pub error: Option<String>,
    pub submitting: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct ChatFolder {
    pub id: u64,
    pub name: String,
    pub chat_ids: BTreeSet<ChatId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SearchOrigin {
    #[default]
    LeftPanel,
    TopDropdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ChatListFilter {
    #[default]
    All,
    Unread,
    Mentions,
    Groups,
    Departments,
    Archive,
    Folder(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SearchScope {
    #[default]
    All,
    Chats,
    Contacts,
    ThisChat,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SearchFilters {
    pub sender_id: Option<UserId>,
    pub chat_id: Option<ChatId>,
    pub department_id: Option<DepartmentId>,
    pub online_only: bool,
    pub date_from: String,
    pub date_to: String,
    pub content_type: messenger_protocol::features::SearchContentFilter,
}

impl SearchFilters {
    pub fn has_non_chat_message_filter(&self, scope: SearchScope) -> bool {
        matches!(
            scope,
            SearchScope::All | SearchScope::Chats | SearchScope::ThisChat
        ) && (self.sender_id.is_some()
            || !self.date_from.trim().is_empty()
            || !self.date_to.trim().is_empty()
            || self.content_type != messenger_protocol::features::SearchContentFilter::Any)
    }

    pub fn has_message_filter(&self, scope: SearchScope) -> bool {
        self.has_non_chat_message_filter(scope)
            || (matches!(scope, SearchScope::All | SearchScope::Chats) && self.chat_id.is_some())
    }

    pub fn active_count_for_scope(&self, scope: SearchScope) -> usize {
        let mut count = 0usize;
        match scope {
            SearchScope::Contacts => {
                if self.department_id.is_some() {
                    count += 1;
                }
                if self.online_only {
                    count += 1;
                }
            }
            SearchScope::ThisChat => {
                if self.sender_id.is_some() {
                    count += 1;
                }
                if !self.date_from.trim().is_empty() || !self.date_to.trim().is_empty() {
                    count += 1;
                }
                if self.content_type != messenger_protocol::features::SearchContentFilter::Any {
                    count += 1;
                }
            }
            SearchScope::All | SearchScope::Chats => {
                if self.sender_id.is_some() {
                    count += 1;
                }
                if self.chat_id.is_some() {
                    count += 1;
                }
                if !self.date_from.trim().is_empty() || !self.date_to.trim().is_empty() {
                    count += 1;
                }
                if self.content_type != messenger_protocol::features::SearchContentFilter::Any {
                    count += 1;
                }
            }
        }
        count
    }

    pub fn reset_for_scope(&mut self, scope: SearchScope) {
        match scope {
            SearchScope::Contacts => {
                self.department_id = None;
                self.online_only = false;
            }
            SearchScope::ThisChat => {
                self.sender_id = None;
                self.date_from.clear();
                self.date_to.clear();
                self.content_type = messenger_protocol::features::SearchContentFilter::Any;
            }
            SearchScope::All | SearchScope::Chats => {
                self.sender_id = None;
                self.chat_id = None;
                self.date_from.clear();
                self.date_to.clear();
                self.content_type = messenger_protocol::features::SearchContentFilter::Any;
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PanelSearchState {
    pub active: bool,
    pub query: String,
    pub scope: SearchScope,
    pub sort_asc: bool,
    pub filters: SearchFilters,
    pub draft_scope: SearchScope,
    pub draft_filters: SearchFilters,
    pub results: Vec<MessageDto>,
    pub selected_idx: Option<usize>,
    pub busy: bool,
    pub seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum CallSidePanel {
    None,
    #[default]
    Chat,
    Participants,
}

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "active call UI/media toggles (mute, RNNoise, local speaking, audio socket status)"
)]
pub(crate) struct ActiveCallSession {
    pub call_id: Uuid,
    pub chat_id: ChatId,
    pub participants: Vec<UserId>,
    pub muted_user_ids: BTreeSet<UserId>,
    pub speaking_user_ids: BTreeSet<UserId>,
    pub side_panel: CallSidePanel,
    pub chat_messages: Vec<CallChatMessageDto>,
    pub chat_input: String,
    pub unread_chat_count: u64,
    pub participant_volumes: BTreeMap<UserId, f32>,
    pub started_at: Instant,
    pub elapsed_secs: u64,
    pub muted: bool,
    pub rnnoise_enabled: bool,
    pub local_speaking: bool,
    pub local_input_level: f32,
    pub audio_connected: bool,
    pub reconnect_attempt: u32,
    pub speaking_hold_ticks: u8,
    pub media_note: Option<String>,
    pub presentation: Option<messenger_protocol::call::CallPresentationDto>,
    pub share_menu_open: bool,
    pub stage_collapsed: bool,
    pub strip_hidden: bool,
    pub pending_takeover: Option<messenger_protocol::call::CallPresentationKind>,
    pub screen_frame: Option<crate::screen_share::DecodedScreenFrame>,
    pub screen_upload_started: Option<Instant>,
    pub pip_open: bool,
    pub screen_fps_actual: u8,
    pub screen_fps_frames: u32,
    pub screen_fps_window: Option<Instant>,
    pub poker_topic_draft: String,
}

#[derive(Debug, Clone)]
pub(crate) struct InAppNotification {
    pub id: u64,
    pub chat_id: ChatId,
    pub sender_id: Option<UserId>,
    pub title: String,
    pub sender: String,
    pub preview: String,
    pub badge: Option<String>,
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PipDragMode {
    Move,
    Resize,
}

#[derive(Debug, Clone)]
pub(crate) struct StagePipState {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub positioned: bool,
    pub drag_mode: Option<PipDragMode>,
    pub drag_start_cursor: Option<iced::Point>,
    pub drag_start_rect: (f32, f32, f32, f32),
}

impl Default for StagePipState {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 340.0,
            height: 215.0,
            positioned: false,
            drag_mode: None,
            drag_start_cursor: None,
            drag_start_rect: (0.0, 0.0, 340.0, 215.0),
        }
    }
}

impl StagePipState {
    pub fn ensure_in_bounds(&mut self, win_w: f32, win_h: f32) {
        self.width = self.width.clamp(240.0, (win_w - 24.0).clamp(240.0, 720.0));
        self.height = self.height.clamp(150.0, (win_h - 60.0).clamp(150.0, 480.0));
        if self.positioned {
            self.x = self.x.clamp(12.0, (win_w - self.width - 12.0).max(12.0));
            self.y = self.y.clamp(46.0, (win_h - self.height - 12.0).max(46.0));
        } else {
            self.x = (win_w - self.width - 24.0).max(12.0);
            self.y = (win_h - self.height - 92.0).max(46.0);
            self.positioned = true;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WsStatus {
    Connecting,
    Connected,
    Offline,
}

#[derive(Debug, Clone)]
pub(crate) struct LightboxState {
    pub items: Vec<MessageFileDto>,
    pub index: usize,
    pub loading: bool,
    pub error: Option<String>,
    pub zoom: f32,
}

#[derive(Debug, Clone)]
pub(crate) struct ReplyDraft {
    pub message_id: MessageId,
    pub sender_name: String,
    pub preview: String,
}

#[derive(Debug, Clone)]
pub(crate) struct PollDraft {
    pub question: String,
    pub options: Vec<String>,
    pub is_anonymous: bool,
    pub allows_multiple: bool,
}

impl Default for PollDraft {
    fn default() -> Self {
        Self {
            question: String::new(),
            options: vec![String::new(), String::new()],
            is_anonymous: true,
            allows_multiple: false,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct UiAnim {
    pub drawer: f32,
    pub call_panel: f32,
    pub board_props: f32,
    pub last_call_panel: CallSidePanel,
    pub toast: f32,
    pub modal: f32,
    pub picker: f32,
    pub menu: f32,
    pub fab: f32,
    pub pulse_phase: f32,
    pub last_tick: Option<std::time::Instant>,
}

impl UiAnim {
    pub(crate) fn step_toward(cur: f32, target: f32, speed: f32, dt: f32) -> f32 {
        if (cur - target).abs() <= 0.004 {
            target
        } else if target > cur {
            (cur + speed * dt).min(target)
        } else {
            (cur - speed * dt).max(target)
        }
    }

    pub(crate) fn advance(&mut self, ws: &Workspace, now: std::time::Instant) {
        let dt = self
            .last_tick
            .map_or(1.0 / 60.0, |prev| (now - prev).as_secs_f32())
            .clamp(0.001, 0.05);
        self.last_tick = Some(now);
        let drawer_target = f32::from(ws.responsive_layout().show_drawer);
        self.drawer = Self::step_toward(self.drawer, drawer_target, 4.8, dt);
        let active_panel = ws
            .active_call
            .as_ref()
            .map_or(CallSidePanel::None, |c| c.side_panel);
        if active_panel != CallSidePanel::None {
            self.last_call_panel = active_panel;
        }
        let call_panel_target = f32::from(active_panel != CallSidePanel::None);
        self.call_panel = Self::step_toward(self.call_panel, call_panel_target, 5.4, dt);
        let board_props_target =
            f32::from(ws.active_call.is_some() && ws.board.open && ws.board.show_props_panel());
        self.board_props = Self::step_toward(self.board_props, board_props_target, 6.4, dt);
        self.toast = Self::step_toward(self.toast, f32::from(ws.status_note.is_some()), 5.2, dt);
        self.modal = Self::step_toward(
            self.modal,
            f32::from(!matches!(ws.modal, ActiveModal::None)),
            6.0,
            dt,
        );
        self.picker = Self::step_toward(self.picker, f32::from(ws.picker.is_some()), 6.5, dt);
        self.menu = Self::step_toward(self.menu, f32::from(ws.more_menu_open), 6.8, dt);
        self.fab = Self::step_toward(self.fab, f32::from(ws.show_scroll_down), 5.6, dt);
        self.pulse_phase = (self.pulse_phase + dt * 5.2).rem_euclid(std::f32::consts::TAU);
    }

    pub(crate) fn needs_frame(&self, ws: &Workspace) -> bool {
        let drawer_target = f32::from(ws.responsive_layout().show_drawer);
        let call_panel_target = f32::from(
            ws.active_call
                .as_ref()
                .is_some_and(|c| c.side_panel != CallSidePanel::None),
        );
        let board_props_target =
            f32::from(ws.active_call.is_some() && ws.board.open && ws.board.show_props_panel());
        let moving = (self.drawer - drawer_target).abs() > 0.004
            || (self.call_panel - call_panel_target).abs() > 0.004
            || (self.board_props - board_props_target).abs() > 0.004
            || (self.toast - f32::from(ws.status_note.is_some())).abs() > 0.004
            || (self.modal - f32::from(!matches!(ws.modal, ActiveModal::None))).abs() > 0.004
            || (self.picker - f32::from(ws.picker.is_some())).abs() > 0.004
            || (self.menu - f32::from(ws.more_menu_open)).abs() > 0.004
            || (self.fab - f32::from(ws.show_scroll_down)).abs() > 0.004;
        let pulsing = ws.voice_recording.is_some()
            || !ws.typing_users.is_empty()
            || ws.ws_status == WsStatus::Connecting
            || ws.active_call.is_some()
            || ws.incoming_call.is_some()
            || ws.highlighted_message_id.is_some();
        moving || pulsing
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "derived responsive panel visibility flags computed from window width"
)]
pub(crate) struct ResponsiveLayout {
    pub show_rail: bool,
    pub show_list: bool,
    pub show_chat: bool,
    pub show_drawer: bool,
    pub can_show_drawer: bool,
    pub show_back_button: bool,
    pub show_top_search: bool,
    pub show_top_brand_text: bool,
    pub list_full_width: bool,
    pub compact_window: bool,
    pub effective_list_width: f32,
    pub max_bubble_width: f32,
}

#[derive(Debug, Clone, Copy)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "saved workspace toggle flags passed to pure responsive layout calculation"
)]
pub(crate) struct LayoutInput {
    pub window_width: f32,
    pub has_selected_chat: bool,
    pub narrow_show_list: bool,
    pub saved_drawer_open: bool,
    pub saved_list_collapsed: bool,
    pub saved_list_width: f32,
}

pub(crate) fn compute_responsive_layout(input: LayoutInput) -> ResponsiveLayout {
    const RAIL_W: f32 = 72.0;
    const LIST_COLLAPSED_W: f32 = 68.0;
    const DRAWER_W: f32 = 318.0;
    const MIN_FEED_W: f32 = 340.0;
    const SHELL_PAD: f32 = 20.0;

    let LayoutInput {
        window_width,
        has_selected_chat,
        narrow_show_list,
        saved_drawer_open,
        saved_list_collapsed,
        saved_list_width,
    } = input;

    let show_rail = window_width >= 520.0;
    let show_top_search = window_width >= 760.0;
    let show_top_brand_text = window_width >= 450.0;
    let compact_window = window_width < 560.0;
    let dual_pane = window_width >= 760.0;

    let (show_list, show_chat, list_full_width, show_back_button, effective_list_width) =
        if dual_pane {
            let avail_for_list = (window_width - RAIL_W - MIN_FEED_W - SHELL_PAD).max(180.0);
            let eff_w = if saved_list_collapsed {
                LIST_COLLAPSED_W
            } else {
                saved_list_width.clamp(180.0, 440.0).min(avail_for_list)
            };
            (true, true, false, false, eff_w)
        } else if has_selected_chat && !narrow_show_list {
            (
                false,
                true,
                false,
                true,
                saved_list_width.clamp(180.0, 440.0),
            )
        } else {
            let full_w = (window_width - if show_rail { RAIL_W } else { 0.0 } - 18.0).max(200.0);
            (true, false, true, false, full_w)
        };

    let used_list_w = if show_list { effective_list_width } else { 0.0 };
    let used_rail_w = if show_rail { RAIL_W } else { 0.0 };
    let can_show_drawer = dual_pane
        && has_selected_chat
        && window_width >= used_rail_w + used_list_w + DRAWER_W + MIN_FEED_W + SHELL_PAD;
    let show_drawer = can_show_drawer && saved_drawer_open;

    let max_bubble_width = if compact_window {
        (window_width - if show_rail { RAIL_W } else { 0.0 } - 78.0).clamp(196.0, 480.0)
    } else {
        480.0
    };

    ResponsiveLayout {
        show_rail,
        show_list,
        show_chat,
        show_drawer,
        can_show_drawer,
        show_back_button,
        show_top_search,
        show_top_brand_text,
        list_full_width,
        compact_window,
        effective_list_width,
        max_bubble_width,
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent UI toggle states inside the desktop workspace shell"
)]
pub(crate) struct Workspace {
    pub window_width: f32,
    pub window_height: f32,
    pub narrow_show_list: bool,
    pub narrow_show_drawer: bool,
    pub chat_scroll: BTreeMap<ChatId, ui_state::ChatScrollState>,
    pub pending_restore_chat_id: Option<ChatId>,
    pub pending_restore_drawer_files: bool,
    pub ui_state_dirty: bool,
    pub scroll_restore_guard: Option<(ChatId, Instant)>,
    pub user: UserSummaryDto,
    pub real_roles: messenger_protocol::user::UserRolesDto,
    pub debug_roles_override: Option<messenger_protocol::user::UserRolesDto>,
    pub settings: UserSettingsDto,
    pub section: NavSection,
    pub nav_history: Vec<NavSection>,
    pub nav_index: usize,
    pub admin_section: AdminSection,
    pub ws_status: WsStatus,
    pub ping_rtt_ms: Option<u64>,
    pub chats: Vec<ChatDto>,
    pub users: BTreeMap<UserId, UserSummaryDto>,
    pub departments: Vec<DepartmentDto>,
    pub avatar_handles: BTreeMap<UserId, iced::widget::image::Handle>,
    pub avatar_order: VecDeque<UserId>,
    pub selected_chat_id: Option<ChatId>,
    pub last_group_chat_id: Option<ChatId>,
    pub last_direct_chat_id: Option<ChatId>,
    pub drawer_file_search: String,
    pub drawer_member_search: String,
    pub list_collapsed: bool,
    pub list_width: f32,
    pub admin_sidebar_collapsed: bool,
    pub admin_sidebar_width: f32,
    pub resizing_panel: Option<ResizePanel>,
    pub list_filter: String,
    pub unread_only: bool,
    pub chat_list_filter: ChatListFilter,
    pub pinned_chat_ids: BTreeSet<ChatId>,
    pub mentioned_chat_ids: BTreeSet<ChatId>,
    pub manual_unread_chat_ids: BTreeSet<ChatId>,
    pub archived_chat_ids: BTreeSet<ChatId>,
    pub chat_folders: Vec<ChatFolder>,
    pub folder_name_draft: String,
    pub editing_folder_id: Option<u64>,
    pub unread_divider_count: u64,
    pub show_scroll_down: bool,
    pub feed_offsets: Vec<f32>,
    pub feed_offsets_key: (Option<ChatId>, usize, i64, i64),
    pub feed_abs_y: f32,
    pub feed_viewport_h: f32,
    pub feed_window: Option<(usize, usize)>,
    pub feed_sticky_bottom: bool,
    pub drag_file_hover: bool,
    pub drawer_open: bool,
    pub drawer_mode: DrawerMode,
    pub more_menu_open: bool,
    pub emoji_picker_open: bool,
    pub reaction_picker_target: Option<MessageId>,
    pub emoji_tab: emoji_picker::EmojiTab,
    pub emoji_search: String,
    pub recent_emojis: Vec<String>,
    pub chat_drafts: BTreeMap<ChatId, String>,
    pub thumb_handles: BTreeMap<String, iced::widget::image::Handle>,
    pub thumb_loading: BTreeSet<String>,
    pub image_handles: BTreeMap<String, iced::widget::image::Handle>,
    pub image_loading: BTreeSet<String>,
    pub image_failed: BTreeSet<String>,
    pub gif_anims: BTreeMap<String, crate::gif_anim::GifAnimation>,
    pub gif_start: Instant,
    pub gif_elapsed_ms: u64,
    pub link_previews: BTreeMap<String, Option<messenger_protocol::features::LinkPreviewDto>>,
    pub link_preview_loading: BTreeSet<String>,
    pub lightbox: Option<LightboxState>,
    pub chat_counts: Option<ChatCountsDto>,
    pub chat_members: Vec<ChatMemberDto>,
    pub chat_members_cache: BTreeMap<ChatId, BTreeSet<UserId>>,
    pub pinned_messages: Vec<MessageDto>,
    pub drawer_files: Vec<MessageFileDto>,
    pub drawer_polls: Vec<MessageDto>,
    pub thread_root: Option<MessageDto>,
    pub thread_replies: Vec<MessageDto>,
    pub thread_loading: bool,
    pub thread_input: String,
    pub rename_chat_input: String,
    pub messages: Vec<MessageDto>,
    pub scheduled_messages: Vec<messenger_protocol::message::ScheduledMessageDto>,
    pub outbox: Vec<OutboxItem>,
    pub has_older: bool,
    pub loading_older: bool,
    pub has_newer: bool,
    pub loading_newer: bool,
    pub hovered_message_id: Option<MessageId>,
    pub highlighted_message_id: Option<MessageId>,
    pub selected_message_ids: BTreeSet<MessageId>,
    pub bulk_forward_active: bool,
    pub typing_users: BTreeMap<ChatId, UserId>,
    pub composer_text: String,
    pub composer_editor: iced::widget::text_editor::Content,
    pub reply_to: Option<ReplyDraft>,
    pub editing_message_id: Option<MessageId>,
    pub pending_uploads: Vec<PendingUploadDto>,
    pub pending_upload_thumbs: BTreeMap<String, iced::widget::image::Handle>,
    pub poll_draft: PollDraft,
    pub poll_pending_selections: BTreeMap<PollId, Vec<PollOptionId>>,
    pub message_menu_id: Option<MessageId>,
    pub global_search_query: String,
    pub global_search_open: bool,
    pub panel_search: PanelSearchState,
    pub top_search: PanelSearchState,
    pub search_modal_target: SearchOrigin,
    pub admin_search_query: String,
    pub admin_dept_search_query: String,
    pub audit_logs: Vec<messenger_protocol::user::AuditLogEntryDto>,
    pub audit_filter: AuditLogFilter,
    pub audit_adv_filter: AuditAdvFilterState,
    pub audit_presets: Vec<crate::ui_state::PersistedAuditPreset>,
    pub audit_preset_name_input: String,
    pub audit_loading: bool,
    pub audit_has_more: bool,
    pub audit_next_before_id: Option<i64>,
    pub audit_error: Option<String>,
    pub selected_dept_id: Option<DepartmentId>,
    pub send_with_ctrl_enter: bool,
    pub minimize_to_tray: bool,
    pub quiet_hours_enabled: bool,
    pub quiet_hours_start: u8,
    pub quiet_hours_end: u8,
    pub in_app_popups_enabled: bool,
    pub sounds_enabled: bool,
    pub sound_messages: bool,
    pub sound_calls: bool,
    pub sound_sent: bool,
    pub sound_volume: f32,
    pub notifications: Vec<InAppNotification>,
    pub dept_search_query: String,
    pub dept_view_mode: DeptViewMode,
    pub kanban_cards: BTreeMap<DepartmentId, Vec<messenger_protocol::kanban::KanbanCardDto>>,
    pub kanban_settings: BTreeMap<DepartmentId, messenger_protocol::kanban::KanbanBoardSettingsDto>,
    pub kanban_loaded_depts: BTreeSet<DepartmentId>,
    pub kanban_show_archived: bool,
    pub kanban_loading: bool,
    pub kanban_error: Option<String>,
    pub kanban_search_query: String,
    pub kanban_filter: KanbanFilterMode,
    pub kanban_drag: Option<KanbanDragState>,
    pub kanban_desc_editor: iced::widget::text_editor::Content,
    pub collapsed_depts: BTreeSet<DepartmentId>,
    pub active_sessions: Vec<messenger_protocol::auth::ActiveSessionDto>,
    pub sessions_loading: bool,
    pub profile_edit: ProfileEditSection,
    pub profile_surname: String,
    pub profile_name: String,
    pub profile_midname: String,
    pub chat_active_call: Option<CallStateDto>,
    pub incoming_call: Option<CallStateDto>,
    pub active_call: Option<ActiveCallSession>,
    pub call_history: Vec<messenger_protocol::call::CallHistoryItemDto>,
    pub call_history_filter: messenger_protocol::call::CallHistoryFilter,
    pub call_history_loading: bool,
    pub call_history_has_more: bool,
    pub call_history_error: Option<String>,
    pub unseen_missed_calls: u64,
    pub board: crate::whiteboard::WhiteboardState,
    pub selected_input_device: Option<String>,
    pub selected_output_device: Option<String>,
    pub call_volumes: BTreeMap<UserId, f32>,
    pub audio_input_devices: Vec<String>,
    pub audio_output_devices: Vec<String>,
    pub screen_sources: Vec<crate::screen_share::ScreenSource>,
    pub screen_sources_loading: bool,
    pub screen_pending_source_id: Option<String>,
    pub screen_preset: crate::screen_share::ScreenSharePreset,
    pub screen_time_limit: crate::screen_share::ScreenTimeLimit,
    pub screen_share_audio: bool,
    pub stage_pip: StagePipState,
    pub modal: ActiveModal,
    pub picker: Option<PickerState>,
    pub accent_rgb: (u8, u8, u8),
    pub downloaded_files: BTreeMap<String, PathBuf>,
    pub voice_cache: BTreeMap<MessageId, Vec<u8>>,
    pub voice_transcripts: BTreeMap<MessageId, String>,
    pub voice_transcribing: BTreeSet<MessageId>,
    pub voice_transcript_hidden: BTreeSet<MessageId>,
    pub voice_playback: audio::PlaybackSnapshot,
    pub voice_loading_id: Option<MessageId>,
    pub voice_recording: Option<audio::RecordingSnapshot>,
    pub anim: UiAnim,
    pub status_note: Option<String>,
}

pub(crate) enum Screen {
    Restoring,
    Login,
    Workspace(Box<Workspace>),
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent UI chrome and login flags on top-level desktop app state"
)]
pub(crate) struct MessengerApp {
    pub profile_suffix: Option<String>,
    pub server_url: String,
    pub username: String,
    pub password: String,
    pub remember_me: bool,
    pub show_password: bool,
    pub show_server_modal: bool,
    pub server_url_draft: String,
    pub window_id: Option<window::Id>,
    pub window_width: f32,
    pub window_height: f32,
    pub window_focused: bool,
    pub window_hidden: bool,
    pub is_maximized: bool,
    pub close_hovered: bool,
    pub system_mode: iced::theme::Mode,
    pub accent_rgb: (u8, u8, u8),
    pub toast_seq: u64,
    pub notif_seq: u64,
    pub is_busy: bool,
    pub error_banner: Option<String>,
    pub login_notice: Option<String>,
    pub screen: Screen,
    pub(crate) auth: Option<Arc<AuthSessionManager>>,
    pub(crate) cache: Option<LocalCache>,
    pub(crate) voice_player: audio::VoicePlayerHandle,
    pub(crate) voice_recorder: audio::VoiceRecorderHandle,
    pub(crate) sounds: crate::sounds::SoundEngine,
    pub(crate) call_audio: Option<call_audio::CallAudioHandle>,
    pub(crate) screen_share: Option<crate::screen_share::ScreenShareHandle>,
    pub(crate) tray: Option<tray::TrayController>,
    pub(crate) ws_outbound: Option<mpsc::Sender<ClientEvent>>,
    pub(crate) ws_stop: Option<watch::Sender<bool>>,
}

pub(crate) type SessionBundle = (Arc<AuthSessionManager>, UserSummaryDto, LocalCache);

impl Workspace {
    pub(crate) fn responsive_layout(&self) -> ResponsiveLayout {
        compute_responsive_layout(LayoutInput {
            window_width: self.window_width,
            has_selected_chat: self.selected_chat_id.is_some(),
            narrow_show_list: self.narrow_show_list,
            saved_drawer_open: self.drawer_open,
            saved_list_collapsed: self.list_collapsed,
            saved_list_width: self.list_width,
        })
    }

    pub(crate) fn set_composer_text(&mut self, text: String) {
        use iced::widget::text_editor;
        self.composer_editor = text_editor::Content::with_text(&text);
        self.composer_editor
            .perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
        self.composer_text = text;
    }

    pub(crate) fn clear_composer(&mut self) {
        self.composer_text.clear();
        self.composer_editor = iced::widget::text_editor::Content::new();
    }

    pub(crate) fn refresh_feed_offsets(&mut self) {
        let len = self.messages.len();
        let first_id = self.messages.first().map_or(0, |m| m.id.get());
        let last_id = self.messages.last().map_or(0, |m| m.id.get());
        let key = (self.selected_chat_id, len, first_id, last_id);
        if self.feed_offsets_key == key && self.feed_offsets.len() == len + 1 {
            return;
        }
        self.feed_offsets_key = key;
        self.feed_offsets = crate::helpers::compute_prefix_offsets(&self.messages);
        self.feed_window = None;
    }
}

#[cfg(test)]
mod tests {
    use messenger_protocol::enums::UserStatusType;
    use messenger_protocol::user::UserRolesDto;

    use super::*;

    fn mk_user(id: i64, dept_id: Option<i64>, is_admin: bool) -> UserSummaryDto {
        UserSummaryDto {
            id: UserId(id),
            username: format!("u{id}"),
            surname: Some("Иванов".to_owned()),
            name: Some("Иван".to_owned()),
            midname: None,
            department_id: dept_id.map(DepartmentId),
            avatar_url: None,
            status_type: UserStatusType::Online,
            status_expires_at: None,
            last_online_at: None,
            is_online: false,
            is_banned: false,
            roles: UserRolesDto {
                is_admin,
                is_department_head: false,
            },
        }
    }

    fn mk_dept(id: i64, head_id: Option<i64>) -> DepartmentDto {
        DepartmentDto {
            id: DepartmentId(id),
            name: format!("Отдел {id}"),
            parent_department_id: None,
            chat_id: None,
            head_id: head_id.map(UserId),
            is_admin_department: false,
        }
    }

    #[test]
    fn audit_action_category_mapping_matches_server_target_types() {
        assert!(audit_action_matches_category(
            "kanban.move",
            AuditLogFilter::Kanban
        ));
        assert!(audit_action_matches_category(
            "kanban.",
            AuditLogFilter::Kanban
        ));
        assert!(!audit_action_matches_category(
            "kanban.settings",
            AuditLogFilter::Kanban
        ));
        assert!(audit_action_matches_category(
            "kanban.settings",
            AuditLogFilter::Departments
        ));
        assert!(audit_action_matches_category(
            "department.member_add",
            AuditLogFilter::Departments
        ));
        assert!(audit_action_matches_category(
            "user.ban",
            AuditLogFilter::Users
        ));
        assert!(!audit_action_matches_category(
            "user.ban",
            AuditLogFilter::Kanban
        ));
        assert!(audit_action_matches_category(
            "kanban.settings",
            AuditLogFilter::All
        ));
        assert_eq!(
            category_for_audit_action("kanban.settings"),
            Some(AuditLogFilter::Departments)
        );
        assert_eq!(
            category_for_audit_action("kanban.create"),
            Some(AuditLogFilter::Kanban)
        );
        assert_eq!(
            category_for_audit_action("user.role"),
            Some(AuditLogFilter::Users)
        );
        assert_eq!(
            category_for_audit_action("kanban.custom"),
            Some(AuditLogFilter::Kanban)
        );
    }

    #[test]
    fn audit_actor_and_department_relation_is_symmetric() {
        let dept_a = mk_dept(1, Some(10));
        let dept_b = mk_dept(2, None);
        let member_a = mk_user(11, Some(1), false);
        let head_a_from_b = mk_user(10, Some(2), false);
        let outsider_b = mk_user(12, Some(2), false);
        let admin = mk_user(1, Some(99), true);

        assert!(audit_user_matches_department(&member_a, &dept_a));
        assert!(audit_department_matches_actor(&dept_a, &member_a));
        assert!(!audit_user_matches_department(&member_a, &dept_b));
        assert!(!audit_department_matches_actor(&dept_b, &member_a));

        assert!(audit_user_matches_department(&head_a_from_b, &dept_a));
        assert!(audit_user_matches_department(&head_a_from_b, &dept_b));
        assert!(audit_department_matches_actor(&dept_a, &head_a_from_b));

        assert!(!audit_user_matches_department(&outsider_b, &dept_a));
        assert!(audit_user_matches_department(&admin, &dept_a));
        assert!(audit_user_matches_department(&admin, &dept_b));
        assert!(audit_department_matches_actor(&dept_a, &admin));
        assert!(audit_department_matches_actor(&dept_b, &admin));
    }
}
