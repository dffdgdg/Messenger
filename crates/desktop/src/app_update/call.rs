//! Call lifecycle, audio device, reconnect, and call history transitions.

use std::collections::BTreeSet;
use std::time::Instant;

use iced::Task;
use messenger_protocol::enums::ChatType;
use messenger_protocol::ws::ClientEvent;

use crate::MessengerApp;
use crate::actions::Action;
use crate::call_audio;
use crate::helpers::save_audio_pref;
use crate::types::{ActiveCallSession, ActiveModal, CallSidePanel, NavSection, Screen};

impl MessengerApp {
    #[expect(
        clippy::too_many_lines,
        reason = "domain action dispatcher for calls and call history"
    )]
    pub(super) fn try_update_call(&mut self, action: Action) -> super::Dispatch {
        let task = match action {
            Action::StartOrOpenCall => self.start_or_open_call_task(),
            Action::JoinActiveCall(call_id) => self.join_call_task(call_id),
            Action::AcceptIncomingCall { call_id, chat_id } => {
                self.sounds.stop_ringtone();
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.incoming_call = None;
                }
                self.join_call_for_chat_task(chat_id, call_id)
            }
            Action::DeclineIncomingCall => {
                self.sounds.stop_ringtone();
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.incoming_call = None;
                }
                Task::none()
            }
            Action::OpenAudioDevicePicker { is_input } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    if is_input {
                        ws.audio_input_devices = call_audio::list_input_devices();
                    } else {
                        ws.audio_output_devices = call_audio::list_output_devices();
                    }
                    ws.modal = ActiveModal::AudioDevicePicker { is_input };
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                Task::none()
            }
            Action::OpenCallAudioSettings => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audio_input_devices = call_audio::list_input_devices();
                    ws.audio_output_devices = call_audio::list_output_devices();
                    ws.modal = ActiveModal::CallAudioSettings;
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                Task::none()
            }
            Action::SelectAudioDevice { is_input, device } => {
                let mut applied_live = false;
                if let Some(handle) = self.call_audio.as_ref() {
                    if is_input {
                        handle.set_input_device(device.clone());
                    } else {
                        handle.set_output_device(device.clone());
                    }
                    applied_live = true;
                }
                if let Screen::Workspace(ws) = &mut self.screen {
                    if is_input {
                        ws.selected_input_device = device;
                    } else {
                        ws.selected_output_device = device;
                    }
                    save_audio_pref(
                        self.profile_suffix.as_deref(),
                        ws.selected_input_device.as_deref(),
                        ws.selected_output_device.as_deref(),
                    );
                    if !matches!(ws.modal, ActiveModal::CallAudioSettings) {
                        ws.modal = ActiveModal::None;
                    }
                    ws.status_note = Some(if applied_live {
                        "Аудиоустройство переключено".to_owned()
                    } else {
                        "Аудиоустройство сохранено".to_owned()
                    });
                }
                Task::none()
            }
            Action::RefreshAudioDevices => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.audio_input_devices = call_audio::list_input_devices();
                    ws.audio_output_devices = call_audio::list_output_devices();
                    ws.status_note = Some("Список устройств обновлён".to_owned());
                }
                Task::none()
            }
            Action::SetParticipantVolume { user_id, volume } => {
                let clamped = volume.clamp(0.0, 1.5);
                if let Screen::Workspace(ws) = &mut self.screen {
                    if (clamped - 1.0).abs() <= 0.01 {
                        ws.call_volumes.remove(&user_id);
                    } else {
                        ws.call_volumes.insert(user_id, clamped);
                    }
                    ws.ui_state_dirty = true;
                    if let Some(call) = &mut ws.active_call {
                        call.participant_volumes.insert(user_id, clamped);
                    }
                }
                if let Some(handle) = self.call_audio.as_ref()
                    && let Ok(uid_u64) = u64::try_from(user_id.get())
                {
                    handle.set_peer_volume(uid_u64, clamped);
                }
                Task::none()
            }
            Action::ToggleMuteParticipant(user_id) => {
                let mut next_vol = 0.0_f32;
                if let Screen::Workspace(ws) = &mut self.screen {
                    let cur = ws
                        .active_call
                        .as_ref()
                        .and_then(|c| c.participant_volumes.get(&user_id).copied())
                        .or_else(|| ws.call_volumes.get(&user_id).copied())
                        .unwrap_or(1.0);
                    next_vol = if cur <= 0.01 { 1.0 } else { 0.0 };
                    if (next_vol - 1.0).abs() <= 0.01 {
                        ws.call_volumes.remove(&user_id);
                    } else {
                        ws.call_volumes.insert(user_id, next_vol);
                    }
                    ws.ui_state_dirty = true;
                    if let Some(call) = &mut ws.active_call {
                        call.participant_volumes.insert(user_id, next_vol);
                    }
                }
                if let Some(handle) = self.call_audio.as_ref()
                    && let Ok(uid_u64) = u64::try_from(user_id.get())
                {
                    handle.set_peer_volume(uid_u64, next_vol);
                }
                Task::none()
            }
            Action::ReconnectCallAudio => {
                if let Some(handle) = self.call_audio.as_ref() {
                    handle.request_reconnect();
                }
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.reconnect_attempt = call.reconnect_attempt.max(1);
                    ws.status_note = Some("Переподключение аудиоканала...".to_owned());
                }
                Task::none()
            }
            Action::ActiveCallSynced { call_id, result } => {
                let mut clear_audio = false;
                if let Screen::Workspace(ws) = &mut self.screen {
                    match result {
                        Ok(Some(state)) if state.call_id == call_id => {
                            if let Some(active) = &mut ws.active_call
                                && active.call_id == call_id
                            {
                                active.participants = state.participant_ids;
                                let mut muted_set: BTreeSet<_> =
                                    state.muted_user_ids.into_iter().collect();
                                if active.muted {
                                    muted_set.insert(ws.user.id);
                                } else {
                                    muted_set.remove(&ws.user.id);
                                }
                                active.muted_user_ids = muted_set;
                                active.speaking_user_ids.retain(|uid| {
                                    active.participants.contains(uid)
                                        && !active.muted_user_ids.contains(uid)
                                });
                            }
                        }
                        Ok(_) => {
                            if ws
                                .active_call
                                .as_ref()
                                .is_some_and(|c| c.call_id == call_id)
                            {
                                ws.active_call = None;
                                clear_audio = true;
                                if ws.section == NavSection::Call {
                                    ws.section = NavSection::Chats;
                                }
                                ws.status_note = Some("Звонок завершён".to_owned());
                            }
                        }
                        Err(_) => {}
                    }
                }
                if clear_audio {
                    self.call_audio = None;
                    self.screen_share = None;
                }
                Task::none()
            }
            Action::CallJoined { chat_id, result } => {
                let mut load_call_id = None;
                let mut input_dev = None;
                let mut output_dev = None;
                let mut initial_volumes = std::collections::HashMap::new();
                if let Screen::Workspace(ws) = &mut self.screen {
                    match *result {
                        Ok(creds) => {
                            let source = ws
                                .incoming_call
                                .as_ref()
                                .filter(|c| c.call_id == creds.call_id)
                                .or(ws.chat_active_call.as_ref());
                            let (participants, muted_user_ids) = source.map_or_else(
                                || (vec![ws.user.id], BTreeSet::new()),
                                |s| {
                                    (
                                        s.participant_ids.clone(),
                                        s.muted_user_ids.iter().copied().collect(),
                                    )
                                },
                            );
                            ws.incoming_call = None;
                            input_dev.clone_from(&ws.selected_input_device);
                            output_dev.clone_from(&ws.selected_output_device);
                            for (&uid, &vol) in &ws.call_volumes {
                                if let Ok(uid_u64) = u64::try_from(uid.get()) {
                                    initial_volumes.insert(uid_u64, vol);
                                }
                            }
                            load_call_id = Some(creds.call_id);
                            ws.active_call = Some(ActiveCallSession {
                                call_id: creds.call_id,
                                chat_id,
                                participants,
                                muted_user_ids,
                                speaking_user_ids: BTreeSet::new(),
                                side_panel: CallSidePanel::Chat,
                                chat_messages: Vec::new(),
                                chat_input: String::new(),
                                unread_chat_count: 0,
                                participant_volumes: ws.call_volumes.clone(),
                                started_at: Instant::now(),
                                elapsed_secs: 0,
                                muted: false,
                                rnnoise_enabled: true,
                                local_speaking: false,
                                local_input_level: 0.0,
                                audio_connected: false,
                                reconnect_attempt: 0,
                                speaking_hold_ticks: 0,
                                media_note: None,
                                presentation: None,
                                share_menu_open: false,
                                stage_collapsed: false,
                                strip_hidden: false,
                                pending_takeover: None,
                                screen_frame: None,
                                screen_upload_started: None,
                                pip_open: false,
                                screen_fps_actual: 0,
                                screen_fps_frames: 0,
                                screen_fps_window: None,
                                poker_topic_draft: String::new(),
                            });
                            ws.section = NavSection::Call;
                        }
                        Err(err) => {
                            let friendly = if err.contains("SFU calls are not configured") {
                                "Сервер звонков (LiveKit) не запущен. Для теста запустите: docker compose -f deploy/docker-compose.yml --env-file deploy/.env --profile calls up -d".to_owned()
                            } else {
                                format!("Звонок недоступен: {err}")
                            };
                            ws.status_note = Some(friendly);
                        }
                    }
                }
                if let Some(call_id) = load_call_id {
                    self.sounds.stop_ringtone();
                    let _ = self.sounds.play(crate::sounds::SoundEvent::CallJoin);
                    let mut tasks = vec![
                        self.load_call_chat_task(call_id),
                        self.load_call_presentation_task(call_id),
                    ];
                    let wiring = call_audio::CallAudioHandle::spawn(
                        false,
                        true,
                        input_dev,
                        output_dev,
                        initial_volumes,
                    );
                    self.call_audio = Some(wiring.handle);
                    let (screen_wiring, screen_in_tx) =
                        crate::screen_share::ScreenShareHandle::spawn();
                    self.screen_share = Some(screen_wiring.handle);
                    if let Some(auth) = self.auth.clone() {
                        let auth_screen = std::sync::Arc::clone(&auth);
                        tasks.push(Task::perform(
                            async move {
                                messenger_client_core::ws::run_call_audio_ws(
                                    auth,
                                    call_id,
                                    wiring.outbound_rx,
                                    wiring.inbound_tx,
                                    wiring.connected,
                                    wiring.reconnect_attempt,
                                    wiring.reconnect_rx,
                                    wiring.shutdown_rx,
                                )
                                .await;
                                Action::Noop
                            },
                            |m| m,
                        ));
                        tasks.push(Task::perform(
                            async move {
                                messenger_client_core::ws::run_call_screen_ws(
                                    auth_screen,
                                    call_id,
                                    screen_wiring.outbound_rx,
                                    screen_in_tx,
                                    screen_wiring.ws_shutdown_rx,
                                )
                                .await;
                                Action::Noop
                            },
                            |m| m,
                        ));
                    }
                    return super::Dispatch::Handled(Task::batch(tasks));
                }
                Task::none()
            }
            Action::ToggleCallMute => {
                let mut outbound = None;
                let mut next_muted = None;
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.muted = !call.muted;
                    next_muted = Some(call.muted);
                    if call.muted {
                        call.muted_user_ids.insert(ws.user.id);
                        call.speaking_user_ids.remove(&ws.user.id);
                        call.local_speaking = false;
                        call.speaking_hold_ticks = 0;
                    } else {
                        call.muted_user_ids.remove(&ws.user.id);
                    }
                    outbound = Some(ClientEvent::CallMediaState {
                        call_id: call.call_id,
                        is_muted: call.muted,
                        is_speaking: call.local_speaking,
                    });
                }
                if let (Some(m), Some(handle)) = (next_muted, self.call_audio.as_ref()) {
                    handle.set_muted(m);
                    let _ = self.sounds.play(if m {
                        crate::sounds::SoundEvent::MicMute
                    } else {
                        crate::sounds::SoundEvent::MicUnmute
                    });
                }
                if let (Some(ev), Some(tx)) = (outbound, self.ws_outbound.as_ref()) {
                    let _ = tx.try_send(ev);
                }
                Task::none()
            }
            Action::ToggleCallRnnoise => {
                let mut next_rn = None;
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.rnnoise_enabled = !call.rnnoise_enabled;
                    next_rn = Some(call.rnnoise_enabled);
                }
                if let (Some(rn), Some(handle)) = (next_rn, self.call_audio.as_ref()) {
                    handle.set_rnnoise(rn);
                }
                Task::none()
            }
            Action::SetCallSidePanel(panel) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.side_panel = if call.side_panel == panel {
                        CallSidePanel::None
                    } else {
                        panel
                    };
                    if call.side_panel == CallSidePanel::Chat {
                        call.unread_chat_count = 0;
                    }
                }
                Task::none()
            }
            Action::CallChatInputChanged(v) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.chat_input = v;
                }
                Task::none()
            }
            Action::SendCallChat => self.send_call_chat_task(),
            Action::CallChatLoaded { call_id, result } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                    && call.call_id == call_id
                    && let Ok(msgs) = result
                {
                    for m in msgs {
                        if !call
                            .chat_messages
                            .iter()
                            .any(|existing| existing.id == m.id)
                        {
                            call.chat_messages.push(m);
                        }
                    }
                }
                Task::none()
            }
            Action::CallChatSent { call_id, result } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    match result {
                        Ok(msg) => {
                            if let Some(call) = &mut ws.active_call
                                && call.call_id == call_id
                                && !call.chat_messages.iter().any(|m| m.id == msg.id)
                            {
                                call.chat_messages.push(msg);
                            }
                        }
                        Err(err) => {
                            ws.status_note = Some(format!("Чат звонка: {err}"));
                        }
                    }
                }
                Task::none()
            }
            Action::LeaveCall => {
                self.sounds.stop_ringtone();
                let _ = self.sounds.play(crate::sounds::SoundEvent::CallLeave);
                self.call_audio = None;
                self.screen_share = None;
                self.leave_call_task()
            }
            Action::CallLeft(res) => {
                self.sounds.stop_ringtone();
                self.call_audio = None;
                self.screen_share = None;
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.active_call = None;
                    ws.screen_pending_source_id = None;
                    ws.board.reset_for_no_call();
                    if ws.section == NavSection::Call {
                        ws.section = NavSection::Chats;
                    }
                    if let Err(err) = res {
                        ws.status_note = Some(err);
                    }
                }
                Task::none()
            }
            Action::CallTick => {
                let (audio_connected, reconnect_attempt, raw_speaking, input_level, audio_err) =
                    self.call_audio
                        .as_ref()
                        .map_or((false, 0, false, 0.0, None), |h| {
                            (
                                h.is_connected(),
                                h.reconnect_attempt(),
                                h.is_speaking(),
                                h.input_level(),
                                h.take_error(),
                            )
                        });
                let mut outbound = None;
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.elapsed_secs = call.started_at.elapsed().as_secs();
                    call.audio_connected = audio_connected;
                    call.reconnect_attempt = reconnect_attempt;
                    call.local_input_level = input_level;
                    if let Some(err) = audio_err {
                        call.media_note = Some(err);
                    }
                    let next_speaking = if call.muted {
                        call.speaking_hold_ticks = 0;
                        false
                    } else if raw_speaking {
                        call.speaking_hold_ticks = 3;
                        true
                    } else if call.speaking_hold_ticks > 0 {
                        call.speaking_hold_ticks -= 1;
                        true
                    } else {
                        false
                    };
                    if next_speaking != call.local_speaking {
                        call.local_speaking = next_speaking;
                        if next_speaking {
                            call.speaking_user_ids.insert(ws.user.id);
                        } else {
                            call.speaking_user_ids.remove(&ws.user.id);
                        }
                        outbound = Some(ClientEvent::CallMediaState {
                            call_id: call.call_id,
                            is_muted: call.muted,
                            is_speaking: next_speaking,
                        });
                    }
                }
                if let (Some(ev), Some(tx)) = (outbound, self.ws_outbound.as_ref()) {
                    let _ = tx.try_send(ev);
                }
                Task::none()
            }
            Action::CloseModal => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.modal = ActiveModal::None;
                    ws.picker = None;
                }
                Task::none()
            }
            Action::DismissToast => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.status_note = None;
                }
                Task::none()
            }
            Action::StartCallWithUser(uid) => {
                let existing = match &self.screen {
                    Screen::Workspace(ws) => ws
                        .chats
                        .iter()
                        .find(|c| c.chat_type == ChatType::Direct && c.peer_user_id == Some(uid))
                        .map(|c| c.id),
                    _ => None,
                };
                if let Some(cid) = existing {
                    let t1 = self.select_chat(cid);
                    let t2 = self.start_or_open_call_task();
                    Task::batch([t1, t2])
                } else {
                    self.create_direct_with(uid)
                }
            }
            Action::StartCallForChat(chat_id) => self.start_call_for_chat_task(chat_id),
            Action::JoinCallFromHistory { chat_id, call_id } => {
                self.join_call_for_chat_task(chat_id, call_id)
            }
            Action::SetCallHistoryFilter(filter) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.call_history_filter = filter;
                    ws.call_history_loading = true;
                    ws.call_history_error = None;
                }
                self.load_call_history_task(filter, None)
            }
            Action::RefreshCallHistory => {
                let filter = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        ws.call_history_loading = true;
                        ws.call_history_error = None;
                        ws.call_history_filter
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                self.load_call_history_task(filter, None)
            }
            Action::LoadMoreCallHistory => {
                let (filter, before) = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        if ws.call_history_loading || !ws.call_history_has_more {
                            return super::Dispatch::Handled(Task::none());
                        }
                        ws.call_history_loading = true;
                        (
                            ws.call_history_filter,
                            ws.call_history.last().map(|item| item.started_at),
                        )
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                self.load_call_history_task(filter, before)
            }
            Action::CallHistoryLoaded {
                append,
                filter,
                result,
            } => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    if ws.call_history_filter != filter {
                        return super::Dispatch::Handled(Task::none());
                    }
                    ws.call_history_loading = false;
                    match result {
                        Ok(items) => {
                            ws.call_history_error = None;
                            ws.call_history_has_more = items.len() >= 50;
                            if append {
                                let existing_ids: std::collections::BTreeSet<uuid::Uuid> =
                                    ws.call_history.iter().map(|i| i.call_id).collect();
                                for item in items {
                                    if !existing_ids.contains(&item.call_id) {
                                        ws.call_history.push(item);
                                    }
                                }
                            } else {
                                ws.call_history = items;
                            }
                        }
                        Err(err) => {
                            ws.call_history_error = Some(err);
                        }
                    }
                }
                Task::none()
            }
            Action::ToggleShareMenu => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.share_menu_open = !call.share_menu_open;
                }
                Task::none()
            }
            Action::CloseShareMenu => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.share_menu_open = false;
                }
                Task::none()
            }
            Action::StartCallPresentation { kind, force } => {
                let call_id = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call) = &mut ws.active_call else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        call.share_menu_open = false;
                        call.pending_takeover = None;
                        call.call_id
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                self.set_call_presentation_task(call_id, kind, force)
            }
            Action::StopCallPresentation => {
                let call_id = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call) = &mut ws.active_call else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        call.share_menu_open = false;
                        call.pending_takeover = None;
                        call.call_id
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                self.stop_call_presentation_task(call_id)
            }
            Action::CancelTakeoverPresentation => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.pending_takeover = None;
                    ws.screen_pending_source_id = None;
                }
                Task::none()
            }
            Action::OpenScreenSourcePicker => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    if let Some(call) = &mut ws.active_call {
                        call.share_menu_open = false;
                    }
                    ws.screen_sources.clear();
                    ws.screen_sources_loading = true;
                    ws.modal = ActiveModal::ScreenSourcePicker;
                    ws.anim.modal = 0.0;
                    ws.anim.last_tick = None;
                }
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(crate::screen_share::list_sources)
                            .await
                            .unwrap_or_default()
                    },
                    Action::ScreenSourcesLoaded,
                )
            }
            Action::ScreenSourcesLoaded(sources) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.screen_sources = sources;
                    ws.screen_sources_loading = false;
                }
                Task::none()
            }
            Action::SelectScreenSource(source_id) => {
                let call_id = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        ws.modal = ActiveModal::None;
                        ws.screen_pending_source_id = Some(source_id);
                        let Some(call) = &mut ws.active_call else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        call.share_menu_open = false;
                        call.pending_takeover = None;
                        call.call_id
                    }
                    _ => return super::Dispatch::Handled(Task::none()),
                };
                self.set_call_presentation_task(
                    call_id,
                    messenger_protocol::call::CallPresentationKind::Screen,
                    false,
                )
            }
            Action::SetScreenPreset(preset) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.screen_preset = preset;
                }
                Task::none()
            }
            Action::SetScreenTimeLimit(limit) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.screen_time_limit = limit;
                }
                Task::none()
            }
            Action::ToggleScreenShareAudio => {
                let live_screen_audio = if let Screen::Workspace(ws) = &mut self.screen {
                    ws.screen_share_audio = !ws.screen_share_audio;
                    let presenting_screen = ws.active_call.as_ref().is_some_and(|c| {
                        c.presentation.as_ref().is_some_and(|p| {
                            p.kind == messenger_protocol::call::CallPresentationKind::Screen
                                && p.presenter_id == ws.user.id
                        })
                    });
                    presenting_screen.then_some(ws.screen_share_audio)
                } else {
                    None
                };
                if let (Some(enabled), Some(audio)) = (live_screen_audio, self.call_audio.as_ref())
                {
                    audio.set_screen_audio(enabled);
                }
                Task::none()
            }
            Action::ScreenTick => {
                let mut expired_call_id = None;
                let mut to_allocate = None;
                let now = Instant::now();
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    // Guard against an unexpected dropped upload callback.
                    if call
                        .screen_upload_started
                        .is_some_and(|t| now.duration_since(t) >= std::time::Duration::from_secs(2))
                    {
                        call.screen_upload_started = None;
                    }
                    if call.screen_upload_started.is_none()
                        && let Some(frame) = self
                            .screen_share
                            .as_ref()
                            .and_then(crate::screen_share::ScreenShareHandle::take_latest_frame)
                        && call.presentation.as_ref().is_some_and(|p| {
                            p.kind == messenger_protocol::call::CallPresentationKind::Screen
                                && p.presenter_id == frame.presenter_id
                        })
                    {
                        call.screen_upload_started = Some(now);
                        to_allocate = Some(frame);
                    }
                    if let Some(pres) = &call.presentation
                        && pres.kind == messenger_protocol::call::CallPresentationKind::Screen
                        && pres.presenter_id == ws.user.id
                        && pres.expires_at.is_some_and(|exp| chrono::Utc::now() >= exp)
                    {
                        expired_call_id = Some(call.call_id);
                    }
                }
                let mut tasks = Vec::new();
                if let Some(frame) = to_allocate {
                    let handle = frame.handle.clone();
                    tasks.push(iced::widget::image::allocate(handle).map(move |result| {
                        Action::ScreenFrameReady {
                            frame: frame.clone(),
                            result,
                        }
                    }));
                }
                if let Some(cid) = expired_call_id {
                    tasks.push(self.show_toast(
                        "Лимит показа экрана истёк — трансляция остановлена".to_owned(),
                    ));
                    tasks.push(self.stop_call_presentation_task(cid));
                }
                if tasks.is_empty() {
                    Task::none()
                } else {
                    Task::batch(tasks)
                }
            }
            Action::ScreenFrameReady { mut frame, result } => {
                let mut next_allocate = None;
                let now = Instant::now();
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.screen_upload_started = None;
                    if let Ok(allocation) = result
                        && call.presentation.as_ref().is_some_and(|p| {
                            p.kind == messenger_protocol::call::CallPresentationKind::Screen
                                && p.presenter_id == frame.presenter_id
                        })
                    {
                        // Pre-allocated GPU texture guarantees zero blank-frame flashes on swap.
                        frame.allocation = Some(allocation);
                        call.screen_frame = Some(frame);
                        let win_start = call.screen_fps_window.get_or_insert(now);
                        call.screen_fps_frames = call.screen_fps_frames.saturating_add(1);
                        let elapsed = now.duration_since(*win_start);
                        if elapsed >= std::time::Duration::from_secs(1) {
                            let secs = elapsed.as_secs_f32().max(0.001);
                            #[expect(
                                clippy::cast_possible_truncation,
                                clippy::cast_sign_loss,
                                clippy::cast_precision_loss,
                                reason = "FPS counter bounded to 0..=60"
                            )]
                            let fps =
                                ((call.screen_fps_frames as f32) / secs).round().min(60.0) as u8;
                            call.screen_fps_actual = fps;
                            call.screen_fps_frames = 0;
                            call.screen_fps_window = Some(now);
                        }
                    }
                    // Immediately pipeline the next queued frame without waiting for ScreenTick.
                    if let Some(next_frame) = self
                        .screen_share
                        .as_ref()
                        .and_then(crate::screen_share::ScreenShareHandle::take_latest_frame)
                        && call.presentation.as_ref().is_some_and(|p| {
                            p.kind == messenger_protocol::call::CallPresentationKind::Screen
                                && p.presenter_id == next_frame.presenter_id
                        })
                    {
                        call.screen_upload_started = Some(now);
                        next_allocate = Some(next_frame);
                    }
                }
                if let Some(next_frame) = next_allocate {
                    let handle = next_frame.handle.clone();
                    iced::widget::image::allocate(handle).map(move |res| Action::ScreenFrameReady {
                        frame: next_frame.clone(),
                        result: res,
                    })
                } else {
                    Task::none()
                }
            }
            Action::OpenStagePip => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.stage_pip
                        .ensure_in_bounds(ws.window_width, ws.window_height);
                    if let Some(call) = &mut ws.active_call
                        && call.presentation.is_some()
                    {
                        call.pip_open = true;
                        call.stage_collapsed = true;
                        ws.board.open = false;
                    }
                }
                Task::none()
            }
            Action::ExpandStagePip => {
                let need_board = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        ws.stage_pip.drag_mode = None;
                        if let Some(call) = &mut ws.active_call {
                            call.pip_open = false;
                            call.stage_collapsed = false;
                            ws.section = NavSection::Call;
                            let is_wb = matches!(
                                call.presentation.as_ref().map(|p| &p.kind),
                                Some(messenger_protocol::call::CallPresentationKind::Whiteboard)
                            );
                            ws.board.open = is_wb;
                            if is_wb && ws.board.loaded_for_call != Some(call.call_id) {
                                ws.board.loaded_for_call = Some(call.call_id);
                                Some(call.call_id)
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                need_board.map_or_else(Task::none, |cid| self.load_call_board_task(cid))
            }
            Action::CloseStagePip => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.stage_pip.drag_mode = None;
                    if let Some(call) = &mut ws.active_call {
                        call.pip_open = false;
                    }
                }
                Task::none()
            }
            Action::PipDragStart(mode) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.stage_pip
                        .ensure_in_bounds(ws.window_width, ws.window_height);
                    ws.stage_pip.drag_mode = Some(mode);
                    ws.stage_pip.drag_start_cursor = None;
                    ws.stage_pip.drag_start_rect = (
                        ws.stage_pip.x,
                        ws.stage_pip.y,
                        ws.stage_pip.width,
                        ws.stage_pip.height,
                    );
                }
                Task::none()
            }
            Action::PipDragMove(pos) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    let pip = &mut ws.stage_pip;
                    if let Some(mode) = pip.drag_mode {
                        let start = *pip.drag_start_cursor.get_or_insert(pos);
                        let dx = pos.x - start.x;
                        let dy = pos.y - start.y;
                        let (sx, sy, sw, sh) = pip.drag_start_rect;
                        match mode {
                            crate::types::PipDragMode::Move => {
                                pip.x = sx + dx;
                                pip.y = sy + dy;
                            }
                            crate::types::PipDragMode::Resize => {
                                pip.width = sw + dx;
                                pip.height = sh + dy;
                            }
                        }
                        pip.ensure_in_bounds(ws.window_width, ws.window_height);
                    }
                }
                Task::none()
            }
            Action::PipDragEnd => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.stage_pip.drag_mode = None;
                }
                Task::none()
            }
            Action::PokerTopicDraftChanged(val) => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.poker_topic_draft = val;
                }
                Task::none()
            }
            Action::CallActivitySend(act) => {
                let call_id = match &self.screen {
                    Screen::Workspace(ws) => ws.active_call.as_ref().map(|c| c.call_id),
                    _ => None,
                };
                call_id.map_or_else(Task::none, |cid| self.send_call_activity_task(cid, act))
            }
            Action::CallActivityUpdated { call_id, result } => match result {
                Ok(pres) => self.apply_call_presentation_state(call_id, Some(&pres)),
                Err(err) => self.show_toast(format!("Ошибка активности: {err}")),
            },
            Action::ToggleStageCollapsed => {
                let need_board = match &mut self.screen {
                    Screen::Workspace(ws) => {
                        let Some(call) = &mut ws.active_call else {
                            return super::Dispatch::Handled(Task::none());
                        };
                        call.stage_collapsed = !call.stage_collapsed;
                        let is_wb = matches!(
                            call.presentation.as_ref().map(|p| &p.kind),
                            Some(messenger_protocol::call::CallPresentationKind::Whiteboard)
                        );
                        ws.board.open = is_wb && !call.stage_collapsed;
                        if ws.board.open && ws.board.loaded_for_call != Some(call.call_id) {
                            ws.board.loaded_for_call = Some(call.call_id);
                            Some(call.call_id)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                need_board.map_or_else(Task::none, |cid| self.load_call_board_task(cid))
            }
            Action::ToggleStripHidden => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && let Some(call) = &mut ws.active_call
                {
                    call.strip_hidden = !call.strip_hidden;
                }
                Task::none()
            }
            Action::CallPresentationLoaded { call_id, result } => match result {
                Ok(pres) => self.apply_call_presentation_state(call_id, pres.as_ref()),
                Err(_) => Task::none(),
            },
            Action::CallPresentationChanged {
                call_id,
                attempted_kind,
                result,
            } => match result {
                Ok(pres) => self.apply_call_presentation_state(call_id, Some(&pres)),
                Err(err) => {
                    let is_conflict = err.contains("другой участник")
                        || err.contains("409")
                        || err.to_lowercase().contains("conflict");
                    if let Screen::Workspace(ws) = &mut self.screen
                        && let Some(call) = &mut ws.active_call
                        && call.call_id == call_id
                        && is_conflict
                    {
                        call.pending_takeover = Some(attempted_kind);
                        return super::Dispatch::Handled(Task::none());
                    }
                    self.show_toast(format!("Не удалось включить показ: {err}"))
                }
            },
            Action::CallPresentationStopped { call_id, result } => match result {
                Ok(()) => self.apply_call_presentation_state(call_id, None),
                Err(err) => self.show_toast(format!("Не удалось остановить показ: {err}")),
            },
            Action::BoardLoaded { call_id, result } => {
                if let Screen::Workspace(ws) = &mut self.screen
                    && ws
                        .active_call
                        .as_ref()
                        .is_some_and(|c| c.call_id == call_id)
                {
                    match result {
                        Ok(items) => {
                            ws.board.elements = items;
                            ws.board.loaded_for_call = Some(call_id);
                        }
                        Err(err) => {
                            ws.board.loaded_for_call = None;
                            ws.status_note = Some(format!("Не удалось загрузить доску: {err}"));
                        }
                    }
                }
                Task::none()
            }
            Action::BoardSetTool(tool) => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.board.tool = tool;
                    if tool != crate::whiteboard::BoardTool::Select {
                        ws.board.selected_id = None;
                    }
                    if tool != crate::whiteboard::BoardTool::Text {
                        ws.board.pending_text_pos = None;
                        ws.board.pending_text_input.clear();
                    }
                }
                Task::none()
            }
            other => return super::Dispatch::Pass(other),
        };
        super::Dispatch::Handled(task)
    }
}
