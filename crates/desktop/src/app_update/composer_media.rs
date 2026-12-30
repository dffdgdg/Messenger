//! Clipboard, lightbox, voice record/playback, scheduled/silent send, and outbox transitions.

use std::collections::BTreeSet;

use iced::widget::operation;
use iced::{Task, window};
use messenger_protocol::chat::UpdateChatRequest;
use messenger_protocol::ids::MessageId;

use crate::actions::Action;
use crate::helpers::{
    bump_chat_preview_with_message, pick_chat_files_task, read_clipboard_image_png,
    reveal_local_path,
};
use crate::types::{ActiveModal, NavSection, Screen, SearchOrigin, SearchScope};
use crate::{CHAT_FEED_ID, COMPOSER_INPUT_ID, MessengerApp, PANEL_SEARCH_ID};
use crate::{audio, tray};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "domain action dispatcher for composer, voice, media, scheduled sends, and outbox"
    )]
    pub(super) fn try_update_composer_media(&mut self, action: Action) -> super::Dispatch {
        let task = match action {
            Action::CheckClipboardImage => {
                let can_paste = matches!(
                    &self.screen,
                    Screen::Workspace(ws)
                        if matches!(ws.section, NavSection::Chats | NavSection::Contacts)
                            && ws.selected_chat_id.is_some()
                            && matches!(ws.modal, ActiveModal::None)
                );
                if !can_paste {
                    return super::Dispatch::Handled(Task::none());
                }
                Task::perform(read_clipboard_image_png(), Action::ClipboardImageReady)
            }
            Action::ClipboardImageReady(path_opt) => {
                path_opt.map_or_else(Task::none, |path| self.upload_path_task(path))
            }
            Action::ArrowUpPressed => {
                let search_open = matches!(
                    &self.screen,
                    Screen::Workspace(ws) if ws.global_search_open || ws.panel_search.active
                );
                if search_open {
                    self.update(Action::SearchNavStep(-1))
                } else {
                    self.update(Action::ShortcutEditLastMessage)
                }
            }
            Action::SearchNavStep(delta) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let origin = if ws.global_search_open {
                        Some(SearchOrigin::TopDropdown)
                    } else if ws.panel_search.active {
                        Some(SearchOrigin::LeftPanel)
                    } else {
                        None
                    };
                    if let Some(orig) = origin {
                        let ps = match orig {
                            SearchOrigin::LeftPanel => &ws.panel_search,
                            SearchOrigin::TopDropdown => &ws.top_search,
                        };
                        let len = crate::view_chat::collect_search_targets(ws, ps).len();
                        let state = match orig {
                            SearchOrigin::LeftPanel => &mut ws.panel_search,
                            SearchOrigin::TopDropdown => &mut ws.top_search,
                        };
                        if len == 0 {
                            state.selected_idx = None;
                        } else {
                            let len_i = i32::try_from(len).unwrap_or(1);
                            let next = match state.selected_idx {
                                None if delta >= 0 => 0,
                                None => len - 1,
                                Some(cur) => {
                                    let c = i32::try_from(cur).unwrap_or(0);
                                    usize::try_from((c + i32::from(delta)).rem_euclid(len_i))
                                        .unwrap_or(0)
                                }
                            };
                            state.selected_idx = Some(next);
                        }
                    }
                }
                Task::none()
            }
            Action::SearchNavActivate(origin) => {
                let chosen = if let Screen::Workspace(ws) = &self.screen {
                    let ps = match origin {
                        SearchOrigin::LeftPanel => &ws.panel_search,
                        SearchOrigin::TopDropdown => &ws.top_search,
                    };
                    let targets = crate::view_chat::collect_search_targets(ws, ps);
                    ps.selected_idx
                        .and_then(|i| targets.get(i).copied())
                        .or_else(|| targets.first().copied())
                } else {
                    None
                };
                match chosen {
                    Some(crate::view_chat::SearchHitTarget::Chat(cid)) => self.select_chat(cid),
                    Some(crate::view_chat::SearchHitTarget::Contact(uid)) => {
                        self.create_direct_with(uid)
                    }
                    Some(crate::view_chat::SearchHitTarget::Message {
                        chat_id,
                        message_id,
                    }) => self.jump_to_chat_message(chat_id, message_id),
                    None => self.run_panel_search_task(origin),
                }
            }
            Action::ShortcutEditLastMessage => {
                let last_editable = if let Screen::Workspace(ws) = &self.screen {
                    if matches!(ws.section, NavSection::Chats | NavSection::Contacts)
                        && ws.composer_text.is_empty()
                        && ws.editing_message_id.is_none()
                        && ws.lightbox.is_none()
                        && matches!(ws.modal, ActiveModal::None)
                    {
                        ws.messages
                            .iter()
                            .rev()
                            .find(|m| {
                                !m.is_deleted
                                    && m.sender_id == Some(ws.user.id)
                                    && m.content.is_some()
                            })
                            .map(|m| m.id)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(mid) = last_editable {
                    self.begin_edit(mid);
                    operation::focus(iced::widget::Id::new(COMPOSER_INPUT_ID))
                } else {
                    Task::none()
                }
            }
            Action::LightboxLoaded {
                download_url,
                result,
            } => {
                const MAX_IMAGE_HANDLES: usize = 32;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.image_loading.remove(&download_url);
                    match result {
                        Ok(bytes) => {
                            ws.image_failed.remove(&download_url);
                            let gif_bytes =
                                crate::gif_anim::looks_like_gif(&bytes).then(|| bytes.clone());
                            let handle = iced::widget::image::Handle::from_bytes(bytes);
                            if ws.image_handles.len() >= MAX_IMAGE_HANDLES {
                                let in_view: BTreeSet<&str> = ws
                                    .messages
                                    .iter()
                                    .flat_map(|m| m.files.iter())
                                    .map(|f| f.download_url.as_str())
                                    .collect();
                                let evict_key = ws
                                    .image_handles
                                    .keys()
                                    .find(|k| !in_view.contains(k.as_str()))
                                    .or_else(|| ws.image_handles.keys().next())
                                    .cloned();
                                if let Some(key) = evict_key {
                                    ws.image_handles.remove(&key);
                                }
                            }
                            ws.image_handles.insert(download_url.clone(), handle);
                            if let Some(lb) = &mut ws.lightbox
                                && lb
                                    .items
                                    .get(lb.index)
                                    .is_some_and(|i| i.download_url == download_url)
                            {
                                lb.loading = false;
                                lb.error = None;
                            }
                            if let Some(raw_gif) = gif_bytes
                                && !ws.gif_anims.contains_key(&download_url)
                            {
                                return super::Dispatch::Handled(Task::perform(
                                    async move {
                                        let anim = tokio::task::spawn_blocking(move || {
                                            crate::gif_anim::decode_gif(&raw_gif)
                                        })
                                        .await
                                        .ok()
                                        .flatten();
                                        Action::GifDecoded { download_url, anim }
                                    },
                                    |m| m,
                                ));
                            }
                        }
                        Err(err) => {
                            ws.image_failed.insert(download_url.clone());
                            if let Some(lb) = &mut ws.lightbox
                                && lb
                                    .items
                                    .get(lb.index)
                                    .is_some_and(|i| i.download_url == download_url)
                            {
                                lb.loading = false;
                                lb.error = Some(err);
                            }
                        }
                    }
                }
                Task::none()
            }
            Action::GifDecoded { download_url, anim } => {
                const MAX_GIF_ANIMS: usize = 24;
                if let (Some(anim), Screen::Workspace(ws)) = (anim, &mut self.screen) {
                    if ws.gif_anims.len() >= MAX_GIF_ANIMS {
                        let in_view: BTreeSet<&str> = ws
                            .messages
                            .iter()
                            .flat_map(|m| m.files.iter())
                            .map(|f| f.download_url.as_str())
                            .collect();
                        let evict_key = ws
                            .gif_anims
                            .keys()
                            .find(|k| !in_view.contains(k.as_str()))
                            .or_else(|| ws.gif_anims.keys().next())
                            .cloned();
                        if let Some(key) = evict_key {
                            ws.gif_anims.remove(&key);
                        }
                    }
                    ws.gif_anims.insert(download_url, anim);
                }
                Task::none()
            }
            Action::GifTick => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.gif_elapsed_ms =
                        u64::try_from(ws.gif_start.elapsed().as_millis()).unwrap_or(u64::MAX);
                }
                Task::none()
            }
            Action::LinkPreviewLoaded { url, preview } => {
                const MAX_LINK_PREVIEWS: usize = 256;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.link_preview_loading.remove(&url);
                    if ws.link_previews.len() >= MAX_LINK_PREVIEWS
                        && let Some(first_key) = ws.link_previews.keys().next().cloned()
                    {
                        ws.link_previews.remove(&first_key);
                    }
                    ws.link_previews.insert(url, preview);
                }
                Task::none()
            }
            Action::LightboxStep(delta) => self.step_lightbox(delta),
            Action::LightboxZoom(delta) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(lb) = &mut ws.lightbox
                {
                    lb.zoom = (lb.zoom + delta).clamp(0.5, 4.0);
                }
                Task::none()
            }
            Action::LightboxZoomReset => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(lb) = &mut ws.lightbox
                {
                    lb.zoom = 1.0;
                }
                Task::none()
            }
            Action::LightboxClose => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.lightbox = None;
                }
                Task::none()
            }
            Action::StartVoiceRecord => {
                if let Err(err) = self.voice_recorder.start() {
                    return super::Dispatch::Handled(self.show_toast(err));
                }
                self.voice_player.stop();
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.voice_playback = audio::PlaybackSnapshot::default();
                    ws.voice_recording = Some(audio::RecordingSnapshot::default());
                }
                Task::none()
            }
            Action::CancelVoiceRecord => {
                self.voice_recorder.cancel();
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.voice_recording = None;
                }
                Task::none()
            }
            Action::VoiceRecordTick => {
                let snap = self.voice_recorder.snapshot();
                if let Some(err) = snap.error {
                    self.voice_recorder.cancel();
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.voice_recording = None;
                    }
                    return super::Dispatch::Handled(self.show_toast(err));
                }
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.voice_recording.is_some()
                {
                    ws.voice_recording = Some(snap);
                }
                Task::none()
            }
            Action::SendVoiceRecord => self.send_voice_record_task(),
            Action::VoiceRecordFinished(res) => match *res {
                Ok(msg) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        if ws.selected_chat_id == Some(msg.chat_id)
                            && !ws.messages.iter().any(|m| m.id == msg.id)
                        {
                            ws.messages.push(msg.clone());
                            ws.refresh_feed_offsets();
                        }
                        bump_chat_preview_with_message(&mut ws.chats, &msg);
                    }
                    Task::batch([
                        self.refresh_chats_task(),
                        operation::snap_to_end(iced::widget::Id::new(CHAT_FEED_ID)),
                    ])
                }
                Err(err) => self.show_toast(err),
            },
            Action::SendCurrent => self.send_current(),
            Action::SendCurrentSilent => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::None;
                }
                self.send_current_with_silent(true)
            }
            Action::OpenSendOptions => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let default_dt = (chrono::Local::now() + chrono::Duration::hours(1))
                        .format("%d.%m.%Y %H:%M")
                        .to_string();
                    ws.modal = ActiveModal::SendOptions {
                        date_time_input: default_dt,
                        is_silent: false,
                        error: None,
                    };
                }
                Task::none()
            }
            Action::SendOptionsDateChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::SendOptions {
                        date_time_input,
                        error,
                        ..
                    } = &mut ws.modal
                {
                    *date_time_input = v;
                    *error = None;
                }
                Task::none()
            }
            Action::SendOptionsSilentToggled(flag) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let ActiveModal::SendOptions { is_silent, .. } = &mut ws.modal
                {
                    *is_silent = flag;
                }
                Task::none()
            }
            Action::SchedulePresetMinutes(mins) => {
                let silent = match &self.screen {
                    Screen::Workspace(ws) => match &ws.modal {
                        ActiveModal::SendOptions { is_silent, .. } => *is_silent,
                        _ => false,
                    },
                    _ => false,
                };
                let when = chrono::Utc::now() + chrono::Duration::minutes(mins);
                self.schedule_current_task(when, silent)
            }
            Action::ScheduleTomorrowMorning => {
                let silent = match &self.screen {
                    Screen::Workspace(ws) => match &ws.modal {
                        ActiveModal::SendOptions { is_silent, .. } => *is_silent,
                        _ => false,
                    },
                    _ => false,
                };
                let tomorrow = (chrono::Local::now() + chrono::Duration::days(1)).date_naive();
                let Some(naive) = tomorrow.and_hms_opt(9, 0, 0) else {
                    return super::Dispatch::Handled(Task::none());
                };
                let when = chrono::TimeZone::from_local_datetime(&chrono::Local, &naive)
                    .earliest()
                    .map_or_else(
                        || chrono::Utc::now() + chrono::Duration::hours(12),
                        |dt| dt.with_timezone(&chrono::Utc),
                    );
                self.schedule_current_task(when, silent)
            }
            Action::SubmitScheduledMessage => {
                let parsed = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        if let ActiveModal::SendOptions {
                            date_time_input,
                            is_silent,
                            error,
                        } = &mut ws.modal
                        {
                            if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(
                                date_time_input.trim(),
                                "%d.%m.%Y %H:%M",
                            ) {
                                if let Some(local_dt) =
                                    chrono::TimeZone::from_local_datetime(&chrono::Local, &naive)
                                        .earliest()
                                {
                                    let utc = local_dt.with_timezone(&chrono::Utc);
                                    if utc <= chrono::Utc::now() + chrono::Duration::seconds(5) {
                                        *error = Some(
                                            "Укажите время хотя бы на минуту в будущем".to_owned(),
                                        );
                                        None
                                    } else {
                                        Some((utc, *is_silent))
                                    }
                                } else {
                                    *error = Some("Некорректная локальная дата".to_owned());
                                    None
                                }
                            } else {
                                *error = Some(
                                    "Формат: ДД.ММ.ГГГГ ЧЧ:ММ (например, 30.12.2026 09:30)"
                                        .to_owned(),
                                );
                                None
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some((when, silent)) = parsed {
                    self.schedule_current_task(when, silent)
                } else {
                    Task::none()
                }
            }
            Action::OpenScheduledMessages => {
                let cid = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        ws.modal = ActiveModal::ScheduledMessages;
                        ws.selected_chat_id
                    }
                    _ => None,
                };
                cid.map_or_else(Task::none, |c| self.load_scheduled_messages_task(c))
            }
            Action::ScheduledMessagesLoaded { chat_id, items } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws.selected_chat_id == Some(chat_id)
                {
                    ws.scheduled_messages = items;
                }
                Task::none()
            }
            Action::CancelScheduledMessage(sched_id) => {
                let (Some(auth), Screen::Workspace(ws)) = (self.auth.clone(), &self.screen) else {
                    return super::Dispatch::Handled(Task::none());
                };
                let Some(chat_id) = ws.selected_chat_id else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        let res = auth
                            .cancel_scheduled_message(chat_id, sched_id)
                            .await
                            .map(|()| None)
                            .map_err(|e| e.to_string());
                        Action::ScheduledActionFinished {
                            chat_id,
                            result: Box::new(res),
                        }
                    },
                    |m| m,
                )
            }
            Action::SendScheduledNow(sched_id) => {
                let (Some(auth), Screen::Workspace(ws)) = (self.auth.clone(), &self.screen) else {
                    return super::Dispatch::Handled(Task::none());
                };
                let Some(chat_id) = ws.selected_chat_id else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        let res = auth
                            .send_scheduled_now(chat_id, sched_id)
                            .await
                            .map(Some)
                            .map_err(|e| e.to_string());
                        Action::ScheduledActionFinished {
                            chat_id,
                            result: Box::new(res),
                        }
                    },
                    |m| m,
                )
            }
            Action::ScheduledActionFinished { chat_id, result } => {
                let refresh = self.load_scheduled_messages_task(chat_id);
                match *result {
                    Ok(Some(msg)) => {
                        let t1 = self.show_toast("Отложенное сообщение отправлено".to_owned());
                        if let Screen::Workspace(ws) = &mut self.screen
                            && ws.selected_chat_id == Some(chat_id)
                            && !ws.has_newer
                            && !ws.messages.iter().any(|m| m.id == msg.id)
                        {
                            ws.messages.push(msg);
                            ws.refresh_feed_offsets();
                        }
                        Task::batch([refresh, t1, self.refresh_chats_task()])
                    }
                    Ok(None) => {
                        let t1 = self.show_toast("Готово".to_owned());
                        Task::batch([refresh, t1])
                    }
                    Err(err) => {
                        let t1 = self.show_toast(format!("Ошибка: {err}"));
                        Task::batch([refresh, t1])
                    }
                }
            }
            Action::ToggleSendWithCtrlEnter(enabled) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.send_with_ctrl_enter = enabled;
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::ToggleMinimizeToTray(enabled) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.minimize_to_tray = enabled;
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::ToggleQuietHours(enabled) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.quiet_hours_enabled = enabled;
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::StepQuietHourStart(delta) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let next = (i16::from(ws.quiet_hours_start) + i16::from(delta)).rem_euclid(24);
                    ws.quiet_hours_start = u8::try_from(next).unwrap_or(0);
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::StepQuietHourEnd(delta) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let next = (i16::from(ws.quiet_hours_end) + i16::from(delta)).rem_euclid(24);
                    ws.quiet_hours_end = u8::try_from(next).unwrap_or(0);
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::ToggleInAppPopups(enabled) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.in_app_popups_enabled = enabled;
                    if !enabled {
                        ws.notifications.clear();
                    }
                }
                self.save_ui_state_now();
                Task::none()
            }
            Action::ToggleSoundsEnabled(enabled) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.sounds_enabled = enabled;
                }
                self.sync_sound_config();
                self.save_ui_state_now();
                Task::none()
            }
            Action::ToggleSoundMessages(enabled) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.sound_messages = enabled;
                }
                self.sync_sound_config();
                self.save_ui_state_now();
                Task::none()
            }
            Action::ToggleSoundCalls(enabled) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.sound_calls = enabled;
                }
                self.sync_sound_config();
                self.save_ui_state_now();
                Task::none()
            }
            Action::ToggleSoundSent(enabled) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.sound_sent = enabled;
                }
                self.sync_sound_config();
                self.save_ui_state_now();
                Task::none()
            }
            Action::StepSoundVolume(delta_pct) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let next = (ws.sound_volume + f32::from(delta_pct) / 100.0).clamp(0.0, 1.0);
                    ws.sound_volume = (next * 10.0).round() / 10.0;
                }
                self.sync_sound_config();
                self.save_ui_state_now();
                Task::none()
            }
            Action::PreviewSound(ev) => {
                self.sounds.play_preview(ev);
                Task::none()
            }
            Action::DismissInAppNotification(id) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.notifications.retain(|n| n.id != id);
                }
                Task::none()
            }
            Action::OpenChatFromNotification { id, chat_id } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.notifications
                        .retain(|n| n.id != id && n.chat_id != chat_id);
                    ws.section = crate::types::NavSection::Chats;
                }
                self.select_chat(chat_id)
            }
            Action::TrayTick => {
                let (unread, accent) = match &self.screen {
                    Screen::Workspace(ws) => {
                        let sum = ws.chats.iter().map(|c| c.unread_count).sum();
                        (sum, ws.accent_rgb)
                    }
                    _ => (0, self.accent_rgb),
                };
                let ev = self.tray.as_mut().and_then(|t| {
                    t.sync(unread, accent);
                    t.poll()
                });
                match ev {
                    Some(tray::TrayAction::ShowWindow) => {
                        self.window_hidden = false;
                        self.window_id.map_or_else(Task::none, |wid| {
                            Task::batch([
                                window::set_mode(wid, window::Mode::Windowed),
                                window::gain_focus(wid),
                            ])
                        })
                    }
                    Some(tray::TrayAction::Quit) => self.graceful_exit_task(),
                    None => Task::none(),
                }
            }
            Action::UpdateChatPermission {
                chat_id,
                permissions,
            } => {
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        let res = auth
                            .update_chat(
                                chat_id,
                                &UpdateChatRequest {
                                    name: None,
                                    show_history_for_new_members: None,
                                    permissions: Some(permissions),
                                },
                            )
                            .await
                            .map_err(|e| e.to_string());
                        Action::ChatUpdated(Box::new(res))
                    },
                    |m| m,
                )
            }
            Action::SendFinished {
                client_nonce,
                result,
            } => self.on_send_finished(&client_nonce, *result),
            Action::RetryOutbox => self.flush_outbox_task(),
            Action::OutboxFlushed(res) => self.on_outbox_flushed(&res),
            Action::BeginReply(id) => {
                self.begin_reply(id);
                operation::focus(iced::widget::Id::new(COMPOSER_INPUT_ID))
            }
            Action::CancelReply => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.reply_to = None;
                }
                Task::none()
            }
            Action::BeginEdit(id) => {
                self.begin_edit(id);
                operation::focus(iced::widget::Id::new(COMPOSER_INPUT_ID))
            }
            Action::CancelEdit => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.editing_message_id = None;
                    ws.clear_composer();
                }
                Task::none()
            }
            Action::EditFinished(res) => {
                self.on_edit_finished(*res);
                Task::none()
            }
            Action::TogglePin { message_id, pin } => self.pin_task(message_id, pin),
            Action::PinFinished {
                chat_id,
                message_id,
                pinned,
                result,
            } => self.on_pin_finished(chat_id, message_id, pinned, result),
            Action::RemoveMsg(id) => self.delete_message_task(id),
            Action::MsgRemoved {
                chat_id,
                message_id,
                result,
            } => {
                self.on_msg_removed(chat_id, message_id, result);
                Task::none()
            }
            Action::PickChatFiles => {
                let has_chat = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        ws.more_menu_open = false;
                        ws.selected_chat_id.is_some()
                    }
                    _ => false,
                };
                if !has_chat {
                    return super::Dispatch::Handled(
                        self.show_toast("Сначала выберите чат для отправки файла".to_owned()),
                    );
                }
                pick_chat_files_task()
            }
            Action::ChatFilesPicked(paths) => {
                if paths.is_empty() {
                    return super::Dispatch::Handled(Task::none());
                }
                let tasks: Vec<Task<Action>> = paths
                    .into_iter()
                    .map(|p| self.upload_path_task(p))
                    .collect();
                Task::batch(tasks)
            }
            Action::FileDropped(path) => self.handle_file_dropped(path),
            Action::UploadFinished {
                result,
                preview_bytes,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match result {
                        Ok(pending) => {
                            if let Some(bytes) = preview_bytes {
                                ws.pending_upload_thumbs.insert(
                                    pending.upload_token.clone(),
                                    iced::widget::image::Handle::from_bytes(bytes),
                                );
                            }
                            ws.status_note =
                                Some(format!("Файл прикреплён: {}", pending.file_name));
                            ws.pending_uploads.push(pending);
                        }
                        Err(err) => ws.status_note = Some(format!("Ошибка загрузки: {err}")),
                    }
                }
                Task::none()
            }
            Action::RemovePendingUpload(tok) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.pending_uploads.retain(|p| p.upload_token != tok);
                    ws.pending_upload_thumbs.remove(&tok);
                }
                Task::none()
            }
            Action::DownloadAttachment {
                download_url,
                file_name,
            } => self.open_or_download_attachment(download_url, file_name),
            Action::DownloadFinished {
                download_url,
                file_name,
                result,
            } => match result {
                Ok((path, size_bytes)) => {
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.downloaded_files
                            .insert(download_url.clone(), path.clone());
                    }
                    if let Some(cache) = self.cache.clone() {
                        let rec = messenger_client_core::cache::DownloadedFileRecord {
                            download_url,
                            local_path: path.display().to_string(),
                            file_name: file_name.clone(),
                            size_bytes,
                            downloaded_at: chrono::Utc::now(),
                        };
                        drop(tokio::spawn(async move {
                            let _ = cache.record_downloaded_file(&rec).await;
                        }));
                    }
                    self.show_toast(format!(
                        "Скачано: {file_name} (нажмите ещё раз, чтобы открыть)"
                    ))
                }
                Err(err) => self.show_toast(format!("Ошибка скачивания: {err}")),
            },
            Action::DownloadedFilesLoaded(map) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.downloaded_files = map;
                }
                Task::none()
            }
            Action::RevealFile(download_url) => {
                let path = match &self.screen {
                    Screen::Workspace(ws) => ws.downloaded_files.get(&download_url).cloned(),
                    _ => None,
                };
                if let Some(p) = path
                    && p.exists()
                {
                    reveal_local_path(&p);
                    Task::none()
                } else {
                    self.show_toast("Файл не найден на диске".to_owned())
                }
            }
            Action::ToggleVoicePlay {
                message_id,
                download_url,
                duration_ms,
            } => self.toggle_voice_play(message_id, download_url, duration_ms),
            Action::SeekVoice {
                message_id,
                download_url,
                duration_ms,
                fraction,
            } => self.seek_voice(message_id, download_url, duration_ms, fraction),
            Action::VoiceBytesLoaded {
                message_id,
                duration_ms,
                start_fraction,
                result,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.voice_loading_id = None;
                }
                match result {
                    Ok(bytes) => {
                        match self.voice_player.play_ogg_at(
                            message_id,
                            &bytes,
                            duration_ms,
                            start_fraction,
                        ) {
                            Ok(()) => {
                                let snap = self.voice_player.snapshot();
                                if let Screen::Workspace(ws) = &mut self.screen {
                                    ws.voice_cache.insert(message_id, bytes);
                                    ws.voice_playback = snap;
                                }
                                Task::none()
                            }
                            Err(err) => self.show_toast(err),
                        }
                    }
                    Err(err) => self.show_toast(format!("Не удалось загрузить аудио: {err}")),
                }
            }
            Action::VoiceTick => {
                let snap = self.voice_player.snapshot();
                if let Some(err) = snap.error {
                    let speed = self.voice_player.snapshot().speed;
                    self.voice_player.stop();
                    if let Screen::Workspace(ws) = &mut self.screen {
                        ws.voice_playback = audio::PlaybackSnapshot {
                            speed,
                            ..Default::default()
                        };
                    }
                    return super::Dispatch::Handled(self.show_toast(err));
                }
                let mut next_voice: Option<(MessageId, String, u32)> = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    if snap.finished {
                        let finished_id = snap.message_id;
                        let was_active =
                            finished_id.is_some() && ws.voice_playback.message_id == finished_id;
                        if was_active
                            && let Some(fid) = finished_id
                            && let Some(next_msg) =
                                ws.messages.iter().find(|m| m.id > fid && m.voice.is_some())
                            && let Some(v) = &next_msg.voice
                        {
                            next_voice = Some((next_msg.id, v.download_url.clone(), v.duration_ms));
                        }
                        ws.voice_playback = audio::PlaybackSnapshot {
                            speed: snap.speed,
                            ..Default::default()
                        };
                    } else {
                        ws.voice_playback = snap;
                    }
                }
                if let Some((next_id, url, dur_ms)) = next_voice {
                    self.voice_player.stop();
                    return super::Dispatch::Handled(self.toggle_voice_play(next_id, url, dur_ms));
                }
                Task::none()
            }
            Action::TranscribeVoice(message_id) => {
                let toggle_only = if let Screen::Workspace(ws) = &mut self.screen {
                    if ws.voice_transcripts.contains_key(&message_id) {
                        if !ws.voice_transcript_hidden.remove(&message_id) {
                            ws.voice_transcript_hidden.insert(message_id);
                        }
                        true
                    } else {
                        ws.voice_transcribing.insert(message_id);
                        false
                    }
                } else {
                    return super::Dispatch::Handled(Task::none());
                };
                if toggle_only {
                    return super::Dispatch::Handled(Task::none());
                }
                let Some(auth) = self.auth.clone() else {
                    return super::Dispatch::Handled(Task::none());
                };
                Task::perform(
                    async move {
                        let res = auth
                            .transcribe_voice(message_id)
                            .await
                            .map_err(|e| e.to_string());
                        Action::VoiceTranscribed {
                            message_id,
                            result: res,
                        }
                    },
                    |m| m,
                )
            }
            Action::VoiceTranscribed { message_id, result } => {
                let err_toast = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.voice_transcribing.remove(&message_id);
                    match result {
                        Ok(txt) => {
                            let display = if txt.trim().is_empty() {
                                "(речь не распознана)".to_owned()
                            } else {
                                txt
                            };
                            ws.voice_transcripts.insert(message_id, display);
                            ws.voice_transcript_hidden.remove(&message_id);
                            None
                        }
                        Err(err) => {
                            if err.contains("STT_NOT_CONFIGURED") {
                                Some(
                                    "Распознавание речи не настроено на сервере (укажите STT_API_URL)"
                                        .to_owned(),
                                )
                            } else {
                                Some(format!("Ошибка распознавания: {err}"))
                            }
                        }
                    }
                } else {
                    None
                };
                err_toast.map_or_else(Task::none, |m| self.show_toast(m))
            }
            Action::ToggleSearch => {
                let can_open = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.more_menu_open = false;
                    if ws.selected_chat_id.is_some() {
                        ws.panel_search.active = true;
                        ws.panel_search.scope = SearchScope::ThisChat;
                        ws.list_collapsed = false;
                        true
                    } else {
                        false
                    }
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
            Action::GlobalSearchQueryChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let was_open = ws.global_search_open;
                    ws.global_search_query.clone_from(&v);
                    ws.top_search.query = v;
                    if !was_open {
                        ws.top_search.scope = SearchScope::All;
                    }
                    ws.global_search_open = true;
                }
                self.run_panel_search_task(SearchOrigin::TopDropdown)
            }
            Action::OpenGlobalSearch => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.global_search_open = true;
                    ws.more_menu_open = false;
                    ws.emoji_picker_open = false;
                    ws.top_search.query.clone_from(&ws.global_search_query);
                }
                Task::batch([
                    operation::focus(iced::widget::Id::new(crate::GLOBAL_SEARCH_ID)),
                    self.run_panel_search_task(SearchOrigin::TopDropdown),
                ])
            }
            Action::CloseGlobalSearch => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.global_search_open = false;
                }
                Task::none()
            }
            other => return super::Dispatch::Pass(other),
        };
        super::Dispatch::Handled(task)
    }
}
