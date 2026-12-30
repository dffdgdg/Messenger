//! Main `update()` state transition dispatcher for `MessengerApp`, split by domain.

mod admin;
mod call;
mod chat;
mod composer_media;
mod kanban;
mod search;
mod whiteboard;

use iced::{Task, window};

use crate::MessengerApp;
use crate::actions::Action;
use crate::types::{
    ActiveModal, DangerOperation, DeptViewMode, DrawerMode, NavSection, PollDraft, ResizePanel,
    Screen,
};
use crate::{format, ui_state};

#[expect(
    clippy::large_enum_variant,
    reason = "transient stack return value avoiding heap allocation per dispatch hop"
)]
pub(super) enum Dispatch {
    Handled(Task<Action>),
    Pass(Action),
}

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "top-level Elm update dispatcher routing domain submodules and core lifecycle actions"
    )]
    pub(crate) fn update(&mut self, action: Action) -> Task<Action> {
        let action = match self.try_update_kanban(action) {
            Dispatch::Handled(task) => return task,
            Dispatch::Pass(action) => action,
        };
        let action = match self.try_update_admin(action) {
            Dispatch::Handled(task) => return task,
            Dispatch::Pass(action) => action,
        };
        let action = match self.try_update_chat(action) {
            Dispatch::Handled(task) => return task,
            Dispatch::Pass(action) => action,
        };
        let action = match self.try_update_composer_media(action) {
            Dispatch::Handled(task) => return task,
            Dispatch::Pass(action) => action,
        };
        let action = match self.try_update_search(action) {
            Dispatch::Handled(task) => return task,
            Dispatch::Pass(action) => action,
        };
        let action = match self.try_update_call(action) {
            Dispatch::Handled(task) => return task,
            Dispatch::Pass(action) => action,
        };
        let action = match self.try_update_whiteboard(action) {
            Dispatch::Handled(task) => return task,
            Dispatch::Pass(action) => action,
        };

        match action {
            Action::UsernameChanged(v) => {
                self.username = v;
                self.error_banner = None;
                self.login_notice = None;
                Task::none()
            }
            Action::PasswordChanged(v) => {
                self.password = v;
                self.error_banner = None;
                self.login_notice = None;
                Task::none()
            }
            Action::RememberMeToggled(v) => {
                self.remember_me = v;
                Task::none()
            }
            Action::ToggleShowPassword => {
                self.show_password = !self.show_password;
                Task::none()
            }
            Action::OpenServerModal => {
                self.server_url_draft.clone_from(&self.server_url);
                self.show_server_modal = true;
                Task::none()
            }
            Action::CloseServerModal => {
                self.show_server_modal = false;
                Task::none()
            }
            Action::ServerUrlDraftChanged(v) => {
                self.server_url_draft = v;
                Task::none()
            }
            Action::SaveServerModal => {
                let trimmed = self.server_url_draft.trim().to_owned();
                if !trimmed.is_empty() {
                    self.server_url = trimmed;
                }
                self.show_server_modal = false;
                Task::none()
            }
            Action::StartResize(panel) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.resizing_panel = Some(panel);
                }
                Task::none()
            }
            Action::ResizeMoved(cursor_x) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(panel) = ws.resizing_panel
                {
                    let target = (cursor_x - 80.0).max(0.0);
                    match panel {
                        ResizePanel::ChatsList => {
                            if target < 148.0 {
                                ws.list_collapsed = true;
                            } else {
                                ws.list_collapsed = false;
                                ws.list_width = target.clamp(180.0, 440.0);
                            }
                        }
                        ResizePanel::AdminSidebar => {
                            if target < 132.0 {
                                ws.admin_sidebar_collapsed = true;
                            } else {
                                ws.admin_sidebar_collapsed = false;
                                ws.admin_sidebar_width = target.clamp(160.0, 360.0);
                            }
                        }
                    }
                }
                Task::none()
            }
            Action::StopResize => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.resizing_panel = None;
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::ToggleAdminSidebarCollapsed => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.admin_sidebar_collapsed = !ws.admin_sidebar_collapsed;
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::SelectMyDept(did) => {
                let mut need_load = false;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.selected_dept_id = Some(did);
                    need_load = ws.dept_view_mode == DeptViewMode::Kanban
                        || !ws.kanban_loaded_depts.contains(&did);
                }
                self.save_ui_state_now();
                if need_load {
                    self.load_kanban_cards_task(did)
                } else {
                    Task::none()
                }
            }
            Action::SetDeptViewMode(mode) => {
                let load_dept = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.dept_view_mode = mode;
                    (mode == DeptViewMode::Kanban).then_some(())
                } else {
                    None
                };
                if load_dept.is_some()
                    && let Some(did) = self.active_dept_id()
                {
                    let loaded = matches!(&self.screen, Screen::Workspace(ws) if ws.kanban_loaded_depts.contains(&did));
                    if !loaded {
                        return self.load_kanban_cards_task(did);
                    }
                }
                Task::none()
            }
            Action::KanbanSearchChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.kanban_search_query = v;
                }
                Task::none()
            }
            Action::OpenUserProfileModal(uid) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::UserProfile(uid);
                }
                Task::none()
            }
            Action::ToggleChatNotifications { chat_id, enabled } => {
                self.toggle_chat_notifications_task(chat_id, enabled)
            }
            Action::ChatNotificationsSaved {
                chat_id,
                enabled,
                result,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match result {
                        Ok(()) => {
                            if let Some(c) = ws.chats.iter_mut().find(|c| c.id == chat_id) {
                                c.notifications_enabled = enabled;
                            }
                        }
                        Err(err) => ws.status_note = Some(err),
                    }
                }
                Task::none()
            }
            Action::RenameChatInputChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.rename_chat_input = v;
                }
                Task::none()
            }
            Action::SubmitRenameChat(chat_id) => self.submit_rename_chat_task(chat_id),
            Action::ChatUpdated(res) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match *res {
                        Ok(chat) => {
                            if let Some(slot) = ws.chats.iter_mut().find(|c| c.id == chat.id) {
                                *slot = chat;
                            }
                            ws.drawer_mode = DrawerMode::Info;
                            ws.status_note = Some("Название обновлено".to_owned());
                        }
                        Err(err) => ws.status_note = Some(err),
                    }
                }
                Task::none()
            }
            Action::AddChatMember { chat_id, user_id } => {
                self.add_chat_member_task(chat_id, user_id)
            }
            Action::KickChatMember { chat_id, user_id } => {
                self.remove_chat_member_task(chat_id, user_id)
            }
            Action::GroupDeleted { chat_id, result } => match result {
                Ok(()) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.chats.retain(|c| c.id != chat_id);
                        ws.archived_chat_ids.remove(&chat_id);
                        ws.manual_unread_chat_ids.remove(&chat_id);
                        ws.pinned_chat_ids.retain(|id| *id != chat_id);
                        ws.chat_drafts.remove(&chat_id);
                        for f in &mut ws.chat_folders {
                            f.chat_ids.retain(|id| *id != chat_id);
                        }
                        if ws.selected_chat_id == Some(chat_id) {
                            ws.selected_chat_id = None;
                            ws.messages.clear();
                            ws.refresh_feed_offsets();
                            ws.outbox.clear();
                            ws.drawer_open = false;
                            ws.more_menu_open = false;
                        }
                        ws.ui_state_dirty = true;
                    }
                    self.show_toast("Группа удалена".to_owned())
                }
                Err(err) => self.show_toast(format!("Не удалось удалить группу: {err}")),
            },
            Action::LeaveGroupChat(chat_id) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(chat) = ws.chats.iter().find(|c| c.id == chat_id)
                {
                    let title = format::format_chat_title(chat, &ws.users);
                    ws.more_menu_open = false;
                    ws.modal = ActiveModal::ConfirmDanger {
                        operation: DangerOperation::LeaveGroup(chat_id),
                        title: "Выход из группы".to_owned(),
                        description: format!(
                            "Вы уверены, что хотите покинуть группу «{title}»? Вернуться можно только по приглашению."
                        ),
                        expected: title,
                        confirm_label: "Выйти".to_owned(),
                        confirm_input: String::new(),
                    };
                }
                Task::none()
            }
            Action::ChatMemberChanged { chat_id, result } => match result {
                Ok(()) => {
                    Task::batch([self.refresh_chats_task(), self.load_chat_meta_task(chat_id)])
                }
                Err(err) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.status_note = Some(err);
                    }
                    Task::none()
                }
            },
            Action::OpenDeleteGroupModal => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(cid) = ws.selected_chat_id
                    && let Some(chat) = ws.chats.iter().find(|c| c.id == cid)
                {
                    let title = format::format_chat_title(chat, &ws.users);
                    ws.more_menu_open = false;
                    ws.modal = ActiveModal::ConfirmDanger {
                        operation: DangerOperation::DeleteGroup(cid),
                        title: "Удаление группы".to_owned(),
                        description: format!(
                            "Вы уверены, что хотите удалить группу «{title}»? Это действие нельзя отменить."
                        ),
                        expected: title,
                        confirm_label: "Подтвердить".to_owned(),
                        confirm_input: String::new(),
                    };
                }
                Task::none()
            }
            Action::DangerConfirmInput(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ConfirmDanger { confirm_input, .. } = &mut ws.modal
                {
                    *confirm_input = v;
                }
                Task::none()
            }
            Action::ExecuteDangerConfirm => self.execute_danger_confirm(),
            Action::OpenCreateGroupModal => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::CreateGroup {
                        name: String::new(),
                        selected_member_ids: Vec::new(),
                    };
                }
                Task::none()
            }
            Action::CreateGroupNameChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::CreateGroup { name, .. } = &mut ws.modal
                {
                    *name = v;
                }
                Task::none()
            }
            Action::SubmitCreateGroup => self.submit_create_group_task(),
            Action::ChatCreated(res) => self.on_chat_created(*res),
            Action::TogglePollDraft => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.more_menu_open = false;
                    ws.poll_draft = PollDraft::default();
                    ws.modal = ActiveModal::CreatePoll;
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                Task::none()
            }
            Action::PollQuestionChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.poll_draft.question = v;
                }
                Task::none()
            }
            Action::PollOptionChanged { index, value } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(slot) = ws.poll_draft.options.get_mut(index)
                {
                    *slot = value;
                }
                Task::none()
            }
            Action::AddPollOption => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.poll_draft.options.len() < 10
                {
                    ws.poll_draft.options.push(String::new());
                }
                Task::none()
            }
            Action::RemovePollOption(index) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.poll_draft.options.len() > 2
                    && index < ws.poll_draft.options.len()
                {
                    ws.poll_draft.options.remove(index);
                }
                Task::none()
            }
            Action::PollAnonymousToggled(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.poll_draft.is_anonymous = v;
                }
                Task::none()
            }
            Action::PollMultiToggled(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.poll_draft.allows_multiple = v;
                }
                Task::none()
            }
            Action::SubmitPoll => self.submit_poll_task(),
            Action::PollCreated(res) => self.on_poll_created(*res),
            Action::VotePoll { poll_id, option_id } => self.vote_poll_task(poll_id, option_id),
            Action::TogglePollPendingOption { poll_id, option_id } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let list = ws.poll_pending_selections.entry(poll_id).or_default();
                    if let Some(pos) = list.iter().position(|&id| id == option_id) {
                        list.remove(pos);
                    } else {
                        list.push(option_id);
                    }
                    if list.is_empty() {
                        ws.poll_pending_selections.remove(&poll_id);
                    }
                }
                Task::none()
            }
            Action::SubmitPollVotes(poll_id) => self.submit_poll_votes_task(poll_id),
            Action::ToggleMessageMenu(menu_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = if menu_id.is_some() && ws.message_menu_id == menu_id {
                        None
                    } else {
                        menu_id
                    };
                    ws.more_menu_open = false;
                }
                Task::none()
            }
            Action::RetractPollVote(poll_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                }
                self.retract_poll_vote_task(poll_id)
            }
            Action::OpenPollResults { poll_id, question } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                    ws.modal = ActiveModal::PollResults { poll_id, question };
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                self.refresh_poll_task(poll_id)
            }
            Action::ClosePoll(poll_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.message_menu_id = None;
                }
                self.close_poll_task(poll_id)
            }
            Action::PollRefreshed { poll_id, result } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match result {
                        Ok(poll) => {
                            let closed = poll.closes_at.is_some_and(|ts| ts <= chrono::Utc::now());
                            if !poll.my_option_ids.is_empty() || closed {
                                ws.poll_pending_selections.remove(&poll_id);
                            }
                            if poll.my_option_ids.is_empty() || closed {
                                let menu_mid = ws.message_menu_id;
                                if let Some(mid) = menu_mid
                                    && ws.messages.iter().chain(ws.drawer_polls.iter()).any(|m| {
                                        m.id == mid
                                            && m.poll.as_ref().is_some_and(|p| p.id == poll_id)
                                    })
                                {
                                    ws.message_menu_id = None;
                                }
                            }
                            for m in &mut ws.messages {
                                if m.poll.as_ref().is_some_and(|p| p.id == poll_id) {
                                    m.poll = Some(poll.clone());
                                }
                            }
                            for m in &mut ws.drawer_polls {
                                if m.poll.as_ref().is_some_and(|p| p.id == poll_id) {
                                    m.poll = Some(poll.clone());
                                }
                            }
                        }
                        Err(err) => ws.status_note = Some(err),
                    }
                }
                Task::none()
            }
            Action::AutoDismissToast(seq) => {
                if seq == self.toast_seq
                    && let Screen::Workspace(ws) = &mut self.screen
                {
                    ws.status_note = None;
                }
                Task::none()
            }
            Action::SystemThemeChanged(mode) => {
                self.system_mode = mode;
                Task::none()
            }
            Action::DiscardOutboxItem(nonce) => {
                if let Some(cache) = self.cache.clone() {
                    let nonce_ret = nonce.clone();
                    Task::perform(
                        async move {
                            let _ = cache.remove_outbox(&nonce).await;
                            nonce_ret
                        },
                        Action::OutboxItemDiscarded,
                    )
                } else {
                    Task::none()
                }
            }
            Action::OutboxItemDiscarded(nonce) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.outbox.retain(|i| i.client_nonce != nonce);
                }
                Task::none()
            }
            Action::EscapePressed => {
                if self.show_server_modal {
                    self.show_server_modal = false;
                    return Task::none();
                }
                if let Screen::Workspace(ws) = &mut self.screen {
                    let layout = ws.responsive_layout();
                    if ws.lightbox.is_some() {
                        ws.lightbox = None;
                    } else if ws.picker.is_some() {
                        ws.picker = None;
                    } else if !matches!(ws.modal, ActiveModal::None) {
                        ws.modal = ActiveModal::None;
                    } else if ws.section == NavSection::Call
                        && ws
                            .active_call
                            .as_ref()
                            .is_some_and(|c| c.share_menu_open || c.pending_takeover.is_some())
                    {
                        if let Some(call) = &mut ws.active_call {
                            call.share_menu_open = false;
                            call.pending_takeover = None;
                        }
                    } else if ws.section == NavSection::Call
                        && ws.board.open
                        && (ws.board.pending_text_pos.is_some() || ws.board.selected_id.is_some())
                    {
                        ws.board.pending_text_pos = None;
                        ws.board.pending_text_input.clear();
                        ws.board.selected_id = None;
                    } else if ws.more_menu_open
                        || ws.emoji_picker_open
                        || ws.message_menu_id.is_some()
                    {
                        ws.more_menu_open = false;
                        ws.emoji_picker_open = false;
                        ws.reaction_picker_target = None;
                        ws.message_menu_id = None;
                    } else if !ws.selected_message_ids.is_empty() {
                        ws.selected_message_ids.clear();
                        ws.bulk_forward_active = false;
                    } else if ws.global_search_open {
                        ws.global_search_open = false;
                    } else if ws.panel_search.active {
                        ws.panel_search.active = false;
                        ws.panel_search.query.clear();
                        ws.panel_search.results.clear();
                        ws.list_filter.clear();
                        ws.highlighted_message_id = None;
                    } else if ws.highlighted_message_id.is_some() {
                        ws.highlighted_message_id = None;
                    } else if ws.narrow_show_drawer && !layout.can_show_drawer {
                        if ws.drawer_mode == DrawerMode::Info {
                            ws.narrow_show_drawer = false;
                        } else {
                            ws.drawer_mode = DrawerMode::Info;
                        }
                    } else if ws.drawer_open && layout.show_drawer {
                        ws.drawer_open = false;
                    } else if !layout.show_list && ws.selected_chat_id.is_some() {
                        ws.narrow_show_list = true;
                    } else if ws.section == NavSection::Call {
                        ws.section = NavSection::Chats;
                    }
                }
                Task::none()
            }
            Action::WindowIdLoaded(id) => {
                self.window_id = id;
                if let Some(wid) = id {
                    if self.is_maximized {
                        return window::maximize(wid, true);
                    }
                    return window::is_maximized(wid).map(Action::WindowMaximizedChanged);
                }
                Task::none()
            }
            Action::WindowMaximizedChanged(val) => {
                if self.is_maximized != val {
                    self.is_maximized = val;
                    self.save_ui_state_now();
                }
                Task::none()
            }
            Action::AnimFrame(now) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let mut next = ws.anim.clone();
                    next.advance(ws, now);
                    ws.anim = next;
                }
                Task::none()
            }
            Action::WindowResized(size) => {
                self.window_width = size.width;
                self.window_height = size.height;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.window_width = size.width;
                    ws.window_height = size.height;
                    let next_layout = ws.responsive_layout();
                    if !next_layout.show_drawer {
                        ws.anim.drawer = 0.0;
                    }
                    if next_layout.can_show_drawer {
                        ws.narrow_show_drawer = false;
                    }
                    ws.ui_state_dirty = true;
                } else {
                    ui_state::save_window_state(
                        ui_state::WindowState {
                            width: self.window_width,
                            height: self.window_height,
                            maximized: self.is_maximized,
                        },
                        self.profile_suffix.as_deref(),
                    );
                }
                self.window_id.map_or_else(
                    || window::oldest().map(Action::WindowIdLoaded),
                    |wid| window::is_maximized(wid).map(Action::WindowMaximizedChanged),
                )
            }
            Action::WindowClosing | Action::CloseWindow => self.handle_close_request(),
            Action::QuitReady => iced::exit(),
            Action::FlushUiState => {
                self.save_ui_state_now();
                Task::none()
            }
            Action::NarrowShowList(show) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.narrow_show_list = show;
                    if show {
                        ws.narrow_show_drawer = false;
                    }
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::NarrowShowDrawer(show) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.narrow_show_drawer = show;
                    if show {
                        ws.drawer_mode = DrawerMode::Info;
                        ws.more_menu_open = false;
                    }
                }
                Task::none()
            }
            Action::DragWindow => self.window_id.map_or_else(Task::none, window::drag),
            Action::ResizeWindow(dir) => self
                .window_id
                .map_or_else(Task::none, |wid| window::drag_resize(wid, dir)),
            Action::MinimizeWindow => self
                .window_id
                .map_or_else(Task::none, |wid| window::minimize(wid, true)),
            Action::ToggleMaximizeWindow => self.window_id.map_or_else(Task::none, |wid| {
                Task::batch([
                    window::toggle_maximize(wid),
                    window::is_maximized(wid).map(Action::WindowMaximizedChanged),
                ])
            }),
            Action::CloseHoverChanged(val) => {
                self.close_hovered = val;
                Task::none()
            }
            Action::Logout => self.begin_logout(),
            Action::LogoutFinished => {
                self.is_busy = false;
                self.error_banner = None;
                self.screen = Screen::Login;
                Task::none()
            }
            Action::WsEvent(ev) => self.handle_ws_event(ev),
            Action::Noop => Task::none(),
            other => {
                debug_assert!(false, "unhandled Action variant: {other:?}");
                let _ = other;
                Task::none()
            }
        }
    }
}
