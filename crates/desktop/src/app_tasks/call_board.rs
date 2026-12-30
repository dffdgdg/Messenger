//! Domain async task builders extracted from `app_tasks`.

use iced::Task;
use messenger_protocol::ids::ChatId;
use uuid::Uuid;

use crate::MessengerApp;
use crate::actions::Action;
use crate::types::{NavSection, Screen};

impl MessengerApp {
    pub(crate) fn load_call_presentation_task(&self, call_id: Uuid) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth
                    .get_call_presentation(call_id)
                    .await
                    .map_err(|e| e.to_string());
                Action::CallPresentationLoaded { call_id, result }
            },
            |m| m,
        )
    }

    pub(crate) fn set_call_presentation_task(
        &self,
        call_id: Uuid,
        kind: messenger_protocol::call::CallPresentationKind,
        force: bool,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let max_duration_secs = if kind == messenger_protocol::call::CallPresentationKind::Screen {
            match &self.screen {
                Screen::Workspace(ws) => ws.screen_time_limit.as_secs(),
                _ => Some(1800),
            }
        } else {
            None
        };
        let attempted_kind = kind.clone();
        Task::perform(
            async move {
                let result = auth
                    .set_call_presentation(call_id, kind, force, max_duration_secs)
                    .await
                    .map_err(|e| e.to_string());
                Action::CallPresentationChanged {
                    call_id,
                    attempted_kind,
                    result,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn send_call_activity_task(
        &self,
        call_id: Uuid,
        action: messenger_protocol::call::CallActivityAction,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth
                    .send_call_activity_action(call_id, &action)
                    .await
                    .map_err(|e| e.to_string());
                Action::CallActivityUpdated { call_id, result }
            },
            |m| m,
        )
    }

    pub(crate) fn stop_call_presentation_task(&self, call_id: Uuid) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let result = auth
                    .stop_call_presentation(call_id)
                    .await
                    .map_err(|e| e.to_string());
                Action::CallPresentationStopped { call_id, result }
            },
            |m| m,
        )
    }

    /// Applies an authoritative call presentation update, keeping whiteboard visibility
    /// and lazy-loaded Kanban/board data in sync.
    #[expect(
        clippy::too_many_lines,
        reason = "synchronizes stage presentation kind, board/kanban lazy loading, screen capture, and WASAPI loopback state"
    )]
    pub(crate) fn apply_call_presentation_state(
        &mut self,
        call_id: Uuid,
        presentation: Option<&messenger_protocol::call::CallPresentationDto>,
    ) -> Task<Action> {
        let (load_board, load_kanban_dept, screen_action, enable_screen_audio, screen_cue) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let Some(active) = &mut ws.active_call else {
                return Task::none();
            };
            if active.call_id != call_id {
                return Task::none();
            }
            let was_screen = matches!(
                active.presentation.as_ref().map(|p| &p.kind),
                Some(messenger_protocol::call::CallPresentationKind::Screen)
            );
            let now_screen = matches!(
                presentation.map(|p| &p.kind),
                Some(messenger_protocol::call::CallPresentationKind::Screen)
            );
            let screen_cue = match (was_screen, now_screen) {
                (false, true) => Some(crate::sounds::SoundEvent::ScreenShareStart),
                (true, false) => Some(crate::sounds::SoundEvent::ScreenShareStop),
                _ => None,
            };
            let prev_disc = active
                .presentation
                .as_ref()
                .map(|p| std::mem::discriminant(&p.kind));
            let next_disc = presentation.map(|p| std::mem::discriminant(&p.kind));
            let changed_kind = prev_disc != next_disc;
            let changed_presenter = active.presentation.as_ref().map(|p| p.presenter_id)
                != presentation.map(|p| p.presenter_id);
            if changed_kind {
                active.stage_collapsed = false;
                active.pip_open = false;
            }
            if changed_kind || changed_presenter {
                active.screen_frame = None;
                active.screen_upload_started = None;
                active.screen_fps_actual = 0;
                active.screen_fps_frames = 0;
                active.screen_fps_window = None;
            }
            active.pending_takeover = None;
            active.presentation = presentation.cloned();
            let preset = ws.screen_preset;
            let share_audio = ws.screen_share_audio;
            if let Some(p) = presentation {
                match p.kind {
                    messenger_protocol::call::CallPresentationKind::Whiteboard => {
                        ws.board.open = !active.stage_collapsed;
                        let need = (ws.board.open && ws.board.loaded_for_call != Some(call_id))
                            .then_some(call_id);
                        if need.is_some() {
                            ws.board.loaded_for_call = Some(call_id);
                        }
                        ws.screen_pending_source_id = None;
                        (need, None, Some(None), false, screen_cue)
                    }
                    messenger_protocol::call::CallPresentationKind::Kanban { department_id } => {
                        ws.board.open = false;
                        ws.screen_pending_source_id = None;
                        let need = (!active.stage_collapsed
                            && !ws.kanban_loaded_depts.contains(&department_id)
                            && ws.departments.iter().any(|d| d.id == department_id))
                        .then_some(department_id);
                        (None, need, Some(None), false, screen_cue)
                    }
                    messenger_protocol::call::CallPresentationKind::Screen => {
                        ws.board.open = false;
                        if p.presenter_id == ws.user.id {
                            let src = ws.screen_pending_source_id.take();
                            (
                                None,
                                None,
                                src.map(|id| Some((id, ws.user.id, preset))),
                                share_audio,
                                screen_cue,
                            )
                        } else {
                            ws.screen_pending_source_id = None;
                            (None, None, Some(None), false, screen_cue)
                        }
                    }
                    messenger_protocol::call::CallPresentationKind::Timer { .. }
                    | messenger_protocol::call::CallPresentationKind::Poker { .. } => {
                        ws.board.open = false;
                        ws.screen_pending_source_id = None;
                        (None, None, Some(None), false, screen_cue)
                    }
                }
            } else {
                ws.board.open = false;
                ws.screen_pending_source_id = None;
                active.pip_open = false;
                (None, None, Some(None), false, screen_cue)
            }
        };
        if let Some(cue) = screen_cue {
            let _ = self.sounds.play(cue);
        }
        if let Some(audio) = self.call_audio.as_ref() {
            audio.set_screen_audio(enable_screen_audio);
        }
        if let Some(handle) = self.screen_share.as_mut() {
            match screen_action {
                Some(Some((source_id, self_id, preset))) => {
                    handle.start_capture(source_id, self_id, preset);
                }
                Some(None) => {
                    handle.stop_capture();
                    handle.clear_frame();
                }
                None => {}
            }
        }
        let mut tasks = Vec::new();
        if let Some(cid) = load_board {
            tasks.push(self.load_call_board_task(cid));
        }
        if let Some(did) = load_kanban_dept {
            tasks.push(self.load_kanban_cards_task(did));
        }
        Task::batch(tasks)
    }

    pub(crate) fn load_call_board_task(&self, call_id: Uuid) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth
                    .list_call_board(call_id)
                    .await
                    .map_err(|e| e.to_string());
                Action::BoardLoaded {
                    call_id,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn send_call_board_op_task(
        &self,
        call_id: Uuid,
        op: messenger_protocol::call::BoardOpDto,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                if let Err(err) = auth.apply_call_board_op(call_id, &op).await {
                    Action::BoardOpSyncFailed(format!("Ошибка синхронизации доски: {err}"))
                } else {
                    Action::Noop
                }
            },
            |m| m,
        )
    }

    pub(crate) fn export_whiteboard_svg_task(
        elements: Vec<messenger_protocol::call::BoardElementDto>,
        is_light: bool,
    ) -> Task<Action> {
        let default_name = format!(
            "whiteboard-{}.svg",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        Task::perform(
            async move {
                let picked = tokio::task::spawn_blocking(move || {
                    rfd::FileDialog::new()
                        .set_title("Экспорт доски в SVG")
                        .set_file_name(&default_name)
                        .add_filter("SVG", &["svg"])
                        .save_file()
                })
                .await
                .map_err(|e| e.to_string())?;
                let Some(path) = picked else {
                    return Ok(None);
                };
                let svg = crate::whiteboard_export::export_whiteboard_svg(&elements, is_light);
                tokio::fs::write(&path, svg.into_bytes())
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(Some(path))
            },
            Action::BoardExported,
        )
    }

    pub(crate) fn export_whiteboard_png_task(
        elements: Vec<messenger_protocol::call::BoardElementDto>,
        is_light: bool,
    ) -> Task<Action> {
        let default_name = format!(
            "whiteboard-{}.png",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        Task::perform(
            async move {
                let picked = tokio::task::spawn_blocking(move || {
                    rfd::FileDialog::new()
                        .set_title("Экспорт доски в PNG")
                        .set_file_name(&default_name)
                        .add_filter("PNG", &["png"])
                        .save_file()
                })
                .await
                .map_err(|e| e.to_string())?;
                let Some(path) = picked else {
                    return Ok(None);
                };
                let png = tokio::task::spawn_blocking(move || {
                    crate::whiteboard_export::export_whiteboard_png(&elements, is_light)
                })
                .await
                .map_err(|e| e.to_string())??;
                tokio::fs::write(&path, png)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(Some(path))
            },
            Action::BoardExported,
        )
    }

    pub(crate) fn send_whiteboard_snapshot_task(
        &self,
        chat_id: ChatId,
        elements: Vec<messenger_protocol::call::BoardElementDto>,
        is_light: bool,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let file_name = format!(
            "whiteboard-{}.png",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        Task::perform(
            async move {
                let png = tokio::task::spawn_blocking(move || {
                    crate::whiteboard_export::export_whiteboard_png(&elements, is_light)
                })
                .await
                .map_err(|e| e.to_string())??;
                let uploaded = auth
                    .upload_file(chat_id, file_name, png)
                    .await
                    .map_err(|e| e.to_string())?;
                let nonce = format!("board-{}", uuid::Uuid::new_v4());
                auth.send_message_with_attachments(
                    chat_id,
                    nonce,
                    Some("Снимок доски".to_owned()),
                    None,
                    vec![uploaded.upload_token],
                )
                .await
                .map_err(|e| e.to_string())?;
                Ok(())
            },
            Action::BoardSnapshotSent,
        )
    }

    pub(crate) fn load_call_history_task(
        &self,
        filter: messenger_protocol::call::CallHistoryFilter,
        before: Option<chrono::DateTime<chrono::Utc>>,
    ) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let append = before.is_some();
        Task::perform(
            async move {
                let res = auth
                    .list_call_history(filter, 50, before)
                    .await
                    .map_err(|e| e.to_string());
                Action::CallHistoryLoaded {
                    append,
                    filter,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn start_call_for_chat_task(&mut self, chat_id: ChatId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        if let Screen::Workspace(ws) = &mut self.screen
            && let Some(active) = &ws.active_call
            && active.chat_id == chat_id
        {
            ws.section = NavSection::Call;
            return Task::none();
        }
        Task::perform(
            async move {
                let res = auth.start_call(chat_id).await.map_err(|e| e.to_string());
                Action::CallJoined {
                    chat_id,
                    result: Box::new(res),
                }
            },
            |m| m,
        )
    }

    pub(crate) fn start_or_open_call_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let (chat_id, existing_call_id) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let Some(chat_id) = ws.selected_chat_id else {
                return Task::none();
            };
            if let Some(active) = &ws.active_call
                && active.chat_id == chat_id
            {
                ws.section = NavSection::Call;
                return Task::none();
            }
            (chat_id, ws.chat_active_call.as_ref().map(|c| c.call_id))
        };
        if let Some(call_id) = existing_call_id {
            return self.join_call_task(call_id);
        }
        Task::perform(
            async move {
                let res = auth.start_call(chat_id).await.map_err(|e| e.to_string());
                Action::CallJoined {
                    chat_id,
                    result: Box::new(res),
                }
            },
            |m| m,
        )
    }

    pub(crate) fn join_call_task(&self, call_id: Uuid) -> Task<Action> {
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let Some(chat_id) = ws.selected_chat_id else {
            return Task::none();
        };
        self.join_call_for_chat_task(chat_id, call_id)
    }

    pub(crate) fn join_call_for_chat_task(&self, chat_id: ChatId, call_id: Uuid) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth.join_call(call_id).await.map_err(|e| e.to_string());
                Action::CallJoined {
                    chat_id,
                    result: Box::new(res),
                }
            },
            |m| m,
        )
    }

    pub(crate) fn leave_call_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &self.screen else {
            return Task::none();
        };
        let Some(call) = &ws.active_call else {
            return Task::none();
        };
        let call_id = call.call_id;
        Task::perform(
            async move { auth.leave_call(call_id).await.map_err(|e| e.to_string()) },
            Action::CallLeft,
        )
    }

    pub(crate) fn load_call_chat_task(&self, call_id: Uuid) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth
                    .list_call_chat_messages(call_id)
                    .await
                    .map_err(|e| e.to_string());
                Action::CallChatLoaded {
                    call_id,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn sync_active_call_task(&self, chat_id: ChatId, call_id: Uuid) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let res = auth
                    .get_active_call(chat_id)
                    .await
                    .map_err(|e| e.to_string());
                Action::ActiveCallSynced {
                    call_id,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn send_call_chat_task(&mut self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        let Some(call) = &mut ws.active_call else {
            return Task::none();
        };
        let trimmed = call.chat_input.trim().to_owned();
        if trimmed.is_empty() {
            return Task::none();
        }
        let call_id = call.call_id;
        call.chat_input.clear();
        Task::perform(
            async move {
                let res = auth
                    .send_call_chat_message(call_id, trimmed)
                    .await
                    .map_err(|e| e.to_string());
                Action::CallChatSent {
                    call_id,
                    result: res,
                }
            },
            |m| m,
        )
    }
}
