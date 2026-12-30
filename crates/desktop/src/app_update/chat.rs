//! Chat organization, folders, reactions, threads, bulk actions, and emoji transitions.

use std::collections::BTreeSet;
use std::time::Duration;

use iced::widget::operation;
use iced::{Task, clipboard};
use messenger_protocol::ids::MessageId;

use crate::actions::Action;
use crate::helpers::{
    apply_chat_scroll_restore, estimate_anchor_message_id, open_external_url,
    save_active_draft_to_map,
};
use crate::types::{ActiveModal, ChatFolder, ChatListFilter, DrawerMode, Screen};
use crate::{CHAT_FEED_ID, COMPOSER_INPUT_ID, MessengerApp};
use crate::{emoji_picker, format, rich_text, ui_state};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "domain action dispatcher for chats, folders, threads, reactions, and emoji"
    )]
    pub(super) fn try_update_chat(&mut self, action: Action) -> super::Dispatch {
        let task = match action {
            Action::SettingsLoaded(res) => {
                if let (Screen::Workspace(ws), Ok(settings)) = (&mut self.screen, res) {
                    ws.settings = settings;
                }
                Task::none()
            }
            Action::AvatarLoaded { user_id, bytes } => {
                self.store_avatar(user_id, bytes);
                Task::none()
            }
            Action::ToggleListCollapsed => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.list_collapsed = !ws.list_collapsed;
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::SetChatListFilter(filter) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.chat_list_filter = filter;
                    ws.unread_only = filter == ChatListFilter::Unread;
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::TogglePinChat(cid) => {
                let pinned = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.more_menu_open = false;
                    if ws.pinned_chat_ids.remove(&cid) {
                        false
                    } else {
                        ws.pinned_chat_ids.insert(cid);
                        true
                    }
                } else {
                    return super::Dispatch::Handled(Task::none());
                };
                self.save_ui_state_now();
                self.show_toast(
                    if pinned {
                        "Чат закреплён сверху списка"
                    } else {
                        "Чат откреплён"
                    }
                    .to_owned(),
                )
            }
            Action::ToggleManualUnread(cid) => {
                let marked = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.more_menu_open = false;
                    if ws.manual_unread_chat_ids.remove(&cid) {
                        false
                    } else {
                        ws.manual_unread_chat_ids.insert(cid);
                        true
                    }
                } else {
                    return super::Dispatch::Handled(Task::none());
                };
                self.save_ui_state_now();
                Task::batch([
                    self.sync_chat_state_task(
                        cid,
                        messenger_protocol::user::UpdateUserChatStateRequest {
                            is_manual_unread: Some(marked),
                            ..Default::default()
                        },
                    ),
                    self.show_toast(
                        if marked {
                            "Чат помечен как непрочитанный"
                        } else {
                            "Пометка «непрочитано» снята"
                        }
                        .to_owned(),
                    ),
                ])
            }
            Action::ToggleArchiveChat(cid) => {
                let archived = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.more_menu_open = false;
                    if ws.archived_chat_ids.remove(&cid) {
                        false
                    } else {
                        ws.archived_chat_ids.insert(cid);
                        true
                    }
                } else {
                    return super::Dispatch::Handled(Task::none());
                };
                self.save_ui_state_now();
                Task::batch([
                    self.sync_chat_state_task(
                        cid,
                        messenger_protocol::user::UpdateUserChatStateRequest {
                            is_archived: Some(archived),
                            ..Default::default()
                        },
                    ),
                    self.show_toast(
                        if archived {
                            "Чат перенесён в архив"
                        } else {
                            "Чат возвращён из архива"
                        }
                        .to_owned(),
                    ),
                ])
            }
            Action::OpenManageFoldersModal => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.more_menu_open = false;
                    ws.folder_name_draft.clear();
                    ws.editing_folder_id = ws.chat_folders.first().map(|f| f.id);
                    ws.modal = ActiveModal::ManageFolders;
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                Task::none()
            }
            Action::FolderNameDraftChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.folder_name_draft = v;
                }
                Task::none()
            }
            Action::CreateChatFolder => {
                let created = if let Screen::Workspace(ws) = &mut self.screen {
                    let name = ws.folder_name_draft.trim().to_owned();
                    if name.is_empty() {
                        false
                    } else {
                        let next_id = ws
                            .chat_folders
                            .iter()
                            .map(|f| f.id)
                            .max()
                            .unwrap_or(0)
                            .saturating_add(1);
                        ws.chat_folders.push(ChatFolder {
                            id: next_id,
                            name,
                            chat_ids: BTreeSet::new(),
                        });
                        ws.editing_folder_id = Some(next_id);
                        ws.folder_name_draft.clear();
                        true
                    }
                } else {
                    false
                };
                if created {
                    self.save_ui_state_now();
                    Task::batch([
                        self.sync_folders_task(),
                        self.show_toast("Папка создана".to_owned()),
                    ])
                } else {
                    Task::none()
                }
            }
            Action::DeleteChatFolder(fid) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.chat_folders.retain(|f| f.id != fid);
                    if ws.chat_list_filter == ChatListFilter::Folder(fid) {
                        ws.chat_list_filter = ChatListFilter::All;
                    }
                    if ws.editing_folder_id == Some(fid) {
                        ws.editing_folder_id = ws.chat_folders.first().map(|f| f.id);
                    }
                }
                self.save_ui_state_now();
                Task::batch([
                    self.sync_folders_task(),
                    self.show_toast("Папка удалена".to_owned()),
                ])
            }
            Action::SelectEditFolder(fid) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.editing_folder_id = fid;
                }
                Task::none()
            }
            Action::ToggleChatInFolder { folder_id, chat_id } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(folder) = ws.chat_folders.iter_mut().find(|f| f.id == folder_id)
                    && !folder.chat_ids.remove(&chat_id)
                {
                    folder.chat_ids.insert(chat_id);
                }
                self.save_ui_state_now();
                self.sync_folders_task()
            }
            Action::WorkspaceStateLoaded(res) => {
                if let Ok(dto) = res
                    && let Screen::Workspace(ws) = &mut self.screen
                {
                    ws.chat_folders = dto
                        .folders
                        .into_iter()
                        .map(|f| ChatFolder {
                            id: u64::try_from(f.id).unwrap_or(0),
                            name: f.name,
                            chat_ids: f.chat_ids.into_iter().collect(),
                        })
                        .collect();
                    ws.archived_chat_ids = dto.archived_chat_ids.into_iter().collect();
                    ws.manual_unread_chat_ids = dto.manual_unread_chat_ids.into_iter().collect();
                    for (cid, draft) in dto.drafts {
                        if !draft.trim().is_empty() && Some(cid) != ws.selected_chat_id {
                            ws.chat_drafts.insert(cid, draft);
                        }
                    }
                    ws.ui_state_dirty = true;
                }
                Task::none()
            }
            Action::FoldersSynced(res) => {
                if let Ok(saved) = res
                    && let Screen::Workspace(ws) = &mut self.screen
                {
                    ws.chat_folders = saved
                        .into_iter()
                        .map(|f| ChatFolder {
                            id: u64::try_from(f.id).unwrap_or(0),
                            name: f.name,
                            chat_ids: f.chat_ids.into_iter().collect(),
                        })
                        .collect();
                    if let ChatListFilter::Folder(fid) = ws.chat_list_filter
                        && !ws.chat_folders.iter().any(|f| f.id == fid)
                    {
                        ws.chat_list_filter = ChatListFilter::All;
                    }
                    if let Some(eid) = ws.editing_folder_id
                        && !ws.chat_folders.iter().any(|f| f.id == eid)
                    {
                        ws.editing_folder_id = ws.chat_folders.first().map(|f| f.id);
                    }
                    ws.ui_state_dirty = true;
                }
                Task::none()
            }
            Action::OpenMessageReactions(message_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                    ws.modal = ActiveModal::MessageReactions(message_id);
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                Task::none()
            }
            Action::OpenMessageReaders(message_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                    ws.modal = ActiveModal::MessageReaders(message_id);
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                Task::none()
            }
            Action::OpenActiveSessions => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::ActiveSessions;
                    ws.sessions_loading = true;
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                self.load_active_sessions_task()
            }
            Action::ActiveSessionsLoaded(res) => match res {
                Ok(list) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.active_sessions = list;
                        ws.sessions_loading = false;
                    }
                    Task::none()
                }
                Err(err) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.sessions_loading = false;
                    }
                    self.show_toast(format!("Не удалось загрузить сессии: {err}"))
                }
            },
            Action::RevokeSession(family_id) => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        let res = auth
                            .revoke_session(family_id)
                            .await
                            .map(|()| "Сессия завершена".to_owned())
                            .map_err(|e| e.to_string());
                        Action::SessionRevoked(res)
                    },
                    |m| m,
                )
            }
            Action::RevokeOtherSessions => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        let res = auth
                            .revoke_other_sessions()
                            .await
                            .map(|cnt| {
                                if cnt == 0 {
                                    "Других активных сессий нет".to_owned()
                                } else {
                                    format!("Завершено сессий: {cnt}")
                                }
                            })
                            .map_err(|e| e.to_string());
                        Action::SessionRevoked(res)
                    },
                    |m| m,
                )
            }
            Action::SessionRevoked(res) => match res {
                Ok(note) => {
                    let t1 = self.show_toast(note);
                    let t2 = self.load_active_sessions_task();
                    Task::batch([t1, t2])
                }
                Err(err) => self.show_toast(format!("Ошибка завершения сессии: {err}")),
            },
            Action::WindowFocusChanged(focused) => {
                self.window_focused = focused;
                Task::none()
            }
            Action::FeedScrolled {
                rel_y,
                abs_y,
                viewport_h,
                is_scrollable,
            } => {
                let mut auto_load_older = false;
                let mut auto_load_newer = false;
                if let Screen::Workspace(ws) = &mut self.screen {
                    let at_bottom = rel_y >= 0.94;
                    ws.show_scroll_down = (is_scrollable && !at_bottom) || ws.has_newer;
                    ws.feed_abs_y = abs_y.max(0.0);
                    ws.feed_viewport_h = viewport_h.max(200.0);
                    ws.feed_sticky_bottom = at_bottom;
                    if ws.messages.len() > crate::helpers::VIRTUALIZE_THRESHOLD {
                        ws.refresh_feed_offsets();
                        let win = crate::helpers::compute_virtual_window(
                            &ws.feed_offsets,
                            ws.feed_abs_y,
                            ws.feed_viewport_h,
                            at_bottom,
                            ws.feed_window,
                            None,
                        );
                        ws.feed_window = Some((win.start, win.end));
                    }
                    if is_scrollable
                        && !ws.messages.is_empty()
                        && let Some(cid) = ws.selected_chat_id
                    {
                        let guarded = ws.scroll_restore_guard.is_some_and(|(gcid, at)| {
                            gcid == cid && at.elapsed() < Duration::from_millis(350)
                        });
                        if guarded {
                            let expected = ws.chat_scroll.get(&cid).map(|s| s.rel_y);
                            if expected.is_some_and(|ey| (ey - rel_y).abs() > 0.08) {
                                return super::Dispatch::Handled(Task::none());
                            }
                            ws.scroll_restore_guard = None;
                        }
                        if rel_y < 0.06 && ws.has_older && !ws.loading_older {
                            auto_load_older = true;
                        } else if rel_y > 0.94 && ws.has_newer && !ws.loading_newer {
                            auto_load_newer = true;
                        }
                        let last_id = ws.messages.last().map(|m| m.id.get());
                        let anchor_id = (!at_bottom)
                            .then(|| estimate_anchor_message_id(&ws.messages, rel_y))
                            .flatten();
                        let next_state = if at_bottom {
                            ui_state::ChatScrollState::bottom(last_id)
                        } else {
                            ui_state::ChatScrollState {
                                rel_y: rel_y.clamp(0.0, 1.0),
                                at_bottom: false,
                                anchor_message_id: anchor_id,
                                last_message_id: last_id,
                            }
                        };
                        if ws.chat_scroll.get(&cid) != Some(&next_state) {
                            ws.chat_scroll.insert(cid, next_state);
                            ws.ui_state_dirty = true;
                        }
                    }
                }
                if auto_load_older {
                    return super::Dispatch::Handled(self.load_older_task());
                }
                if auto_load_newer {
                    return super::Dispatch::Handled(self.load_newer_task());
                }
                Task::none()
            }
            Action::ScrollFeedToBottom => {
                let mut reload_cid = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.show_scroll_down = false;
                    ws.feed_sticky_bottom = true;
                    ws.feed_window = None;
                    ws.scroll_restore_guard = None;
                    if let Some(cid) = ws.selected_chat_id {
                        if ws.has_newer {
                            reload_cid = Some(cid);
                        }
                        let last_id = ws.messages.last().map(|m| m.id.get());
                        ws.chat_scroll
                            .insert(cid, ui_state::ChatScrollState::bottom(last_id));
                        ws.ui_state_dirty = true;
                    }
                }
                if let Some(cid) = reload_cid {
                    return super::Dispatch::Handled(self.reload_latest_messages_task(cid));
                }
                operation::snap_to_end(iced::widget::Id::new(CHAT_FEED_ID))
            }
            Action::FileHoverActive(active) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.drag_file_hover = active;
                }
                Task::none()
            }
            Action::OpenForwardModal(mid) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                    ws.bulk_forward_active = false;
                    let preview = ws
                        .messages
                        .iter()
                        .find(|m| m.id == mid)
                        .map_or_else(String::new, format::format_message_body);
                    ws.modal = ActiveModal::ForwardMessage {
                        message_id: mid,
                        preview: format::truncate_chars(&preview, 80),
                        comment: String::new(),
                        search: String::new(),
                    };
                }
                Task::none()
            }
            Action::ToggleMessageSelection(mid) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                    if !ws.selected_message_ids.remove(&mid) {
                        ws.selected_message_ids.insert(mid);
                    }
                }
                Task::none()
            }
            Action::ClearMessageSelection => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.selected_message_ids.clear();
                    ws.bulk_forward_active = false;
                }
                Task::none()
            }
            Action::BulkCopySelected => {
                let text = if let Screen::Workspace(ws) = &mut self.screen {
                    let ids = std::mem::take(&mut ws.selected_message_ids);
                    ws.bulk_forward_active = false;
                    let parts: Vec<String> = ws
                        .messages
                        .iter()
                        .filter(|m| ids.contains(&m.id))
                        .filter_map(|m| m.content.as_deref().map(str::trim))
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect();
                    (!parts.is_empty()).then(|| parts.join("\n\n"))
                } else {
                    None
                };
                if let Some(joined) = text {
                    return super::Dispatch::Handled(Task::batch([
                        clipboard::write(joined),
                        self.show_toast("Выбранные сообщения скопированы".to_owned()),
                    ]));
                }
                self.show_toast("В выбранных сообщениях нет текста".to_owned())
            }
            Action::BulkForwardSelected => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(&first_id) = ws.selected_message_ids.iter().next()
                {
                    let count = ws.selected_message_ids.len();
                    ws.bulk_forward_active = true;
                    ws.modal = ActiveModal::ForwardMessage {
                        message_id: first_id,
                        preview: format!("Выбрано сообщений: {count}"),
                        comment: String::new(),
                        search: String::new(),
                    };
                }
                Task::none()
            }
            Action::BulkDeleteSelected => {
                let ids: Vec<MessageId> = if let Screen::Workspace(ws) = &mut self.screen {
                    let selected = std::mem::take(&mut ws.selected_message_ids);
                    ws.bulk_forward_active = false;
                    let chat_role = ws
                        .selected_chat_id
                        .and_then(|cid| ws.chats.iter().find(|c| c.id == cid))
                        .map(|c| c.my_role);
                    let is_mod = ws.user.roles.is_admin
                        || matches!(
                            chat_role,
                            Some(
                                messenger_protocol::enums::ChatRole::Admin
                                    | messenger_protocol::enums::ChatRole::Owner
                            )
                        );
                    ws.messages
                        .iter()
                        .filter(|m| {
                            selected.contains(&m.id)
                                && !m.is_deleted
                                && (is_mod || m.sender_id == Some(ws.user.id))
                        })
                        .map(|m| m.id)
                        .collect()
                } else {
                    Vec::new()
                };
                if ids.is_empty() {
                    return super::Dispatch::Handled(
                        self.show_toast("Нет доступных для удаления сообщений".to_owned()),
                    );
                }
                let count = ids.len();
                let mut tasks: Vec<Task<Action>> = ids
                    .into_iter()
                    .map(|id| self.delete_message_task(id))
                    .collect();
                tasks.push(self.show_toast(format!("Удалено сообщений: {count}")));
                Task::batch(tasks)
            }
            Action::ForwardCommentChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ForwardMessage { comment, .. } = &mut ws.modal
                {
                    *comment = v;
                }
                Task::none()
            }
            Action::ForwardSearchChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ForwardMessage { search, .. } = &mut ws.modal
                {
                    *search = v;
                }
                Task::none()
            }
            Action::ForwardToChat(target_chat_id) => self.forward_to_chat_task(target_chat_id),
            Action::SetChatMemberRole {
                chat_id,
                user_id,
                role,
            } => self.set_chat_member_role_task(chat_id, user_id, role),
            Action::ChatMemberRoleUpdated {
                chat_id,
                user_id,
                role,
                result,
            } => match result {
                Ok(()) => {
                    if let Screen::Workspace(ws) = &mut self.screen
                        && ws.selected_chat_id == Some(chat_id)
                        && let Some(m) = ws.chat_members.iter_mut().find(|m| m.user_id == user_id)
                    {
                        m.role = role;
                    }
                    self.show_toast("Роль участника обновлена".to_owned())
                }
                Err(err) => self.show_toast(err),
            },
            Action::SelectChat(chat_id) | Action::OpenChatFromCallHistory(chat_id) => {
                self.select_chat(chat_id)
            }
            Action::StartDirectWith(peer_id) => self.create_direct_with(peer_id),
            Action::CachedMessagesLoaded {
                chat_id,
                messages,
                outbox,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.selected_chat_id == Some(chat_id)
                    && ws.messages.is_empty()
                {
                    ws.messages = messages;
                    ws.refresh_feed_offsets();
                    ws.outbox = outbox;
                    let scroll_task = apply_chat_scroll_restore(ws, chat_id);
                    return super::Dispatch::Handled(Task::batch([
                        self.load_missing_chat_images_task(),
                        self.load_missing_link_previews_task(),
                        scroll_task,
                    ]));
                }
                Task::none()
            }
            Action::RemoteMessagesLoaded {
                chat_id,
                messages,
                has_older,
                has_newer,
                mode,
            } => self.on_remote_messages(chat_id, messages, has_older, has_newer, mode),
            Action::ChatMetaLoaded {
                chat_id,
                counts,
                members,
                pinned,
                active_call,
            } => {
                let mut should_load_media = false;
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.selected_chat_id == Some(chat_id)
                {
                    should_load_media = pinned.iter().any(|m| !m.files.is_empty());
                    ws.chat_counts = counts;
                    ws.chat_members = members;
                    ws.pinned_messages = pinned;
                    ws.chat_active_call = active_call;
                }
                if should_load_media {
                    self.load_missing_chat_images_task()
                } else {
                    Task::none()
                }
            }
            Action::DrawerFilesLoaded { chat_id, files } => {
                let mut should_load = false;
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.selected_chat_id == Some(chat_id)
                {
                    ws.drawer_files = files;
                    should_load = true;
                }
                if should_load {
                    self.load_missing_chat_images_task()
                } else {
                    Task::none()
                }
            }
            Action::DrawerPollsLoaded { chat_id, polls } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.selected_chat_id == Some(chat_id)
                {
                    ws.drawer_polls = polls;
                }
                Task::none()
            }
            Action::OpenThread(root_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                }
                self.open_drawer_mode(DrawerMode::Thread(root_id))
            }
            Action::ThreadLoaded {
                chat_id,
                root_id,
                result,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.selected_chat_id == Some(chat_id)
                    && ws.drawer_mode == DrawerMode::Thread(root_id)
                {
                    ws.thread_loading = false;
                    match *result {
                        Ok(thread) => {
                            let has_files = !thread.root.files.is_empty()
                                || thread.replies.iter().any(|m| !m.files.is_empty());
                            if let Some(parent) = ws.messages.iter_mut().find(|m| m.id == root_id) {
                                parent.reply_count =
                                    u32::try_from(thread.replies.len()).unwrap_or(u32::MAX);
                            }
                            ws.thread_root = Some(thread.root);
                            ws.thread_replies = thread.replies;
                            if has_files {
                                return super::Dispatch::Handled(
                                    self.load_missing_chat_images_task(),
                                );
                            }
                        }
                        Err(err) => ws.status_note = Some(err),
                    }
                }
                Task::none()
            }
            Action::ThreadInputChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.thread_input = v;
                }
                Task::none()
            }
            Action::SendThreadReply => self.send_thread_reply_task(),
            Action::ThreadReplySent {
                chat_id,
                root_id,
                result,
            } => match *result {
                Ok(msg) => {
                    if let Screen::Workspace(ws) = &mut self.screen
                        && ws.selected_chat_id == Some(chat_id)
                    {
                        if let Some(parent) = ws.messages.iter_mut().find(|m| m.id == root_id) {
                            parent.reply_count = parent.reply_count.saturating_add(1);
                        }
                        if ws.drawer_mode == DrawerMode::Thread(root_id)
                            && !ws.thread_replies.iter().any(|m| m.id == msg.id)
                        {
                            ws.thread_replies.push(msg.clone());
                        }
                        if !ws.has_newer && !ws.messages.iter().any(|m| m.id == msg.id) {
                            ws.messages.push(msg);
                            ws.refresh_feed_offsets();
                        }
                    }
                    self.refresh_chats_task()
                }
                Err(err) => self.show_toast(format!("Не удалось отправить в ветку: {err}")),
            },
            Action::LoadOlder => self.load_older_task(),
            Action::OlderLoadFailed => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.loading_older = false;
                }
                Task::none()
            }
            Action::LoadNewer => self.load_newer_task(),
            Action::NewerLoadFailed => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.loading_newer = false;
                }
                Task::none()
            }
            Action::InsertMention(username) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let next = rich_text::apply_mention(&ws.composer_text, &username);
                    ws.set_composer_text(next);
                    save_active_draft_to_map(ws);
                    ws.ui_state_dirty = true;
                }
                operation::focus(iced::widget::Id::new(COMPOSER_INPUT_ID))
            }
            Action::InsertShortcodeEmoji(emoji) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    emoji_picker::push_recent(
                        self.profile_suffix.as_deref(),
                        &mut ws.recent_emojis,
                        &emoji,
                    );
                    let next = emoji_picker::apply_shortcode(&ws.composer_text, &emoji);
                    ws.set_composer_text(next);
                    save_active_draft_to_map(ws);
                    ws.ui_state_dirty = true;
                }
                operation::focus(iced::widget::Id::new(COMPOSER_INPUT_ID))
            }
            Action::OpenUrl(url) => {
                if url.starts_with("https://") || url.starts_with("http://") {
                    open_external_url(&url);
                }
                Task::none()
            }
            Action::ComposerEdited(ev) => {
                self.on_composer_editor_action(ev);
                Task::none()
            }
            Action::OpenSavedMessages => self.open_saved_messages_task(),
            Action::ToggleEmojiPicker => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let was_reaction_mode = ws.reaction_picker_target.is_some();
                    ws.reaction_picker_target = None;
                    ws.emoji_picker_open = !ws.emoji_picker_open || was_reaction_mode;
                    if ws.emoji_picker_open {
                        ws.emoji_search.clear();
                        ws.emoji_tab = if ws.recent_emojis.is_empty() {
                            emoji_picker::EmojiTab::Smileys
                        } else {
                            emoji_picker::EmojiTab::Recent
                        };
                    }
                }
                Task::none()
            }
            Action::OpenReactionPicker(message_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                    ws.reaction_picker_target = Some(message_id);
                    ws.emoji_picker_open = true;
                    ws.emoji_search.clear();
                    ws.emoji_tab = if ws.recent_emojis.is_empty() {
                        emoji_picker::EmojiTab::Smileys
                    } else {
                        emoji_picker::EmojiTab::Recent
                    };
                }
                Task::none()
            }
            Action::SetEmojiTab(tab) => {
                let target_y = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.emoji_tab = tab;
                    ws.emoji_search.clear();
                    Some(emoji_picker::tab_scroll_offset(
                        !ws.recent_emojis.is_empty(),
                        ws.recent_emojis.len(),
                        tab,
                    ))
                } else {
                    None
                };
                if let Some(y) = target_y {
                    operation::snap_to(
                        iced::widget::Id::new(crate::EMOJI_SCROLL_ID),
                        iced::widget::scrollable::RelativeOffset { x: 0.0, y },
                    )
                } else {
                    Task::none()
                }
            }
            Action::EmojiSearchChanged(val) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.emoji_search = val;
                }
                Task::none()
            }
            Action::InsertEmoji(e) => {
                let reaction_target = if let Screen::Workspace(ws) = &mut self.screen {
                    emoji_picker::push_recent(
                        self.profile_suffix.as_deref(),
                        &mut ws.recent_emojis,
                        &e,
                    );
                    if let Some(mid) = ws.reaction_picker_target.take() {
                        ws.emoji_picker_open = false;
                        Some((mid, e))
                    } else {
                        let mut next = ws.composer_text.clone();
                        next.push_str(&e);
                        ws.set_composer_text(next);
                        save_active_draft_to_map(ws);
                        ws.ui_state_dirty = true;
                        None
                    }
                } else {
                    None
                };
                if let Some((message_id, emoji)) = reaction_target {
                    return super::Dispatch::Handled(self.toggle_reaction_task(message_id, emoji));
                }
                operation::focus(iced::widget::Id::new(COMPOSER_INPUT_ID))
            }
            Action::ToggleReaction { message_id, emoji } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                }
                self.toggle_reaction_task(message_id, emoji)
            }
            Action::ReactionUpdated {
                chat_id,
                message_id,
                result,
            } => match result {
                Ok(reactions) => {
                    if let Screen::Workspace(ws) = &mut self.screen
                        && ws.selected_chat_id == Some(chat_id)
                        && let Some(slot) = ws.messages.iter_mut().find(|m| m.id == message_id)
                    {
                        slot.reactions = reactions;
                    }
                    Task::none()
                }
                Err(err) => self.show_toast(format!("Ошибка реакции: {err}")),
            },
            Action::CycleVoiceSpeed => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let cur = ws.voice_playback.speed;
                    let next = if (cur - 1.0).abs() < 0.05 {
                        1.5
                    } else if (cur - 1.5).abs() < 0.05 {
                        2.0
                    } else {
                        1.0
                    };
                    ws.voice_playback.speed = next;
                    self.voice_player.set_speed(next);
                }
                Task::none()
            }
            Action::OpenImageLightbox(file) => self.open_image_lightbox(file),
            Action::OpenTextPreview(file) => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                let url = file.download_url.clone();
                let local_path = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::TextPreview {
                        file_name: file.file_name,
                        download_url: url.clone(),
                        content: String::new(),
                        loading: true,
                        error: None,
                        truncated: false,
                    };
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                    ws.downloaded_files
                        .get(&url)
                        .cloned()
                        .filter(|p| p.exists())
                } else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        const MAX_PREVIEW_BYTES: usize = 128 * 1024;
                        let bytes_res = if let Some(path) = local_path {
                            tokio::fs::read(path).await.map_err(|e| e.to_string())
                        } else {
                            auth.download_bytes(&url).await.map_err(|e| e.to_string())
                        };
                        let result = bytes_res.map(|bytes| {
                            let truncated = bytes.len() > MAX_PREVIEW_BYTES;
                            let slice = bytes.get(..MAX_PREVIEW_BYTES).unwrap_or(&bytes);
                            (String::from_utf8_lossy(slice).into_owned(), truncated)
                        });
                        Action::TextPreviewLoaded {
                            download_url: url,
                            result,
                        }
                    },
                    |m| m,
                )
            }
            Action::TextPreviewLoaded {
                download_url,
                result,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::TextPreview {
                        download_url: cur_url,
                        content,
                        loading,
                        error,
                        truncated,
                        ..
                    } = &mut ws.modal
                    && *cur_url == download_url
                {
                    *loading = false;
                    match result {
                        Ok((txt, is_trunc)) => {
                            *content = txt;
                            *truncated = is_trunc;
                            *error = None;
                        }
                        Err(err) => {
                            *error = Some(err);
                        }
                    }
                }
                Task::none()
            }
            Action::ThumbLoaded {
                download_url,
                result,
                fallback_original,
            } => {
                const MAX_THUMB_HANDLES: usize = 256;
                match result {
                    Ok(bytes) => {
                        if let Screen::Workspace(ws) = &mut self.screen {
                            ws.thumb_loading.remove(&download_url);
                            ws.image_failed.remove(&download_url);
                            let handle = iced::widget::image::Handle::from_bytes(bytes);
                            if ws.thumb_handles.len() >= MAX_THUMB_HANDLES {
                                let in_view: BTreeSet<&str> = ws
                                    .messages
                                    .iter()
                                    .flat_map(|m| m.files.iter())
                                    .map(|f| f.download_url.as_str())
                                    .collect();
                                let evict_key = ws
                                    .thumb_handles
                                    .keys()
                                    .find(|k| !in_view.contains(k.as_str()))
                                    .or_else(|| ws.thumb_handles.keys().next())
                                    .cloned();
                                if let Some(key) = evict_key {
                                    ws.thumb_handles.remove(&key);
                                }
                            }
                            ws.thumb_handles.insert(download_url, handle);
                        }
                        Task::none()
                    }
                    Err(_) if fallback_original => {
                        if let Screen::Workspace(ws) = &mut self.screen {
                            ws.thumb_loading.remove(&download_url);
                            if !ws.image_loading.insert(download_url.clone()) {
                                return super::Dispatch::Handled(Task::none());
                            }
                        }
                        self.load_lightbox_image_task(download_url, None)
                    }
                    Err(_) => {
                        if let Screen::Workspace(ws) = &mut self.screen {
                            ws.thumb_loading.remove(&download_url);
                            ws.image_failed.insert(download_url);
                        }
                        Task::none()
                    }
                }
            }
            other => return super::Dispatch::Pass(other),
        };
        super::Dispatch::Handled(task)
    }
}
