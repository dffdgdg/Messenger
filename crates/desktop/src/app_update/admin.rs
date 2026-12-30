//! Department, employee, admin, audit log, profile, and settings transitions.

use std::collections::BTreeSet;

use iced::Task;

use crate::MessengerApp;
use crate::actions::Action;
use crate::helpers::{pick_avatar_file_task, save_accent_pref};
use crate::types::{
    ActiveModal, AddEmployeeDraft, AdminSection, ColorPickerDraft, CreateDeptDraft,
    DangerOperation, EditEmployeeDraft, EmployeeField, NavSection, PasswordField, PickerState,
    PickerTarget, ProfileEditSection, Screen,
};
use crate::{format, style};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "domain action dispatcher for admin, departments, audit, profile, and settings"
    )]
    pub(super) fn try_update_admin(&mut self, action: Action) -> super::Dispatch {
        let task = match action {
            Action::ToggleDeptExpanded(did) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && !ws.collapsed_depts.remove(&did)
                {
                    ws.collapsed_depts.insert(did);
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::OpenAddDeptMemberModal(dept_id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.picker = Some(PickerState {
                        target: PickerTarget::AddDeptMembers { dept_id },
                        title: "Добавить сотрудников в отдел".to_owned(),
                        multi: true,
                        search: String::new(),
                        selected: BTreeSet::new(),
                    });
                }
                Task::none()
            }
            Action::RemoveDeptMember { dept_id, user_id } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(user) = ws.users.get(&user_id)
                {
                    let dept_name = ws
                        .departments
                        .iter()
                        .find(|d| d.id == dept_id)
                        .map_or_else(|| "отдела".to_owned(), |d| d.name.clone());
                    let display = format::format_display_name(user);
                    ws.modal = ActiveModal::ConfirmDanger {
                        operation: DangerOperation::RemoveDeptMember { dept_id, user_id },
                        title: "Удаление сотрудника из отдела".to_owned(),
                        description: format!(
                            "Убрать «{display}» (@{}) из отдела «{dept_name}»?",
                            user.username
                        ),
                        expected: user.username.clone(),
                        confirm_label: "Удалить".to_owned(),
                        confirm_input: String::new(),
                    };
                }
                Task::none()
            }
            Action::DeptMembersUpdated(res) => match res {
                Ok(()) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.modal = ActiveModal::None;
                        ws.picker = None;
                    }
                    let toast = self.show_toast("Состав отдела обновлён".to_owned());
                    Task::batch([self.load_users_task(), self.load_departments_task(), toast])
                }
                Err(err) => self.show_toast(err),
            },
            Action::OpenEditDeptModal(dept_id) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(d) = ws.departments.iter().find(|d| d.id == dept_id)
                {
                    ws.modal = ActiveModal::EditDepartment {
                        dept_id,
                        name: d.name.clone(),
                        parent_department_id: d.parent_department_id,
                        head_id: d.head_id,
                    };
                }
                Task::none()
            }
            Action::EditDeptNameChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::EditDepartment { name, .. } = &mut ws.modal
                {
                    *name = v;
                }
                Task::none()
            }
            Action::SubmitEditDept => self.submit_edit_dept_task(),
            Action::ToggleAddEmployeePasswordVisible => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::AddEmployee(d) = &mut ws.modal
                {
                    d.show_password = !d.show_password;
                }
                Task::none()
            }
            Action::ToggleResetPasswordVisible => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ResetPassword { show_password, .. } = &mut ws.modal
                {
                    *show_password = !*show_password;
                }
                Task::none()
            }
            Action::OpenChangePasswordModal => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::ChangePassword(Box::default());
                }
                Task::none()
            }
            Action::ChangePasswordField { field, value } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ChangePassword(d) = &mut ws.modal
                {
                    d.error = None;
                    match field {
                        PasswordField::Current => d.current = value,
                        PasswordField::New => d.new_password = value,
                        PasswordField::Confirm => d.confirm_password = value,
                    }
                }
                Task::none()
            }
            Action::ToggleChangePasswordVisible(field) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ChangePassword(d) = &mut ws.modal
                {
                    match field {
                        PasswordField::Current => d.show_current = !d.show_current,
                        PasswordField::New => d.show_new = !d.show_new,
                        PasswordField::Confirm => d.show_confirm = !d.show_confirm,
                    }
                }
                Task::none()
            }
            Action::SubmitChangePassword => self.submit_change_password_task(),
            Action::SelfPasswordChanged(res) => match res {
                Ok(()) => {
                    self.stop_ws();
                    self.auth = None;
                    self.cache = None;
                    self.is_busy = false;
                    self.password.clear();
                    self.error_banner = None;
                    self.login_notice =
                        Some("Пароль успешно изменён. Войдите с новым паролем.".to_owned());
                    self.screen = Screen::Login;
                    Task::none()
                }
                Err(err) => {
                    if let Screen::Workspace(ws) = &mut self.screen
                        && let ActiveModal::ChangePassword(d) = &mut ws.modal
                    {
                        d.submitting = false;
                        d.error = Some(err);
                    }
                    Task::none()
                }
            },
            Action::OpenPicker(target) => {
                self.open_picker(target);
                Task::none()
            }
            Action::PickerSearchChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(p) = &mut ws.picker
                {
                    p.search = v;
                }
                Task::none()
            }
            Action::PickerToggleItem(id) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(p) = &mut ws.picker
                {
                    if p.multi {
                        if !p.selected.remove(&id) {
                            p.selected.insert(id);
                        }
                    } else {
                        p.selected.clear();
                        p.selected.insert(id);
                    }
                }
                Task::none()
            }
            Action::PickerConfirm => self.confirm_picker(),
            Action::PickerClose => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.picker = None;
                }
                Task::none()
            }
            Action::SubmitLogin => self.submit_login(),
            Action::RestoreFinished(res) => self.on_restore_finished(*res),
            Action::LoginFinished(res) => self.on_login_finished(*res),
            Action::Navigate(target) => self.navigate_to(target),
            Action::NavBack => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.nav_index > 0
                {
                    ws.nav_index -= 1;
                    ws.section = ws.nav_history[ws.nav_index];
                }
                Task::none()
            }
            Action::NavForward => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.nav_index + 1 < ws.nav_history.len()
                {
                    ws.nav_index += 1;
                    ws.section = ws.nav_history[ws.nav_index];
                }
                Task::none()
            }
            Action::SwitchAdminSection(sec) => {
                let need_audit = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.admin_section = sec;
                    sec == AdminSection::AuditLog
                } else {
                    false
                };
                self.save_ui_state_now();
                let mut tasks = vec![self.load_users_task(), self.load_departments_task()];
                if need_audit {
                    tasks.push(self.load_audit_logs_task(None));
                }
                Task::batch(tasks)
            }
            Action::SetAuditFilter(filter) => {
                let mut toast_msg = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_filter = filter;
                    if ws.audit_adv_filter.action.as_deref().is_some_and(|code| {
                        !crate::types::audit_action_matches_category(code, filter)
                    }) {
                        ws.audit_adv_filter.action = None;
                        toast_msg = Some(
                            "Фильтр «Действие» сброшен: не относится к выбранной категории"
                                .to_owned(),
                        );
                    }
                }
                match toast_msg {
                    Some(msg) => {
                        Task::batch([self.show_toast(msg), self.load_audit_logs_task(None)])
                    }
                    None => self.load_audit_logs_task(None),
                }
            }
            Action::ToggleAuditFiltersPanel => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_adv_filter.panel_open = !ws.audit_adv_filter.panel_open;
                }
                Task::none()
            }
            Action::AuditFilterQueryChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_adv_filter.query = v;
                    ws.audit_adv_filter.error = None;
                }
                Task::none()
            }
            Action::AuditFilterTargetIdChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_adv_filter.target_id_input = v
                        .chars()
                        .filter(|c| c.is_ascii_digit() || *c == '#')
                        .take(18)
                        .collect();
                    ws.audit_adv_filter.error = None;
                }
                Task::none()
            }
            Action::AuditFilterDateFromChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_adv_filter.date_from_input = v;
                    ws.audit_adv_filter.error = None;
                }
                Task::none()
            }
            Action::AuditFilterDateToChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_adv_filter.date_to_input = v;
                    ws.audit_adv_filter.error = None;
                }
                Task::none()
            }
            Action::AuditFilterPresetDays(days_opt) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match days_opt {
                        None => {
                            ws.audit_adv_filter.date_from_input.clear();
                            ws.audit_adv_filter.date_to_input.clear();
                        }
                        Some(days) => {
                            let today = chrono::Local::now().date_naive();
                            let from = today - chrono::Duration::days(i64::from(days));
                            ws.audit_adv_filter.date_from_input =
                                crate::view_pages::kanban::format_due_date_ru(from);
                            ws.audit_adv_filter.date_to_input =
                                crate::view_pages::kanban::format_due_date_ru(today);
                        }
                    }
                    ws.audit_adv_filter.error = None;
                }
                self.load_audit_logs_task(None)
            }
            Action::AuditFilterApply | Action::RefreshAuditLogs => self.load_audit_logs_task(None),
            Action::AuditFilterReset => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_filter = crate::AuditLogFilter::All;
                    ws.audit_adv_filter.reset();
                }
                self.load_audit_logs_task(None)
            }
            Action::AuditFilterRemove(field) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match field {
                        crate::types::AuditFilterField::Action => {
                            ws.audit_adv_filter.action = None;
                        }
                        crate::types::AuditFilterField::Actor => {
                            ws.audit_adv_filter.actor_id = None;
                        }
                        crate::types::AuditFilterField::Department => {
                            ws.audit_adv_filter.department_id = None;
                        }
                        crate::types::AuditFilterField::TargetId => {
                            ws.audit_adv_filter.target_id_input.clear();
                        }
                        crate::types::AuditFilterField::DateFrom => {
                            ws.audit_adv_filter.date_from_input.clear();
                        }
                        crate::types::AuditFilterField::DateTo => {
                            ws.audit_adv_filter.date_to_input.clear();
                        }
                        crate::types::AuditFilterField::Query => {
                            ws.audit_adv_filter.query.clear();
                        }
                    }
                    ws.audit_adv_filter.error = None;
                }
                self.load_audit_logs_task(None)
            }
            Action::AuditFilterSelectEvent(act) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    if ws.audit_filter != crate::AuditLogFilter::All
                        && !crate::types::audit_action_matches_category(&act, ws.audit_filter)
                    {
                        ws.audit_filter = crate::types::category_for_audit_action(&act)
                            .unwrap_or(crate::AuditLogFilter::All);
                    }
                    ws.audit_adv_filter.action = Some(act);
                }
                self.load_audit_logs_task(None)
            }
            Action::AuditFilterSelectDepartment(did) => {
                let mut toast_msg = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_adv_filter.department_id = Some(did);
                    if let Some(uid) = ws.audit_adv_filter.actor_id
                        && let Some(dept) = ws.departments.iter().find(|d| d.id == did)
                        && let Some(user) = ws.users.get(&uid)
                        && !crate::types::audit_user_matches_department(user, dept)
                    {
                        ws.audit_adv_filter.actor_id = None;
                        toast_msg = Some(
                            "Фильтр «Сотрудник» сброшен: не относится к выбранному отделу"
                                .to_owned(),
                        );
                    }
                    ws.audit_adv_filter.error = None;
                }
                match toast_msg {
                    Some(msg) => {
                        Task::batch([self.show_toast(msg), self.load_audit_logs_task(None)])
                    }
                    None => self.load_audit_logs_task(None),
                }
            }
            Action::AuditOpenTarget {
                target_type,
                target_id,
                department_id,
            } => self.open_audit_target(&target_type, target_id, department_id),
            Action::AuditPresetNameChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_preset_name_input = v.chars().take(48).collect();
                }
                Task::none()
            }
            Action::AuditPresetSave => {
                let toast = if let Screen::Workspace(ws) = &mut self.screen {
                    let name = ws.audit_preset_name_input.trim().to_owned();
                    if name.is_empty() {
                        Some("Введите название пресета".to_owned())
                    } else if ws.audit_filter == crate::AuditLogFilter::All
                        && ws.audit_adv_filter.active_count() == 0
                    {
                        Some("Сначала задайте хотя бы один фильтр".to_owned())
                    } else if ws.audit_presets.len() >= crate::ui_state::MAX_AUDIT_PRESETS {
                        Some(format!(
                            "Достигнут лимит пресетов ({})",
                            crate::ui_state::MAX_AUDIT_PRESETS
                        ))
                    } else {
                        let next_id = ws
                            .audit_presets
                            .iter()
                            .map(|p| p.id)
                            .max()
                            .unwrap_or(0)
                            .saturating_add(1);
                        let af = &ws.audit_adv_filter;
                        ws.audit_presets
                            .push(crate::ui_state::PersistedAuditPreset {
                                id: next_id,
                                name: name.clone(),
                                category: ws.audit_filter.to_str().to_owned(),
                                action: af.action.clone(),
                                actor_id: af.actor_id.map(messenger_protocol::ids::UserId::get),
                                department_id: af
                                    .department_id
                                    .map(messenger_protocol::ids::DepartmentId::get),
                                target_id_input: af.target_id_input.trim().to_owned(),
                                date_from_input: af.date_from_input.trim().to_owned(),
                                date_to_input: af.date_to_input.trim().to_owned(),
                                query: af.query.trim().to_owned(),
                            });
                        ws.audit_preset_name_input.clear();
                        ws.ui_state_dirty = true;
                        Some(format!("Пресет «{name}» сохранён"))
                    }
                } else {
                    None
                };
                self.save_ui_state_now();
                toast.map_or_else(Task::none, |m| self.show_toast(m))
            }
            Action::AuditPresetApply(preset_id) => {
                let mut found = None;
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(p) = ws.audit_presets.iter().find(|p| p.id == preset_id).cloned()
                {
                    ws.audit_filter = crate::AuditLogFilter::from_str_lossy(&p.category);
                    ws.audit_adv_filter.action = p.action;
                    ws.audit_adv_filter.actor_id = p.actor_id.map(messenger_protocol::ids::UserId);
                    ws.audit_adv_filter.department_id =
                        p.department_id.map(messenger_protocol::ids::DepartmentId);
                    ws.audit_adv_filter.target_id_input = p.target_id_input;
                    ws.audit_adv_filter.date_from_input = p.date_from_input;
                    ws.audit_adv_filter.date_to_input = p.date_to_input;
                    ws.audit_adv_filter.query = p.query;
                    ws.audit_adv_filter.error = None;
                    found = Some(p.name);
                }
                match found {
                    Some(name) => Task::batch([
                        self.show_toast(format!("Применён пресет «{name}»")),
                        self.load_audit_logs_task(None),
                    ]),
                    None => Task::none(),
                }
            }
            Action::AuditPresetDelete(preset_id) => {
                let mut removed = false;
                if let Screen::Workspace(ws) = &mut self.screen {
                    let before = ws.audit_presets.len();
                    ws.audit_presets.retain(|p| p.id != preset_id);
                    removed = ws.audit_presets.len() != before;
                }
                if removed {
                    self.save_ui_state_now();
                }
                Task::none()
            }
            Action::LoadMoreAuditLogs => {
                let before_id = if let Screen::Workspace(ws) = &mut self.screen
                    && !ws.audit_loading
                    && ws.audit_has_more
                {
                    ws.audit_next_before_id
                } else {
                    return super::Dispatch::Handled(Task::none());
                };
                self.load_audit_logs_task(before_id)
            }
            Action::ExportAuditLogs(fmt) => self.export_audit_logs_task(fmt),
            Action::AuditLogsExported(res) => match res {
                Ok(Some(path)) => {
                    let name = path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("audit-logs");
                    self.show_toast(format!("Журнал экспортирован: {name}"))
                }
                Ok(None) => Task::none(),
                Err(err) => self.show_toast(format!("Ошибка экспорта: {err}")),
            },
            Action::AuditLogsLoaded { append, result } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audit_loading = false;
                    match result {
                        Ok(page) => {
                            ws.audit_error = None;
                            ws.audit_has_more = page.has_more;
                            ws.audit_next_before_id = page.next_before_id;
                            if append {
                                ws.audit_logs.extend(page.items);
                            } else {
                                ws.audit_logs = page.items;
                            }
                        }
                        Err(err) => ws.audit_error = Some(err),
                    }
                }
                Task::none()
            }
            Action::RefreshAll => Task::batch([
                self.refresh_chats_task(),
                self.load_users_task(),
                self.load_departments_task(),
            ]),
            Action::ChatsLoaded(res) => self.on_chats_loaded(res),
            Action::UsersLoaded(res) => self.on_users_loaded(res),
            Action::DepartmentsLoaded(res) => {
                let mut load_did = None;
                if let (Screen::Workspace(ws), Ok(list)) = (&mut self.screen, res) {
                    ws.departments = list;
                    if ws.section == NavSection::Department {
                        load_did = Some(());
                    }
                }
                if load_did.is_some()
                    && let Some(did) = self.active_dept_id()
                {
                    let loaded = matches!(&self.screen, Screen::Workspace(ws) if ws.kanban_loaded_depts.contains(&did));
                    if !loaded {
                        return super::Dispatch::Handled(self.load_kanban_cards_task(did));
                    }
                }
                Task::none()
            }
            Action::SetTheme(theme) => self.save_theme_task(theme),
            Action::ToggleNotifications(enabled) => self.save_notifications_task(enabled),
            Action::ClearCache => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::ConfirmDanger {
                        operation: DangerOperation::ClearCache,
                        title: "Очистка локального кэша".to_owned(),
                        description: "Все локально сохранённые сообщения и черновики будут удалены с этого устройства.".to_owned(),
                        expected: "ОЧИСТИТЬ".to_owned(),
                        confirm_label: "Очистить".to_owned(),
                        confirm_input: String::new(),
                    };
                }
                Task::none()
            }
            Action::CacheCleared(res) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match res {
                        Ok(()) => {
                            ws.messages.clear();
                            ws.refresh_feed_offsets();
                            ws.status_note = Some("Локальный кэш очищен".to_owned());
                        }
                        Err(err) => ws.status_note = Some(err),
                    }
                }
                Task::none()
            }
            Action::ToggleProfileEdit(sec) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.profile_edit = if ws.profile_edit == sec {
                        ProfileEditSection::None
                    } else {
                        sec
                    };
                }
                Task::none()
            }
            Action::SetStatus(status) => self.set_status_task(status),
            Action::StatusUpdated(res) => self.on_self_user_updated(*res, "Статус обновлён"),
            Action::ProfileSurnameChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.profile_surname = v;
                }
                Task::none()
            }
            Action::ProfileNameChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.profile_name = v;
                }
                Task::none()
            }
            Action::ProfileMidnameChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.profile_midname = v;
                }
                Task::none()
            }
            Action::SaveProfile => self.save_profile_task(),
            Action::ProfileSaved(res) => self.on_self_user_updated(*res, "Профиль сохранён"),
            Action::PickAvatarFile => pick_avatar_file_task(),
            Action::AvatarFilePicked(opt) => {
                opt.map_or_else(Task::none, |path| self.upload_avatar_from_path(path))
            }
            Action::DeleteAvatar => self.delete_avatar_task(),
            Action::AvatarChanged(res) => self.on_avatar_changed(res),
            Action::AdminSearchChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.admin_search_query = v;
                }
                Task::none()
            }
            Action::OpenAddEmployeeModal => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::AddEmployee(AddEmployeeDraft::default());
                }
                Task::none()
            }
            Action::AddEmployeeField { field, value } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::AddEmployee(draft) = &mut ws.modal
                {
                    match field {
                        EmployeeField::Username => draft.username = value,
                        EmployeeField::Password => draft.password = value,
                        EmployeeField::Surname => draft.surname = value,
                        EmployeeField::Name => draft.name = value,
                        EmployeeField::Midname => draft.midname = value,
                    }
                }
                Task::none()
            }
            Action::SubmitAddEmployee => self.submit_add_employee_task(),
            Action::OpenEditEmployeeModal(uid) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(u) = ws.users.get(&uid)
                {
                    ws.modal = ActiveModal::EditEmployee(EditEmployeeDraft {
                        user_id: u.id,
                        username: u.username.clone(),
                        surname: u.surname.clone().unwrap_or_default(),
                        name: u.name.clone().unwrap_or_default(),
                        midname: u.midname.clone().unwrap_or_default(),
                        department_id: u.department_id,
                    });
                }
                Task::none()
            }
            Action::EditEmployeeField { field, value } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::EditEmployee(draft) = &mut ws.modal
                {
                    match field {
                        EmployeeField::Surname => draft.surname = value,
                        EmployeeField::Name => draft.name = value,
                        EmployeeField::Midname => draft.midname = value,
                        EmployeeField::Username | EmployeeField::Password => {}
                    }
                }
                Task::none()
            }
            Action::SubmitEditEmployee => self.submit_edit_employee_task(),
            Action::AdminUserUpdated(res) => match *res {
                Ok(u) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        if u.id == ws.user.id {
                            ws.real_roles = u.roles;
                            ws.user = u.clone();
                            if let Some(ov) = ws.debug_roles_override {
                                ws.user.roles = ov;
                            }
                        }
                        ws.users.insert(u.id, u);
                        ws.modal = ActiveModal::None;
                        ws.picker = None;
                        ws.status_note = Some("Учётная запись обновлена".to_owned());
                    }
                    self.load_departments_task()
                }
                Err(err) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.status_note = Some(err);
                    }
                    Task::none()
                }
            },
            Action::SetAccentRgb(rgb) => {
                self.accent_rgb = rgb;
                save_accent_pref(self.profile_suffix.as_deref(), rgb);
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.accent_rgb = rgb;
                }
                Task::none()
            }
            Action::OpenColorPickerModal => {
                let rgb = self.accent_rgb;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::ColorPicker(ColorPickerDraft::from_rgb(rgb));
                }
                Task::none()
            }
            Action::ColorPickerHsChanged(h, s) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ColorPicker(draft) = &mut ws.modal
                {
                    draft.hue = h;
                    draft.sat = s;
                    draft.hex = style::format_hex(draft.current_rgb());
                }
                Task::none()
            }
            Action::ColorPickerLightnessChanged(l) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ColorPicker(draft) = &mut ws.modal
                {
                    draft.lightness = l;
                    draft.hex = style::format_hex(draft.current_rgb());
                }
                Task::none()
            }
            Action::ColorPickerHexChanged(raw) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ColorPicker(draft) = &mut ws.modal
                {
                    if let Some(rgb) = style::parse_hex(&raw) {
                        let (h, s, l) = style::rgb_to_hsl(rgb);
                        draft.hue = h;
                        draft.sat = s;
                        draft.lightness = l;
                    }
                    draft.hex = raw.trim_start_matches('#').chars().take(6).collect();
                }
                Task::none()
            }
            Action::SaveColorPicker => {
                let next_rgb = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let picked = match &ws.modal {
                            ActiveModal::ColorPicker(draft) => Some(draft.current_rgb()),
                            _ => None,
                        };
                        if let Some(rgb) = picked {
                            ws.accent_rgb = rgb;
                            ws.modal = ActiveModal::None;
                        }
                        picked
                    }
                    _ => None,
                };
                if let Some(rgb) = next_rgb {
                    self.accent_rgb = rgb;
                    save_accent_pref(self.profile_suffix.as_deref(), rgb);
                }
                Task::none()
            }
            Action::AdminToggleBan { user_id, banned } => {
                if banned {
                    if let Screen::Workspace(ws) = &mut self.screen
                        && let Some(user) = ws.users.get(&user_id)
                    {
                        let display = format::format_display_name(user);
                        ws.modal = ActiveModal::ConfirmDanger {
                            operation: DangerOperation::BanUser { user_id },
                            title: "Блокировка сотрудника".to_owned(),
                            description: format!(
                                "Пользователь «{display}» (@{}) потеряет доступ к мессенджеру.",
                                user.username
                            ),
                            expected: user.username.clone(),
                            confirm_label: "Заблокировать".to_owned(),
                            confirm_input: String::new(),
                        };
                    }
                    Task::none()
                } else {
                    self.admin_toggle_ban_task(user_id, false)
                }
            }
            Action::OpenResetPasswordModal { user_id, label } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::ResetPassword {
                        user_id,
                        label,
                        new_password: String::new(),
                        show_password: false,
                    };
                }
                Task::none()
            }
            Action::ResetPasswordInputChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::ResetPassword { new_password, .. } = &mut ws.modal
                {
                    *new_password = v;
                }
                Task::none()
            }
            Action::SubmitResetPassword(uid) => self.submit_reset_password_task(uid),
            Action::AdminPasswordReset(res) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match res {
                        Ok(()) => {
                            ws.modal = ActiveModal::None;
                            ws.status_note = Some("Пароль сброшен".to_owned());
                        }
                        Err(err) => ws.status_note = Some(err),
                    }
                }
                Task::none()
            }
            Action::OpenCreateDeptModal => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::CreateDepartment(CreateDeptDraft::default());
                }
                Task::none()
            }
            Action::CreateDeptNameChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::CreateDepartment(d) = &mut ws.modal
                {
                    d.name = v;
                }
                Task::none()
            }
            Action::SubmitCreateDept => self.submit_create_dept_task(),
            Action::AdminDeleteDepartment(did) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(dept) = ws.departments.iter().find(|d| d.id == did)
                {
                    let name = dept.name.clone();
                    ws.modal = ActiveModal::ConfirmDanger {
                        operation: DangerOperation::DeleteDepartment(did),
                        title: "Удаление отдела".to_owned(),
                        description: format!(
                            "Вы уверены, что хотите удалить отдел «{name}»? Это действие нельзя отменить."
                        ),
                        expected: name,
                        confirm_label: "Удалить отдел".to_owned(),
                        confirm_input: String::new(),
                    };
                }
                Task::none()
            }
            Action::AdminDeptActionDone(res) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match res {
                        Ok(()) => {
                            ws.modal = ActiveModal::None;
                            ws.status_note = Some("Отделы обновлены".to_owned());
                        }
                        Err(err) => ws.status_note = Some(err),
                    }
                }
                self.load_departments_task()
            }
            other => return super::Dispatch::Pass(other),
        };
        super::Dispatch::Handled(task)
    }

    fn open_audit_target(
        &mut self,
        target_type: &str,
        target_id: i64,
        department_id: Option<messenger_protocol::ids::DepartmentId>,
    ) -> Task<Action> {
        let mut toast_msg = None;
        let mut load_kanban_for = None;
        let mut reload_audit = false;
        if let Screen::Workspace(ws) = &mut self.screen {
            match target_type {
                "user" => {
                    let uid = messenger_protocol::ids::UserId(target_id);
                    if ws.users.contains_key(&uid) {
                        ws.modal = ActiveModal::UserProfile(uid);
                    } else {
                        ws.audit_filter = crate::AuditLogFilter::Users;
                        ws.audit_adv_filter.target_id_input = target_id.to_string();
                        ws.audit_adv_filter.error = None;
                        toast_msg = Some(format!(
                            "Сотрудник #{target_id} не найден — показаны его записи"
                        ));
                        reload_audit = true;
                    }
                }
                "department" => {
                    let did = messenger_protocol::ids::DepartmentId(target_id);
                    if ws.departments.iter().any(|d| d.id == did) {
                        ws.selected_dept_id = Some(did);
                        ws.dept_view_mode = crate::types::DeptViewMode::Members;
                        ws.section = NavSection::Department;
                    } else {
                        ws.audit_filter = crate::AuditLogFilter::Departments;
                        ws.audit_adv_filter.department_id = Some(did);
                        ws.audit_adv_filter.target_id_input = target_id.to_string();
                        ws.audit_adv_filter.error = None;
                        toast_msg =
                            Some(format!("Отдел #{target_id} удалён — показаны его записи"));
                        reload_audit = true;
                    }
                }
                "kanban_card" => {
                    if let Some(did) = department_id
                        && ws.departments.iter().any(|d| d.id == did)
                    {
                        ws.selected_dept_id = Some(did);
                        ws.dept_view_mode = crate::types::DeptViewMode::Kanban;
                        ws.section = NavSection::Department;
                        load_kanban_for = Some(did);
                    } else {
                        ws.audit_filter = crate::AuditLogFilter::Kanban;
                        ws.audit_adv_filter.target_id_input = target_id.to_string();
                        ws.audit_adv_filter.error = None;
                        reload_audit = true;
                    }
                }
                _ => {
                    ws.audit_adv_filter.target_id_input = target_id.to_string();
                    ws.audit_adv_filter.error = None;
                    reload_audit = true;
                }
            }
        }
        let mut tasks = Vec::new();
        if let Some(msg) = toast_msg {
            tasks.push(self.show_toast(msg));
        }
        if let Some(did) = load_kanban_for {
            self.save_ui_state_now();
            tasks.push(self.load_kanban_cards_task(did));
        } else if reload_audit {
            tasks.push(self.load_audit_logs_task(None));
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }
}
