//! Domain async task builders extracted from `app_tasks`.

use iced::Task;
use iced::widget::operation;
use messenger_protocol::enums::ChatType;
use messenger_protocol::features::{CreatePollRequest, CreatedPollResponse};
use messenger_protocol::ids::{ChatId, MessageId, PollId, PollOptionId};

use crate::actions::Action;
use crate::helpers::{estimate_message_scroll_y, parse_ru_date};
use crate::types::{ActiveModal, NavSection, PollDraft, Screen, SearchScope};
use crate::{CHAT_FEED_ID, MessengerApp};

impl MessengerApp {
    pub(crate) fn load_missing_chat_members_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let missing: Vec<ChatId> = ws
            .chats
            .iter()
            .filter(|c| c.chat_type != ChatType::Direct)
            .map(|c| c.id)
            .filter(|cid| !ws.chat_members_cache.contains_key(cid))
            .collect();
        if missing.is_empty() {
            return Task::none();
        }
        let tasks: Vec<Task<Action>> = missing
            .into_iter()
            .map(|cid| {
                let a = auth.clone();
                Task::perform(
                    async move {
                        let ids = a
                            .list_chat_members(cid)
                            .await
                            .unwrap_or_default()
                            .into_iter()
                            .map(|m| m.user_id)
                            .collect();
                        Action::SearchChatMembersLoaded {
                            chat_id: cid,
                            member_ids: ids,
                        }
                    },
                    |m| m,
                )
            })
            .collect();
        Task::batch(tasks)
    }

    pub(crate) fn run_panel_search_task(
        &mut self,
        origin: crate::types::SearchOrigin,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (seq, scope, query, selected_chat, req_opt) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let selected_chat = ws.selected_chat_id;
            let state = match origin {
                crate::types::SearchOrigin::LeftPanel => &mut ws.panel_search,
                crate::types::SearchOrigin::TopDropdown => &mut ws.top_search,
            };
            state.seq = state.seq.wrapping_add(1);
            state.selected_idx = None;
            let seq = state.seq;
            let scope = state.scope;
            let query = state.query.trim().to_owned();
            if scope == SearchScope::Contacts {
                state.results.clear();
                state.busy = false;
                return Task::none();
            }
            let has_filter = state.filters.has_message_filter(scope);
            let long_enough = query.chars().count() >= 2;
            if !long_enough && !has_filter {
                state.results.clear();
                state.busy = false;
                return Task::none();
            }
            if scope == SearchScope::ThisChat && selected_chat.is_none() {
                state.results.clear();
                state.busy = false;
                return Task::none();
            }
            let f = &state.filters;
            let req = messenger_protocol::features::SearchMessagesRequest {
                query: query.clone(),
                before_id: None,
                limit: Some(40),
                sender_id: f.sender_id,
                chat_id: if scope == SearchScope::ThisChat {
                    None
                } else {
                    f.chat_id
                },
                group_only: (scope == SearchScope::Chats).then_some(true),
                date_from: parse_ru_date(&f.date_from, false),
                date_to: parse_ru_date(&f.date_to, true),
                content_type: (f.content_type
                    != messenger_protocol::features::SearchContentFilter::Any)
                    .then_some(f.content_type),
                sort_asc: Some(state.sort_asc),
            };
            state.busy = true;
            (seq, scope, query, selected_chat, Some(req))
        };
        let _ = query;
        let Some(req) = req_opt else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = if scope == SearchScope::ThisChat
                    && let Some(cid) = selected_chat
                {
                    auth.search_in_chat_filtered(cid, req).await
                } else {
                    auth.search_global_filtered(req).await
                };
                Action::PanelSearchLoaded {
                    origin,
                    seq,
                    result: res.map(|p| p.items).map_err(|e| e.to_string()),
                }
            },
            |m| m,
        )
    }

    pub(crate) fn jump_to_chat_message(
        &mut self,
        chat_id: ChatId,
        message_id: MessageId,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (target_section, already_loaded_y) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let is_direct = ws
                .chats
                .iter()
                .find(|c| c.id == chat_id)
                .is_some_and(|c| c.chat_type == ChatType::Direct);
            let sec = if is_direct {
                NavSection::Contacts
            } else {
                NavSection::Chats
            };
            let same_chat = ws.selected_chat_id == Some(chat_id);
            ws.section = sec;
            ws.selected_chat_id = Some(chat_id);
            ws.global_search_open = false;
            ws.narrow_show_list = false;
            if is_direct {
                ws.last_direct_chat_id = Some(chat_id);
            } else {
                ws.last_group_chat_id = Some(chat_id);
            }
            if same_chat && ws.messages.iter().any(|m| m.id == message_id) {
                ws.highlighted_message_id = Some(message_id);
                (
                    sec,
                    Some(estimate_message_scroll_y(&ws.messages, message_id)),
                )
            } else {
                (sec, None)
            }
        };
        let _ = target_section;
        if let Some(y) = already_loaded_y {
            return operation::snap_to(
                iced::widget::Id::new(CHAT_FEED_ID),
                iced::widget::scrollable::RelativeOffset { x: 0.0, y },
            );
        }
        Task::batch([
            self.load_chat_meta_task(chat_id),
            Task::perform(
                async move {
                    let res = auth
                        .list_messages_around(chat_id, message_id, 40)
                        .await
                        .map_err(|e| e.to_string());
                    Action::JumpMessagesLoaded {
                        chat_id,
                        target_id: message_id,
                        result: Box::new(res),
                    }
                },
                |m| m,
            ),
        ])
    }

    pub(crate) fn submit_poll_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        let Some(chat_id) = ws.selected_chat_id else {
            return Task::none();
        };
        let question = ws.poll_draft.question.trim().to_owned();
        let options: Vec<String> = ws
            .poll_draft
            .options
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if question.is_empty() || options.len() < 2 {
            ws.status_note = Some("Введите вопрос и минимум 2 варианта ответа".to_owned());
            return Task::none();
        }
        let req = CreatePollRequest {
            question,
            options,
            is_anonymous: ws.poll_draft.is_anonymous,
            allows_multiple_answers: ws.poll_draft.allows_multiple,
            closes_at: None,
        };
        ws.poll_draft = PollDraft::default();
        ws.modal = ActiveModal::None;
        Task::perform(
            async move {
                auth.create_poll(chat_id, &req)
                    .await
                    .map_err(|e| e.to_string())
            },
            |res| Action::PollCreated(Box::new(res)),
        )
    }

    pub(crate) fn on_poll_created(
        &mut self,
        res: Result<CreatedPollResponse, String>,
    ) -> Task<Action> {
        match res {
            Ok(_) => {
                if let Screen::Workspace(ws) = &self.screen
                    && let Some(cid) = ws.selected_chat_id
                {
                    return self.open_chat_task(cid);
                }
                Task::none()
            }
            Err(err) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.status_note = Some(err);
                }
                Task::none()
            }
        }
    }

    pub(crate) fn vote_poll_task(&self, poll_id: PollId, option_id: PollOptionId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        if let Some(existing) = ws
            .messages
            .iter()
            .chain(ws.drawer_polls.iter())
            .filter_map(|m| m.poll.as_ref())
            .find(|p| p.id == poll_id)
            && (!existing.my_option_ids.is_empty()
                || existing
                    .closes_at
                    .is_some_and(|ts| ts <= chrono::Utc::now()))
        {
            return Task::none();
        }
        let option_ids = vec![option_id];
        Task::perform(
            async move {
                let res = auth
                    .vote_poll(poll_id, option_ids)
                    .await
                    .map_err(|e| e.to_string());
                Action::PollRefreshed {
                    poll_id,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn retract_poll_vote_task(&self, poll_id: PollId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth
                    .retract_poll_vote(poll_id)
                    .await
                    .map_err(|e| e.to_string());
                Action::PollRefreshed {
                    poll_id,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn submit_poll_votes_task(&mut self, poll_id: PollId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        let Some(option_ids) = ws.poll_pending_selections.remove(&poll_id) else {
            return Task::none();
        };
        if option_ids.is_empty() {
            return Task::none();
        }
        Task::perform(
            async move {
                let res = auth
                    .vote_poll(poll_id, option_ids)
                    .await
                    .map_err(|e| e.to_string());
                Action::PollRefreshed {
                    poll_id,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn refresh_poll_task(&self, poll_id: PollId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth.get_poll(poll_id).await.map_err(|e| e.to_string());
                Action::PollRefreshed {
                    poll_id,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn close_poll_task(&self, poll_id: PollId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth.close_poll(poll_id).await.map_err(|e| e.to_string());
                Action::PollRefreshed {
                    poll_id,
                    result: res,
                }
            },
            |m| m,
        )
    }
}
