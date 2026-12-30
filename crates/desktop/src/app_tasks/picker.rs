//! Domain async task builders extracted from `app_tasks`.

use std::collections::BTreeSet;

use iced::Task;
use messenger_protocol::ids::UserId;

use crate::MessengerApp;
use crate::actions::Action;
use crate::helpers::known_chat_members;
use crate::types::{ActiveModal, PickerItemId, PickerState, PickerTarget, Screen};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "initializes Telegram-style picker overlay state for all modal targets"
    )]
    pub(crate) fn open_picker(&mut self, target: PickerTarget) {
        let Screen::Workspace(ws) = &mut self.screen else {
            return;
        };
        let (title, multi, selected) = match &target {
            PickerTarget::CreateGroupMembers => {
                let mut set = BTreeSet::new();
                if let ActiveModal::CreateGroup {
                    selected_member_ids,
                    ..
                } = &ws.modal
                {
                    for &uid in selected_member_ids {
                        set.insert(PickerItemId::User(uid));
                    }
                }
                ("Участники группы".to_owned(), true, set)
            }
            PickerTarget::AddEmployeeDepartment => {
                let mut set = BTreeSet::new();
                if let ActiveModal::AddEmployee(draft) = &ws.modal {
                    set.insert(
                        draft
                            .department_id
                            .map_or(PickerItemId::NoneOpt, PickerItemId::Dept),
                    );
                }
                ("Выбор отдела".to_owned(), false, set)
            }
            PickerTarget::EditEmployeeDepartment => {
                let mut set = BTreeSet::new();
                if let ActiveModal::EditEmployee(draft) = &ws.modal {
                    set.insert(
                        draft
                            .department_id
                            .map_or(PickerItemId::NoneOpt, PickerItemId::Dept),
                    );
                }
                ("Выбор отдела".to_owned(), false, set)
            }
            PickerTarget::CreateDeptParent => {
                let mut set = BTreeSet::new();
                if let ActiveModal::CreateDepartment(draft) = &ws.modal {
                    set.insert(
                        draft
                            .parent_department_id
                            .map_or(PickerItemId::NoneOpt, PickerItemId::Dept),
                    );
                }
                ("Родительский отдел".to_owned(), false, set)
            }
            PickerTarget::CreateDeptHead => {
                let mut set = BTreeSet::new();
                if let ActiveModal::CreateDepartment(draft) = &ws.modal {
                    set.insert(
                        draft
                            .head_id
                            .map_or(PickerItemId::NoneOpt, PickerItemId::User),
                    );
                }
                ("Руководитель отдела".to_owned(), false, set)
            }
            PickerTarget::EditDeptParent { .. } => {
                let mut set = BTreeSet::new();
                if let ActiveModal::EditDepartment {
                    parent_department_id,
                    ..
                } = &ws.modal
                {
                    set.insert(
                        parent_department_id.map_or(PickerItemId::NoneOpt, PickerItemId::Dept),
                    );
                }
                ("Родительский отдел".to_owned(), false, set)
            }
            PickerTarget::EditDeptHead => {
                let mut set = BTreeSet::new();
                if let ActiveModal::EditDepartment { head_id, .. } = &ws.modal {
                    set.insert(head_id.map_or(PickerItemId::NoneOpt, PickerItemId::User));
                }
                ("Руководитель отдела".to_owned(), false, set)
            }
            PickerTarget::AddDeptMembers { .. } => {
                ("Добавить сотрудников".to_owned(), true, BTreeSet::new())
            }
            PickerTarget::KanbanAssignee { .. } => {
                let mut set = BTreeSet::new();
                if let ActiveModal::KanbanCard(draft) = &ws.modal {
                    set.insert(
                        draft
                            .assignee_id
                            .map_or(PickerItemId::NoneOpt, PickerItemId::User),
                    );
                }
                ("Исполнитель".to_owned(), false, set)
            }
            PickerTarget::SearchSender => {
                let mut set = BTreeSet::new();
                set.insert(
                    ws.panel_search
                        .draft_filters
                        .sender_id
                        .map_or(PickerItemId::NoneOpt, PickerItemId::User),
                );
                ("От кого".to_owned(), false, set)
            }
            PickerTarget::SearchChat => {
                let mut set = BTreeSet::new();
                set.insert(
                    ws.panel_search
                        .draft_filters
                        .chat_id
                        .map_or(PickerItemId::NoneOpt, PickerItemId::Chat),
                );
                ("В чате".to_owned(), false, set)
            }
            PickerTarget::SearchDepartment => {
                let mut set = BTreeSet::new();
                set.insert(
                    ws.panel_search
                        .draft_filters
                        .department_id
                        .map_or(PickerItemId::NoneOpt, PickerItemId::Dept),
                );
                ("Отдел".to_owned(), false, set)
            }
            PickerTarget::AuditActor => {
                let mut set = BTreeSet::new();
                set.insert(
                    ws.audit_adv_filter
                        .actor_id
                        .map_or(PickerItemId::NoneOpt, PickerItemId::User),
                );
                ("Сотрудник (кто выполнил)".to_owned(), false, set)
            }
            PickerTarget::AuditDepartment => {
                let mut set = BTreeSet::new();
                set.insert(
                    ws.audit_adv_filter
                        .department_id
                        .map_or(PickerItemId::NoneOpt, PickerItemId::Dept),
                );
                ("Отдел".to_owned(), false, set)
            }
            PickerTarget::AuditAction => {
                let mut set = BTreeSet::new();
                let item = ws
                    .audit_adv_filter
                    .action
                    .as_deref()
                    .and_then(|code| {
                        crate::types::AUDIT_ACTION_OPTIONS
                            .iter()
                            .position(|opt| opt.code == code)
                    })
                    .map_or(PickerItemId::NoneOpt, PickerItemId::AuditAction);
                set.insert(item);
                ("Действие".to_owned(), false, set)
            }
        };
        ws.picker = Some(PickerState {
            target,
            title,
            multi,
            search: String::new(),
            selected,
        });
    }

    #[expect(
        clippy::too_many_lines,
        reason = "applies confirmed Telegram-style picker selection to each modal target"
    )]
    pub(crate) fn confirm_picker(&mut self) -> Task<Action> {
        let Some(picker) = (match &mut self.screen {
            Screen::Workspace(ws) => ws.picker.take(),
            _ => None,
        }) else {
            return Task::none();
        };

        match picker.target {
            PickerTarget::CreateGroupMembers => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::CreateGroup {
                        selected_member_ids,
                        ..
                    } = &mut ws.modal
                {
                    *selected_member_ids = picker
                        .selected
                        .into_iter()
                        .filter_map(|id| match id {
                            PickerItemId::User(uid) => Some(uid),
                            _ => None,
                        })
                        .collect();
                }
                Task::none()
            }
            PickerTarget::AddEmployeeDepartment => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::AddEmployee(draft) = &mut ws.modal
                {
                    draft.department_id = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::Dept(did) => Some(*did),
                        _ => None,
                    });
                }
                Task::none()
            }
            PickerTarget::EditEmployeeDepartment => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::EditEmployee(draft) = &mut ws.modal
                {
                    draft.department_id = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::Dept(did) => Some(*did),
                        _ => None,
                    });
                }
                Task::none()
            }
            PickerTarget::CreateDeptParent => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::CreateDepartment(draft) = &mut ws.modal
                {
                    draft.parent_department_id =
                        picker.selected.iter().next().and_then(|id| match id {
                            PickerItemId::Dept(did) => Some(*did),
                            _ => None,
                        });
                }
                Task::none()
            }
            PickerTarget::CreateDeptHead => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::CreateDepartment(draft) = &mut ws.modal
                {
                    draft.head_id = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::User(uid) => Some(*uid),
                        _ => None,
                    });
                }
                Task::none()
            }
            PickerTarget::EditDeptParent { .. } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::EditDepartment {
                        parent_department_id,
                        ..
                    } = &mut ws.modal
                {
                    *parent_department_id = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::Dept(did) => Some(*did),
                        _ => None,
                    });
                }
                Task::none()
            }
            PickerTarget::EditDeptHead => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::EditDepartment { head_id, .. } = &mut ws.modal
                {
                    *head_id = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::User(uid) => Some(*uid),
                        _ => None,
                    });
                }
                Task::none()
            }
            PickerTarget::AddDeptMembers { dept_id } => {
                let ids: Vec<UserId> = picker
                    .selected
                    .into_iter()
                    .filter_map(|id| match id {
                        PickerItemId::User(uid) => Some(uid),
                        _ => None,
                    })
                    .collect();
                if ids.is_empty() {
                    Task::none()
                } else {
                    self.assign_dept_members_task(dept_id, ids)
                }
            }
            PickerTarget::SearchSender => {
                let mut toast_msg = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    let new_sender = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::User(uid) => Some(*uid),
                        _ => None,
                    });
                    ws.panel_search.draft_filters.sender_id = new_sender;
                    if let (Some(sid), Some(cid)) =
                        (new_sender, ws.panel_search.draft_filters.chat_id)
                        && let Some(members) = known_chat_members(ws, cid)
                        && !members.contains(&sid)
                    {
                        ws.panel_search.draft_filters.chat_id = None;
                        toast_msg = Some(
                            "Фильтр «В чате» сброшен: пользователь не состоит в выбранном чате"
                                .to_owned(),
                        );
                    }
                }
                toast_msg.map_or_else(Task::none, |m| self.show_toast(m))
            }
            PickerTarget::SearchChat => {
                let mut toast_msg = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    let new_chat = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::Chat(cid) => Some(*cid),
                        _ => None,
                    });
                    ws.panel_search.draft_filters.chat_id = new_chat;
                    if let (Some(cid), Some(sid)) =
                        (new_chat, ws.panel_search.draft_filters.sender_id)
                        && let Some(members) = known_chat_members(ws, cid)
                        && !members.contains(&sid)
                    {
                        ws.panel_search.draft_filters.sender_id = None;
                        toast_msg = Some(
                            "Фильтр «От кого» сброшен: пользователь не состоит в выбранном чате"
                                .to_owned(),
                        );
                    }
                }
                toast_msg.map_or_else(Task::none, |m| self.show_toast(m))
            }
            PickerTarget::SearchDepartment => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.panel_search.draft_filters.department_id =
                        picker.selected.iter().next().and_then(|id| match id {
                            PickerItemId::Dept(did) => Some(*did),
                            _ => None,
                        });
                }
                Task::none()
            }
            PickerTarget::KanbanAssignee { .. } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::KanbanCard(draft) = &mut ws.modal
                {
                    draft.assignee_id = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::User(uid) => Some(*uid),
                        _ => None,
                    });
                }
                Task::none()
            }
            PickerTarget::AuditActor => {
                let mut toast_msg = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    let new_actor = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::User(uid) => Some(*uid),
                        _ => None,
                    });
                    ws.audit_adv_filter.actor_id = new_actor;
                    if let (Some(aid), Some(did)) = (new_actor, ws.audit_adv_filter.department_id)
                        && let Some(actor) = ws.users.get(&aid)
                        && let Some(dept) = ws.departments.iter().find(|d| d.id == did)
                        && !crate::types::audit_department_matches_actor(dept, actor)
                    {
                        ws.audit_adv_filter.department_id = None;
                        toast_msg = Some(
                            "Фильтр «Отдел» сброшен: не связан с выбранным сотрудником".to_owned(),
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
            PickerTarget::AuditDepartment => {
                let mut toast_msg = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    let new_dept = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::Dept(did) => Some(*did),
                        _ => None,
                    });
                    ws.audit_adv_filter.department_id = new_dept;
                    if let (Some(did), Some(aid)) = (new_dept, ws.audit_adv_filter.actor_id)
                        && let Some(dept) = ws.departments.iter().find(|d| d.id == did)
                        && let Some(actor) = ws.users.get(&aid)
                        && !crate::types::audit_user_matches_department(actor, dept)
                    {
                        ws.audit_adv_filter.actor_id = None;
                        toast_msg = Some(
                            "Фильтр «Сотрудник» сброшен: не связан с выбранным отделом".to_owned(),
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
            PickerTarget::AuditAction => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let new_action = picker.selected.iter().next().and_then(|id| match id {
                        PickerItemId::AuditAction(idx) => crate::types::AUDIT_ACTION_OPTIONS
                            .get(*idx)
                            .map(|opt| opt.code.to_owned()),
                        _ => None,
                    });
                    if let Some(code) = new_action.as_deref()
                        && ws.audit_filter != crate::AuditLogFilter::All
                        && !crate::types::audit_action_matches_category(code, ws.audit_filter)
                    {
                        ws.audit_filter = crate::types::category_for_audit_action(code)
                            .unwrap_or(crate::AuditLogFilter::All);
                    }
                    ws.audit_adv_filter.action = new_action;
                }
                self.load_audit_logs_task(None)
            }
        }
    }
}
