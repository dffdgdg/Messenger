//! WebSocket connection and realtime event handlers for `MessengerApp`.

use std::collections::BTreeSet;

use chrono::Timelike as _;
use iced::Task;
use iced::widget::operation;
use messenger_client_core::ws::WsConnectionEvent;
use messenger_protocol::ids::UserId;
use messenger_protocol::ws::{ClientEvent, ServerEvent};

use crate::actions::Action;
use crate::format;
use crate::helpers::{
    ToastPayload, bump_chat_preview_with_message, is_in_quiet_hours, notify_windows_toast,
    sort_chats_by_activity,
};
use crate::types::{ActiveModal, CallSidePanel, NavSection, Screen, WsStatus};
use crate::{CHAT_FEED_ID, MessengerApp};

impl MessengerApp {
    pub(crate) fn handle_ws_event(&mut self, ev: WsConnectionEvent) -> Task<Action> {
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        match ev {
            WsConnectionEvent::Connecting => {
                ws.ws_status = WsStatus::Connecting;
                Task::none()
            }
            WsConnectionEvent::Connected { .. } => {
                ws.ws_status = WsStatus::Connected;
                let active_call = ws.active_call.as_ref().map(|a| (a.chat_id, a.call_id));
                let mut tasks = vec![
                    self.refresh_chats_task(),
                    self.load_users_task(),
                    self.load_departments_task(),
                    self.load_workspace_state_task(),
                    self.flush_outbox_task(),
                ];
                if let Some((chat_id, call_id)) = active_call {
                    tasks.push(self.sync_active_call_task(chat_id, call_id));
                    tasks.push(self.load_call_chat_task(call_id));
                    tasks.push(self.load_call_presentation_task(call_id));
                }
                Task::batch(tasks)
            }
            WsConnectionEvent::PingRtt { millis } => {
                ws.ping_rtt_ms = Some(millis);
                Task::none()
            }
            WsConnectionEvent::Disconnected { .. } => {
                ws.ws_status = WsStatus::Offline;
                ws.ping_rtt_ms = None;
                Task::none()
            }
            WsConnectionEvent::ServerEvent(server_ev) => self.handle_server_event(*server_ev),
        }
    }

