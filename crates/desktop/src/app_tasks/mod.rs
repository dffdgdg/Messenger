//! Async task builders and callback handlers for `MessengerApp`, split by domain.

mod admin_dept;
mod call_board;
mod chat;
mod kanban;
mod media_voice;
mod picker;
mod polls_search;

use std::time::Duration;

use iced::widget::operation;
use iced::{Task, window};
use messenger_protocol::ids::{ChatId, DepartmentId, UserId};
use messenger_protocol::user::UserSummaryDto;

use crate::actions::Action;
use crate::helpers::save_active_draft_to_map;
use crate::types::{ActiveModal, Screen, SessionBundle};
use crate::ui_state;
use crate::{LOGIN_USER_ID, MAX_AVATAR_CACHE_ITEMS, MessengerApp};

impl MessengerApp {
    pub(crate) fn store_avatar(&mut self, user_id: UserId, bytes: Vec<u8>) {
        let Screen::Workspace(ws) = &mut self.screen else {
            return;
        };
        if !ws.avatar_handles.contains_key(&user_id) {
            if ws.avatar_order.len() >= MAX_AVATAR_CACHE_ITEMS
                && let Some(evict) = ws.avatar_order.pop_front()
            {
                ws.avatar_handles.remove(&evict);
            }
            ws.avatar_order.push_back(user_id);
        }
        ws.avatar_handles
            .insert(user_id, iced::widget::image::Handle::from_bytes(bytes));
    }

