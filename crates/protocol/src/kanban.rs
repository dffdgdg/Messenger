use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Deserializer, Serialize};

use crate::ids::{DepartmentId, KanbanCardId, UserId};

#[expect(
    clippy::option_option,
    reason = "tri-state PATCH distinguishes omitted field from explicit JSON null"
)]
fn deserialize_double_option<'de, T, D>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    T: Deserialize<'de>,
    D: Deserializer<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KanbanColumn {
    Todo,
    InProgress,
    Review,
    Done,
}

impl KanbanColumn {
    pub const ALL: [Self; 4] = [Self::Todo, Self::InProgress, Self::Review, Self::Done];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::InProgress => "in_progress",
            Self::Review => "review",
            Self::Done => "done",
        }
    }

    #[must_use]
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Todo => Some(Self::InProgress),
            Self::InProgress => Some(Self::Review),
            Self::Review => Some(Self::Done),
            Self::Done => None,
        }
    }

    #[must_use]
    pub const fn prev(self) -> Option<Self> {
        match self {
            Self::Todo => None,
            Self::InProgress => Some(Self::Todo),
            Self::Review => Some(Self::InProgress),
            Self::Done => Some(Self::Review),
        }
    }
}

#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum KanbanPriority {
    Low,
    #[default]
    Medium,
    High,
    Urgent,
}

impl KanbanPriority {
    pub const ALL: [Self; 4] = [Self::Low, Self::Medium, Self::High, Self::Urgent];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Urgent => "urgent",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KanbanCardDto {
    pub id: KanbanCardId,
    pub department_id: DepartmentId,
    pub title: String,
    pub description: String,
    pub column: KanbanColumn,
    pub priority: KanbanPriority,
    pub position: i32,
    pub assignee_id: Option<UserId>,
    pub created_by_id: Option<UserId>,
    pub due_date: Option<NaiveDate>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub is_archived: bool,
    #[serde(default)]
    pub archived_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub source_message_id: Option<crate::ids::MessageId>,
    #[serde(default)]
    pub checklist_done: u32,
    #[serde(default)]
    pub checklist_total: u32,
    #[serde(default)]
    pub comments_count: u32,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateKanbanCardRequest {
    pub title: String,
    #[serde(default)]
    pub description: String,
    pub column: KanbanColumn,
    #[serde(default)]
    pub priority: KanbanPriority,
    pub assignee_id: Option<UserId>,
    pub due_date: Option<NaiveDate>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub source_message_id: Option<crate::ids::MessageId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UpdateKanbanCardRequest {
    pub title: Option<String>,
    pub description: Option<String>,
    pub priority: Option<KanbanPriority>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub assignee_id: Option<Option<UserId>>,
    #[serde(default, deserialize_with = "deserialize_double_option")]
    pub due_date: Option<Option<NaiveDate>>,
    pub labels: Option<Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveKanbanCardRequest {
    pub column: KanbanColumn,
    pub position: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveKanbanCardRequest {
    pub archived: bool,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "five independent per-department Kanban permission/policy flags"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KanbanBoardSettingsDto {
    pub department_id: DepartmentId,
    pub wip_todo: Option<i32>,
    pub wip_in_progress: Option<i32>,
    pub wip_review: Option<i32>,
    pub wip_done: Option<i32>,
    pub allow_members_create: bool,
    pub allow_members_edit_others: bool,
    pub allow_members_move_to_done: bool,
    pub allow_members_delete_own: bool,
    pub require_due_date: bool,
}

impl KanbanBoardSettingsDto {
    #[must_use]
    pub const fn default_for(department_id: DepartmentId) -> Self {
        Self {
            department_id,
            wip_todo: None,
            wip_in_progress: None,
            wip_review: None,
            wip_done: None,
            allow_members_create: true,
            allow_members_edit_others: true,
            allow_members_move_to_done: true,
            allow_members_delete_own: true,
            require_due_date: false,
        }
    }

    #[must_use]
    pub const fn wip_limit(&self, col: KanbanColumn) -> Option<i32> {
        match col {
            KanbanColumn::Todo => self.wip_todo,
            KanbanColumn::InProgress => self.wip_in_progress,
            KanbanColumn::Review => self.wip_review,
            KanbanColumn::Done => self.wip_done,
        }
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "five independent per-department Kanban policy flags updated atomically"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateKanbanBoardSettingsRequest {
    pub wip_todo: Option<i32>,
    pub wip_in_progress: Option<i32>,
    pub wip_review: Option<i32>,
    pub wip_done: Option<i32>,
    pub allow_members_create: bool,
    pub allow_members_edit_others: bool,
    pub allow_members_move_to_done: bool,
    pub allow_members_delete_own: bool,
    pub require_due_date: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KanbanChecklistItemDto {
    pub id: i64,
    pub card_id: KanbanCardId,
    pub text: String,
    pub is_done: bool,
    pub position: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateChecklistItemRequest {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UpdateChecklistItemRequest {
    pub text: Option<String>,
    pub is_done: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KanbanCommentDto {
    pub id: i64,
    pub card_id: KanbanCardId,
    pub author_id: Option<UserId>,
    pub body: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateKanbanCommentRequest {
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KanbanCardDetailsDto {
    pub card: KanbanCardDto,
    pub checklist: Vec<KanbanChecklistItemDto>,
    pub comments: Vec<KanbanCommentDto>,
}
