//! Domain async task builders extracted from `app_tasks`.

use std::time::Instant;

use iced::Task;
use iced::widget::operation;
use messenger_client_core::cache::OutboxStatus;
use messenger_protocol::chat::{ChatDto, UpdateChatRequest};
use messenger_protocol::enums::{ChatRole, ChatType};
use messenger_protocol::ids::{ChatId, MessageId, UserId};
use messenger_protocol::message::MessageDto;
use messenger_protocol::ws::ClientEvent;
use uuid::Uuid;

use crate::actions::Action;
use crate::helpers::{
    apply_chat_scroll_restore, bump_chat_preview_with_message, estimate_message_scroll_y,
    save_active_draft_to_map, sort_chats_by_activity,
};
use crate::types::{ActiveModal, DrawerMode, NavSection, ReplyDraft, Screen};
use crate::{CHAT_FEED_ID, COMPOSER_INPUT_ID, HISTORY_PAGE_SIZE, MessengerApp};
use crate::{format, ui_state};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "opens chat while preserving drawer, restoring scroll, and syncing draft/manual-unread state"
    )]
    pub(crate) fn open_chat_preserving_drawer(
        &mut self,
        chat_id: ChatId,
        keep_section: Option<NavSection>,
        restore_drawer_mode: bool,
    ) -> Task<Action> {
        let mut restore_drawer_task = None;
        let mut cleared_manual_unread = false;
        let mut prev_draft_sync: Option<(ChatId, String)> = None;
        if let Screen::Workspace(ws) = &mut self.screen {
            let unread = ws
                .chats
                .iter()
                .find(|c| c.id == chat_id)
                .map_or(0, |c| c.unread_count);
            if let Some(prev) = ws.selected_chat_id
                && prev != chat_id
            {
                save_active_draft_to_map(ws);
                let prev_draft = ws.chat_drafts.get(&prev).cloned().unwrap_or_default();
                prev_draft_sync = Some((prev, prev_draft));
            }
            ws.selected_chat_id = Some(chat_id);
            ws.global_search_open = false;
            if ws.mentioned_chat_ids.remove(&chat_id) {
                ws.ui_state_dirty = true;
            }
            if ws.manual_unread_chat_ids.remove(&chat_id) {
                ws.ui_state_dirty = true;
                cleared_manual_unread = true;
            }
            ws.selected_message_ids.clear();
            ws.bulk_forward_active = false;
            let draft = ws.chat_drafts.get(&chat_id).cloned().unwrap_or_default();
            ws.set_composer_text(draft);
            ws.unread_divider_count = unread;
            let mut is_direct = false;
            if let Some(chat) = ws.chats.iter_mut().find(|c| c.id == chat_id) {
                chat.unread_count = 0;
                is_direct = chat.chat_type == ChatType::Direct;
            }
            if is_direct {
                ws.last_direct_chat_id = Some(chat_id);
            } else {
                ws.last_group_chat_id = Some(chat_id);
            }
            if let Some(sec) = keep_section {
                ws.section = sec;
            } else if !restore_drawer_mode {
                ws.narrow_show_list = false;
                ws.narrow_show_drawer = false;
                ws.section = if is_direct {
                    NavSection::Contacts
                } else {
                    NavSection::Chats
                };
            }
            ws.drawer_file_search.clear();
            ws.drawer_member_search.clear();
            ws.modal = ActiveModal::None;
            ws.more_menu_open = false;
            ws.message_menu_id = None;
            ws.messages.clear();
            ws.scheduled_messages.clear();
            ws.refresh_feed_offsets();
            ws.feed_abs_y = 0.0;
            ws.feed_window = None;
            ws.outbox.clear();
            ws.has_older = false;
            ws.loading_older = false;
            ws.has_newer = false;
            ws.loading_newer = false;
            ws.hovered_message_id = None;
            ws.highlighted_message_id = None;
            ws.reply_to = None;
            ws.editing_message_id = None;
            ws.pending_uploads.clear();
            ws.pending_upload_thumbs.clear();
            ws.chat_counts = None;
            ws.chat_members.clear();
            ws.pinned_messages.clear();
            ws.drawer_files.clear();
            ws.drawer_polls.clear();
            ws.thread_root = None;
            ws.thread_replies.clear();
            ws.thread_loading = false;
            ws.thread_input.clear();
            ws.image_failed.clear();
            if restore_drawer_mode {
                if ws.pending_restore_drawer_files {
                    ws.pending_restore_drawer_files = false;
                    restore_drawer_task = Some(ws.drawer_mode);
                }
            } else {
                ws.drawer_mode = DrawerMode::Info;
            }
            ws.chat_active_call = None;
            let at_bottom = ws.chat_scroll.get(&chat_id).is_none_or(|s| s.at_bottom);
            ws.show_scroll_down = !at_bottom;
            ws.feed_sticky_bottom = at_bottom;
            ws.scroll_restore_guard = Some((chat_id, Instant::now()));
        }
        let mut tasks = vec![self.open_chat_task(chat_id)];
        if cleared_manual_unread {
            tasks.push(self.sync_chat_state_task(
                chat_id,
                messenger_protocol::user::UpdateUserChatStateRequest {
                    is_manual_unread: Some(false),
                    ..Default::default()
                },
            ));
        }
        if let Some((prev_cid, draft)) = prev_draft_sync {
            tasks.push(self.sync_chat_state_task(
                prev_cid,
                messenger_protocol::user::UpdateUserChatStateRequest {
                    draft_text: Some(draft),
                    ..Default::default()
                },
            ));
        }
        if let Some(mode) = restore_drawer_task {
            tasks.push(self.open_drawer_mode(mode));
        }
        if !restore_drawer_mode {
            tasks.push(operation::focus(iced::widget::Id::new(COMPOSER_INPUT_ID)));
        }
        Task::batch(tasks)
    }

    pub(crate) fn select_chat(&mut self, chat_id: ChatId) -> Task<Action> {
        let task = self.open_chat_preserving_drawer(chat_id, None, false);
        self.save_ui_state_now();
        task
    }

    pub(crate) fn toggle_drawer(&mut self) -> Task<Action> {
        let cid = match &mut self.screen {
            Screen::Workspace(ws) => {
                let can_side = ws.responsive_layout().can_show_drawer;
                if can_side {
                    ws.drawer_open = !ws.drawer_open;
                    ws.drawer_mode = DrawerMode::Info;
                    ws.more_menu_open = false;
                    ws.drawer_open.then_some(ws.selected_chat_id).flatten()
                } else {
                    ws.narrow_show_drawer = !ws.narrow_show_drawer;
                    ws.drawer_mode = DrawerMode::Info;
                    ws.more_menu_open = false;
                    ws.narrow_show_drawer
                        .then_some(ws.selected_chat_id)
                        .flatten()
                }
            }
            _ => None,
        };
        self.save_ui_state_now();
        cid.map_or_else(Task::none, |id| self.load_chat_meta_task(id))
    }

    pub(crate) fn open_drawer_mode(&mut self, mode: DrawerMode) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let chat_id = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let Some(chat_id) = ws.selected_chat_id else {
                return Task::none();
            };
            if ws.responsive_layout().can_show_drawer {
                ws.drawer_open = true;
            } else {
                ws.narrow_show_drawer = true;
            }
            ws.drawer_mode = mode;
            ws.more_menu_open = false;
            chat_id
        };
        self.save_ui_state_now();

        match mode {
            DrawerMode::Files | DrawerMode::Photos => Task::perform(
                async move {
                    let files = auth
                        .list_chat_files(chat_id, None, 50)
                        .await
                        .unwrap_or_default();
                    Action::DrawerFilesLoaded { chat_id, files }
                },
                |m| m,
            ),
            DrawerMode::Polls => Task::perform(
                async move {
                    let polls = auth
                        .list_chat_polls(chat_id, None, 30)
                        .await
                        .unwrap_or_default();
                    Action::DrawerPollsLoaded { chat_id, polls }
                },
                |m| m,
            ),
            DrawerMode::Rename => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(chat) = ws.chats.iter().find(|c| c.id == chat_id)
                {
                    ws.rename_chat_input = format::format_chat_title(chat, &ws.users);
                }
                Task::none()
            }
            DrawerMode::Thread(root_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.thread_loading = true;
                    ws.thread_replies.clear();
                    ws.thread_root = ws.messages.iter().find(|m| m.id == root_id).cloned();
                }
                Task::perform(
                    async move {
                        let res = auth
                            .get_thread(chat_id, root_id)
                            .await
                            .map_err(|e| e.to_string());
                        Action::ThreadLoaded {
                            chat_id,
                            root_id,
                            result: Box::new(res),
                        }
                    },
                    |m| m,
                )
            }
            DrawerMode::Info | DrawerMode::Members | DrawerMode::Pinned | DrawerMode::AddMember => {
                self.load_chat_meta_task(chat_id)
            }
        }
    }

    pub(crate) fn open_header_profile(&mut self) -> Task<Action> {
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        if let Some(cid) = ws.selected_chat_id
            && let Some(chat) = ws.chats.iter().find(|c| c.id == cid)
        {
            if chat.chat_type == ChatType::Direct
                && let Some(peer) = chat.peer_user_id
            {
                ws.modal = ActiveModal::UserProfile(peer);
                return Task::none();
            }
            if ws.responsive_layout().can_show_drawer {
                ws.drawer_open = true;
            } else {
                ws.narrow_show_drawer = true;
            }
            ws.drawer_mode = DrawerMode::Info;
            return self.load_chat_meta_task(cid);
        }
        Task::none()
    }

    pub(crate) fn toggle_reaction_task(
        &self,
        message_id: MessageId,
        emoji: String,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let chat_id = match &self.screen {
            Screen::Workspace(ws) => ws.selected_chat_id,
            _ => None,
        };
        let Some(chat_id) = chat_id else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth
                    .toggle_message_reaction(chat_id, message_id, emoji)
                    .await
                    .map_err(|e| e.to_string());
                Action::ReactionUpdated {
                    chat_id,
                    message_id,
                    result,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn begin_reply(&mut self, id: MessageId) {
        let Screen::Workspace(ws) = &mut self.screen else {
            return;
        };
        if let Some(m) = ws.messages.iter().find(|m| m.id == id) {
            let sender_name = m.sender_id.map_or_else(
                || "Сообщение".to_owned(),
                |uid| format::resolve_user_name(&ws.users, uid),
            );
            let preview = format::format_message_body(m);
            ws.editing_message_id = None;
            ws.reply_to = Some(ReplyDraft {
                message_id: id,
                sender_name,
                preview,
            });
        }
    }

    pub(crate) fn begin_edit(&mut self, id: MessageId) {
        let Screen::Workspace(ws) = &mut self.screen else {
            return;
        };
        if let Some(m) = ws.messages.iter().find(|m| m.id == id)
            && let Some(content) = &m.content
        {
            ws.reply_to = None;
            ws.editing_message_id = Some(id);
            ws.set_composer_text(content.clone());
        }
    }

    pub(crate) fn on_edit_finished(&mut self, res: Result<MessageDto, String>) {
        if let Screen::Workspace(ws) = &mut self.screen {
            match res {
                Ok(msg) => {
                    if let Some(slot) = ws.messages.iter_mut().find(|m| m.id == msg.id) {
                        *slot = msg;
                    }
                    ws.status_note = None;
                }
                Err(err) => ws.status_note = Some(err),
            }
        }
    }

    pub(crate) fn pin_task(&self, message_id: MessageId, pin: bool) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let Some(chat_id) = ws.selected_chat_id else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = if pin {
                    auth.pin_message(chat_id, message_id).await
                } else {
                    auth.unpin_message(chat_id, message_id).await
                }
                .map_err(|e| e.to_string());
                Action::PinFinished {
                    chat_id,
                    message_id,
                    pinned: pin,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn on_pin_finished(
        &mut self,
        chat_id: ChatId,
        message_id: MessageId,
        pinned: bool,
        result: Result<(), String>,
    ) -> Task<Action> {
        if let Screen::Workspace(ws) = &mut self.screen {
            match result {
                Ok(()) => {
                    if ws.selected_chat_id == Some(chat_id)
                        && let Some(m) = ws.messages.iter_mut().find(|m| m.id == message_id)
                    {
                        m.pinned_at = pinned.then(chrono::Utc::now);
                        m.pinned_by_user_id = pinned.then_some(ws.user.id);
                    }
                    return self.load_chat_meta_task(chat_id);
                }
                Err(err) => ws.status_note = Some(err),
            }
        }
        Task::none()
    }

    pub(crate) fn toggle_chat_notifications_task(
        &self,
        chat_id: ChatId,
        enabled: bool,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth
                    .set_chat_notifications(chat_id, enabled)
                    .await
                    .map_err(|e| e.to_string());
                Action::ChatNotificationsSaved {
                    chat_id,
                    enabled,
                    result,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn submit_rename_chat_task(&self, chat_id: ChatId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let name = ws.rename_chat_input.trim().to_owned();
        if name.is_empty() {
            return Task::none();
        }
        Task::perform(
            async move {
                let res = auth
                    .update_chat(
                        chat_id,
                        &UpdateChatRequest {
                            name: Some(name),
                            show_history_for_new_members: None,
                            permissions: None,
                        },
                    )
                    .await
                    .map_err(|e| e.to_string());
                Action::ChatUpdated(Box::new(res))
            },
            |m| m,
        )
    }

    pub(crate) fn add_chat_member_task(&self, chat_id: ChatId, user_id: UserId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth
                    .add_chat_member(chat_id, user_id)
                    .await
                    .map_err(|e| e.to_string());
                Action::ChatMemberChanged { chat_id, result }
            },
            |m| m,
        )
    }

    pub(crate) fn remove_chat_member_task(&self, chat_id: ChatId, user_id: UserId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth
                    .remove_chat_member(chat_id, user_id)
                    .await
                    .map_err(|e| e.to_string());
                Action::ChatMemberChanged { chat_id, result }
            },
            |m| m,
        )
    }

    pub(crate) fn submit_create_group_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        let ActiveModal::CreateGroup {
            name,
            selected_member_ids,
        } = std::mem::replace(&mut ws.modal, ActiveModal::None)
        else {
            return Task::none();
        };
        let trimmed = name.trim().to_owned();
        if trimmed.is_empty() {
            return Task::none();
        }
        Task::perform(
            async move {
                auth.create_group_chat(trimmed, selected_member_ids, true)
                    .await
                    .map_err(|e| e.to_string())
            },
            |res| Action::ChatCreated(Box::new(res)),
        )
    }

    pub(crate) fn forward_to_chat_task(&mut self, target_chat_id: ChatId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (message_ids, comment) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let ActiveModal::ForwardMessage {
                message_id,
                comment,
                ..
            } = std::mem::replace(&mut ws.modal, ActiveModal::None)
            else {
                return Task::none();
            };
            let ids = if ws.bulk_forward_active && !ws.selected_message_ids.is_empty() {
                ws.bulk_forward_active = false;
                std::mem::take(&mut ws.selected_message_ids)
                    .into_iter()
                    .collect::<Vec<_>>()
            } else {
                vec![message_id]
            };
            let trimmed = comment.trim().to_owned();
            (ids, (!trimmed.is_empty()).then_some(trimmed))
        };
        let count = message_ids.len();
        let mut tasks = Vec::with_capacity(count + 1);
        for (idx, mid) in message_ids.into_iter().enumerate() {
            let auth_c = std::sync::Arc::clone(&auth);
            let nonce = Uuid::new_v4().to_string();
            let cmt = if idx == 0 { comment.clone() } else { None };
            tasks.push(Task::perform(
                async move {
                    let res = auth_c
                        .forward_message(target_chat_id, nonce.clone(), mid, cmt)
                        .await
                        .map_err(|e| e.to_string());
                    Action::SendFinished {
                        client_nonce: nonce,
                        result: Box::new(res),
                    }
                },
                |m| m,
            ));
        }
        let toast = if count > 1 {
            format!("Переслано сообщений: {count}")
        } else {
            "Сообщение переслано".to_owned()
        };
        tasks.push(self.show_toast(toast));
        Task::batch(tasks)
    }

    pub(crate) fn set_chat_member_role_task(
        &self,
        chat_id: ChatId,
        user_id: UserId,
        role: ChatRole,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth
                    .set_chat_member_role(chat_id, user_id, role)
                    .await
                    .map_err(|e| e.to_string());
                Action::ChatMemberRoleUpdated {
                    chat_id,
                    user_id,
                    role,
                    result,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn load_scheduled_messages_task(&self, chat_id: ChatId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let items = auth
                    .list_scheduled_messages(chat_id)
                    .await
                    .unwrap_or_default();
                Action::ScheduledMessagesLoaded { chat_id, items }
            },
            |m| m,
        )
    }

    pub(crate) fn schedule_current_task(
        &mut self,
        when: chrono::DateTime<chrono::Utc>,
        is_silent: bool,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (chat_id, content, reply_id) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let Some(cid) = ws.selected_chat_id else {
                return Task::none();
            };
            let text = ws.composer_text.trim().to_owned();
            if text.is_empty() {
                if let ActiveModal::SendOptions { error, .. } = &mut ws.modal {
                    *error = Some("Введите текст сообщения для отложенной отправки".to_owned());
                }
                return Task::none();
            }
            ws.clear_composer();
            ws.chat_drafts.remove(&cid);
            let rid = ws.reply_to.take().map(|r| r.message_id);
            ws.modal = ActiveModal::None;
            ws.ui_state_dirty = true;
            (cid, text, rid)
        };
        Task::perform(
            async move {
                let res = auth
                    .create_scheduled_message(
                        chat_id,
                        &messenger_protocol::message::CreateScheduledMessageRequest {
                            content,
                            reply_to_message_id: reply_id,
                            is_silent,
                            scheduled_for: when,
                        },
                    )
                    .await
                    .map(|_| None)
                    .map_err(|e| e.to_string());
                Action::ScheduledActionFinished {
                    chat_id,
                    result: Box::new(res),
                }
            },
            |m| m,
        )
    }

    pub(crate) fn send_thread_reply_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (chat_id, root_id, content) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let Some(cid) = ws.selected_chat_id else {
                return Task::none();
            };
            let DrawerMode::Thread(rid) = ws.drawer_mode else {
                return Task::none();
            };
            let text = ws.thread_input.trim().to_owned();
            if text.is_empty() {
                return Task::none();
            }
            ws.thread_input.clear();
            (cid, rid, text)
        };
        let nonce = Uuid::new_v4().to_string();
        Task::perform(
            async move {
                let res = auth
                    .send_message(chat_id, nonce, content, Some(root_id))
                    .await
                    .map_err(|e| e.to_string());
                Action::ThreadReplySent {
                    chat_id,
                    root_id,
                    result: Box::new(res),
                }
            },
            |m| m,
        )
    }

    pub(crate) fn delete_group_task(&self, chat_id: ChatId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let cache = self.cache.clone();
        Task::perform(
            async move {
                let result = auth.delete_chat(chat_id).await.map_err(|e| e.to_string());
                if result.is_ok()
                    && let Some(c) = cache
                {
                    let _ = c.remove_chat(chat_id).await;
                }
                Action::GroupDeleted { chat_id, result }
            },
            |m| m,
        )
    }

    #[expect(
        clippy::too_many_lines,
        reason = "handles replace, prepend, and append sliding-window merges with scroll preservation"
    )]
    pub(crate) fn on_remote_messages(
        &mut self,
        chat_id: ChatId,
        messages: Vec<MessageDto>,
        has_older: bool,
        has_newer: bool,
        mode: crate::actions::HistoryMergeMode,
    ) -> Task<Action> {
        if let Screen::Workspace(ws) = &mut self.screen
            && ws.selected_chat_id == Some(chat_id)
        {
            match mode {
                crate::actions::HistoryMergeMode::Prepend => {
                    ws.loading_older = false;
                    let prev_abs_y = ws.feed_abs_y;
                    let summary = crate::helpers::merge_history_window(
                        &mut ws.messages,
                        messages,
                        true,
                        crate::helpers::MAX_LOADED_MESSAGES,
                    );
                    ws.refresh_feed_offsets();
                    ws.feed_window = None;
                    ws.has_older = has_older;
                    if summary.trimmed_tail > 0 {
                        ws.has_newer = true;
                        ws.show_scroll_down = true;
                    }
                    let keep_y_opt = (summary.added_prefix > 0).then(|| {
                        let added_h = ws
                            .feed_offsets
                            .get(summary.added_prefix)
                            .copied()
                            .unwrap_or(0.0);
                        ws.feed_abs_y = (prev_abs_y + added_h).max(0.0);
                        let new_total_h = ws.feed_offsets.last().copied().unwrap_or(0.0);
                        let viewport = ws.feed_viewport_h.max(300.0);
                        let denom = (new_total_h - viewport).max(1.0);
                        let keep_y = (ws.feed_abs_y / denom).clamp(0.08, 0.92);
                        let last_id = ws.messages.last().map(|m| m.id.get());
                        ws.chat_scroll.insert(
                            chat_id,
                            ui_state::ChatScrollState {
                                rel_y: keep_y,
                                at_bottom: false,
                                anchor_message_id: crate::helpers::estimate_anchor_message_id(
                                    &ws.messages,
                                    keep_y,
                                ),
                                last_message_id: last_id,
                            },
                        );
                        ws.scroll_restore_guard = Some((chat_id, Instant::now()));
                        keep_y
                    });
                    let img_task = self.load_missing_chat_images_task();
                    let lp_task = self.load_missing_link_previews_task();
                    if let Some(keep_y) = keep_y_opt {
                        return Task::batch([
                            img_task,
                            lp_task,
                            operation::snap_to(
                                iced::widget::Id::new(CHAT_FEED_ID),
                                iced::widget::scrollable::RelativeOffset { x: 0.0, y: keep_y },
                            ),
                        ]);
                    }
                    return Task::batch([img_task, lp_task]);
                }
                crate::actions::HistoryMergeMode::Append => {
                    ws.loading_newer = false;
                    let prev_abs_y = ws.feed_abs_y;
                    let mut pre_offsets = ws.feed_offsets.clone();
                    if pre_offsets.len() != ws.messages.len() + 1 {
                        pre_offsets = crate::helpers::compute_prefix_offsets(&ws.messages);
                    }
                    let summary = crate::helpers::merge_history_window(
                        &mut ws.messages,
                        messages,
                        false,
                        crate::helpers::MAX_LOADED_MESSAGES,
                    );
                    ws.refresh_feed_offsets();
                    ws.feed_window = None;
                    ws.has_newer = has_newer;
                    if summary.trimmed_head > 0 {
                        ws.has_older = true;
                    }
                    ws.show_scroll_down = has_newer || !ws.feed_sticky_bottom;
                    let keep_y_opt = (summary.trimmed_head > 0).then(|| {
                        let trimmed_h = pre_offsets
                            .get(summary.trimmed_head)
                            .copied()
                            .unwrap_or(0.0);
                        ws.feed_abs_y = (prev_abs_y - trimmed_h).max(0.0);
                        let new_total_h = ws.feed_offsets.last().copied().unwrap_or(0.0);
                        let viewport = ws.feed_viewport_h.max(300.0);
                        let denom = (new_total_h - viewport).max(1.0);
                        let keep_y = (ws.feed_abs_y / denom).clamp(0.08, 0.90);
                        let last_id = ws.messages.last().map(|m| m.id.get());
                        ws.chat_scroll.insert(
                            chat_id,
                            ui_state::ChatScrollState {
                                rel_y: keep_y,
                                at_bottom: false,
                                anchor_message_id: crate::helpers::estimate_anchor_message_id(
                                    &ws.messages,
                                    keep_y,
                                ),
                                last_message_id: last_id,
                            },
                        );
                        ws.scroll_restore_guard = Some((chat_id, Instant::now()));
                        keep_y
                    });
                    let img_task = self.load_missing_chat_images_task();
                    let lp_task = self.load_missing_link_previews_task();
                    if let Some(keep_y) = keep_y_opt {
                        return Task::batch([
                            img_task,
                            lp_task,
                            operation::snap_to(
                                iced::widget::Id::new(CHAT_FEED_ID),
                                iced::widget::scrollable::RelativeOffset { x: 0.0, y: keep_y },
                            ),
                        ]);
                    }
                    return Task::batch([img_task, lp_task]);
                }
                crate::actions::HistoryMergeMode::Replace => {
                    ws.loading_older = false;
                    ws.loading_newer = false;
                    ws.messages = messages;
                    ws.refresh_feed_offsets();
                    ws.feed_window = None;
                    ws.has_older = has_older;
                    ws.has_newer = has_newer;
                    let scroll_task = apply_chat_scroll_restore(ws, chat_id);
                    if has_newer {
                        ws.show_scroll_down = true;
                    }
                    return Task::batch([
                        self.load_missing_chat_images_task(),
                        self.load_missing_link_previews_task(),
                        scroll_task,
                    ]);
                }
            }
        }
        Task::none()
    }

    pub(crate) fn on_composer_editor_action(&mut self, action: iced::widget::text_editor::Action) {
        if let Screen::Workspace(ws) = &mut self.screen {
            let is_edit = action.is_edit();
            ws.composer_editor.perform(action);
            if is_edit {
                let v = ws.composer_editor.text();
                let is_typing = !v.trim().is_empty();
                ws.composer_text = v;
                save_active_draft_to_map(ws);
                ws.ui_state_dirty = true;
                if let (Some(cid), Some(tx)) = (ws.selected_chat_id, self.ws_outbound.as_ref()) {
                    let _ = tx.try_send(ClientEvent::Typing {
                        chat_id: cid,
                        is_typing,
                    });
                }
            }
        }
    }

    pub(crate) fn open_saved_messages_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth.open_saved_chat().await.map_err(|e| e.to_string());
                Action::ChatCreated(Box::new(res))
            },
            |m| m,
        )
    }

    pub(crate) fn on_outbox_flushed(&mut self, res: &Result<usize, String>) -> Task<Action> {
        if let Screen::Workspace(ws) = &mut self.screen
            && let Ok(n) = res
            && *n > 0
        {
            ws.status_note = Some(format!("Отправлено из очереди: {n}"));
            if let Some(cid) = ws.selected_chat_id {
                return self.open_chat_task(cid);
            }
        }
        Task::none()
    }

    pub(crate) fn on_msg_removed(
        &mut self,
        chat_id: ChatId,
        message_id: MessageId,
        result: Result<(), String>,
    ) {
        if let Screen::Workspace(ws) = &mut self.screen {
            match result {
                Ok(()) => {
                    if ws.selected_chat_id == Some(chat_id) {
                        ws.messages.retain(|m| m.id != message_id);
                        ws.refresh_feed_offsets();
                    }
                }
                Err(err) => ws.status_note = Some(err),
            }
        }
    }

    pub(crate) fn on_chats_loaded(&mut self, res: Result<Vec<ChatDto>, String>) -> Task<Action> {
        let restore_cid = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            match res {
                Ok(mut chats) => {
                    sort_chats_by_activity(&mut chats);
                    ws.chats = chats;
                    if ws.selected_chat_id.is_none() {
                        let desired = ws.pending_restore_chat_id.take().or(match ws.section {
                            NavSection::Contacts => ws.last_direct_chat_id,
                            _ => ws.last_group_chat_id,
                        });
                        desired.filter(|cid| ws.chats.iter().any(|c| c.id == *cid))
                    } else {
                        ws.pending_restore_chat_id = None;
                        None
                    }
                }
                Err(err) => {
                    ws.status_note = Some(err);
                    return Task::none();
                }
            }
        };
        if let Some(cid) = restore_cid {
            return self.open_chat_preserving_drawer(cid, None, true);
        }
        Task::none()
    }

    pub(crate) fn on_send_finished(
        &mut self,
        client_nonce: &str,
        result: Result<MessageDto, String>,
    ) -> Task<Action> {
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        match result {
            Ok(msg) => {
                ws.outbox.retain(|item| item.client_nonce != client_nonce);
                let mut fetch_images = false;
                let mut reload_latest = false;
                if ws.selected_chat_id == Some(msg.chat_id) {
                    if ws.has_newer {
                        reload_latest = true;
                    } else if !ws.messages.iter().any(|m| m.id == msg.id) {
                        fetch_images = msg.files.iter().any(|f| {
                            format::is_image_filename(&f.file_name)
                                || f.content_type.starts_with("image/")
                        });
                        ws.messages.push(msg.clone());
                        ws.refresh_feed_offsets();
                        ws.feed_sticky_bottom = true;
                        ws.chat_scroll.insert(
                            msg.chat_id,
                            ui_state::ChatScrollState::bottom(Some(msg.id.get())),
                        );
                        ws.ui_state_dirty = true;
                    }
                }
                bump_chat_preview_with_message(&mut ws.chats, &msg);
                ws.status_note = None;
                let mut tasks = vec![self.refresh_chats_task()];
                if reload_latest {
                    tasks.push(self.reload_latest_messages_task(msg.chat_id));
                } else {
                    tasks.push(operation::snap_to_end(iced::widget::Id::new(CHAT_FEED_ID)));
                    if fetch_images {
                        tasks.push(self.load_missing_chat_images_task());
                    }
                    if msg
                        .content
                        .as_deref()
                        .is_some_and(|c| c.contains("http://") || c.contains("https://"))
                    {
                        tasks.push(self.load_missing_link_previews_task());
                    }
                }
                Task::batch(tasks)
            }
            Err(err) => {
                if let Some(item) = ws
                    .outbox
                    .iter_mut()
                    .find(|i| i.client_nonce == client_nonce)
                {
                    item.status = OutboxStatus::Failed { error: err.clone() };
                }
                ws.status_note = Some(format!("Не отправлено: {err}"));
                Task::none()
            }
        }
    }

    pub(crate) fn load_older_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (chat_id, before) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            if ws.loading_older || !ws.has_older {
                return Task::none();
            }
            let (Some(chat_id), Some(oldest)) = (ws.selected_chat_id, ws.messages.first()) else {
                return Task::none();
            };
            ws.loading_older = true;
            (chat_id, oldest.id)
        };
        let cache = self.cache.clone();
        Task::perform(
            async move {
                if let Ok(page) = auth
                    .list_messages(chat_id, Some(before), HISTORY_PAGE_SIZE)
                    .await
                {
                    if let Some(c) = cache {
                        let _ = c.upsert_messages(&page.items).await;
                    }
                    Action::RemoteMessagesLoaded {
                        chat_id,
                        messages: page.items,
                        has_older: page.has_older,
                        has_newer: page.has_newer,
                        mode: crate::actions::HistoryMergeMode::Prepend,
                    }
                } else {
                    Action::OlderLoadFailed
                }
            },
            |m| m,
        )
    }

    pub(crate) fn load_newer_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (chat_id, after) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            if ws.loading_newer || !ws.has_newer {
                return Task::none();
            }
            let (Some(chat_id), Some(newest)) = (ws.selected_chat_id, ws.messages.last()) else {
                return Task::none();
            };
            ws.loading_newer = true;
            (chat_id, newest.id)
        };
        let cache = self.cache.clone();
        Task::perform(
            async move {
                if let Ok(page) = auth
                    .list_messages_after(chat_id, after, HISTORY_PAGE_SIZE)
                    .await
                {
                    if let Some(c) = cache {
                        let _ = c.upsert_messages(&page.items).await;
                    }
                    Action::RemoteMessagesLoaded {
                        chat_id,
                        messages: page.items,
                        has_older: page.has_older,
                        has_newer: page.has_newer,
                        mode: crate::actions::HistoryMergeMode::Append,
                    }
                } else {
                    Action::NewerLoadFailed
                }
            },
            |m| m,
        )
    }

    pub(crate) fn reload_latest_messages_task(&mut self, chat_id: ChatId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        if let Screen::Workspace(ws) = &mut self.screen
            && ws.selected_chat_id == Some(chat_id)
        {
            ws.has_newer = false;
            ws.loading_newer = false;
            ws.loading_older = false;
            ws.show_scroll_down = false;
            ws.feed_sticky_bottom = true;
            ws.feed_window = None;
            ws.highlighted_message_id = None;
            ws.scroll_restore_guard = None;
            let last_id = ws.messages.last().map(|m| m.id.get());
            ws.chat_scroll
                .insert(chat_id, ui_state::ChatScrollState::bottom(last_id));
            ws.ui_state_dirty = true;
        }
        let cache = self.cache.clone();
        Task::perform(
            async move {
                if let Ok(page) = auth.list_messages(chat_id, None, HISTORY_PAGE_SIZE).await {
                    if let Some(c) = cache {
                        let _ = c.upsert_messages(&page.items).await;
                    }
                    if let Some(last) = page.items.last() {
                        let _ = auth.mark_read(chat_id, last.id).await;
                    }
                    Action::RemoteMessagesLoaded {
                        chat_id,
                        messages: page.items,
                        has_older: page.has_older,
                        has_newer: false,
                        mode: crate::actions::HistoryMergeMode::Replace,
                    }
                } else {
                    Action::Noop
                }
            },
            |m| m,
        )
    }

    pub(crate) fn delete_message_task(&self, message_id: MessageId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let Some(chat_id) = ws.selected_chat_id else {
            return Task::none();
        };
        let cache = self.cache.clone();
        Task::perform(
            async move {
                let res = auth
                    .delete_message(chat_id, message_id)
                    .await
                    .map_err(|e| e.to_string());
                if res.is_ok()
                    && let Some(c) = cache
                {
                    let _ = c.mark_message_deleted(chat_id, message_id).await;
                }
                Action::MsgRemoved {
                    chat_id,
                    message_id,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn jump_to_message(&mut self, mid: MessageId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (chat_id, loaded_y) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            ws.modal = ActiveModal::None;
            ws.picker = None;
            let Some(cid) = ws.selected_chat_id else {
                return Task::none();
            };
            if ws.messages.iter().any(|m| m.id == mid) {
                ws.highlighted_message_id = Some(mid);
                ws.feed_sticky_bottom = false;
                ws.feed_window = None;
                (cid, Some(estimate_message_scroll_y(&ws.messages, mid)))
            } else {
                (cid, None)
            }
        };

        if let Some(y) = loaded_y {
            operation::snap_to(
                iced::widget::Id::new(CHAT_FEED_ID),
                iced::widget::scrollable::RelativeOffset { x: 0.0, y },
            )
        } else {
            Task::perform(
                async move {
                    let res = auth
                        .list_messages_around(chat_id, mid, 50)
                        .await
                        .map_err(|e| e.to_string());
                    Action::JumpMessagesLoaded {
                        chat_id,
                        target_id: mid,
                        result: Box::new(res),
                    }
                },
                |m| m,
            )
        }
    }

    pub(crate) fn create_direct_with(&self, peer_id: UserId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.create_direct_chat(peer_id)
                    .await
                    .map_err(|e| e.to_string())
            },
            |res| Action::ChatCreated(Box::new(res)),
        )
    }

    pub(crate) fn on_chat_created(&mut self, res: Result<ChatDto, String>) -> Task<Action> {
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        match res {
            Ok(chat) => {
                let cid = chat.id;
                let is_direct = chat.chat_type == ChatType::Direct;
                ws.selected_chat_id = Some(cid);
                if is_direct {
                    ws.last_direct_chat_id = Some(cid);
                    ws.section = NavSection::Contacts;
                } else {
                    ws.last_group_chat_id = Some(cid);
                    ws.section = NavSection::Chats;
                }
                if let Some(slot) = ws.chats.iter_mut().find(|c| c.id == cid) {
                    *slot = chat;
                } else {
                    ws.chats.push(chat);
                }
                sort_chats_by_activity(&mut ws.chats);
                ws.modal = ActiveModal::None;
                ws.status_note = None;
                Task::batch([self.refresh_chats_task(), self.open_chat_task(cid)])
            }
            Err(err) => {
                ws.status_note = Some(err);
                Task::none()
            }
        }
    }
}
