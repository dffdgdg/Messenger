//! Domain async task builders extracted from `app_tasks`.

use std::path::PathBuf;

use iced::Task;
use messenger_protocol::department::{CreateDepartmentRequest, UpdateDepartmentRequest};
use messenger_protocol::enums::{UiTheme, UserStatusType};
use messenger_protocol::ids::{DepartmentId, UserId};
use messenger_protocol::user::{AdminCreateUserRequest, AdminUpdateUserRequest, UserSummaryDto};

use crate::MessengerApp;
use crate::actions::Action;
use crate::format;
use crate::types::{ActiveModal, DangerOperation, NavSection, ProfileEditSection, Screen};

impl MessengerApp {
    pub(crate) fn export_audit_logs_task(&mut self, fmt: &'static str) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let query_dto = match &mut self.screen {
            Screen::Workspace(ws) => match ws.audit_adv_filter.to_query_dto(ws.audit_filter) {
                Ok(dto) => {
                    ws.audit_adv_filter.error = None;
                    dto
                }
                Err(msg) => {
                    ws.audit_adv_filter.error = Some(msg);
                    ws.audit_adv_filter.panel_open = true;
                    return Task::none();
                }
            },
            _ => return Task::none(),
        };
        let default_name = format!(
            "audit-logs-{}.{fmt}",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        Task::perform(
            async move {
                let picked = tokio::task::spawn_blocking(move || {
                    rfd::FileDialog::new()
                        .set_title("Экспорт журнала аудита")
                        .set_file_name(&default_name)
                        .add_filter(if fmt == "json" { "JSON" } else { "CSV" }, &[fmt])
                        .save_file()
                })
                .await
                .map_err(|e| e.to_string())?;
                let Some(path) = picked else {
                    return Ok(None);
                };
                let bytes = auth
                    .export_audit_logs_filtered(fmt, &query_dto)
                    .await
                    .map_err(|e| e.to_string())?;
                tokio::fs::write(&path, bytes)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(Some(path))
            },
            Action::AuditLogsExported,
        )
    }

    pub(crate) fn load_audit_logs_task(&mut self, before_id: Option<i64>) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let query_dto = match &mut self.screen {
            Screen::Workspace(ws) => match ws.audit_adv_filter.to_query_dto(ws.audit_filter) {
                Ok(dto) => {
                    ws.audit_adv_filter.error = None;
                    ws.audit_loading = true;
                    ws.audit_error = None;
                    dto
                }
                Err(msg) => {
                    ws.audit_loading = false;
                    ws.audit_adv_filter.error = Some(msg);
                    ws.audit_adv_filter.panel_open = true;
                    return Task::none();
                }
            },
            _ => return Task::none(),
        };
        let append = before_id.is_some();
        Task::perform(
            async move {
                let res = auth
                    .list_audit_logs_filtered(&query_dto, before_id, 50)
                    .await
                    .map_err(|e| e.to_string());
                Action::AuditLogsLoaded {
                    append,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn save_theme_task(&mut self, theme: UiTheme) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let payload = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            ws.settings.theme = theme;
            ws.settings.clone()
        };
        let toast = self.show_toast(format!(
            "Тема изменена: {}",
            format::format_theme_label(theme)
        ));
        let req = Task::perform(
            async move {
                auth.update_settings(&payload)
                    .await
                    .map_err(|e| e.to_string())
            },
            Action::SettingsLoaded,
        );
        Task::batch([req, toast])
    }

    pub(crate) fn save_notifications_task(&mut self, enabled: bool) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        ws.settings.notifications_enabled = enabled;
        let payload = ws.settings.clone();
        Task::perform(
            async move {
                auth.update_settings(&payload)
                    .await
                    .map_err(|e| e.to_string())
            },
            Action::SettingsLoaded,
        )
    }

    pub(crate) fn clear_cache_task(&self) -> Task<Action> {
        let Some(cache) = self.cache.clone() else {
            return Task::none();
        };
        Task::perform(
            async move { cache.clear_cache_tables().await.map_err(|e| e.to_string()) },
            Action::CacheCleared,
        )
    }