    #[expect(
        clippy::too_many_lines,
        reason = "dispatches all server WebSocket realtime event variants"
    )]
    pub(crate) fn handle_server_event(&mut self, event: ServerEvent) -> Task<Action> {
        let cache = self.cache.clone();
        let auth = self.auth.clone();
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };

        match event {
            ServerEvent::MessageCreated {
                message,
                client_nonce,
            } => {
                let msg = *message;
                let has_client_nonce = client_nonce.is_some();
                if let Some(nonce) = client_nonce {
                    ws.outbox.retain(|item| item.client_nonce != nonce);
                }
                let mut should_scroll = false;
                let msg_id = msg.id;
                let msg_chat_id = msg.chat_id;
                let mut fetch_images = false;
                let mut fetch_preview = false;
                let viewing_detached_history =
                    ws.selected_chat_id == Some(msg_chat_id) && ws.has_newer;
                if viewing_detached_history {
                    ws.show_scroll_down = true;
                }
                if ws.selected_chat_id == Some(msg_chat_id)
                    && !viewing_detached_history
                    && !ws.messages.iter().any(|m| m.id == msg_id)
                {
                    if let Some(reply_root_id) = msg.reply_to.as_ref().map(|r| r.id) {
                        if let Some(parent) = ws.messages.iter_mut().find(|m| m.id == reply_root_id)
                        {
                            parent.reply_count = parent.reply_count.saturating_add(1);
                        }
                        if ws.drawer_mode == crate::DrawerMode::Thread(reply_root_id)
                            && !ws.thread_replies.iter().any(|m| m.id == msg_id)
                        {
                            ws.thread_replies.push(msg.clone());
                        }
                    }
                    fetch_images = msg.files.iter().any(|f| {
                        format::is_image_filename(&f.file_name)
                            || f.content_type.starts_with("image/")
                    });
                    fetch_preview = msg
                        .content
                        .as_deref()
                        .is_some_and(|c| c.contains("http://") || c.contains("https://"));
                    ws.messages.push(msg.clone());
                    ws.refresh_feed_offsets();
                    should_scroll = true;
                    if let Some(tx) = self.ws_outbound.as_ref() {
                        let _ = tx.try_send(ClientEvent::MarkRead {
                            chat_id: msg_chat_id,
                            last_read_message_id: msg_id,
                        });
                    }
                }
                bump_chat_preview_with_message(&mut ws.chats, &msg);
                let in_open_focused_chat = self.window_focused
                    && ws.selected_chat_id == Some(msg_chat_id)
                    && !ws.has_newer
                    && matches!(ws.section, NavSection::Chats | NavSection::Contacts);
                let is_incoming_user_msg = msg.kind == messenger_protocol::enums::MessageKind::User
                    && msg.sender_id != Some(ws.user.id);
                let is_own_confirmed = msg.kind == messenger_protocol::enums::MessageKind::User
                    && msg.sender_id == Some(ws.user.id)
                    && has_client_nonce;
                if is_own_confirmed {
                    let _ = self.sounds.play(crate::sounds::SoundEvent::MessageSent);
                }
                let is_mention = is_incoming_user_msg
                    && msg
                        .content
                        .as_deref()
                        .is_some_and(|t| crate::rich_text::mentions_username(t, &ws.user.username));
                let is_reply_to_me = is_incoming_user_msg
                    && msg
                        .reply_to
                        .as_ref()
                        .is_some_and(|r| r.sender_id == Some(ws.user.id));
                if is_mention && !in_open_focused_chat && ws.mentioned_chat_ids.insert(msg_chat_id)
                {
                    ws.ui_state_dirty = true;
                }
                let quiet_now = is_in_quiet_hours(
                    ws.quiet_hours_enabled,
                    ws.quiet_hours_start,
                    ws.quiet_hours_end,
                    u8::try_from(chrono::Local::now().hour()).unwrap_or(0),
                );
                let chat_allows_notif = ws
                    .chats
                    .iter()
                    .find(|c| c.id == msg_chat_id)
                    .is_none_or(|c| c.notifications_enabled);
                let is_direct = ws
                    .chats
                    .iter()
                    .find(|c| c.id == msg_chat_id)
                    .is_some_and(|c| c.chat_type == messenger_protocol::enums::ChatType::Direct);
                let should_notify = is_incoming_user_msg
                    && !msg.is_silent
                    && !quiet_now
                    && chat_allows_notif
                    && !in_open_focused_chat;
                let mut auto_dismiss_notif: Option<u64> = None;
                if should_notify {
                    let sound_ev = if is_mention || is_reply_to_me {
                        crate::sounds::SoundEvent::Mention
                    } else {
                        crate::sounds::SoundEvent::Message
                    };
                    let played_sound = self.sounds.play(sound_ev);
                    let chat_title = ws.chats.iter().find(|c| c.id == msg_chat_id).map_or_else(
                        || "ВнутрьСеть".to_owned(),
                        |c| format::format_chat_title(c, &ws.users),
                    );
                    let sender = msg
                        .sender_id
                        .map_or_else(String::new, |uid| format::resolve_user_name(&ws.users, uid));
                    let body_txt = format::format_message_body(&msg);
                    let (preview, media_badge) = if body_txt.is_empty() {
                        if msg.voice.is_some() {
                            (
                                "Голосовое сообщение".to_owned(),
                                Some("Голосовое".to_owned()),
                            )
                        } else if !msg.files.is_empty() {
                            ("Вложение".to_owned(), Some("Файл".to_owned()))
                        } else {
                            ("Новое сообщение".to_owned(), None)
                        }
                    } else {
                        (format::truncate_chars(&body_txt, 110), None)
                    };
                    let badge = if is_mention {
                        Some("@Упоминание".to_owned())
                    } else if is_reply_to_me {
                        Some("Ответ".to_owned())
                    } else {
                        media_badge
                    };
                    if ws.in_app_popups_enabled && self.window_focused {
                        self.notif_seq = self.notif_seq.wrapping_add(1);
                        let nid = self.notif_seq;
                        if let Some(pos) = ws
                            .notifications
                            .iter()
                            .position(|n| n.chat_id == msg_chat_id)
                        {
                            let count = ws.notifications[pos].count.saturating_add(1);
                            ws.notifications.remove(pos);
                            ws.notifications.insert(
                                0,
                                crate::types::InAppNotification {
                                    id: nid,
                                    chat_id: msg_chat_id,
                                    sender_id: msg.sender_id,
                                    title: chat_title.clone(),
                                    sender: sender.clone(),
                                    preview: preview.clone(),
                                    badge: badge.clone(),
                                    count,
                                },
                            );
                        } else {
                            ws.notifications.insert(
                                0,
                                crate::types::InAppNotification {
                                    id: nid,
                                    chat_id: msg_chat_id,
                                    sender_id: msg.sender_id,
                                    title: chat_title.clone(),
                                    sender: sender.clone(),
                                    preview: preview.clone(),
                                    badge: badge.clone(),
                                    count: 1,
                                },
                            );
                            ws.notifications.truncate(3);
                        }
                        auto_dismiss_notif = Some(nid);
                    }
                    if ws.settings.notifications_enabled && !self.window_focused {
                        let toast_body = if sender.is_empty() {
                            preview
                        } else {
                            format!("{sender}: {preview}")
                        };
                        let attribution = if is_mention {
                            Some("Упоминание".to_owned())
                        } else if is_reply_to_me {
                            Some("Ответ на сообщение".to_owned())
                        } else if is_direct {
                            Some("Личное сообщение".to_owned())
                        } else {
                            None
                        };
                        notify_windows_toast(ToastPayload {
                            tag: format!("chat_{msg_chat_id}"),
                            group: "chats".to_owned(),
                            title: chat_title,
                            body: toast_body,
                            attribution,
                            silent: played_sound,
                        });
                    }
                }
                if let Some(c) = cache {
                    drop(tokio::spawn(async move {
                        let _ = c.upsert_messages(&[msg]).await;
                    }));
                }
                let mut tasks = vec![self.refresh_chats_task()];
                if let Some(nid) = auto_dismiss_notif {
                    tasks.push(Task::perform(
                        async move {
                            tokio::time::sleep(std::time::Duration::from_secs(6)).await;
                        },
                        move |()| Action::DismissInAppNotification(nid),
                    ));
                }
                if fetch_images {
                    tasks.push(self.load_missing_chat_images_task());
                }
                if fetch_preview {
                    tasks.push(self.load_missing_link_previews_task());
                }
                if should_scroll {
                    tasks.push(operation::snap_to_end(iced::widget::Id::new(CHAT_FEED_ID)));
                }
                Task::batch(tasks)
            }
            ServerEvent::MessageUpdated { message } => {
                let mut msg = *message;
                let mut fetch_images = false;
                if ws.selected_chat_id == Some(msg.chat_id)
                    && let Some(slot) = ws.messages.iter_mut().find(|m| m.id == msg.id)
                {
                    if msg.reactions.is_empty() && !slot.reactions.is_empty() {
                        msg.reactions.clone_from(&slot.reactions);
                    }
                    fetch_images = msg.files.iter().any(|f| {
                        format::is_image_filename(&f.file_name)
                            || f.content_type.starts_with("image/")
                    });
                    *slot = msg.clone();
                }
                if let Some(c) = cache {
                    drop(tokio::spawn(async move {
                        let _ = c.upsert_messages(&[msg]).await;
                    }));
                }
                if fetch_images {
                    self.load_missing_chat_images_task()
                } else {
                    Task::none()
                }
            }
            ServerEvent::MessageReactionsUpdated {
                chat_id,
                message_id,
                reactions,
            } => {
                if ws.selected_chat_id == Some(chat_id)
                    && let Some(slot) = ws.messages.iter_mut().find(|m| m.id == message_id)
                {
                    slot.reactions = reactions;
                }
                Task::none()
            }
            ServerEvent::MessageDeleted {
                chat_id,
                message_id,
            } => {
                if ws.selected_chat_id == Some(chat_id) {
                    ws.messages.retain(|m| m.id != message_id);
                    ws.pinned_messages.retain(|m| m.id != message_id);
                    ws.refresh_feed_offsets();
                }
                if let Some(c) = cache {
                    drop(tokio::spawn(async move {
                        let _ = c.mark_message_deleted(chat_id, message_id).await;
                    }));
                }
                self.refresh_chats_task()
            }
            ServerEvent::MessagePinned {
                chat_id,
                message_id,
                pinned_by_user_id,
                pinned_at,
            } => {
                if ws.selected_chat_id == Some(chat_id) {
                    if let Some(msg) = ws.messages.iter_mut().find(|m| m.id == message_id) {
                        msg.pinned_at = Some(pinned_at);
                        msg.pinned_by_user_id = Some(pinned_by_user_id);
                    }
                    return self.load_chat_meta_task(chat_id);
                }
                Task::none()
            }
            ServerEvent::MessageUnpinned {
                chat_id,
                message_id,
            } => {
                if ws.selected_chat_id == Some(chat_id) {
                    if let Some(msg) = ws.messages.iter_mut().find(|m| m.id == message_id) {
                        msg.pinned_at = None;
                        msg.pinned_by_user_id = None;
                    }
                    return self.load_chat_meta_task(chat_id);
                }
                Task::none()
            }
            ServerEvent::ReadPointerUpdated {
                chat_id,
                user_id,
                last_read_message_id,
                last_read_at,
            } => {
                if ws.selected_chat_id == Some(chat_id)
                    && let Some(member) = ws.chat_members.iter_mut().find(|m| m.user_id == user_id)
                {
                    let should_advance = member
                        .last_read_message_id
                        .is_none_or(|prev| prev < last_read_message_id);
                    if should_advance {
                        member.last_read_message_id = Some(last_read_message_id);
                        member.last_read_at = Some(last_read_at);
                    }
                }
                Task::none()
            }
            ServerEvent::UserTyping {
                chat_id,
                user_id,
                is_typing,
            } => {
                if is_typing {
                    ws.typing_users.insert(chat_id, user_id);
                } else {
                    ws.typing_users.remove(&chat_id);
                }
                Task::none()
            }
            ServerEvent::PresenceChanged {
                user_id,
                is_online,
                last_online_at,
            } => {
                if let Some(u) = ws.users.get_mut(&user_id) {
                    u.is_online = is_online;
                    if let Some(ts) = last_online_at {
                        u.last_online_at = Some(ts);
                    }
                }
                Task::none()
            }
            ServerEvent::StatusChanged {
                user_id,
                status_type,
                status_expires_at,
            } => {
                if let Some(u) = ws.users.get_mut(&user_id) {
                    u.status_type = status_type;
                    u.status_expires_at = status_expires_at;
                }
                if ws.user.id == user_id {
                    ws.user.status_type = status_type;
                    ws.user.status_expires_at = status_expires_at;
                }
                Task::none()
            }
            ServerEvent::UserRolesChanged { user_id, roles } => {
                if let Some(u) = ws.users.get_mut(&user_id) {
                    u.roles = roles;
                }
                if ws.user.id == user_id {
                    ws.real_roles = roles;
                    ws.user.roles = ws.debug_roles_override.unwrap_or(roles);
                }
                Task::none()
            }
            ServerEvent::PollUpdated {
                chat_id,
                message_id,
                poll,
            } => {
                if let Some(p) = poll {
                    if ws.selected_chat_id == Some(chat_id)
                        && let Some(m) = ws.messages.iter_mut().find(|m| m.id == message_id)
                    {
                        m.poll = Some(p);
                    }
                    return Task::none();
                }
                let target_poll_id = ws
                    .messages
                    .iter()
                    .chain(ws.drawer_polls.iter())
                    .find(|m| m.id == message_id)
                    .and_then(|m| m.poll.as_ref().map(|p| p.id));
                let modal_match = matches!(
                    (&ws.modal, target_poll_id),
                    (ActiveModal::PollResults { poll_id, .. }, Some(tid)) if *poll_id == tid
                );
                if (ws.selected_chat_id == Some(chat_id) || modal_match)
                    && let Some(existing_poll_id) = target_poll_id
                    && let Some(a) = auth
                {
                    return Task::perform(
                        async move {
                            let res = a
                                .get_poll(existing_poll_id)
                                .await
                                .map_err(|e| e.to_string());
                            Action::PollRefreshed {
                                poll_id: existing_poll_id,
                                result: res,
                            }
                        },
                        |m| m,
                    );
                }
                Task::none()
            }
            ServerEvent::ChatUpdated { chat } => {
                let updated = *chat;
                if let Some(slot) = ws.chats.iter_mut().find(|c| c.id == updated.id) {
                    *slot = updated;
                } else {
                    ws.chats.insert(0, updated);
                }
                sort_chats_by_activity(&mut ws.chats);
                Task::none()
            }
            ServerEvent::ChatPermissionsUpdated {
                chat_id,
                permissions,
            } => {
                if let Some(chat) = ws.chats.iter_mut().find(|c| c.id == chat_id) {
                    chat.permissions = permissions;
                }
                if let Some(c) = cache {
                    let snapshot = ws.chats.clone();
                    drop(tokio::spawn(async move {
                        let _ = c.upsert_chats(&snapshot).await;
                    }));
                }
                Task::none()
            }
            ServerEvent::ChatRemoved { chat_id } => {
                ws.chats.retain(|c| c.id != chat_id);
                if ws.selected_chat_id == Some(chat_id) {
                    ws.selected_chat_id = None;
                    ws.messages.clear();
                    ws.refresh_feed_offsets();
                    ws.outbox.clear();
                    ws.drawer_open = false;
                }
                if let Some(c) = cache {
                    drop(tokio::spawn(async move {
                        let _ = c.remove_chat(chat_id).await;
                    }));
                }
                Task::none()
            }
            ServerEvent::WorkspaceStateUpdated => self.load_workspace_state_task(),
            ServerEvent::CallInvited { state } => {
                if ws.selected_chat_id == Some(state.chat_id) {
                    ws.chat_active_call = Some(state.clone());
                }
                if ws.active_call.is_none() && state.initiator_id != ws.user.id {
                    let quiet_now = is_in_quiet_hours(
                        ws.quiet_hours_enabled,
                        ws.quiet_hours_start,
                        ws.quiet_hours_end,
                        u8::try_from(chrono::Local::now().hour()).unwrap_or(0),
                    );
                    if !quiet_now {
                        let rang = self.sounds.start_ringtone();
                        if ws.settings.notifications_enabled && !self.window_focused {
                            let caller = format::resolve_user_name(&ws.users, state.initiator_id);
                            let chat_title =
                                ws.chats.iter().find(|c| c.id == state.chat_id).map_or_else(
                                    || "Входящий звонок".to_owned(),
                                    |c| format::format_chat_title(c, &ws.users),
                                );
                            notify_windows_toast(ToastPayload {
                                tag: format!("call_{}", state.call_id),
                                group: "calls".to_owned(),
                                title: format!("Звонок · {chat_title}"),
                                body: format!("{caller} приглашает в голосовой звонок"),
                                attribution: Some("Входящий звонок".to_owned()),
                                silent: rang,
                            });
                        }
                    }
                    ws.incoming_call = Some(state);
                }
                if ws.section == NavSection::Calls {
                    let filter = ws.call_history_filter;
                    return self.load_call_history_task(filter, None);
                }
                Task::none()
            }
            ServerEvent::CallStateUpdated { state } => {
                if ws.selected_chat_id == Some(state.chat_id) {
                    ws.chat_active_call = Some(state.clone());
                }
                if let Some(inc) = &mut ws.incoming_call
                    && inc.call_id == state.call_id
                {
                    *inc = state.clone();
                }
                if let Some(active) = &mut ws.active_call
                    && active.call_id == state.call_id
                {
                    active.participants.clone_from(&state.participant_ids);
                    let mut muted_set: BTreeSet<UserId> =
                        state.muted_user_ids.iter().copied().collect();
                    if active.muted {
                        muted_set.insert(ws.user.id);
                    } else {
                        muted_set.remove(&ws.user.id);
                    }
                    active.muted_user_ids = muted_set;
                    active.speaking_user_ids.retain(|uid| {
                        state.participant_ids.contains(uid) && !active.muted_user_ids.contains(uid)
                    });
                }
                Task::none()
            }
            ServerEvent::CallChatMessage { message } => {
                if let Some(active) = &mut ws.active_call
                    && active.call_id == message.call_id
                    && !active.chat_messages.iter().any(|m| m.id == message.id)
                {
                    let is_incoming = message.sender_id != ws.user.id;
                    let chat_visible =
                        ws.section == NavSection::Call && active.side_panel == CallSidePanel::Chat;
                    if is_incoming && !chat_visible {
                        active.unread_chat_count = active.unread_chat_count.saturating_add(1);
                    }
                    active.chat_messages.push(message);
                }
                Task::none()
            }
            ServerEvent::CallParticipantState {
                call_id,
                user_id,
                is_muted,
                is_speaking,
            } => {
                if let Some(active) = &mut ws.active_call
                    && active.call_id == call_id
                {
                    if is_muted {
                        active.muted_user_ids.insert(user_id);
                        active.speaking_user_ids.remove(&user_id);
                    } else {
                        active.muted_user_ids.remove(&user_id);
                        if is_speaking {
                            active.speaking_user_ids.insert(user_id);
                        } else {
                            active.speaking_user_ids.remove(&user_id);
                        }
                    }
                }
                Task::none()
            }
            ServerEvent::CallEnded { ended } => {
                if ws
                    .chat_active_call
                    .as_ref()
                    .is_some_and(|c| c.call_id == ended.call_id)
                {
                    ws.chat_active_call = None;
                }
                let was_ringing_here = ws
                    .incoming_call
                    .as_ref()
                    .is_some_and(|c| c.call_id == ended.call_id);
                if was_ringing_here {
                    ws.incoming_call = None;
                    self.sounds.stop_ringtone();
                }
                let mut clear_mic = false;
                if ws
                    .active_call
                    .as_ref()
                    .is_some_and(|c| c.call_id == ended.call_id)
                {
                    let _ = self.sounds.play(crate::sounds::SoundEvent::CallLeave);
                    ws.active_call = None;
                    ws.board.reset_for_no_call();
                    clear_mic = true;
                    if ws.section == NavSection::Call {
                        ws.section = NavSection::Chats;
                    }
                    ws.status_note = Some("Звонок завершён".to_owned());
                } else if was_ringing_here && ws.section != NavSection::Calls {
                    ws.unseen_missed_calls = ws.unseen_missed_calls.saturating_add(1);
                }
                let refresh_filter =
                    (ws.section == NavSection::Calls).then_some(ws.call_history_filter);
                if clear_mic {
                    self.call_audio = None;
                    self.screen_share = None;
                }
                refresh_filter.map_or_else(Task::none, |filter| {
                    self.load_call_history_task(filter, None)
                })
            }
            ServerEvent::CallBoardUpdated { call_id, op } => {
                if ws
                    .active_call
                    .as_ref()
                    .is_some_and(|c| c.call_id == call_id)
                {
                    ws.board.apply_op_local(&op);
                }
                Task::none()
            }
            ServerEvent::CallBoardCursor {
                call_id,
                user_id,
                x,
                y,
            } => {
                if ws
                    .active_call
                    .as_ref()
                    .is_some_and(|c| c.call_id == call_id)
                    && user_id != ws.user.id
                {
                    let now = std::time::Instant::now();
                    ws.board.prune_stale_cursors(now);
                    ws.board.remote_cursors.insert(
                        user_id,
                        (messenger_protocol::call::BoardPoint { x, y }, now),
                    );
                }
                Task::none()
            }
            ServerEvent::CallPresentationUpdated {
                call_id,
                presentation,
            } => self.apply_call_presentation_state(call_id, presentation.as_ref()),
            ServerEvent::KanbanUpdated { department_id } => {
                let open_card_id = match &ws.modal {
                    ActiveModal::KanbanCard(d) if d.dept_id == department_id => d.card_id,
                    _ => None,
                };
                let should_reload = ws.kanban_loaded_depts.contains(&department_id)
                    || (ws.section == NavSection::Department
                        && self.active_dept_id() == Some(department_id));
                let mut tasks = Vec::new();
                if should_reload {
                    tasks.push(self.load_kanban_cards_task(department_id));
                }
                if let Some(cid) = open_card_id {
                    tasks.push(self.load_kanban_card_details_task(department_id, cid));
                }
                Task::batch(tasks)
            }
            _ => Task::none(),
        }
    }

    pub(crate) fn flush_outbox_task(&self) -> Task<Action> {
        let (Some(auth), Some(cache)) = (self.auth.clone(), self.cache.clone()) else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.flush_outbox(&cache)
                    .await
                    .map(|sent| sent.len())
                    .map_err(|e| e.to_string())
            },
            Action::OutboxFlushed,
        )
    }
}
