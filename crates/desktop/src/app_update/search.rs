//! Panel search, global search, and jump-to-message transitions.

use iced::widget::operation;
use iced::{Task, clipboard};
use messenger_protocol::enums::ChatType;

use crate::actions::Action;
use crate::format;
use crate::helpers::{estimate_message_scroll_y, known_chat_members};
use crate::types::{ActiveModal, ChatListFilter, NavSection, Screen, SearchOrigin, SearchScope};
use crate::{CHAT_FEED_ID, MessengerApp, PANEL_SEARCH_ID};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "domain action dispatcher for search and jump navigation"
    )]
    pub(super) fn try_update_search(&mut self, action: Action) -> super::Dispatch {
        let task = match action {
            Action::OpenPanelSearch => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    if !ws.panel_search.active {
                        ws.panel_search.scope = if ws.section == NavSection::Contacts {
                            SearchScope::Contacts
                        } else {
                            SearchScope::Chats
                        };
                    }
                    ws.panel_search.active = true;
                    ws.list_collapsed = false;
                }
                operation::focus(iced::widget::Id::new(PANEL_SEARCH_ID))
            }
            Action::ClosePanelSearch => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.panel_search.active = false;
                    ws.panel_search.query.clear();
                    ws.panel_search.results.clear();
                    ws.panel_search.busy = false;
                    ws.list_filter.clear();
                }
                Task::none()
            }
            Action::PanelSearchQueryChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.panel_search.query = v;
                }
                self.run_panel_search_task(SearchOrigin::LeftPanel)
            }
            Action::SetPanelSearchScope(origin, scope) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match origin {
                        SearchOrigin::LeftPanel => ws.panel_search.scope = scope,
                        SearchOrigin::TopDropdown => ws.top_search.scope = scope,
                    }
                }
                self.run_panel_search_task(origin)
            }
            Action::TogglePanelSearchSort(origin) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match origin {
                        SearchOrigin::LeftPanel => {
                            ws.panel_search.sort_asc = !ws.panel_search.sort_asc;
                        }
                        SearchOrigin::TopDropdown => {
                            ws.top_search.sort_asc = !ws.top_search.sort_asc;
                        }
                    }
                }
                self.run_panel_search_task(origin)
            }
            Action::PanelSearchLoaded {
                origin,
                seq,
                result,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let state = match origin {
                        SearchOrigin::LeftPanel => &mut ws.panel_search,
                        SearchOrigin::TopDropdown => &mut ws.top_search,
                    };
                    if state.seq == seq {
                        state.busy = false;
                        state.selected_idx = None;
                        match result {
                            Ok(items) => state.results = items,
                            Err(err) => ws.status_note = Some(err),
                        }
                    }
                }
                Task::none()
            }
            Action::OpenSearchFiltersModal(origin) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.search_modal_target = origin;
                    let (draft_scope, draft_filters) = match origin {
                        SearchOrigin::LeftPanel => {
                            let sc = if ws.panel_search.active {
                                ws.panel_search.scope
                            } else if ws.section == NavSection::Contacts {
                                SearchScope::Contacts
                            } else {
                                SearchScope::Chats
                            };
                            (sc, ws.panel_search.filters.clone())
                        }
                        SearchOrigin::TopDropdown => {
                            (ws.top_search.scope, ws.top_search.filters.clone())
                        }
                    };
                    ws.panel_search.draft_scope = draft_scope;
                    ws.panel_search.draft_filters = draft_filters;
                    ws.modal = ActiveModal::SearchFilters;
                }
                self.load_missing_chat_members_task()
            }
            Action::SearchChatMembersLoaded {
                chat_id,
                member_ids,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.chat_members_cache.insert(chat_id, member_ids.clone());
                    if ws.panel_search.draft_filters.chat_id == Some(chat_id)
                        && let Some(sid) = ws.panel_search.draft_filters.sender_id
                        && !member_ids.contains(&sid)
                    {
                        ws.panel_search.draft_filters.sender_id = None;
                    }
                }
                Task::none()
            }
            Action::SetDraftSearchScope(scope) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.panel_search.draft_scope = scope;
                    if scope == SearchScope::ThisChat
                        && let Some(cid) = ws.selected_chat_id
                        && let Some(sid) = ws.panel_search.draft_filters.sender_id
                        && let Some(members) = known_chat_members(ws, cid)
                        && !members.contains(&sid)
                    {
                        ws.panel_search.draft_filters.sender_id = None;
                    }
                }
                Task::none()
            }
            Action::SetDraftSearchContent(kind) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.panel_search.draft_filters.content_type = kind;
                }
                Task::none()
            }
            Action::SetDraftSearchDateFrom(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.panel_search.draft_filters.date_from = v;
                }
                Task::none()
            }
            Action::SetDraftSearchDateTo(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.panel_search.draft_filters.date_to = v;
                }
                Task::none()
            }
            Action::ToggleDraftSearchOnline(val) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.panel_search.draft_filters.online_only = val;
                }
                Task::none()
            }
            Action::ResetSearchFilters => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let sc = ws.panel_search.draft_scope;
                    ws.panel_search.draft_filters.reset_for_scope(sc);
                }
                Task::none()
            }
            Action::ResetActiveSearchFilters(origin) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match origin {
                        SearchOrigin::LeftPanel => {
                            let sc = ws.panel_search.scope;
                            ws.panel_search.filters.reset_for_scope(sc);
                        }
                        SearchOrigin::TopDropdown => {
                            let sc = ws.top_search.scope;
                            ws.top_search.filters.reset_for_scope(sc);
                        }
                    }
                }
                self.run_panel_search_task(origin)
            }
            Action::ApplySearchFilters => {
                let target = if let Screen::Workspace(ws) = &mut self.screen {
                    let origin = ws.search_modal_target;
                    let next_scope = ws.panel_search.draft_scope;
                    let next_filters = ws.panel_search.draft_filters.clone();
                    match origin {
                        SearchOrigin::LeftPanel => {
                            ws.panel_search.scope = next_scope;
                            ws.panel_search.filters = next_filters;
                            ws.panel_search.active = true;
                            ws.list_collapsed = false;
                            if !matches!(ws.section, NavSection::Chats | NavSection::Contacts) {
                                ws.section = NavSection::Chats;
                            }
                        }
                        SearchOrigin::TopDropdown => {
                            ws.top_search.scope = next_scope;
                            ws.top_search.filters = next_filters;
                            ws.global_search_open = true;
                        }
                    }
                    ws.modal = ActiveModal::None;
                    Some(origin)
                } else {
                    None
                };
                target.map_or_else(Task::none, |origin| self.run_panel_search_task(origin))
            }
            Action::OpenDatePickerModal(date) => {
                use chrono::Datelike as _;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::JumpToDate {
                        year: date.year(),
                        month: date.month(),
                    };
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                Task::none()
            }
            Action::StepDatePickerMonth(delta) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::JumpToDate { year, month } = &mut ws.modal
                {
                    let total = *year * 12 + i32::try_from(*month).unwrap_or(1) - 1 + delta;
                    *year = total.div_euclid(12);
                    *month = u32::try_from(total.rem_euclid(12) + 1).unwrap_or(1);
                }
                Task::none()
            }
            Action::JumpToDate(date) => {
                enum Outcome {
                    Local(f32),
                    Remote(messenger_protocol::ids::ChatId),
                    None,
                }
                use chrono::TimeZone as _;
                let auth = self.auth.clone();
                let outcome = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::None;
                    if let Some(msg) = ws
                        .messages
                        .iter()
                        .find(|m| format::message_local_date(m.created_at) == date)
                    {
                        let mid = msg.id;
                        ws.highlighted_message_id = Some(mid);
                        ws.feed_sticky_bottom = false;
                        ws.show_scroll_down = true;
                        Outcome::Local(estimate_message_scroll_y(&ws.messages, mid))
                    } else if let Some(cid) = ws.selected_chat_id {
                        Outcome::Remote(cid)
                    } else {
                        Outcome::None
                    }
                } else {
                    Outcome::None
                };
                match outcome {
                    Outcome::Local(y) => operation::snap_to(
                        iced::widget::Id::new(CHAT_FEED_ID),
                        iced::widget::scrollable::RelativeOffset { x: 0.0, y },
                    ),
                    Outcome::Remote(chat_id) => {
                        let Some(a) = auth else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        let from = date.and_hms_opt(0, 0, 0).and_then(|dt| {
                            chrono::Local
                                .from_local_datetime(&dt)
                                .single()
                                .map(|l| l.with_timezone(&chrono::Utc))
                        });
                        let to = date.and_hms_opt(23, 59, 59).and_then(|dt| {
                            chrono::Local
                                .from_local_datetime(&dt)
                                .single()
                                .map(|l| l.with_timezone(&chrono::Utc))
                        });
                        let req = messenger_protocol::features::SearchMessagesRequest {
                            query: String::new(),
                            before_id: None,
                            limit: Some(1),
                            sender_id: None,
                            chat_id: None,
                            group_only: None,
                            date_from: from,
                            date_to: to,
                            content_type: None,
                            sort_asc: Some(true),
                        };
                        Task::perform(
                            async move {
                                let mid = a
                                    .search_in_chat_filtered(chat_id, req)
                                    .await
                                    .ok()
                                    .and_then(|p| p.items.into_iter().next().map(|m| m.id));
                                Action::JumpToDateResolved {
                                    chat_id,
                                    message_id: mid,
                                }
                            },
                            |m| m,
                        )
                    }
                    Outcome::None => Task::none(),
                }
            }
            Action::JumpToDateResolved {
                chat_id,
                message_id,
            } => {
                if let Some(mid) = message_id {
                    self.jump_to_chat_message(chat_id, mid)
                } else {
                    self.show_toast("За выбранную дату сообщений нет".to_owned())
                }
            }
            Action::JumpToChatMessage {
                chat_id,
                message_id,
            } => self.jump_to_chat_message(chat_id, message_id),
            Action::ToggleMoreMenu => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.more_menu_open = !ws.more_menu_open;
                    if ws.more_menu_open {
                        ws.anim.menu = 0.0;
                    }
                    ws.anim.last_tick = None;
                }
                Task::none()
            }
            Action::ToggleDrawer => self.toggle_drawer(),
            Action::OpenDrawerMode(mode) => self.open_drawer_mode(mode),
            Action::OpenHeaderProfile => self.open_header_profile(),
            Action::ShortcutFindInChat => {
                let can_open = if let Screen::Workspace(ws) = &mut self.screen
                    && ws.selected_chat_id.is_some()
                    && matches!(ws.section, NavSection::Chats | NavSection::Contacts)
                {
                    ws.panel_search.active = true;
                    ws.panel_search.scope = SearchScope::ThisChat;
                    ws.list_collapsed = false;
                    ws.narrow_show_list = true;
                    true
                } else {
                    false
                };
                if can_open {
                    Task::batch([
                        operation::focus(iced::widget::Id::new(PANEL_SEARCH_ID)),
                        self.run_panel_search_task(SearchOrigin::LeftPanel),
                    ])
                } else {
                    Task::none()
                }
            }
            Action::ShortcutGlobalSearch => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let layout = ws.responsive_layout();
                    if layout.show_top_search {
                        ws.global_search_open = true;
                        ws.top_search.query.clone_from(&ws.global_search_query);
                        operation::focus(iced::widget::Id::new(crate::GLOBAL_SEARCH_ID))
                    } else {
                        ws.panel_search.active = true;
                        ws.panel_search.scope = SearchScope::All;
                        ws.list_collapsed = false;
                        ws.narrow_show_list = true;
                        if !matches!(ws.section, NavSection::Chats | NavSection::Contacts) {
                            ws.section = NavSection::Chats;
                        }
                        operation::focus(iced::widget::Id::new(PANEL_SEARCH_ID))
                    }
                } else {
                    Task::none()
                }
            }
            Action::CycleChat(delta) => {
                let next_cid = if let Screen::Workspace(ws) = &self.screen {
                    let mut ids: Vec<_> = if ws.section == NavSection::Contacts {
                        ws.chats
                            .iter()
                            .filter(|c| c.chat_type == ChatType::Direct)
                            .map(|c| c.id)
                            .collect()
                    } else {
                        let show_archive = ws.chat_list_filter == ChatListFilter::Archive;
                        let mut groups: Vec<_> = ws
                            .chats
                            .iter()
                            .filter(|c| {
                                c.chat_type != ChatType::Direct
                                    && ws.archived_chat_ids.contains(&c.id) == show_archive
                            })
                            .collect();
                        groups.sort_by_key(|c| !ws.pinned_chat_ids.contains(&c.id));
                        groups.into_iter().map(|c| c.id).collect()
                    };
                    if ids.is_empty() {
                        ids = ws.chats.iter().map(|c| c.id).collect();
                    }
                    if ids.is_empty() {
                        None
                    } else {
                        let cur_idx = ws
                            .selected_chat_id
                            .and_then(|cid| ids.iter().position(|&id| id == cid))
                            .unwrap_or(0);
                        let len = i32::try_from(ids.len()).unwrap_or(1);
                        let cur = i32::try_from(cur_idx).unwrap_or(0);
                        let next_idx =
                            usize::try_from((cur + i32::from(delta)).rem_euclid(len)).unwrap_or(0);
                        ids.get(next_idx).copied()
                    }
                } else {
                    None
                };
                next_cid.map_or_else(Task::none, |cid| self.select_chat(cid))
            }
            Action::CopyText(val) => {
                let toast = self.show_toast(format!("Скопировано: {val}"));
                Task::batch([clipboard::write(val), toast])
            }
            Action::MessageHover(mid) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.hovered_message_id = mid;
                }
                Task::none()
            }
            Action::JumpToMessage(mid) => self.jump_to_message(mid),
            Action::JumpMessagesLoaded {
                chat_id,
                target_id,
                result,
            } => {
                let mut scroll_y = None;
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.selected_chat_id == Some(chat_id)
                {
                    match *result {
                        Ok(page) => {
                            ws.messages = page.items;
                            ws.has_older = page.has_older;
                            ws.has_newer = page.has_newer;
                            ws.loading_older = false;
                            ws.loading_newer = false;
                            ws.feed_window = None;
                            ws.refresh_feed_offsets();
                            ws.highlighted_message_id = Some(target_id);
                            ws.feed_sticky_bottom = false;
                            ws.show_scroll_down = page.has_newer;
                            scroll_y = Some(estimate_message_scroll_y(&ws.messages, target_id));
                        }
                        Err(err) => ws.status_note = Some(err),
                    }
                }
                scroll_y.map_or_else(Task::none, |y| {
                    Task::batch([
                        self.load_missing_chat_images_task(),
                        operation::snap_to(
                            iced::widget::Id::new(CHAT_FEED_ID),
                            iced::widget::scrollable::RelativeOffset { x: 0.0, y },
                        ),
                    ])
                })
            }
            Action::DrawerFileSearchChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.drawer_file_search = v;
                }
                Task::none()
            }
            Action::DrawerMemberSearchChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.drawer_member_search = v;
                }
                Task::none()
            }
            Action::ToggleDirectNotifications(uid) => {
                let target = match &self.screen {
                    Screen::Workspace(ws) => ws
                        .chats
                        .iter()
                        .find(|c| c.chat_type == ChatType::Direct && c.peer_user_id == Some(uid))
                        .map(|c| (c.id, !c.notifications_enabled)),
                    _ => None,
                };
                if let Some((cid, enabled)) = target {
                    self.toggle_chat_notifications_task(cid, enabled)
                } else {
                    self.show_toast("Сначала откройте диалог с пользователем".to_owned())
                }
            }
            other => return super::Dispatch::Pass(other),
        };
        super::Dispatch::Handled(task)
    }
}