    pub(crate) fn set_status_task(&self, status: UserStatusType) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.set_status(status, None)
                    .await
                    .map_err(|e| e.to_string())
            },
            |res| Action::StatusUpdated(Box::new(res)),
        )
    }

    pub(crate) fn save_profile_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let opt = |s: &str| {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_owned())
        };
        let surname = opt(&ws.profile_surname);
        let name = opt(&ws.profile_name);
        let midname = opt(&ws.profile_midname);
        Task::perform(
            async move {
                auth.update_profile(surname, name, midname)
                    .await
                    .map_err(|e| e.to_string())
            },
            |res| Action::ProfileSaved(Box::new(res)),
        )
    }

    pub(crate) fn on_self_user_updated(
        &mut self,
        res: Result<UserSummaryDto, String>,
        ok_note: &str,
    ) -> Task<Action> {
        if let Screen::Workspace(ws) = &mut self.screen {
            match res {
                Ok(u) => {
                    ws.users.insert(u.id, u.clone());
                    ws.real_roles = u.roles;
                    ws.user = u;
                    if let Some(ov) = ws.debug_roles_override {
                        ws.user.roles = ov;
                    }
                    ws.profile_edit = ProfileEditSection::None;
                    ws.status_note = Some(ok_note.to_owned());
                }
                Err(err) => ws.status_note = Some(err),
            }
        }
        Task::none()
    }

    pub(crate) fn handle_file_dropped(&mut self, path: PathBuf) -> Task<Action> {
        let (section, selected_chat) = match &mut self.screen {
            Screen::Workspace(ws) => {
                ws.drag_file_hover = false;
                (ws.section, ws.selected_chat_id)
            }
            _ => return Task::none(),
        };
        match section {
            NavSection::Profile => self.upload_avatar_from_path(path),
            NavSection::Chats | NavSection::Contacts => {
                if selected_chat.is_some() {
                    self.upload_path_task(path)
                } else {
                    self.show_toast("Сначала выберите чат, чтобы прикрепить файл".to_owned())
                }
            }
            _ => self.show_toast(
                "Откройте чат (для вложения) или Профиль (для смены аватара)".to_owned(),
            ),
        }
    }

    pub(crate) fn upload_avatar_from_path(&mut self, path: PathBuf) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("avatar.png")
            .to_owned();
        if !format::is_image_filename(&file_name) {
            return self.show_toast(
                "Для аватара поддерживаются только изображения (PNG, JPG, WebP, GIF, BMP)"
                    .to_owned(),
            );
        }
        if let Screen::Workspace(ws) = &mut self.screen {
            ws.status_note = Some("Загрузка аватара…".to_owned());
        }
        Task::perform(
            async move {
                let bytes = tokio::fs::read(&path)
                    .await
                    .map_err(|e| format!("Не удалось прочитать файл: {e}"))?;
                auth.upload_avatar(file_name, bytes)
                    .await
                    .map(|r| r.avatar_url)
                    .map_err(|e| e.to_string())
            },
            Action::AvatarChanged,
        )
    }

    pub(crate) fn delete_avatar_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.delete_avatar()
                    .await
                    .map(|()| None)
                    .map_err(|e| e.to_string())
            },
            Action::AvatarChanged,
        )
    }

    pub(crate) fn on_avatar_changed(
        &mut self,
        res: Result<Option<String>, String>,
    ) -> Task<Action> {
        let my_id = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            match res {
                Ok(url) => {
                    ws.user.avatar_url.clone_from(&url);
                    if let Some(u) = ws.users.get_mut(&ws.user.id) {
                        u.avatar_url.clone_from(&url);
                    }
                    ws.profile_edit = ProfileEditSection::None;
                    if url.is_none() {
                        ws.avatar_handles.remove(&ws.user.id);
                        ws.status_note = Some("Аватар удалён".to_owned());
                        return Task::none();
                    }
                    ws.status_note = Some("Аватар обновлён".to_owned());
                    ws.user.id
                }
                Err(err) => {
                    ws.status_note = Some(err);
                    return Task::none();
                }
            }
        };
        self.fetch_avatar_task(my_id)
    }

    pub(crate) fn submit_add_employee_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let ActiveModal::AddEmployee(draft) = &ws.modal else {
            return Task::none();
        };
        let opt = |s: &str| {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_owned())
        };
        let req = AdminCreateUserRequest {
            username: draft.username.trim().to_owned(),
            password: draft.password.clone(),
            surname: opt(&draft.surname),
            name: opt(&draft.name),
            midname: opt(&draft.midname),
            department_id: draft.department_id,
            is_admin: false,
        };
        Task::perform(
            async move {
                let res = auth
                    .admin_create_user(&req)
                    .await
                    .map_err(|e| e.to_string());
                Action::AdminUserUpdated(Box::new(res))
            },
            |m| m,
        )
    }

    pub(crate) fn submit_edit_employee_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let ActiveModal::EditEmployee(draft) = &ws.modal else {
            return Task::none();
        };
        let opt = |s: &str| {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_owned())
        };
        let uid = draft.user_id;
        let req = AdminUpdateUserRequest {
            surname: opt(&draft.surname),
            name: opt(&draft.name),
            midname: opt(&draft.midname),
            department_id: Some(draft.department_id),
        };
        Task::perform(
            async move {
                let res = auth
                    .admin_update_user(uid, &req)
                    .await
                    .map_err(|e| e.to_string());
                Action::AdminUserUpdated(Box::new(res))
            },
            |m| m,
        )
    }

    pub(crate) fn admin_toggle_ban_task(&self, user_id: UserId, banned: bool) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth
                    .admin_set_banned(user_id, banned)
                    .await
                    .map_err(|e| e.to_string());
                Action::AdminUserUpdated(Box::new(res))
            },
            |m| m,
        )
    }

    pub(crate) fn submit_reset_password_task(&self, user_id: UserId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let ActiveModal::ResetPassword { new_password, .. } = &ws.modal else {
            return Task::none();
        };
        let pw = new_password.clone();
        Task::perform(
            async move {
                auth.admin_reset_password(user_id, pw)
                    .await
                    .map_err(|e| e.to_string())
            },
            Action::AdminPasswordReset,
        )
    }

    pub(crate) fn submit_create_dept_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let ActiveModal::CreateDepartment(draft) = &ws.modal else {
            return Task::none();
        };
        let name = draft.name.trim().to_owned();
        if name.is_empty() {
            return Task::none();
        }
        let parent_department_id = draft.parent_department_id;
        let head_id = draft.head_id;
        Task::perform(
            async move {
                auth.create_department(&CreateDepartmentRequest {
                    name,
                    parent_department_id,
                    head_id,
                })
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
            },
            Action::AdminDeptActionDone,
        )
    }

    pub(crate) fn submit_edit_dept_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let ActiveModal::EditDepartment {
            dept_id,
            name,
            parent_department_id,
            head_id,
        } = &ws.modal
        else {
            return Task::none();
        };
        let trimmed = name.trim().to_owned();
        if trimmed.is_empty() {
            return Task::none();
        }
        let did = *dept_id;
        let parent = *parent_department_id;
        let head = *head_id;
        Task::perform(
            async move {
                auth.update_department(
                    did,
                    &UpdateDepartmentRequest {
                        name: Some(trimmed),
                        parent_department_id: Some(parent),
                        head_id: Some(head),
                    },
                )
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
            },
            Action::AdminDeptActionDone,
        )
    }

    pub(crate) fn execute_danger_confirm(&mut self) -> Task<Action> {
        let (op, my_id) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let ActiveModal::ConfirmDanger {
                operation,
                expected,
                confirm_input,
                ..
            } = &ws.modal
            else {
                return Task::none();
            };
            if confirm_input.trim() != expected.trim() {
                return Task::none();
            }
            let op = operation.clone();
            let my_id = ws.user.id;
            ws.modal = ActiveModal::None;
            (op, my_id)
        };

        match op {
            DangerOperation::DeleteGroup(chat_id) => self.delete_group_task(chat_id),
            DangerOperation::DeleteDepartment(did) => self.delete_dept_task(did),
            DangerOperation::RemoveDeptMember { dept_id, user_id } => {
                self.remove_dept_member_task(dept_id, user_id)
            }
            DangerOperation::BanUser { user_id } => self.admin_toggle_ban_task(user_id, true),
            DangerOperation::LeaveGroup(chat_id) => self.remove_chat_member_task(chat_id, my_id),
            DangerOperation::ClearCache => self.clear_cache_task(),
        }
    }

    pub(crate) fn assign_dept_members_task(
        &self,
        dept_id: DepartmentId,
        user_ids: Vec<UserId>,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                for uid in user_ids {
                    auth.assign_department_member(dept_id, uid)
                        .await
                        .map_err(|e| e.to_string())?;
                }
                Ok(())
            },
            Action::DeptMembersUpdated,
        )
    }

    pub(crate) fn remove_dept_member_task(
        &self,
        dept_id: DepartmentId,
        user_id: UserId,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.remove_department_member(dept_id, user_id)
                    .await
                    .map_err(|e| e.to_string())
            },
            Action::DeptMembersUpdated,
        )
    }

    pub(crate) fn delete_dept_task(&self, dept_id: DepartmentId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.delete_department(dept_id)
                    .await
                    .map_err(|e| e.to_string())
            },
            Action::AdminDeptActionDone,
        )
    }
}
