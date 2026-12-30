//! Large SFU call orchestration (`LiveKit` + Redis call state + strict chat membership ACL).

use std::sync::Arc;

use chrono::{DateTime, Utc};
use messenger_domain::enums::{CallEndReason, CallStatus, ChatRole, SystemEventType};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_domain::ids::{ChatId, DepartmentId, UserId};
use messenger_domain::permissions::Actor;
use uuid::Uuid;

use crate::ports::{
    BoardElementKindRecord, BoardElementRecord, BoardOpRecord, BoardPointRecord,
    CallActivityActionRecord, CallChatMessageRecord, CallEndedRecord, CallHistoryFilterRecord,
    CallHistoryItemRecord, CallHistoryRepository, CallMediaProvider, CallPresentationKindRecord,
    CallPresentationRecord, CallRoomCredentials, CallStateRecord, CallStateStore, ChatRepository,
    RealtimeEvent, RealtimePublisher,
};

const CALL_TTL_SECONDS: u64 = 12 * 3600;
const MAX_BOARD_ELEMENTS: usize = 500;
const MAX_BOARD_STROKE_POINTS: usize = 1000;
const MAX_BOARD_TEXT_CHARS: usize = 500;
const MAX_BOARD_COORD: f32 = 50_000.0;

fn valid_point(p: BoardPointRecord) -> bool {
    p.x.is_finite()
        && p.y.is_finite()
        && p.x.abs() <= MAX_BOARD_COORD
        && p.y.abs() <= MAX_BOARD_COORD
}

fn valid_hex_color(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit)
}

