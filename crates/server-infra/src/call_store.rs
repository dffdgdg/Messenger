//! Redis-backed call state store enabling multi-replica signaling coordination.

use chrono::{DateTime, Utc};
use messenger_domain::enums::CallStatus;
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, DepartmentId, UserId};
use messenger_server_app::ports::{
    BoardElementKindRecord, BoardElementRecord, BoardOpRecord, BoardPointRecord,
    BoardStrokeStyleRecord, CallChatMessageRecord, CallPresentationKindRecord,
    CallPresentationRecord, CallStateRecord, CallStateStore,
};
use redis::AsyncCommands as _;
use redis::aio::ConnectionManager;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[expect(
    clippy::needless_pass_by_value,
    reason = "passed directly to Result::map_err"
)]
fn map_err(err: redis::RedisError) -> DomainError {
    tracing::error!(error = %err, "redis call store error");
    DomainError::internal("call store operation failed")
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredCall {
    call_id: Uuid,
    chat_id: i64,
    room_name: String,
    status: String,
    initiator_id: i64,
    started_at: DateTime<Utc>,
    participant_ids: Vec<i64>,
    #[serde(default)]
    muted_user_ids: Vec<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredCallChatMsg {
    id: Uuid,
    call_id: Uuid,
    sender_id: i64,
    content: String,
    created_at: DateTime<Utc>,
}

impl From<&CallStateRecord> for StoredCall {
    fn from(r: &CallStateRecord) -> Self {
        Self {
            call_id: r.call_id,
            chat_id: r.chat_id.get(),
            room_name: r.room_name.clone(),
            status: match r.status {
                CallStatus::Ringing => "ringing",
                CallStatus::Active => "active",
                CallStatus::Ended => "ended",
            }
            .to_owned(),
            initiator_id: r.initiator_id.get(),
            started_at: r.started_at,
            participant_ids: r.participant_ids.iter().map(|u| u.get()).collect(),
            muted_user_ids: r.muted_user_ids.iter().map(|u| u.get()).collect(),
        }
    }
}

impl From<StoredCall> for CallStateRecord {
    fn from(s: StoredCall) -> Self {
        Self {
            call_id: s.call_id,
            chat_id: ChatId(s.chat_id),
            room_name: s.room_name,
            status: match s.status.as_str() {
                "ringing" => CallStatus::Ringing,
                "ended" => CallStatus::Ended,
                _ => CallStatus::Active,
            },
            initiator_id: UserId(s.initiator_id),
            started_at: s.started_at,
            participant_ids: s.participant_ids.into_iter().map(UserId).collect(),
            muted_user_ids: s.muted_user_ids.into_iter().map(UserId).collect(),
        }
    }
}

fn call_key(call_id: Uuid) -> String {
    format!("call:{call_id}")
}

fn chat_call_key(chat_id: ChatId) -> String {
    format!("call:chat:{chat_id}")
}

fn call_chat_key(call_id: Uuid) -> String {
    format!("call:{call_id}:chat")
}

fn call_board_key(call_id: Uuid) -> String {
    format!("call:{call_id}:board")
}

fn call_presentation_key(call_id: Uuid) -> String {
    format!("call:{call_id}:presentation")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum StoredPresentationKind {
    Whiteboard,
    Kanban {
        department_id: i64,
    },
    Screen,
    Timer {
        duration_secs: u32,
        remaining_secs: u32,
        running: bool,
        updated_at_ms: i64,
    },
    Poker {
        topic: String,
        revealed: bool,
        /// Stringified user IDs avoid `serde`'s internal-tag `Content` integer-key limitation.
        #[serde(default)]
        votes: std::collections::BTreeMap<String, String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredPresentation {
    presenter_id: i64,
    kind: StoredPresentationKind,
    started_at: DateTime<Utc>,
    #[serde(default)]
    expires_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct StoredBoardPoint {
    x: f32,
    y: f32,
}

const fn default_opacity() -> f32 {
    1.0
}

const fn default_rounded() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
enum StoredBoardKind {
    Stroke {
        points: Vec<StoredBoardPoint>,
    },
    Line {
        start: StoredBoardPoint,
        end: StoredBoardPoint,
    },
    Arrow {
        start: StoredBoardPoint,
        end: StoredBoardPoint,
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

#[derive(Debug, Serialize, Deserialize)]
struct StoredBoardElement {
    id: Uuid,
    author_id: i64,
    version: u32,
    color: String,
    stroke_width: f32,
    #[serde(default)]
    fill_color: Option<String>,
    #[serde(default)]
    stroke_style: String,
    #[serde(default)]
    roughness: u8,
    #[serde(default = "default_rounded")]
    rounded: bool,
    #[serde(default = "default_opacity")]
    opacity: f32,
    #[serde(default)]
    z_index: i32,
    kind: StoredBoardKind,
}

impl From<&BoardElementRecord> for StoredBoardElement {
    fn from(r: &BoardElementRecord) -> Self {
        let kind = match &r.kind {
            BoardElementKindRecord::Stroke { points } => StoredBoardKind::Stroke {
                points: points
                    .iter()
                    .map(|p| StoredBoardPoint { x: p.x, y: p.y })
                    .collect(),
            },
            BoardElementKindRecord::Line { start, end } => StoredBoardKind::Line {
                start: StoredBoardPoint {
                    x: start.x,
                    y: start.y,
                },
                end: StoredBoardPoint { x: end.x, y: end.y },
            },
            BoardElementKindRecord::Arrow { start, end } => StoredBoardKind::Arrow {
                start: StoredBoardPoint {
                    x: start.x,
                    y: start.y,
                },
                end: StoredBoardPoint { x: end.x, y: end.y },
            },
            BoardElementKindRecord::Rect {
                x,
                y,
                width,
                height,
                filled,
            } => StoredBoardKind::Rect {
                x: *x,
                y: *y,
                width: *width,
                height: *height,
                filled: *filled,
            },
            BoardElementKindRecord::Diamond {
                x,
                y,
                width,
                height,
            } => StoredBoardKind::Diamond {
                x: *x,
                y: *y,
                width: *width,
                height: *height,
            },
            BoardElementKindRecord::Ellipse {
                x,
                y,
                width,
                height,
                filled,
            } => StoredBoardKind::Ellipse {
                x: *x,
                y: *y,
                width: *width,
                height: *height,
                filled: *filled,
            },
            BoardElementKindRecord::Text {
                x,
                y,
                text,
                font_size,
            } => StoredBoardKind::Text {
                x: *x,
                y: *y,
                text: text.clone(),
                font_size: *font_size,
            },
        };
        Self {
            id: r.id,
            author_id: r.author_id.get(),
            version: r.version,
            color: r.color.clone(),
            stroke_width: r.stroke_width,
            fill_color: r.fill_color.clone(),
            stroke_style: match r.stroke_style {
                BoardStrokeStyleRecord::Solid => "solid",
                BoardStrokeStyleRecord::Dashed => "dashed",
                BoardStrokeStyleRecord::Dotted => "dotted",
            }
            .to_owned(),
            roughness: r.roughness,
            rounded: r.rounded,
            opacity: r.opacity,
            z_index: r.z_index,
            kind,
        }
    }
}

impl From<StoredBoardElement> for BoardElementRecord {
    fn from(s: StoredBoardElement) -> Self {
        let kind = match s.kind {
            StoredBoardKind::Stroke { points } => BoardElementKindRecord::Stroke {
                points: points
                    .into_iter()
                    .map(|p| BoardPointRecord { x: p.x, y: p.y })
                    .collect(),
            },
            StoredBoardKind::Line { start, end } => BoardElementKindRecord::Line {
                start: BoardPointRecord {
                    x: start.x,
                    y: start.y,
                },
                end: BoardPointRecord { x: end.x, y: end.y },
            },
            StoredBoardKind::Arrow { start, end } => BoardElementKindRecord::Arrow {
                start: BoardPointRecord {
                    x: start.x,
                    y: start.y,
                },
                end: BoardPointRecord { x: end.x, y: end.y },
            },
            StoredBoardKind::Rect {
                x,
                y,
                width,
                height,
                filled,
            } => BoardElementKindRecord::Rect {
                x,
                y,
                width,
                height,
                filled,
            },
            StoredBoardKind::Diamond {
                x,
                y,
                width,
                height,
            } => BoardElementKindRecord::Diamond {
                x,
                y,
                width,
                height,
            },
            StoredBoardKind::Ellipse {
                x,
                y,
                width,
                height,
                filled,
            } => BoardElementKindRecord::Ellipse {
                x,
                y,
                width,
                height,
                filled,
            },
            StoredBoardKind::Text {
                x,
                y,
                text,
                font_size,
            } => BoardElementKindRecord::Text {
                x,
                y,
                text,
                font_size,
            },
        };
        Self {
            id: s.id,
            author_id: UserId(s.author_id),
            version: s.version,
            color: s.color,
            stroke_width: s.stroke_width,
            fill_color: s.fill_color,
            stroke_style: match s.stroke_style.as_str() {
                "dashed" => BoardStrokeStyleRecord::Dashed,
                "dotted" => BoardStrokeStyleRecord::Dotted,
                _ => BoardStrokeStyleRecord::Solid,
            },
            roughness: s.roughness.min(2),
            rounded: s.rounded,
            opacity: s.opacity.clamp(0.1, 1.0),
            z_index: s.z_index,
            kind,
        }
    }
}

#[derive(Clone)]
pub struct RedisCallStore {
    conn: ConnectionManager,
}

impl std::fmt::Debug for RedisCallStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedisCallStore").finish_non_exhaustive()
    }
}

impl RedisCallStore {
    pub const fn new(conn: ConnectionManager) -> Self {
        Self { conn }
    }
}

impl CallStateStore for RedisCallStore {
    async fn get_active_for_chat(&self, chat_id: ChatId) -> DomainResult<Option<CallStateRecord>> {
        let mut conn = self.conn.clone();
        let raw_id: Option<String> = conn.get(chat_call_key(chat_id)).await.map_err(map_err)?;
        let Some(raw_id) = raw_id else {
            return Ok(None);
        };
        let Ok(call_id) = Uuid::parse_str(&raw_id) else {
            return Ok(None);
        };
        self.get_by_id(call_id).await
    }

    async fn get_by_id(&self, call_id: Uuid) -> DomainResult<Option<CallStateRecord>> {
        let mut conn = self.conn.clone();
        let payload: Option<String> = conn.get(call_key(call_id)).await.map_err(map_err)?;
        let Some(json) = payload else {
            return Ok(None);
        };
        let parsed: StoredCall = serde_json::from_str(&json)
            .map_err(|_| DomainError::internal("corrupt call state in cache"))?;
        Ok(Some(parsed.into()))
    }

    async fn save_active(&self, state: &CallStateRecord, ttl_seconds: u64) -> DomainResult<()> {
        let json = serde_json::to_string(&StoredCall::from(state))
            .map_err(|_| DomainError::internal("failed serializing call state"))?;
        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        pipe.atomic()
            .set_ex(call_key(state.call_id), json, ttl_seconds)
            .set_ex(
                chat_call_key(state.chat_id),
                state.call_id.to_string(),
                ttl_seconds,
            );
        let _: ((), ()) = pipe.query_async(&mut conn).await.map_err(map_err)?;
        Ok(())
    }

    async fn delete_active(&self, call_id: Uuid, chat_id: ChatId) -> DomainResult<()> {
        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        pipe.atomic()
            .del(call_key(call_id))
            .del(chat_call_key(chat_id))
            .del(call_chat_key(call_id))
            .del(call_board_key(call_id))
            .del(call_presentation_key(call_id));
        let _: (i64, i64, i64, i64, i64) = pipe.query_async(&mut conn).await.map_err(map_err)?;
        Ok(())
    }

    async fn append_chat_message(
        &self,
        msg: &CallChatMessageRecord,
        ttl_seconds: u64,
    ) -> DomainResult<()> {
        let stored = StoredCallChatMsg {
            id: msg.id,
            call_id: msg.call_id,
            sender_id: msg.sender_id.get(),
            content: msg.content.clone(),
            created_at: msg.created_at,
        };
        let json = serde_json::to_string(&stored)
            .map_err(|_| DomainError::internal("failed serializing call chat message"))?;
        let key = call_chat_key(msg.call_id);
        let ttl_i64 = i64::try_from(ttl_seconds).unwrap_or(43_200);
        let mut conn = self.conn.clone();
        let mut pipe = redis::pipe();
        pipe.atomic()
            .rpush(&key, json)
            .ltrim(&key, -200, -1)
            .expire(&key, ttl_i64);
        let _: (i64, (), bool) = pipe.query_async(&mut conn).await.map_err(map_err)?;
        Ok(())
    }

    async fn list_chat_messages(&self, call_id: Uuid) -> DomainResult<Vec<CallChatMessageRecord>> {
        let mut conn = self.conn.clone();
        let raw: Vec<String> = conn
            .lrange(call_chat_key(call_id), 0, -1)
            .await
            .map_err(map_err)?;
        let mut out = Vec::with_capacity(raw.len());
        for entry in raw {
            if let Ok(parsed) = serde_json::from_str::<StoredCallChatMsg>(&entry) {
                out.push(CallChatMessageRecord {
                    id: parsed.id,
                    call_id: parsed.call_id,
                    sender_id: UserId(parsed.sender_id),
                    content: parsed.content,
                    created_at: parsed.created_at,
                });
            }
        }
        Ok(out)
    }

    async fn list_board_elements(&self, call_id: Uuid) -> DomainResult<Vec<BoardElementRecord>> {
        let mut conn = self.conn.clone();
        let raw: Vec<(String, String)> = conn
            .hgetall(call_board_key(call_id))
            .await
            .map_err(map_err)?;
        let mut out: Vec<BoardElementRecord> = Vec::with_capacity(raw.len());
        for (_, json) in raw {
            if let Ok(parsed) = serde_json::from_str::<StoredBoardElement>(&json) {
                out.push(parsed.into());
            }
        }
        out.sort_by_key(|el| (el.z_index, el.id));
        Ok(out)
    }

    async fn apply_board_op(
        &self,
        call_id: Uuid,
        op: &BoardOpRecord,
        max_elements: usize,
        ttl_seconds: u64,
    ) -> DomainResult<bool> {
        let key = call_board_key(call_id);
        let ttl_i64 = i64::try_from(ttl_seconds).unwrap_or(43_200);
        let mut conn = self.conn.clone();
        match op {
            BoardOpRecord::Clear => {
                let _: i64 = conn.del(&key).await.map_err(map_err)?;
                Ok(true)
            }
            BoardOpRecord::Delete { element_id } => {
                let removed: i64 = conn
                    .hdel(&key, element_id.to_string())
                    .await
                    .map_err(map_err)?;
                let _: bool = conn.expire(&key, ttl_i64).await.map_err(map_err)?;
                Ok(removed > 0)
            }
            BoardOpRecord::Upsert { element } => {
                let field = element.id.to_string();
                let existing: Option<String> = conn.hget(&key, &field).await.map_err(map_err)?;
                if let Some(prev_json) = existing {
                    if let Ok(prev) = serde_json::from_str::<StoredBoardElement>(&prev_json)
                        && element.version < prev.version
                    {
                        return Ok(false);
                    }
                } else {
                    let count: usize = conn.hlen(&key).await.map_err(map_err)?;
                    if count >= max_elements {
                        return Err(DomainError::validation(
                            "whiteboard element limit reached (500)",
                        ));
                    }
                }
                let json = serde_json::to_string(&StoredBoardElement::from(element))
                    .map_err(|_| DomainError::internal("failed serializing board element"))?;
                let mut pipe = redis::pipe();
                pipe.atomic().hset(&key, field, json).expire(&key, ttl_i64);
                let _: (i64, bool) = pipe.query_async(&mut conn).await.map_err(map_err)?;
                Ok(true)
            }
        }
    }

    async fn get_presentation(
        &self,
        call_id: Uuid,
    ) -> DomainResult<Option<CallPresentationRecord>> {
        let mut conn = self.conn.clone();
        let raw: Option<String> = conn
            .get(call_presentation_key(call_id))
            .await
            .map_err(map_err)?;
        let Some(json) = raw else {
            return Ok(None);
        };
        let Ok(stored) = serde_json::from_str::<StoredPresentation>(&json) else {
            return Ok(None);
        };
        let kind = match stored.kind {
            StoredPresentationKind::Whiteboard => CallPresentationKindRecord::Whiteboard,
            StoredPresentationKind::Kanban { department_id } => {
                CallPresentationKindRecord::Kanban {
                    department_id: DepartmentId(department_id),
                }
            }
            StoredPresentationKind::Screen => CallPresentationKindRecord::Screen,
            StoredPresentationKind::Timer {
                duration_secs,
                remaining_secs,
                running,
                updated_at_ms,
            } => CallPresentationKindRecord::Timer {
                duration_secs,
                remaining_secs,
                running,
                updated_at_ms,
            },
            StoredPresentationKind::Poker {
                topic,
                revealed,
                votes,
            } => CallPresentationKindRecord::Poker {
                topic,
                revealed,
                votes: votes
                    .into_iter()
                    .filter_map(|(uid, card)| uid.parse::<i64>().ok().map(|id| (UserId(id), card)))
                    .collect(),
            },
        };
        Ok(Some(CallPresentationRecord {
            presenter_id: UserId(stored.presenter_id),
            kind,
            started_at: stored.started_at,
            expires_at: stored.expires_at,
        }))
    }

    async fn set_presentation(
        &self,
        call_id: Uuid,
        presentation: Option<&CallPresentationRecord>,
        ttl_seconds: u64,
    ) -> DomainResult<()> {
        let mut conn = self.conn.clone();
        let key = call_presentation_key(call_id);
        let Some(pres) = presentation else {
            let _: i64 = conn.del(&key).await.map_err(map_err)?;
            return Ok(());
        };
        let stored = StoredPresentation {
            presenter_id: pres.presenter_id.get(),
            kind: match &pres.kind {
                CallPresentationKindRecord::Whiteboard => StoredPresentationKind::Whiteboard,
                CallPresentationKindRecord::Kanban { department_id } => {
                    StoredPresentationKind::Kanban {
                        department_id: department_id.get(),
                    }
                }
                CallPresentationKindRecord::Screen => StoredPresentationKind::Screen,
                CallPresentationKindRecord::Timer {
                    duration_secs,
                    remaining_secs,
                    running,
                    updated_at_ms,
                } => StoredPresentationKind::Timer {
                    duration_secs: *duration_secs,
                    remaining_secs: *remaining_secs,
                    running: *running,
                    updated_at_ms: *updated_at_ms,
                },
                CallPresentationKindRecord::Poker {
                    topic,
                    revealed,
                    votes,
                } => StoredPresentationKind::Poker {
                    topic: topic.clone(),
                    revealed: *revealed,
                    votes: votes
                        .iter()
                        .map(|(uid, card)| (uid.get().to_string(), card.clone()))
                        .collect(),
                },
            },
            started_at: pres.started_at,
            expires_at: pres.expires_at,
        };
        let json = serde_json::to_string(&stored)
            .map_err(|_| DomainError::internal("failed serializing call presentation"))?;
        let _: () = conn
            .set_ex(&key, json, ttl_seconds)
            .await
            .map_err(map_err)?;
        Ok(())
    }
}
