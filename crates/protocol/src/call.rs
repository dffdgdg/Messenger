use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::enums::{CallEndReason, CallStatus};
use crate::ids::{ChatId, DepartmentId, UserId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IceServerDto {
    pub urls: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<String>,
}

/// Short-lived SFU credentials returned by `server-api` (no unauthenticated UDP relay).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallJoinCredentialsDto {
    pub call_id: Uuid,
    pub room_name: String,
    pub sfu_url: String,
    pub access_token: String,
    pub expires_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ice_servers: Vec<IceServerDto>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallStateDto {
    pub call_id: Uuid,
    pub chat_id: ChatId,
    pub status: CallStatus,
    pub initiator_id: UserId,
    pub started_at: DateTime<Utc>,
    pub participant_ids: Vec<UserId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muted_user_ids: Vec<UserId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallChatMessageDto {
    pub id: Uuid,
    pub call_id: Uuid,
    pub sender_id: UserId,
    pub content: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendCallChatMessageRequest {
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallEndedDto {
    pub call_id: Uuid,
    pub chat_id: ChatId,
    pub reason: CallEndReason,
    pub ended_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallHistoryDirection {
    Incoming,
    Outgoing,
    Missed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallHistoryFilter {
    #[default]
    All,
    Missed,
    Incoming,
    Outgoing,
}

impl CallHistoryFilter {
    #[must_use]
    pub const fn as_query_param(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Missed => "missed",
            Self::Incoming => "incoming",
            Self::Outgoing => "outgoing",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallHistoryItemDto {
    pub call_id: Uuid,
    pub chat_id: ChatId,
    pub initiator_id: Option<UserId>,
    pub started_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<DateTime<Utc>>,
    pub duration_seconds: u32,
    pub direction: CallHistoryDirection,
    pub is_active: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joined_user_ids: Vec<UserId>,
}

/// World-space 2D coordinate on a collaborative call whiteboard.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoardPoint {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoardStrokeStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

const fn default_board_opacity() -> f32 {
    1.0
}

const fn default_board_rounded() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum BoardElementKind {
    Stroke {
        points: Vec<BoardPoint>,
    },
    Line {
        start: BoardPoint,
        end: BoardPoint,
    },
    Arrow {
        start: BoardPoint,
        end: BoardPoint,
    },
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        #[serde(default)]
        filled: bool,
    },
    Diamond {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    },
    Ellipse {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        #[serde(default)]
        filled: bool,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        font_size: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardElementDto {
    pub id: Uuid,
    pub author_id: UserId,
    pub version: u32,
    pub color: String,
    pub stroke_width: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<String>,
    #[serde(default)]
    pub stroke_style: BoardStrokeStyle,
    #[serde(default)]
    pub roughness: u8,
    #[serde(default = "default_board_rounded")]
    pub rounded: bool,
    #[serde(default = "default_board_opacity")]
    pub opacity: f32,
    #[serde(default)]
    pub z_index: i32,
    pub kind: BoardElementKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BoardOpDto {
    Upsert { element: BoardElementDto },
    Delete { element_id: Uuid },
    Clear,
}

/// Serializes `BTreeMap<UserId, String>` using string keys so `#[serde(tag = "kind")]`
/// deserialization works reliably with `serde_json` (internally tagged enums buffer maps via
/// `Content`, which cannot deserialize stringified JSON keys directly into integers).
mod user_id_votes_map {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::ids::UserId;

    pub fn serialize<S>(map: &BTreeMap<UserId, String>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let raw: BTreeMap<String, &String> =
            map.iter().map(|(k, v)| (k.get().to_string(), v)).collect();
        raw.serialize(serializer)
    }

    pub fn deserialize<'de, D>(deserializer: D) -> Result<BTreeMap<UserId, String>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = BTreeMap::<String, String>::deserialize(deserializer)?;
        raw.into_iter()
            .map(|(k, v)| {
                let id = k
                    .parse::<i64>()
                    .map_err(|e| serde::de::Error::custom(format!("invalid user id key: {e}")))?;
                Ok((UserId(id), v))
            })
            .collect()
    }
}

/// Mutually exclusive content or activity shown on the call stage (at most one active per call).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CallPresentationKind {
    Whiteboard,
    Kanban {
        department_id: DepartmentId,
    },
    Screen,
    /// Shared synchronized standup/focus countdown timer.
    Timer {
        duration_secs: u32,
        remaining_secs: u32,
        running: bool,
        updated_at_ms: i64,
    },
    /// Planning poker activity: card values stay hidden until `revealed == true`.
    Poker {
        topic: String,
        revealed: bool,
        #[serde(default)]
        voted_user_ids: Vec<UserId>,
        #[serde(default, with = "user_id_votes_map")]
        revealed_votes: BTreeMap<UserId, String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallPresentationDto {
    pub presenter_id: UserId,
    pub kind: CallPresentationKind,
    pub started_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCallPresentationRequest {
    pub kind: CallPresentationKind,
    #[serde(default)]
    pub force: bool,
    /// Optional screen-share time limit in seconds (`60..=14400`). `None` means no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_duration_secs: Option<u32>,
}

/// Interactive state mutation applied to the active call activity (`Timer` or `Poker`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum CallActivityAction {
    TimerToggle,
    TimerReset { duration_secs: u32 },
    PokerVote { card: String },
    PokerReveal,
    PokerReset { topic: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_presentation_roundtrips_all_kinds() -> Result<(), serde_json::Error> {
        let now = Utc::now();
        for kind in [
            CallPresentationKind::Whiteboard,
            CallPresentationKind::Kanban {
                department_id: DepartmentId(7),
            },
            CallPresentationKind::Screen,
            CallPresentationKind::Timer {
                duration_secs: 900,
                remaining_secs: 450,
                running: true,
                updated_at_ms: now.timestamp_millis(),
            },
            CallPresentationKind::Poker {
                topic: "Оценка задачи".to_owned(),
                revealed: true,
                voted_user_ids: vec![UserId(1), UserId(2)],
                revealed_votes: BTreeMap::from([
                    (UserId(1), "5".to_owned()),
                    (UserId(2), "8".to_owned()),
                ]),
            },
        ] {
            let dto = CallPresentationDto {
                presenter_id: UserId(42),
                kind,
                started_at: now,
                expires_at: Some(now),
            };
            let json = serde_json::to_string(&dto)?;
            let decoded: CallPresentationDto = serde_json::from_str(&json)?;
            assert_eq!(decoded, dto);
        }
        Ok(())
    }
}