fn validate_board_element(el: &BoardElementRecord) -> DomainResult<()> {
    if !valid_hex_color(&el.color) {
        return Err(DomainError::validation(
            "board element color must be #RRGGBB",
        ));
    }
    if let Some(fill) = &el.fill_color
        && !valid_hex_color(fill)
    {
        return Err(DomainError::validation(
            "board element fill_color must be #RRGGBB",
        ));
    }
    if !el.stroke_width.is_finite() || !(1.0..=16.0).contains(&el.stroke_width) {
        return Err(DomainError::validation(
            "board stroke_width must be 1.0..=16.0",
        ));
    }
    if el.roughness > 2 {
        return Err(DomainError::validation("board roughness must be 0..=2"));
    }
    if !el.opacity.is_finite() || !(0.1..=1.0).contains(&el.opacity) {
        return Err(DomainError::validation("board opacity must be 0.1..=1.0"));
    }
    let ok = match &el.kind {
        BoardElementKindRecord::Stroke { points } => {
            !points.is_empty()
                && points.len() <= MAX_BOARD_STROKE_POINTS
                && points.iter().copied().all(valid_point)
        }
        BoardElementKindRecord::Line { start, end }
        | BoardElementKindRecord::Arrow { start, end } => valid_point(*start) && valid_point(*end),
        BoardElementKindRecord::Rect {
            x,
            y,
            width,
            height,
            ..
        }
        | BoardElementKindRecord::Diamond {
            x,
            y,
            width,
            height,
        }
        | BoardElementKindRecord::Ellipse {
            x,
            y,
            width,
            height,
            ..
        } => {
            valid_point(BoardPointRecord { x: *x, y: *y })
                && width.is_finite()
                && height.is_finite()
                && width.abs() <= MAX_BOARD_COORD
                && height.abs() <= MAX_BOARD_COORD
        }
        BoardElementKindRecord::Text {
            x,
            y,
            text,
            font_size,
        } => {
            let trimmed = text.trim();
            valid_point(BoardPointRecord { x: *x, y: *y })
                && !trimmed.is_empty()
                && trimmed.chars().count() <= MAX_BOARD_TEXT_CHARS
                && font_size.is_finite()
                && (8.0..=96.0).contains(font_size)
        }
    };
    if !ok {
        return Err(DomainError::validation("invalid board element geometry"));
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct CallService<C, S, M, P, H> {
    chats: Arc<C>,
    store: Arc<S>,
    media: Arc<M>,
    realtime: Arc<P>,
    history: Arc<H>,
}

impl<C, S, M, P, H> CallService<C, S, M, P, H>
where
    C: ChatRepository,
    S: CallStateStore,
    M: CallMediaProvider,
    P: RealtimePublisher,
    H: CallHistoryRepository,
{
    pub fn new(
        chats: Arc<C>,
        store: Arc<S>,
        media: Arc<M>,
        realtime: Arc<P>,
        history: Arc<H>,
    ) -> Self {
        Self {
            chats,
            store,
            media,
            realtime,
            history,
        }
    }

    pub async fn list_history(
        &self,
        user_id: UserId,
        filter: CallHistoryFilterRecord,
        limit: u32,
        before: Option<DateTime<Utc>>,
    ) -> DomainResult<Vec<CallHistoryItemRecord>> {
        self.history
            .list_for_user(user_id, filter, limit, before)
            .await
    }

    pub async fn get_active_call(
        &self,
        chat_id: ChatId,
        user_id: UserId,
    ) -> DomainResult<Option<CallStateRecord>> {
        let _ = self
            .chats
            .get_member_access(chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        self.store.get_active_for_chat(chat_id).await
    }

    /// Verifies that `call_id` is active and `user_id` is allowed to connect audio.
    pub async fn verify_audio_member(&self, call_id: Uuid, user_id: UserId) -> DomainResult<()> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        Ok(())
    }

    /// Starts a new SFU call (or joins the active one) strictly for verified chat members.
    pub async fn start_or_join_call(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        display_name: &str,
    ) -> DomainResult<(CallStateRecord, CallRoomCredentials)> {
        let _ = self
            .chats
            .get_member_access(chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        if let Some(existing) = self.store.get_active_for_chat(chat_id).await? {
            return self
                .join_call(existing.call_id, user_id, display_name)
                .await;
        }

        let call_id = Uuid::new_v4();
        let room_name = format!("chat_{chat_id}_{call_id}");
        self.media.ensure_room(&room_name).await?;
        let creds = self
            .media
            .issue_join_credentials(&room_name, user_id, display_name, true)
            .await?;

        let state = CallStateRecord {
            call_id,
            chat_id,
            room_name,
            status: CallStatus::Active,
            initiator_id: user_id,
            started_at: Utc::now(),
            participant_ids: vec![user_id],
            muted_user_ids: Vec::new(),
        };
        self.store.save_active(&state, CALL_TTL_SECONDS).await?;
        let _ = self
            .history
            .record_started(call_id, chat_id, user_id, state.started_at)
            .await;

        let mutation = self
            .chats
            .append_system_event(chat_id, user_id, SystemEventType::CallStarted)
            .await?;
        if let Some(sys_msg) = mutation.system_message {
            let _ = self
                .realtime
                .publish_to_users(
                    &mutation.member_ids,
                    &RealtimeEvent::MessageCreated {
                        message: Box::new(sys_msg),
                        client_nonce: None,
                    },
                )
                .await;
        }
        let invitees: Vec<UserId> = mutation
            .member_ids
            .into_iter()
            .filter(|&id| id != user_id)
            .collect();
        if !invitees.is_empty() {
            let _ = self
                .realtime
                .publish_to_users(
                    &invitees,
                    &RealtimeEvent::CallInvited {
                        state: state.clone(),
                    },
                )
                .await;
        }

        Ok((state, creds))
    }

    pub async fn join_call(
        &self,
        call_id: Uuid,
        user_id: UserId,
        display_name: &str,
    ) -> DomainResult<(CallStateRecord, CallRoomCredentials)> {
        let mut state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        if !state.participant_ids.contains(&user_id) {
            state.participant_ids.push(user_id);
        }
        state.status = CallStatus::Active;
        self.store.save_active(&state, CALL_TTL_SECONDS).await?;
        let _ = self
            .history
            .record_joined(call_id, user_id, Utc::now(), user_id == state.initiator_id)
            .await;

        let creds = self
            .media
            .issue_join_credentials(&state.room_name, user_id, display_name, true)
            .await?;
        let members = self.chats.list_member_ids(state.chat_id).await?;
        let _ = self
            .realtime
            .publish_to_users(
                &members,
                &RealtimeEvent::CallStateUpdated {
                    state: state.clone(),
                },
            )
            .await;

        Ok((state, creds))
    }

    pub async fn leave_call(&self, call_id: Uuid, user_id: UserId) -> DomainResult<()> {
        let mut state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        state.participant_ids.retain(|&id| id != user_id);
        state.muted_user_ids.retain(|&id| id != user_id);
        let _ = self
            .media
            .remove_participant(&state.room_name, user_id)
            .await;

        if state.participant_ids.is_empty() {
            return self
                .finish_call(&state, user_id, CallEndReason::Ended)
                .await;
        }
        self.clear_presentation_if_presenter(call_id, user_id, &state.participant_ids)
            .await;
        self.store.save_active(&state, CALL_TTL_SECONDS).await?;
        let members = self.chats.list_member_ids(state.chat_id).await?;
        let _ = self
            .realtime
            .publish_to_users(&members, &RealtimeEvent::CallStateUpdated { state })
            .await;
        Ok(())
    }

    /// Gracefully removes a participant on audio WS drop after a reconnect grace window.
    /// Returns `Ok(true)` if the participant was removed, or `Ok(false)` if already gone.
    pub async fn leave_call_if_present(
        &self,
        call_id: Uuid,
        user_id: UserId,
    ) -> DomainResult<bool> {
        let Some(mut state) = self.store.get_by_id(call_id).await? else {
            return Ok(false);
        };
        if !state.participant_ids.contains(&user_id) {
            return Ok(false);
        }
        state.participant_ids.retain(|&id| id != user_id);
        state.muted_user_ids.retain(|&id| id != user_id);
        let _ = self
            .media
            .remove_participant(&state.room_name, user_id)
            .await;
        if state.participant_ids.is_empty() {
            let _ = self
                .finish_call(&state, user_id, CallEndReason::Ended)
                .await;
            return Ok(true);
        }
        self.clear_presentation_if_presenter(call_id, user_id, &state.participant_ids)
            .await;
        self.store.save_active(&state, CALL_TTL_SECONDS).await?;
        let members = self.chats.list_member_ids(state.chat_id).await?;
        let _ = self
            .realtime
            .publish_to_users(&members, &RealtimeEvent::CallStateUpdated { state })
            .await;
        Ok(true)
    }

    pub async fn end_call(&self, actor: &Actor, call_id: Uuid) -> DomainResult<()> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let access = self
            .chats
            .get_member_access(state.chat_id, actor.user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        let allowed = actor.is_admin
            || state.initiator_id == actor.user_id
            || matches!(access.my_role, ChatRole::Owner | ChatRole::Admin);
        if !allowed {
            return Err(DomainError::forbidden(
                "only call initiator or chat admin can end the call",
            ));
        }

        for &uid in &state.participant_ids {
            let _ = self.media.remove_participant(&state.room_name, uid).await;
        }
        self.finish_call(&state, actor.user_id, CallEndReason::Ended)
            .await
    }

    pub async fn kick_participant(
        &self,
        actor: &Actor,
        call_id: Uuid,
        target_user_id: UserId,
    ) -> DomainResult<()> {
        let mut state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let access = self
            .chats
            .get_member_access(state.chat_id, actor.user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        let allowed = actor.is_admin
            || state.initiator_id == actor.user_id
            || matches!(access.my_role, ChatRole::Owner | ChatRole::Admin);
        if !allowed {
            return Err(DomainError::forbidden(
                "only call initiator or chat admin can kick participants",
            ));
        }

        state.participant_ids.retain(|&id| id != target_user_id);
        state.muted_user_ids.retain(|&id| id != target_user_id);
        let _ = self
            .media
            .remove_participant(&state.room_name, target_user_id)
            .await;

        if state.participant_ids.is_empty() {
            return self
                .finish_call(&state, actor.user_id, CallEndReason::Ended)
                .await;
        }
        self.clear_presentation_if_presenter(call_id, target_user_id, &state.participant_ids)
            .await;
        self.store.save_active(&state, CALL_TTL_SECONDS).await?;
        let members = self.chats.list_member_ids(state.chat_id).await?;
        let _ = self
            .realtime
            .publish_to_users(&members, &RealtimeEvent::CallStateUpdated { state })
            .await;
        Ok(())
    }

    pub async fn list_chat_messages(
        &self,
        call_id: Uuid,
        user_id: UserId,
    ) -> DomainResult<Vec<CallChatMessageRecord>> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        self.store.list_chat_messages(call_id).await
    }

    pub async fn send_chat_message(
        &self,
        call_id: Uuid,
        user_id: UserId,
        raw_content: &str,
    ) -> DomainResult<CallChatMessageRecord> {
        let content = raw_content.trim();
        if content.is_empty() || content.chars().count() > 2000 {
            return Err(DomainError::validation(
                "call chat message must be 1..=2000 characters",
            ));
        }
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        let msg = CallChatMessageRecord {
            id: Uuid::new_v4(),
            call_id,
            sender_id: user_id,
            content: content.to_owned(),
            created_at: Utc::now(),
        };
        self.store
            .append_chat_message(&msg, CALL_TTL_SECONDS)
            .await?;
        let _ = self
            .realtime
            .publish_to_users(
                &state.participant_ids,
                &RealtimeEvent::CallChatMessage {
                    message: msg.clone(),
                },
            )
            .await;
        Ok(msg)
    }

    pub async fn list_board_elements(
        &self,
        call_id: Uuid,
        user_id: UserId,
    ) -> DomainResult<Vec<BoardElementRecord>> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        self.store.list_board_elements(call_id).await
    }

    pub async fn apply_board_op(
        &self,
        call_id: Uuid,
        user_id: UserId,
        mut op: BoardOpRecord,
    ) -> DomainResult<()> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;

        if let BoardOpRecord::Upsert { ref mut element } = op {
            element.author_id = user_id;
            validate_board_element(element)?;
        }

        let applied = self
            .store
            .apply_board_op(call_id, &op, MAX_BOARD_ELEMENTS, CALL_TTL_SECONDS)
            .await?;
        if applied {
            let recipients: Vec<UserId> = state
                .participant_ids
                .iter()
                .copied()
                .filter(|&id| id != user_id)
                .collect();
            if !recipients.is_empty() {
                let _ = self
                    .realtime
                    .publish_to_users(
                        &recipients,
                        &RealtimeEvent::CallBoardUpdated { call_id, op },
                    )
                    .await;
            }
        }
        Ok(())
    }

    pub async fn broadcast_board_cursor(
        &self,
        call_id: Uuid,
        user_id: UserId,
        x: f32,
        y: f32,
    ) -> DomainResult<()> {
        if !valid_point(BoardPointRecord { x, y }) {
            return Err(DomainError::validation("invalid cursor coordinates"));
        }
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        if !state.participant_ids.contains(&user_id) {
            return Err(DomainError::forbidden("not a participant of this call"));
        }
        let recipients: Vec<UserId> = state
            .participant_ids
            .iter()
            .copied()
            .filter(|&id| id != user_id)
            .collect();
        if !recipients.is_empty() {
            let _ = self
                .realtime
                .publish_to_users(
                    &recipients,
                    &RealtimeEvent::CallBoardCursor {
                        call_id,
                        user_id,
                        x,
                        y,
                    },
                )
                .await;
        }
        Ok(())
    }

    pub async fn get_presentation(
        &self,
        call_id: Uuid,
        user_id: UserId,
    ) -> DomainResult<Option<CallPresentationRecord>> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        self.store.get_presentation(call_id).await
    }

    pub async fn set_presentation(
        &self,
        call_id: Uuid,
        user_id: UserId,
        mut kind: CallPresentationKindRecord,
        force: bool,
        max_duration_secs: Option<u32>,
    ) -> DomainResult<CallPresentationRecord> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        if !state.participant_ids.contains(&user_id) {
            return Err(DomainError::forbidden(
                "must join the call before presenting",
            ));
        }
        let now = Utc::now();
        match &mut kind {
            CallPresentationKindRecord::Kanban {
                department_id: DepartmentId(did),
            } if *did <= 0 => {
                return Err(DomainError::validation("invalid department_id"));
            }
            CallPresentationKindRecord::Timer {
                duration_secs,
                remaining_secs,
                running,
                updated_at_ms,
            } => {
                let dur = (*duration_secs).clamp(10, 4 * 3600);
                *duration_secs = dur;
                *remaining_secs = (*remaining_secs).min(dur);
                if *remaining_secs == 0 {
                    *remaining_secs = dur;
                }
                *running = *running && *remaining_secs > 0;
                *updated_at_ms = now.timestamp_millis();
            }
            CallPresentationKindRecord::Poker {
                topic,
                revealed,
                votes,
            } => {
                *topic = topic.trim().chars().take(120).collect();
                *revealed = false;
                votes.clear();
            }
            _ => {}
        }

        if let Some(current) = self.store.get_presentation(call_id).await?
            && current.presenter_id != user_id
            && !force
        {
            return Err(DomainError::conflict(
                "Сейчас показ уже ведёт другой участник",
            ));
        }

        let expires_at = if matches!(kind, CallPresentationKindRecord::Screen) {
            max_duration_secs
                .map(|s| s.clamp(60, 4 * 3600))
                .map(|s| now + chrono::Duration::seconds(i64::from(s)))
        } else {
            None
        };

        let record = CallPresentationRecord {
            presenter_id: user_id,
            kind,
            started_at: now,
            expires_at,
        };
        self.store
            .set_presentation(call_id, Some(&record), CALL_TTL_SECONDS)
            .await?;
        let _ = self
            .realtime
            .publish_to_users(
                &state.participant_ids,
                &RealtimeEvent::CallPresentationUpdated {
                    call_id,
                    presentation: Some(record.clone()),
                },
            )
            .await;
        Ok(record)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "dispatches interactive state transitions for shared Timer and Planning Poker activities"
    )]
    pub async fn apply_activity_action(
        &self,
        call_id: Uuid,
        user_id: UserId,
        action: CallActivityActionRecord,
    ) -> DomainResult<CallPresentationRecord> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let _ = self
            .chats
            .get_member_access(state.chat_id, user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        if !state.participant_ids.contains(&user_id) {
            return Err(DomainError::forbidden("not a participant of this call"));
        }
        let mut current = self
            .store
            .get_presentation(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("no active call activity"))?;
        let now_ms = Utc::now().timestamp_millis();

        match (&mut current.kind, action) {
            (
                CallPresentationKindRecord::Timer {
                    duration_secs,
                    remaining_secs,
                    running,
                    updated_at_ms,
                },
                CallActivityActionRecord::TimerToggle,
            ) => {
                if *running {
                    let elapsed =
                        u32::try_from((now_ms - *updated_at_ms).max(0) / 1000).unwrap_or(u32::MAX);
                    *remaining_secs = remaining_secs.saturating_sub(elapsed);
                    *running = false;
                } else {
                    if *remaining_secs == 0 {
                        *remaining_secs = *duration_secs;
                    }
                    *running = true;
                }
                *updated_at_ms = now_ms;
            }
            (
                CallPresentationKindRecord::Timer {
                    duration_secs,
                    remaining_secs,
                    running,
                    updated_at_ms,
                },
                CallActivityActionRecord::TimerReset {
                    duration_secs: new_dur,
                },
            ) => {
                let dur = new_dur.clamp(10, 4 * 3600);
                *duration_secs = dur;
                *remaining_secs = dur;
                *running = false;
                *updated_at_ms = now_ms;
            }
            (
                CallPresentationKindRecord::Poker {
                    revealed, votes, ..
                },
                CallActivityActionRecord::PokerVote { card },
            ) => {
                if *revealed {
                    return Err(DomainError::conflict("раунд уже вскрыт"));
                }
                let trimmed = card.trim();
                if !matches!(trimmed, "1" | "2" | "3" | "5" | "8" | "13" | "21" | "?") {
                    return Err(DomainError::validation("unsupported poker card"));
                }
                votes.insert(user_id, trimmed.to_owned());
            }
            (
                CallPresentationKindRecord::Poker { revealed, .. },
                CallActivityActionRecord::PokerReveal,
            ) => {
                *revealed = true;
            }
            (
                CallPresentationKindRecord::Poker {
                    topic,
                    revealed,
                    votes,
                },
                CallActivityActionRecord::PokerReset { topic: next_topic },
            ) => {
                *topic = next_topic.trim().chars().take(120).collect();
                *revealed = false;
                votes.clear();
            }
            _ => {
                return Err(DomainError::validation(
                    "activity action does not match active presentation",
                ));
            }
        }

        self.store
            .set_presentation(call_id, Some(&current), CALL_TTL_SECONDS)
            .await?;
        let _ = self
            .realtime
            .publish_to_users(
                &state.participant_ids,
                &RealtimeEvent::CallPresentationUpdated {
                    call_id,
                    presentation: Some(current.clone()),
                },
            )
            .await;
        Ok(current)
    }

    pub async fn stop_presentation(&self, actor: &Actor, call_id: Uuid) -> DomainResult<()> {
        let state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        let access = self
            .chats
            .get_member_access(state.chat_id, actor.user_id)
            .await?
            .ok_or_else(|| DomainError::forbidden("not a member of this chat"))?;
        let Some(current) = self.store.get_presentation(call_id).await? else {
            return Ok(());
        };
        let allowed = current.presenter_id == actor.user_id
            || actor.is_admin
            || state.initiator_id == actor.user_id
            || matches!(access.my_role, ChatRole::Owner | ChatRole::Admin);
        if !allowed {
            return Err(DomainError::forbidden(
                "only presenter, call initiator, or chat admin may stop presentation",
            ));
        }
        self.store
            .set_presentation(call_id, None, CALL_TTL_SECONDS)
            .await?;
        let _ = self
            .realtime
            .publish_to_users(
                &state.participant_ids,
                &RealtimeEvent::CallPresentationUpdated {
                    call_id,
                    presentation: None,
                },
            )
            .await;
        Ok(())
    }

    async fn clear_presentation_if_presenter(
        &self,
        call_id: Uuid,
        departed_user_id: UserId,
        remaining_participants: &[UserId],
    ) {
        if let Ok(Some(current)) = self.store.get_presentation(call_id).await
            && current.presenter_id == departed_user_id
        {
            let _ = self
                .store
                .set_presentation(call_id, None, CALL_TTL_SECONDS)
                .await;
            let _ = self
                .realtime
                .publish_to_users(
                    remaining_participants,
                    &RealtimeEvent::CallPresentationUpdated {
                        call_id,
                        presentation: None,
                    },
                )
                .await;
        }
    }

    pub async fn set_participant_media_state(
        &self,
        call_id: Uuid,
        user_id: UserId,
        is_muted: bool,
        is_speaking: bool,
    ) -> DomainResult<()> {
        let mut state = self
            .store
            .get_by_id(call_id)
            .await?
            .ok_or_else(|| DomainError::not_found("active call not found"))?;
        if !state.participant_ids.contains(&user_id) {
            return Err(DomainError::forbidden("not a participant of this call"));
        }

        let was_muted = state.muted_user_ids.contains(&user_id);
        if is_muted && !was_muted {
            state.muted_user_ids.push(user_id);
            self.store.save_active(&state, CALL_TTL_SECONDS).await?;
        } else if !is_muted && was_muted {
            state.muted_user_ids.retain(|&id| id != user_id);
            self.store.save_active(&state, CALL_TTL_SECONDS).await?;
        }

        let effective_speaking = !is_muted && is_speaking;
        let _ = self
            .realtime
            .publish_to_users(
                &state.participant_ids,
                &RealtimeEvent::CallParticipantState {
                    call_id,
                    user_id,
                    is_muted,
                    is_speaking: effective_speaking,
                },
            )
            .await;
        Ok(())
    }

    async fn finish_call(
        &self,
        state: &CallStateRecord,
        actor_id: UserId,
        reason: CallEndReason,
    ) -> DomainResult<()> {
        let ended_at = Utc::now();
        self.store
            .delete_active(state.call_id, state.chat_id)
            .await?;
        let _ = self
            .history
            .record_ended(state.call_id, ended_at, reason)
            .await;
        let mutation = self
            .chats
            .append_system_event(state.chat_id, actor_id, SystemEventType::CallEnded)
            .await?;
        if let Some(sys_msg) = mutation.system_message {
            let _ = self
                .realtime
                .publish_to_users(
                    &mutation.member_ids,
                    &RealtimeEvent::MessageCreated {
                        message: Box::new(sys_msg),
                        client_nonce: None,
                    },
                )
                .await;
        }
        let _ = self
            .realtime
            .publish_to_users(
                &mutation.member_ids,
                &RealtimeEvent::CallEnded {
                    ended: CallEndedRecord {
                        call_id: state.call_id,
                        chat_id: state.chat_id,
                        reason,
                        ended_at,
                    },
                },
            )
            .await;
        Ok(())
    }
}