    pub(crate) fn on_users_loaded(
        &mut self,
        res: Result<Vec<UserSummaryDto>, String>,
    ) -> Task<Action> {
        let to_fetch: Vec<UserId> = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let Ok(list) = res else {
                return Task::none();
            };
            let mut missing = Vec::new();
            for u in list {
                if u.id == ws.user.id {
                    ws.real_roles = u.roles;
                    ws.user = u.clone();
                    if let Some(ov) = ws.debug_roles_override {
                        ws.user.roles = ov;
                    }
                }
                if u.avatar_url.is_some() && !ws.avatar_handles.contains_key(&u.id) {
                    missing.push(u.id);
                }
                ws.users.insert(u.id, u);
            }
            missing
        };
        Task::batch(to_fetch.into_iter().map(|uid| self.fetch_avatar_task(uid)))
    }

    pub(crate) fn on_restore_finished(
        &mut self,
        res: Result<Option<SessionBundle>, String>,
    ) -> Task<Action> {
        self.is_busy = false;
        match res {
            Ok(Some((auth, user, cache))) => self.enter_workspace(auth, user, cache),
            Ok(None) => {
                self.screen = Screen::Login;
                operation::focus(iced::widget::Id::new(LOGIN_USER_ID))
            }
            Err(err) => {
                self.error_banner = Some(err);
                self.screen = Screen::Login;
                operation::focus(iced::widget::Id::new(LOGIN_USER_ID))
            }
        }
    }

    pub(crate) fn on_login_finished(&mut self, res: Result<SessionBundle, String>) -> Task<Action> {
        self.is_busy = false;
        self.password.clear();
        match res {
            Ok((auth, user, cache)) => self.enter_workspace(auth, user, cache),
            Err(err) => {
                self.error_banner = Some(err);
                self.screen = Screen::Login;
                Task::none()
            }
        }
    }

    pub(crate) fn load_active_sessions_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth.list_active_sessions().await.map_err(|e| e.to_string());
                Action::ActiveSessionsLoaded(res)
            },
            |m| m,
        )
    }

    pub(crate) fn show_toast(&mut self, msg: String) -> Task<Action> {
        self.toast_seq = self.toast_seq.wrapping_add(1);
        let seq = self.toast_seq;
        if let Screen::Workspace(ws) = &mut self.screen {
            ws.status_note = Some(msg);
            ws.anim.toast = 0.0;
            ws.anim.last_tick = None;
        }
        Task::perform(
            async move {
                tokio::time::sleep(Duration::from_millis(3500)).await;
                seq
            },
            Action::AutoDismissToast,
        )
    }

    pub(crate) fn submit_change_password_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (current, new_pw) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let ActiveModal::ChangePassword(draft) = &mut ws.modal else {
                return Task::none();
            };
            if draft.submitting {
                return Task::none();
            }
            if draft.current.is_empty() {
                draft.error = Some("Введите текущий пароль".to_owned());
                return Task::none();
            }
            if draft.new_password.chars().count() < 8 {
                draft.error = Some("Новый пароль должен быть не короче 8 символов".to_owned());
                return Task::none();
            }
            if draft.new_password != draft.confirm_password {
                draft.error = Some("Пароли не совпадают".to_owned());
                return Task::none();
            }
            if draft.new_password == draft.current {
                draft.error = Some("Новый пароль должен отличаться от текущего".to_owned());
                return Task::none();
            }
            draft.error = None;
            draft.submitting = true;
            (draft.current.clone(), draft.new_password.clone())
        };
        Task::perform(
            async move {
                auth.change_password(&current, &new_pw)
                    .await
                    .map_err(|e| e.to_string())
            },
            Action::SelfPasswordChanged,
        )
    }

    pub(crate) fn load_workspace_state_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move { auth.get_workspace_state().await.map_err(|e| e.to_string()) },
            Action::WorkspaceStateLoaded,
        )
    }

    pub(crate) fn sync_folders_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let folders: Vec<messenger_protocol::user::ChatFolderDto> = ws
            .chat_folders
            .iter()
            .map(|f| messenger_protocol::user::ChatFolderDto {
                id: i64::try_from(f.id).unwrap_or(0),
                name: f.name.clone(),
                chat_ids: f.chat_ids.iter().copied().collect(),
            })
            .collect();
        Task::perform(
            async move {
                auth.replace_folders(folders)
                    .await
                    .map_err(|e| e.to_string())
            },
            Action::FoldersSynced,
        )
    }

    pub(crate) fn sync_chat_state_task(
        &self,
        chat_id: ChatId,
        req: messenger_protocol::user::UpdateUserChatStateRequest,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let _ = auth.update_user_chat_state(chat_id, &req).await;
                Action::Noop
            },
            |m| m,
        )
    }

    pub(crate) fn sync_sound_config(&self) {
        if let Screen::Workspace(ws) = &self.screen {
            self.sounds.set_config(crate::sounds::SoundConfig {
                enabled: ws.sounds_enabled,
                messages: ws.sound_messages,
                calls: ws.sound_calls,
                sent: ws.sound_sent,
                volume: ws.sound_volume,
            });
        }
    }

    pub(crate) fn graceful_exit_task(&mut self) -> Task<Action> {
        self.sounds.stop_ringtone();
        self.save_ui_state_now();
        let active_call_id = match &self.screen {
            Screen::Workspace(ws) => ws.active_call.as_ref().map(|c| c.call_id),
            _ => None,
        };
        if let Some(call_id) = active_call_id {
            self.call_audio = None;
            self.screen_share = None;
            if let Some(auth) = self.auth.clone() {
                return Task::perform(
                    async move {
                        let _ = tokio::time::timeout(
                            std::time::Duration::from_millis(1500),
                            auth.leave_call(call_id),
                        )
                        .await;
                    },
                    |()| Action::QuitReady,
                );
            }
        }
        iced::exit()
    }

    pub(crate) fn handle_close_request(&mut self) -> Task<Action> {
        self.save_ui_state_now();
        let should_hide = self.tray.is_some()
            && matches!(
                &self.screen,
                Screen::Workspace(ws) if ws.minimize_to_tray
            );
        if should_hide && let Some(wid) = self.window_id {
            self.window_hidden = true;
            return window::set_mode(wid, window::Mode::Hidden);
        }
        self.graceful_exit_task()
    }

    pub(crate) fn save_ui_state_now(&mut self) {
        let profile = self.profile_suffix.clone();
        let win = ui_state::WindowState {
            width: self.window_width,
            height: self.window_height,
            maximized: self.is_maximized,
        };
        if let Screen::Workspace(ws) = &mut self.screen {
            save_active_draft_to_map(ws);
            let persisted = ui_state::PersistedUiState {
                window: win,
                section: ui_state::section_to_str(ws.section).to_owned(),
                admin_section: ui_state::admin_section_to_str(ws.admin_section).to_owned(),
                selected_chat_id: ws.selected_chat_id.map(ChatId::get),
                last_group_chat_id: ws.last_group_chat_id.map(ChatId::get),
                last_direct_chat_id: ws.last_direct_chat_id.map(ChatId::get),
                selected_dept_id: ws.selected_dept_id.map(DepartmentId::get),
                narrow_show_list: ws.narrow_show_list,
                unread_only: ws.unread_only,
                send_with_ctrl_enter: ws.send_with_ctrl_enter,
                minimize_to_tray: ws.minimize_to_tray,
                quiet_hours_enabled: ws.quiet_hours_enabled,
                quiet_hours_start: ws.quiet_hours_start,
                quiet_hours_end: ws.quiet_hours_end,
                in_app_popups_enabled: ws.in_app_popups_enabled,
                sounds_enabled: ws.sounds_enabled,
                sound_messages: ws.sound_messages,
                sound_calls: ws.sound_calls,
                sound_sent: ws.sound_sent,
                sound_volume: ws.sound_volume,
                list_collapsed: ws.list_collapsed,
                list_width: ws.list_width,
                admin_sidebar_collapsed: ws.admin_sidebar_collapsed,
                admin_sidebar_width: ws.admin_sidebar_width,
                drawer_open: ws.drawer_open,
                drawer_mode: ui_state::drawer_mode_to_str(ws.drawer_mode).to_owned(),
                collapsed_depts: ws.collapsed_depts.iter().map(|d| d.get()).collect(),
                pinned_chat_ids: ws.pinned_chat_ids.iter().map(|c| c.get()).collect(),
                mentioned_chat_ids: ws.mentioned_chat_ids.iter().map(|c| c.get()).collect(),
                manual_unread_chat_ids: ws.manual_unread_chat_ids.iter().map(|c| c.get()).collect(),
                archived_chat_ids: ws.archived_chat_ids.iter().map(|c| c.get()).collect(),
                chat_folders: ws
                    .chat_folders
                    .iter()
                    .map(|f| ui_state::PersistedChatFolder {
                        id: f.id,
                        name: f.name.clone(),
                        chat_ids: f.chat_ids.iter().map(|c| c.get()).collect(),
                    })
                    .collect(),
                chat_drafts: ws
                    .chat_drafts
                    .iter()
                    .map(|(k, v)| (k.get(), v.clone()))
                    .collect(),
                chat_scroll: ws.chat_scroll.iter().map(|(k, v)| (k.get(), *v)).collect(),
                call_volumes: ws.call_volumes.iter().map(|(k, v)| (k.get(), *v)).collect(),
                audit_presets: ws.audit_presets.clone(),
            };
            persisted.save(ws.user.id, profile.as_deref());
            ws.ui_state_dirty = false;
        } else {
            ui_state::save_window_state(win, profile.as_deref());
        }
    }

    pub(crate) fn begin_logout(&mut self) -> Task<Action> {
        self.save_ui_state_now();
        self.sounds.stop_ringtone();
        self.voice_recorder.cancel();
        self.voice_player.stop();
        self.call_audio = None;
        self.screen_share = None;
        let active_call_id = match &self.screen {
            Screen::Workspace(ws) => ws.active_call.as_ref().map(|c| c.call_id),
            _ => None,
        };
        self.stop_ws();
        self.is_busy = true;
        let auth = self.auth.take();
        self.cache = None;
        Task::perform(
            async move {
                if let Some(a) = auth {
                    if let Some(call_id) = active_call_id {
                        let _ = tokio::time::timeout(
                            std::time::Duration::from_millis(1200),
                            a.leave_call(call_id),
                        )
                        .await;
                    }
                    let _ = a.logout().await;
                }
            },
            |()| Action::LogoutFinished,
        )
    }
}
