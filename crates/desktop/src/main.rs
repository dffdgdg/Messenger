#![cfg_attr(all(target_os = "windows", not(test)), windows_subsystem = "windows")]

//! **`ВнутрьСеть`** desktop client (`Iced` 0.14) over headless `messenger-client-core`.
//!
//! Run multiple side-by-side accounts locally via `MESSENGER_PROFILE`:
//! ```powershell
//! $env:MESSENGER_PROFILE = "alice"; cargo run -p messenger-desktop
//! $env:MESSENGER_PROFILE = "bob";   cargo run -p messenger-desktop
//! ```

mod actions;
mod app_tasks;
mod app_update;
mod app_ws;
mod audio;
mod call_audio;
mod emoji_picker;
mod format;
mod gif_anim;
mod helpers;
mod icons;
mod rich_text;
mod screen_share;
mod sounds;
mod style;
mod tray;
mod types;
mod ui_state;
mod view_chat;
mod view_pages;
mod view_shell;
mod whiteboard;
mod whiteboard_export;

pub(crate) use actions::Action;
pub(crate) use helpers::known_chat_members;
pub(crate) use types::{
    ActiveCallSession, ActiveModal, AddEmployeeDraft, AdminSection, AuditLogFilter, CallSidePanel,
    ChangePasswordDraft, ChatFolder, ChatListFilter, ColorPickerDraft, CreateDeptDraft,
    DeptViewMode, DrawerMode, EditEmployeeDraft, EmployeeField, KanbanFilterMode, LightboxState,
    MessengerApp, NavSection, PanelSearchState, PasswordField, PickerItemId, PickerState,
    PickerTarget, PollDraft, ProfileEditSection, ResizePanel, ResponsiveLayout, Screen,
    SearchOrigin, SearchScope, UiAnim, Workspace, WsStatus,
};

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use iced::{Element, Event, Size, Subscription, Task, Theme, keyboard, mouse, system, window};
use messenger_client_core::ClientConfig;
use messenger_client_core::auth::AuthSessionManager;
use messenger_client_core::cache::{LocalCache, OutboxItem, OutboxStatus};
use messenger_client_core::ws::spawn_ws_loop_with_outbound;
use messenger_protocol::enums::{ChatType, UiTheme};
use messenger_protocol::ids::{ChatId, DepartmentId, UserId};
use messenger_protocol::message::MessageFileDto;
use messenger_protocol::user::{UserSettingsDto, UserSummaryDto};
use tokio::sync::{mpsc, watch};
use uuid::Uuid;

use crate::helpers::{
    cache_path_for, load_accent_pref, load_audio_pref, make_storage, save_active_draft_to_map,
};

pub(crate) const DEFAULT_SERVER_URL: &str = "http://127.0.0.1:8080";
pub(crate) const HISTORY_PAGE_SIZE: u32 = 30;
pub(crate) const MAX_AVATAR_CACHE_ITEMS: usize = 128;

pub(crate) const CHAT_FEED_ID: &str = "chat_feed";
pub(crate) const COMPOSER_INPUT_ID: &str = "composer_input";
pub(crate) const GLOBAL_SEARCH_ID: &str = "global_search";
pub(crate) const PANEL_SEARCH_ID: &str = "panel_search";
pub(crate) const EMOJI_SCROLL_ID: &str = "emoji_scroll";
pub(crate) const LOGIN_USER_ID: &str = "login_user";

pub fn main() -> iced::Result {
    let profile = std::env::var("MESSENGER_PROFILE")
        .ok()
        .filter(|s| !s.trim().is_empty());
    let win = ui_state::load_window_state(profile.as_deref());
    let accent_rgb = load_accent_pref(profile.as_deref());
    let app_icon =
        window::icon::from_rgba(tray::render_tray_icon_rgba(false, accent_rgb), 32, 32).ok();
    iced::application(MessengerApp::boot, MessengerApp::update, MessengerApp::view)
        .title(MessengerApp::title)
        .theme(MessengerApp::theme)
        .subscription(MessengerApp::subscription)
        .default_font(style::APP_FONT)
        .font(icons::FLUENT_ICON_FONT_BYTES)
        .font(icons::FLUENT_FILLED_FONT_BYTES)
        .window(window::Settings {
            size: Size::new(win.width, win.height),
            min_size: Some(Size::new(360.0, 480.0)),
            position: window::Position::Centered,
            decorations: false,
            resizable: true,
            exit_on_close_request: false,
            icon: app_icon,
            ..Default::default()
        })
        .run()
}

impl MessengerApp {
    pub(crate) fn title(&self) -> String {
        self.profile_suffix
            .as_deref()
            .map_or_else(|| "ВнутрьСеть".to_owned(), |p| format!("ВнутрьСеть — {p}"))
    }

    pub(crate) fn effective_theme(&self) -> UiTheme {
        match &self.screen {
            Screen::Workspace(ws) => match ws.settings.theme {
                UiTheme::System => {
                    if self.system_mode == iced::theme::Mode::Dark {
                        UiTheme::Dark
                    } else {
                        UiTheme::Light
                    }
                }
                other => other,
            },
            _ => UiTheme::Light,
        }
    }

    pub(crate) fn theme(&self) -> Theme {
        match self.effective_theme() {
            UiTheme::Dark | UiTheme::Colored => Theme::Dark,
            UiTheme::Light | UiTheme::System => Theme::Light,
        }
    }

    pub(crate) fn palette(&self) -> style::Palette {
        style::Palette::for_theme_with_accent(self.effective_theme(), self.accent_rgb)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "aggregates window, keyboard, lightbox wheel, tray, call, voice, and GIF subscriptions"
    )]
    pub(crate) fn subscription(&self) -> Subscription<Action> {
        let is_resizing =
            matches!(&self.screen, Screen::Workspace(ws) if ws.resizing_panel.is_some());
        let events = iced::event::listen_with(|event, _status, _window_id| match event {
            Event::Window(window::Event::FileHovered(_)) => Some(Action::FileHoverActive(true)),
            Event::Window(window::Event::FilesHoveredLeft) => Some(Action::FileHoverActive(false)),
            Event::Window(window::Event::FileDropped(path)) => Some(Action::FileDropped(path)),
            Event::Window(window::Event::Resized(size)) => Some(Action::WindowResized(size)),
            Event::Window(window::Event::Focused) => Some(Action::WindowFocusChanged(true)),
            Event::Window(window::Event::Unfocused) => Some(Action::WindowFocusChanged(false)),
            Event::Window(window::Event::CloseRequested) => Some(Action::WindowClosing),
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => match key {
                keyboard::Key::Named(keyboard::key::Named::Escape) => Some(Action::EscapePressed),
                keyboard::Key::Named(keyboard::key::Named::ArrowLeft) if modifiers.alt() => {
                    Some(Action::NavBack)
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowRight) if modifiers.alt() => {
                    Some(Action::NavForward)
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowLeft) => {
                    Some(Action::LightboxStep(-1))
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowRight) => {
                    Some(Action::LightboxStep(1))
                }
                keyboard::Key::Named(keyboard::key::Named::Tab) if modifiers.command() => {
                    Some(Action::CycleChat(if modifiers.shift() { -1 } else { 1 }))
                }
                keyboard::Key::Named(keyboard::key::Named::ArrowUp) => Some(Action::ArrowUpPressed),
                keyboard::Key::Named(keyboard::key::Named::ArrowDown) => {
                    Some(Action::SearchNavStep(1))
                }
                keyboard::Key::Named(
                    keyboard::key::Named::Delete | keyboard::key::Named::Backspace,
                ) if !modifiers.command() && !modifiers.alt() => {
                    Some(Action::BoardHotkey("DEL".to_owned()))
                }
                keyboard::Key::Character(ref ch)
                    if !modifiers.command() && !modifiers.alt() && !modifiers.control() =>
                {
                    Some(Action::BoardHotkey(ch.to_string()))
                }
                keyboard::Key::Character(ref ch) if modifiers.command() => match ch.as_str() {
                    "f" | "F" | "а" | "А" => Some(Action::ShortcutFindInChat),
                    "k" | "K" | "л" | "Л" => Some(Action::ShortcutGlobalSearch),
                    "v" | "V" | "м" | "М" => Some(Action::CheckClipboardImage),
                    "z" | "Z" | "я" | "Я" if modifiers.shift() => Some(Action::BoardRedo),
                    "z" | "Z" | "я" | "Я" => Some(Action::BoardUndo),
                    "y" | "Y" | "н" | "Н" => Some(Action::BoardRedo),
                    "1" => Some(Action::Navigate(NavSection::Chats)),
                    "2" => Some(Action::Navigate(NavSection::Contacts)),
                    "3" => Some(Action::Navigate(NavSection::Department)),
                    "4" => Some(Action::Navigate(NavSection::Profile)),
                    "5" => Some(Action::Navigate(NavSection::Settings)),
                    "6" => Some(Action::Navigate(NavSection::Admin)),
                    "7" => Some(Action::Navigate(NavSection::Calls)),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        });
        let sys_theme = system::theme_changes().map(Action::SystemThemeChanged);
        let has_call = matches!(&self.screen, Screen::Workspace(ws) if ws.active_call.is_some());
        let has_voice = matches!(
            &self.screen,
            Screen::Workspace(ws)
                if ws.voice_playback.message_id.is_some()
                    && !ws.voice_playback.paused
                    && !ws.voice_playback.finished
        );
        let is_recording =
            matches!(&self.screen, Screen::Workspace(ws) if ws.voice_recording.is_some());
        let lightbox_open = matches!(&self.screen, Screen::Workspace(ws) if ws.lightbox.is_some());
        let has_active_gif = matches!(
            &self.screen,
            Screen::Workspace(ws) if !ws.gif_anims.is_empty() && (
                ws.lightbox.as_ref().is_some_and(|lb| {
                    lb.items.get(lb.index).is_some_and(|i| ws.gif_anims.contains_key(&i.download_url))
                }) || ws.messages.iter().any(|m| {
                    m.files.iter().any(|f| ws.gif_anims.contains_key(&f.download_url))
                }) || (ws.drawer_open && (
                    ws.pinned_messages.iter().any(|m| {
                        m.files.iter().any(|f| ws.gif_anims.contains_key(&f.download_url))
                    }) || ws.drawer_files.iter().any(|f| ws.gif_anims.contains_key(&f.download_url))
                ))
            )
        );
        let needs_anim = matches!(&self.screen, Screen::Workspace(ws) if ws.anim.needs_frame(ws));
        let needs_flush = matches!(&self.screen, Screen::Workspace(ws) if ws.ui_state_dirty);
        let mut subs = vec![events, sys_theme];
        if needs_anim {
            subs.push(window::frames().map(Action::AnimFrame));
        }
        if needs_flush {
            subs.push(iced::time::every(Duration::from_millis(500)).map(|_| Action::FlushUiState));
        }
        if self.tray.is_some() {
            subs.push(iced::time::every(Duration::from_millis(200)).map(|_| Action::TrayTick));
        }
        let is_kanban_dragging =
            matches!(&self.screen, Screen::Workspace(ws) if ws.kanban_drag.is_some());
        if is_kanban_dragging {
            let kb_drag = iced::event::listen_with(|event, _status, _window_id| match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Action::KanbanDragMove(position))
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Action::KanbanDragEnd)
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) => Some(Action::KanbanDragCancel),
                _ => None,
            });
            subs.push(kb_drag);
        }
        if is_resizing {
            let drag = iced::event::listen_with(|event, _status, _window_id| match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Action::ResizeMoved(position.x))
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Action::StopResize)
                }
                _ => None,
            });
            subs.push(drag);
        }
        if has_call {
            subs.push(iced::time::every(Duration::from_millis(150)).map(|_| Action::CallTick));
        }
        let has_screen_stream = matches!(
            &self.screen,
            Screen::Workspace(ws) if ws.active_call.as_ref().is_some_and(|c| {
                c.presentation.as_ref().is_some_and(|p| {
                    p.kind == messenger_protocol::call::CallPresentationKind::Screen
                })
            })
        );
        if has_screen_stream {
            subs.push(iced::time::every(Duration::from_millis(33)).map(|_| Action::ScreenTick));
        }
        let is_pip_dragging = matches!(
            &self.screen,
            Screen::Workspace(ws) if ws.stage_pip.drag_mode.is_some()
        );
        if is_pip_dragging {
            let pip_drag = iced::event::listen_with(|event, _status, _window_id| match event {
                Event::Mouse(mouse::Event::CursorMoved { position }) => {
                    Some(Action::PipDragMove(position))
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    Some(Action::PipDragEnd)
                }
                _ => None,
            });
            subs.push(pip_drag);
        }
        if has_voice {
            subs.push(iced::time::every(Duration::from_millis(100)).map(|_| Action::VoiceTick));
        }
        if is_recording {
            subs.push(
                iced::time::every(Duration::from_millis(100)).map(|_| Action::VoiceRecordTick),
            );
        }
        if has_active_gif {
            subs.push(iced::time::every(Duration::from_millis(50)).map(|_| Action::GifTick));
        }
        if lightbox_open {
            let lb_events = iced::event::listen_with(|event, _status, _window_id| match event {
                Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                    let dy = match delta {
                        mouse::ScrollDelta::Lines { y, .. } => y,
                        mouse::ScrollDelta::Pixels { y, .. } => y / 60.0,
                    };
                    (dy.abs() > 0.01)
                        .then(|| Action::LightboxZoom(if dy > 0.0 { 0.2 } else { -0.2 }))
                }
                Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => match key {
                    keyboard::Key::Character(ref ch)
                        if ch.as_str() == "+" || ch.as_str() == "=" =>
                    {
                        Some(Action::LightboxZoom(0.25))
                    }
                    keyboard::Key::Character(ref ch)
                        if ch.as_str() == "-" || ch.as_str() == "_" =>
                    {
                        Some(Action::LightboxZoom(-0.25))
                    }
                    keyboard::Key::Character(ref ch) if ch.as_str() == "0" => {
                        Some(Action::LightboxZoomReset)
                    }
                    _ => None,
                },
                _ => None,
            });
            subs.push(lb_events);
        }
        Subscription::batch(subs)
    }

    #[expect(
        clippy::too_many_lines,
        reason = "bootstraps desktop state, window/theme restoration, and optional dev auto-login"
    )]
    pub(crate) fn boot() -> (Self, Task<Action>) {
        let profile_suffix = std::env::var("MESSENGER_PROFILE")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let server_url =
            std::env::var("MESSENGER_SERVER_URL").unwrap_or_else(|_| DEFAULT_SERVER_URL.to_owned());
        let accent_rgb = load_accent_pref(profile_suffix.as_deref());
        let saved_win = ui_state::load_window_state(profile_suffix.as_deref());
        let tray = tray::TrayController::try_new(accent_rgb, profile_suffix.as_deref());

        let app = Self {
            profile_suffix: profile_suffix.clone(),
            server_url: server_url.clone(),
            username: String::new(),
            password: String::new(),
            remember_me: profile_suffix.is_none(),
            show_password: false,
            show_server_modal: false,
            server_url_draft: server_url.clone(),
            window_id: None,
            window_width: saved_win.width,
            window_height: saved_win.height,
            window_focused: true,
            window_hidden: false,
            is_maximized: saved_win.maximized,
            close_hovered: false,
            system_mode: iced::theme::Mode::Light,
            accent_rgb,
            toast_seq: 0,
            notif_seq: 0,
            is_busy: true,
            error_banner: None,
            login_notice: None,
            screen: Screen::Restoring,
            auth: None,
            cache: None,
            voice_player: audio::VoicePlayerHandle::spawn(),
            voice_recorder: audio::VoiceRecorderHandle::spawn(),
            sounds: sounds::SoundEngine::spawn(sounds::SoundConfig::default()),
            call_audio: None,
            screen_share: None,
            tray,
            ws_outbound: None,
            ws_stop: None,
        };

        let auto_login = match (
            std::env::var("MESSENGER_AUTO_LOGIN_USER")
                .ok()
                .filter(|s| !s.trim().is_empty()),
            std::env::var("MESSENGER_AUTO_LOGIN_PASSWORD")
                .ok()
                .filter(|s| !s.is_empty()),
        ) {
            (Some(u), Some(p)) => Some((u.trim().to_owned(), p)),
            _ => None,
        };
        let restore_task = Task::perform(
            async move {
                let config = ClientConfig::new(server_url);
                let storage = make_storage(profile_suffix.as_deref(), true);
                let auth =
                    Arc::new(AuthSessionManager::new(&config, storage).map_err(|e| e.to_string())?);
                let restored = auth.restore_session().await;
                if let Ok(Some(user)) = &restored {
                    let matches_target = auto_login
                        .as_ref()
                        .is_none_or(|(target, _)| user.username.eq_ignore_ascii_case(target));
                    if matches_target {
                        let path = cache_path_for(user.id, profile_suffix.as_deref());
                        let cache = LocalCache::open_file(&path)
                            .await
                            .map_err(|e| e.to_string())?;
                        return Ok(Some((auth, user.clone(), cache)));
                    }
                }
                if let Some((auto_user, auto_pass)) = auto_login {
                    let user = auth
                        .login(&auto_user, &auto_pass)
                        .await
                        .map_err(|e| e.to_string())?;
                    let path = cache_path_for(user.id, profile_suffix.as_deref());
                    let cache = LocalCache::open_file(&path)
                        .await
                        .map_err(|e| e.to_string())?;
                    return Ok(Some((auth, user, cache)));
                }
                match restored {
                    Ok(Some(user)) => {
                        let path = cache_path_for(user.id, profile_suffix.as_deref());
                        let cache = LocalCache::open_file(&path)
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(Some((auth, user, cache)))
                    }
                    Ok(None) => Ok(None),
                    Err(e) => Err(e.to_string()),
                }
            },
            |res| Action::RestoreFinished(Box::new(res)),
        );

        (
            app,
            Task::batch([
                window::oldest().map(Action::WindowIdLoaded),
                system::theme().map(Action::SystemThemeChanged),
                restore_task,
            ]),
        )
    }

    #[expect(
        clippy::too_many_lines,
        reason = "initializes workspace state and loads persisted local preferences"
    )]
    pub(crate) fn enter_workspace(
        &mut self,
        auth: Arc<AuthSessionManager>,
        user: UserSummaryDto,
        cache: LocalCache,
    ) -> Task<Action> {
        let mut users = BTreeMap::new();
        users.insert(user.id, user.clone());
        let profile_surname = user.surname.clone().unwrap_or_default();
        let profile_name = user.name.clone().unwrap_or_default();
        let profile_midname = user.midname.clone().unwrap_or_default();

        let persisted = ui_state::PersistedUiState::load(user.id, self.profile_suffix.as_deref());
        let restored_section = ui_state::section_from_str(&persisted.section, user.roles.is_admin);
        let restored_admin_section = ui_state::admin_section_from_str(&persisted.admin_section);
        let restored_drawer_mode = ui_state::drawer_mode_from_str(&persisted.drawer_mode);
        let restored_drafts: BTreeMap<ChatId, String> = persisted
            .chat_drafts
            .into_iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| (ChatId(k), v))
            .collect();
        let restored_scroll: BTreeMap<ChatId, ui_state::ChatScrollState> = persisted
            .chat_scroll
            .into_iter()
            .map(|(k, v)| (ChatId(k), v))
            .collect();
        let restored_collapsed_depts: BTreeSet<DepartmentId> = persisted
            .collapsed_depts
            .into_iter()
            .map(DepartmentId)
            .collect();
        let restored_pinned_chats: BTreeSet<ChatId> =
            persisted.pinned_chat_ids.into_iter().map(ChatId).collect();
        let pending_restore_chat_id = persisted.selected_chat_id.map(ChatId);
        let pending_restore_drawer_files = persisted.drawer_open
            && matches!(
                restored_drawer_mode,
                DrawerMode::Files | DrawerMode::Photos | DrawerMode::Polls
            );

        self.error_banner = None;
        self.auth = Some(Arc::clone(&auth));
        self.cache = Some(cache);
        self.screen = Screen::Workspace(Box::new(Workspace {
            window_width: self.window_width,
            window_height: self.window_height,
            narrow_show_list: persisted.narrow_show_list,
            narrow_show_drawer: false,
            chat_scroll: restored_scroll,
            pending_restore_chat_id,
            pending_restore_drawer_files,
            ui_state_dirty: false,
            scroll_restore_guard: None,
            real_roles: user.roles,
            debug_roles_override: None,
            user,
            settings: UserSettingsDto {
                theme: UiTheme::Light,
                notifications_enabled: true,
            },
            section: restored_section,
            nav_history: vec![restored_section],
            nav_index: 0,
            admin_section: restored_admin_section,
            ws_status: WsStatus::Connecting,
            ping_rtt_ms: None,
            chats: Vec::new(),
            users,
            departments: Vec::new(),
            avatar_handles: BTreeMap::new(),
            avatar_order: VecDeque::new(),
            selected_chat_id: None,
            last_group_chat_id: persisted.last_group_chat_id.map(ChatId),
            last_direct_chat_id: persisted.last_direct_chat_id.map(ChatId),
            drawer_file_search: String::new(),
            drawer_member_search: String::new(),
            list_collapsed: persisted.list_collapsed,
            list_width: persisted.list_width,
            admin_sidebar_collapsed: persisted.admin_sidebar_collapsed,
            admin_sidebar_width: persisted.admin_sidebar_width,
            resizing_panel: None,
            list_filter: String::new(),
            unread_only: persisted.unread_only,
            chat_list_filter: if persisted.unread_only {
                ChatListFilter::Unread
            } else {
                ChatListFilter::All
            },
            pinned_chat_ids: restored_pinned_chats,
            mentioned_chat_ids: persisted
                .mentioned_chat_ids
                .iter()
                .copied()
                .map(ChatId)
                .collect(),
            manual_unread_chat_ids: persisted
                .manual_unread_chat_ids
                .iter()
                .copied()
                .map(ChatId)
                .collect(),
            archived_chat_ids: persisted
                .archived_chat_ids
                .iter()
                .copied()
                .map(ChatId)
                .collect(),
            chat_folders: persisted
                .chat_folders
                .into_iter()
                .map(|f| ChatFolder {
                    id: f.id,
                    name: f.name,
                    chat_ids: f.chat_ids.into_iter().map(ChatId).collect(),
                })
                .collect(),
            folder_name_draft: String::new(),
            editing_folder_id: None,
            unread_divider_count: 0,
            show_scroll_down: false,
            feed_offsets: vec![0.0],
            feed_offsets_key: (None, 0, 0, 0),
            feed_abs_y: 0.0,
            feed_viewport_h: 600.0,
            feed_window: None,
            feed_sticky_bottom: true,
            drag_file_hover: false,
            drawer_open: persisted.drawer_open,
            drawer_mode: restored_drawer_mode,
            more_menu_open: false,
            emoji_picker_open: false,
            reaction_picker_target: None,
            emoji_tab: {
                let rec = emoji_picker::load_recent(self.profile_suffix.as_deref());
                if rec.is_empty() {
                    emoji_picker::EmojiTab::Smileys
                } else {
                    emoji_picker::EmojiTab::Recent
                }
            },
            emoji_search: String::new(),
            recent_emojis: emoji_picker::load_recent(self.profile_suffix.as_deref()),
            chat_drafts: restored_drafts,
            thumb_handles: BTreeMap::new(),
            thumb_loading: BTreeSet::new(),
            image_handles: BTreeMap::new(),
            image_loading: BTreeSet::new(),
            image_failed: BTreeSet::new(),
            gif_anims: BTreeMap::new(),
            gif_start: std::time::Instant::now(),
            gif_elapsed_ms: 0,
            link_previews: BTreeMap::new(),
            link_preview_loading: BTreeSet::new(),
            lightbox: None,
            chat_counts: None,
            chat_members: Vec::new(),
            chat_members_cache: BTreeMap::new(),
            pinned_messages: Vec::new(),
            drawer_files: Vec::new(),
            drawer_polls: Vec::new(),
            thread_root: None,
            thread_replies: Vec::new(),
            thread_loading: false,
            thread_input: String::new(),
            rename_chat_input: String::new(),
            messages: Vec::new(),
            scheduled_messages: Vec::new(),
            outbox: Vec::new(),
            has_older: false,
            loading_older: false,
            has_newer: false,
            loading_newer: false,
            hovered_message_id: None,
            highlighted_message_id: None,
            selected_message_ids: BTreeSet::new(),
            bulk_forward_active: false,
            typing_users: BTreeMap::new(),
            composer_text: String::new(),
            composer_editor: iced::widget::text_editor::Content::new(),
            reply_to: None,
            editing_message_id: None,
            pending_uploads: Vec::new(),
            pending_upload_thumbs: BTreeMap::new(),
            poll_draft: PollDraft::default(),
            poll_pending_selections: BTreeMap::new(),
            message_menu_id: None,
            global_search_query: String::new(),
            global_search_open: false,
            panel_search: PanelSearchState::default(),
            top_search: PanelSearchState::default(),
            search_modal_target: SearchOrigin::LeftPanel,
            admin_search_query: String::new(),
            admin_dept_search_query: String::new(),
            audit_logs: Vec::new(),
            audit_filter: AuditLogFilter::All,
            audit_adv_filter: crate::types::AuditAdvFilterState::default(),
            audit_presets: persisted.audit_presets,
            audit_preset_name_input: String::new(),
            audit_loading: false,
            audit_has_more: false,
            audit_next_before_id: None,
            audit_error: None,
            selected_dept_id: persisted.selected_dept_id.map(DepartmentId),
            send_with_ctrl_enter: persisted.send_with_ctrl_enter,
            minimize_to_tray: persisted.minimize_to_tray,
            quiet_hours_enabled: persisted.quiet_hours_enabled,
            quiet_hours_start: persisted.quiet_hours_start,
            quiet_hours_end: persisted.quiet_hours_end,
            in_app_popups_enabled: persisted.in_app_popups_enabled,
            sounds_enabled: persisted.sounds_enabled,
            sound_messages: persisted.sound_messages,
            sound_calls: persisted.sound_calls,
            sound_sent: persisted.sound_sent,
            sound_volume: persisted.sound_volume,
            notifications: Vec::new(),
            dept_search_query: String::new(),
            dept_view_mode: DeptViewMode::Members,
            kanban_cards: BTreeMap::new(),
            kanban_settings: BTreeMap::new(),
            kanban_loaded_depts: BTreeSet::new(),
            kanban_show_archived: false,
            kanban_loading: false,
            kanban_error: None,
            kanban_search_query: String::new(),
            kanban_filter: KanbanFilterMode::All,
            kanban_drag: None,
            kanban_desc_editor: iced::widget::text_editor::Content::new(),
            collapsed_depts: restored_collapsed_depts,
            active_sessions: Vec::new(),
            sessions_loading: false,
            profile_edit: ProfileEditSection::None,
            profile_surname,
            profile_name,
            profile_midname,
            chat_active_call: None,
            incoming_call: None,
            active_call: None,
            call_history: Vec::new(),
            call_history_filter: messenger_protocol::call::CallHistoryFilter::All,
            call_history_loading: false,
            call_history_has_more: false,
            call_history_error: None,
            unseen_missed_calls: 0,
            board: whiteboard::WhiteboardState::default(),
            selected_input_device: load_audio_pref(self.profile_suffix.as_deref()).0,
            selected_output_device: load_audio_pref(self.profile_suffix.as_deref()).1,
            call_volumes: persisted
                .call_volumes
                .iter()
                .map(|(&uid, &vol)| (UserId(uid), vol))
                .collect(),
            audio_input_devices: Vec::new(),
            audio_output_devices: Vec::new(),
            screen_sources: Vec::new(),
            screen_sources_loading: false,
            screen_pending_source_id: None,
            screen_preset: screen_share::ScreenSharePreset::default(),
            screen_time_limit: screen_share::ScreenTimeLimit::default(),
            screen_share_audio: true,
            stage_pip: types::StagePipState::default(),
            modal: ActiveModal::None,
            picker: None,
            accent_rgb: self.accent_rgb,
            downloaded_files: BTreeMap::new(),
            voice_cache: BTreeMap::new(),
            voice_transcripts: BTreeMap::new(),
            voice_transcribing: BTreeSet::new(),
            voice_transcript_hidden: BTreeSet::new(),
            voice_playback: audio::PlaybackSnapshot::default(),
            voice_loading_id: None,
            voice_recording: None,
            anim: UiAnim::default(),
            status_note: None,
        }));
        self.sync_sound_config();

        let mut tasks = vec![
            self.start_ws(auth),
            self.refresh_chats_task(),
            self.load_users_task(),
            self.load_departments_task(),
            self.load_settings_task(),
            self.load_workspace_state_task(),
            self.load_downloaded_files_task(),
        ];
        if matches!(
            restored_section,
            NavSection::Contacts | NavSection::Department | NavSection::Admin
        ) {
            tasks.push(self.load_users_task());
            tasks.push(self.load_departments_task());
        }
        if restored_section == NavSection::Admin && restored_admin_section == AdminSection::AuditLog
        {
            tasks.push(self.load_audit_logs_task(None));
        }
        if restored_section == NavSection::Calls {
            tasks.push(
                self.load_call_history_task(messenger_protocol::call::CallHistoryFilter::All, None),
            );
        }
        Task::batch(tasks)
    }

    pub(crate) fn start_ws(&mut self, auth: Arc<AuthSessionManager>) -> Task<Action> {
        self.stop_ws();
        let config = ClientConfig::new(self.server_url.clone());
        let (ev_tx, ev_rx) = mpsc::channel(128);
        let (out_tx, out_rx) = mpsc::channel(64);
        let (stop_tx, stop_rx) = watch::channel(false);
        self.ws_outbound = Some(out_tx);
        self.ws_stop = Some(stop_tx);
        drop(spawn_ws_loop_with_outbound(
            auth, config, ev_tx, out_rx, stop_rx,
        ));

        let stream = iced::futures::stream::unfold(ev_rx, |mut rx| async move {
            rx.recv().await.map(|ev| (Action::WsEvent(ev), rx))
        });
        Task::stream(stream)
    }

    pub(crate) fn stop_ws(&mut self) {
        self.ws_outbound = None;
        if let Some(tx) = self.ws_stop.take() {
            let _ = tx.send(true);
        }
    }

    pub(crate) fn refresh_chats_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let cache = self.cache.clone();
        Task::perform(
            async move {
                let chats = auth.list_chats().await.map_err(|e| e.to_string())?;
                if let Some(c) = cache {
                    let _ = c.upsert_chats(&chats).await;
                }
                Ok(chats)
            },
            Action::ChatsLoaded,
        )
    }

    pub(crate) fn load_users_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move { auth.list_users(None, 200).await.map_err(|e| e.to_string()) },
            Action::UsersLoaded,
        )
    }

    pub(crate) fn load_departments_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move { auth.list_departments().await.map_err(|e| e.to_string()) },
            Action::DepartmentsLoaded,
        )
    }

    pub(crate) fn load_settings_task(&self) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move { auth.get_settings().await.map_err(|e| e.to_string()) },
            Action::SettingsLoaded,
        )
    }

    pub(crate) fn fetch_avatar_task(&self, user_id: UserId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                auth.download_avatar(user_id)
                    .await
                    .ok()
                    .map_or(Action::Noop, |bytes| Action::AvatarLoaded {
                        user_id,
                        bytes,
                    })
            },
            |m| m,
        )
    }

    pub(crate) fn load_chat_meta_task(&self, chat_id: ChatId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        Task::perform(
            async move {
                let counts = auth.get_chat_counts(chat_id).await.ok();
                let members = auth.list_chat_members(chat_id).await.unwrap_or_default();
                let pinned = auth.list_pinned_messages(chat_id).await.unwrap_or_default();
                let active_call = auth.get_active_call(chat_id).await.ok().flatten();
                Action::ChatMetaLoaded {
                    chat_id,
                    counts,
                    members,
                    pinned,
                    active_call,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn open_image_lightbox(&mut self, target: MessageFileDto) -> Task<Action> {
        let (download_url, needs_load, local_path) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let mut items: Vec<MessageFileDto> = Vec::new();
            let mut seen = BTreeSet::new();
            for f in ws
                .messages
                .iter()
                .flat_map(|m| m.files.iter())
                .chain(ws.drawer_files.iter())
            {
                if (format::is_image_filename(&f.file_name) || f.content_type.starts_with("image/"))
                    && seen.insert(f.download_url.clone())
                {
                    items.push(f.clone());
                }
            }
            if !seen.contains(&target.download_url) {
                items.push(target.clone());
            }
            let index = items
                .iter()
                .position(|i| i.download_url == target.download_url)
                .unwrap_or(0);
            let cached = ws.image_handles.contains_key(&target.download_url);
            ws.image_failed.remove(&target.download_url);
            let already_loading = ws.image_loading.contains(&target.download_url);
            let local = ws
                .downloaded_files
                .get(&target.download_url)
                .cloned()
                .filter(|p| p.exists());
            let should_fetch = !cached && !already_loading;
            if should_fetch {
                ws.image_loading.insert(target.download_url.clone());
            }
            ws.lightbox = Some(LightboxState {
                items,
                index,
                loading: !cached,
                error: None,
                zoom: 1.0,
            });
            (target.download_url, should_fetch, local)
        };
        if needs_load {
            self.load_lightbox_image_task(download_url, local_path)
        } else {
            Task::none()
        }
    }

    pub(crate) fn step_lightbox(&mut self, delta: isize) -> Task<Action> {
        let (download_url, needs_load, local_path) = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let Some(lb) = &mut ws.lightbox else {
                return Task::none();
            };
            if lb.items.is_empty() {
                return Task::none();
            }
            let len = lb.items.len();
            let next_idx = if delta < 0 {
                (lb.index + len - 1) % len
            } else {
                (lb.index + 1) % len
            };
            lb.index = next_idx;
            let url = lb.items[next_idx].download_url.clone();
            let cached = ws.image_handles.contains_key(&url);
            ws.image_failed.remove(&url);
            let already_loading = ws.image_loading.contains(&url);
            let should_fetch = !cached && !already_loading;
            if should_fetch {
                ws.image_loading.insert(url.clone());
            }
            lb.loading = !cached;
            lb.error = None;
            lb.zoom = 1.0;
            let local = ws
                .downloaded_files
                .get(&url)
                .cloned()
                .filter(|p| p.exists());
            (url, should_fetch, local)
        };
        if needs_load {
            self.load_lightbox_image_task(download_url, local_path)
        } else {
            Task::none()
        }
    }

    pub(crate) fn load_missing_link_previews_task(&mut self) -> Task<Action> {
        const MAX_PREVIEW_BATCH: usize = 8;
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let to_load: Vec<String> = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let mut batch = Vec::new();
            let mut seen = BTreeSet::new();
            for m in ws.messages.iter().rev() {
                if batch.len() >= MAX_PREVIEW_BATCH {
                    break;
                }
                let Some(content) = m.content.as_deref() else {
                    continue;
                };
                if !(content.contains("http://") || content.contains("https://")) {
                    continue;
                }
                if let Some(url) = rich_text::parse_rich_segments(content)
                    .into_iter()
                    .find_map(|s| match s {
                        rich_text::RichSegment::Url(u) => Some(u),
                        _ => None,
                    })
                    && !ws.link_previews.contains_key(&url)
                    && !ws.link_preview_loading.contains(&url)
                    && seen.insert(url.clone())
                {
                    ws.link_preview_loading.insert(url.clone());
                    batch.push(url);
                }
            }
            batch
        };
        if to_load.is_empty() {
            return Task::none();
        }
        let tasks: Vec<Task<Action>> = to_load
            .into_iter()
            .map(|url| {
                let a = auth.clone();
                Task::perform(
                    async move {
                        let preview = a.get_link_preview(&url).await.ok().flatten();
                        Action::LinkPreviewLoaded { url, preview }
                    },
                    |m| m,
                )
            })
            .collect();
        Task::batch(tasks)
    }

    pub(crate) fn load_missing_chat_images_task(&mut self) -> Task<Action> {
        const MAX_PREFETCH_BATCH: usize = 32;
        let to_load: Vec<(String, Option<PathBuf>, bool)> = {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            let mut batch = Vec::new();
            let mut seen = BTreeSet::new();
            let iter = ws
                .messages
                .iter()
                .rev()
                .flat_map(|m| m.files.iter())
                .chain(ws.pinned_messages.iter().flat_map(|m| m.files.iter()))
                .chain(ws.thread_root.iter().flat_map(|m| m.files.iter()))
                .chain(ws.thread_replies.iter().flat_map(|m| m.files.iter()))
                .chain(ws.drawer_files.iter());
            for f in iter {
                if batch.len() >= MAX_PREFETCH_BATCH {
                    break;
                }
                if !(format::is_image_filename(&f.file_name)
                    || f.content_type.starts_with("image/"))
                {
                    continue;
                }
                let is_gif = format::is_gif_file(&f.file_name, &f.content_type)
                    && usize::try_from(f.size_bytes).is_ok_and(|n| n <= gif_anim::MAX_GIF_BYTES);
                if ws.gif_anims.contains_key(&f.download_url)
                    || ws.image_handles.contains_key(&f.download_url)
                    || (!is_gif && ws.thumb_handles.contains_key(&f.download_url))
                    || ws.thumb_loading.contains(&f.download_url)
                    || ws.image_loading.contains(&f.download_url)
                    || ws.image_failed.contains(&f.download_url)
                    || !seen.insert(f.download_url.clone())
                {
                    continue;
                }
                let local = ws
                    .downloaded_files
                    .get(&f.download_url)
                    .cloned()
                    .filter(|p| p.exists());
                if is_gif {
                    ws.image_loading.insert(f.download_url.clone());
                } else {
                    ws.thumb_loading.insert(f.download_url.clone());
                }
                batch.push((f.download_url.clone(), local, is_gif));
            }
            batch
        };
        if to_load.is_empty() {
            return Task::none();
        }
        let tasks: Vec<Task<Action>> = to_load
            .into_iter()
            .map(|(url, local, is_gif)| {
                if is_gif {
                    self.load_lightbox_image_task(url, local)
                } else {
                    self.load_thumbnail_task(url, local)
                }
            })
            .collect();
        Task::batch(tasks)
    }

    pub(crate) fn load_thumbnail_task(
        &self,
        download_url: String,
        local_path: Option<PathBuf>,
    ) -> Task<Action> {
        let auth = self.auth.clone();
        let thumb_url = format!("{download_url}/thumbnail");
        Task::perform(
            async move {
                if let Some(path) = local_path {
                    let res = tokio::fs::read(path).await.map_err(|e| e.to_string());
                    return Action::ThumbLoaded {
                        download_url,
                        result: res,
                        fallback_original: false,
                    };
                }
                let Some(a) = auth else {
                    return Action::ThumbLoaded {
                        download_url,
                        result: Err("Нет подключения к серверу".to_owned()),
                        fallback_original: false,
                    };
                };
                match a.download_bytes(&thumb_url).await {
                    Ok(bytes) => Action::ThumbLoaded {
                        download_url,
                        result: Ok(bytes),
                        fallback_original: false,
                    },
                    Err(err) => {
                        let fallback = matches!(
                            err,
                            messenger_client_core::error::ClientError::Api {
                                status: 400 | 404 | 415,
                                ..
                            }
                        );
                        Action::ThumbLoaded {
                            download_url,
                            result: Err(err.to_string()),
                            fallback_original: fallback,
                        }
                    }
                }
            },
            |m| m,
        )
    }

    pub(crate) fn load_lightbox_image_task(
        &self,
        download_url: String,
        local_path: Option<PathBuf>,
    ) -> Task<Action> {
        let auth = self.auth.clone();
        Task::perform(
            async move {
                let res = if let Some(path) = local_path {
                    tokio::fs::read(path).await.map_err(|e| e.to_string())
                } else if let Some(a) = auth {
                    a.download_bytes(&download_url)
                        .await
                        .map_err(|e| e.to_string())
                } else {
                    Err("Нет подключения к серверу".to_owned())
                };
                Action::LightboxLoaded {
                    download_url,
                    result: res,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn open_chat_task(&self, chat_id: ChatId) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let cache = self.cache.clone();
        let cache_for_remote = cache.clone();

        let local_task = Task::perform(
            async move {
                let (messages, outbox) = if let Some(c) = cache {
                    let msgs = c
                        .load_latest_messages(chat_id, HISTORY_PAGE_SIZE)
                        .await
                        .unwrap_or_default();
                    let pending = c.list_outbox(Some(chat_id)).await.unwrap_or_default();
                    (msgs, pending)
                } else {
                    (Vec::new(), Vec::new())
                };
                Action::CachedMessagesLoaded {
                    chat_id,
                    messages,
                    outbox,
                }
            },
            |m| m,
        );

        let remote_task = Task::perform(
            async move {
                if let Ok(page) = auth.list_messages(chat_id, None, HISTORY_PAGE_SIZE).await {
                    if let Some(c) = cache_for_remote {
                        let _ = c.upsert_messages(&page.items).await;
                    }
                    if let Some(last) = page.items.last() {
                        let _ = auth.mark_read(chat_id, last.id).await;
                    }
                    Action::RemoteMessagesLoaded {
                        chat_id,
                        messages: page.items,
                        has_older: page.has_older,
                        has_newer: page.has_newer,
                        mode: crate::actions::HistoryMergeMode::Replace,
                    }
                } else {
                    Action::Noop
                }
            },
            |m| m,
        );

        Task::batch([
            local_task,
            remote_task,
            self.load_chat_meta_task(chat_id),
            self.load_scheduled_messages_task(chat_id),
        ])
    }

    pub(crate) fn submit_login(&mut self) -> Task<Action> {
        if self.is_busy {
            return Task::none();
        }
        if self.username.trim().is_empty() || self.password.is_empty() {
            self.error_banner = Some("Введите логин и пароль".to_owned());
            return Task::none();
        }
        self.is_busy = true;
        self.error_banner = None;
        self.login_notice = None;

        let server_url = self.server_url.clone();
        let username = self.username.clone();
        let password = self.password.clone();
        let profile = self.profile_suffix.clone();
        let remember = self.remember_me;

        Task::perform(
            async move {
                let config = ClientConfig::new(server_url);
                let storage = make_storage(profile.as_deref(), remember);
                let auth =
                    Arc::new(AuthSessionManager::new(&config, storage).map_err(|e| e.to_string())?);
                let user = auth
                    .login(&username, &password)
                    .await
                    .map_err(|e| e.to_string())?;
                let path = cache_path_for(user.id, profile.as_deref());
                let cache = LocalCache::open_file(&path)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok((auth, user, cache))
            },
            |res| Action::LoginFinished(Box::new(res)),
        )
    }

    async fn clear_server_draft(auth: &AuthSessionManager, chat_id: ChatId) {
        let _ = auth
            .update_user_chat_state(
                chat_id,
                &messenger_protocol::user::UpdateUserChatStateRequest {
                    draft_text: Some(String::new()),
                    ..Default::default()
                },
            )
            .await;
    }

    pub(crate) fn send_current(&mut self) -> Task<Action> {
        self.send_current_with_silent(false)
    }

    pub(crate) fn send_current_with_silent(&mut self, is_silent: bool) -> Task<Action> {
        let (Some(auth), Some(cache)) = (self.auth.clone(), self.cache.clone()) else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        let Some(chat_id) = ws.selected_chat_id else {
            return Task::none();
        };

        if let Some(edit_id) = ws.editing_message_id.take() {
            let content = ws.composer_text.trim().to_owned();
            if content.is_empty() {
                return Task::none();
            }
            ws.clear_composer();
            return Task::perform(
                async move {
                    let res = auth
                        .edit_message(chat_id, edit_id, content)
                        .await
                        .map_err(|e| e.to_string());
                    Action::EditFinished(Box::new(res))
                },
                |m| m,
            );
        }

        let raw_text = ws.composer_text.trim().to_owned();
        let had_draft = ws.chat_drafts.remove(&chat_id).is_some();
        let tokens: Vec<String> = ws
            .pending_uploads
            .drain(..)
            .map(|u| u.upload_token)
            .collect();
        ws.pending_upload_thumbs.clear();
        if raw_text.is_empty() && tokens.is_empty() {
            return Task::none();
        }
        ws.clear_composer();
        ws.emoji_picker_open = false;
        let reply_id = ws.reply_to.take().map(|r| r.message_id);
        let client_nonce = Uuid::new_v4().to_string();

        if tokens.is_empty() && !is_silent {
            ws.outbox.push(OutboxItem {
                client_nonce: client_nonce.clone(),
                chat_id,
                content: raw_text.clone(),
                reply_to_message_id: reply_id,
                created_at: chrono::Utc::now(),
                status: OutboxStatus::Pending,
            });
            let nonce_ret = client_nonce.clone();
            return Task::perform(
                async move {
                    let res = auth
                        .send_message_with_outbox(&cache, chat_id, client_nonce, raw_text, reply_id)
                        .await
                        .map_err(|e| e.to_string());
                    if had_draft && res.is_ok() {
                        Self::clear_server_draft(&auth, chat_id).await;
                    }
                    Action::SendFinished {
                        client_nonce: nonce_ret,
                        result: Box::new(res),
                    }
                },
                |m| m,
            );
        }

        let content_opt = (!raw_text.is_empty()).then_some(raw_text);
        let nonce_ret = client_nonce.clone();
        Task::perform(
            async move {
                let res = if is_silent {
                    auth.send_silent_message(chat_id, client_nonce, content_opt, reply_id, tokens)
                        .await
                        .map_err(|e| e.to_string())
                } else {
                    auth.send_message_with_attachments(
                        chat_id,
                        client_nonce,
                        content_opt,
                        reply_id,
                        tokens,
                    )
                    .await
                    .map_err(|e| e.to_string())
                };
                if had_draft && res.is_ok() {
                    Self::clear_server_draft(&auth, chat_id).await;
                }
                Action::SendFinished {
                    client_nonce: nonce_ret,
                    result: Box::new(res),
                }
            },
            |m| m,
        )
    }

    pub(crate) fn upload_path_task(&mut self, path: PathBuf) -> Task<Action> {
        let Some(auth) = self.auth.clone() else {
            return Task::none();
        };
        let Screen::Workspace(ws) = &mut self.screen else {
            return Task::none();
        };
        let Some(chat_id) = ws.selected_chat_id else {
            ws.status_note = Some("Сначала выберите чат для отправки файла".to_owned());
            return Task::none();
        };
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_owned();
        ws.status_note = Some(format!("Загрузка {file_name}…"));

        Task::perform(
            async move {
                let bytes = match tokio::fs::read(&path).await {
                    Ok(b) => b,
                    Err(e) => {
                        return Action::UploadFinished {
                            result: Err(format!("Не удалось прочитать файл: {e}")),
                            preview_bytes: None,
                        };
                    }
                };
                let preview_bytes = (format::is_image_filename(&file_name)
                    && bytes.len() <= 10 * 1024 * 1024)
                    .then(|| bytes.clone());
                let result = auth
                    .upload_file(chat_id, file_name, bytes)
                    .await
                    .map_err(|e| e.to_string());
                Action::UploadFinished {
                    preview_bytes: if result.is_ok() { preview_bytes } else { None },
                    result,
                }
            },
            |m| m,
        )
    }

    pub(crate) fn navigate_to(&mut self, target: NavSection) -> Task<Action> {
        let mut switch_chat: Option<ChatId> = None;
        let mut section_changed = false;
        {
            let Screen::Workspace(ws) = &mut self.screen else {
                return Task::none();
            };
            ws.more_menu_open = false;
            if ws.section != target {
                section_changed = true;
                ws.nav_history.truncate(ws.nav_index + 1);
                ws.nav_history.push(target);
                ws.nav_index = ws.nav_history.len() - 1;
                ws.section = target;
                if target == NavSection::Settings {
                    ws.audio_input_devices = call_audio::list_input_devices();
                    ws.audio_output_devices = call_audio::list_output_devices();
                }
                if target == NavSection::Call
                    && let Some(call) = &mut ws.active_call
                    && call.side_panel == CallSidePanel::Chat
                {
                    call.unread_chat_count = 0;
                }
                if target == NavSection::Chats {
                    let is_direct = ws
                        .selected_chat_id
                        .and_then(|cid| ws.chats.iter().find(|c| c.id == cid))
                        .is_some_and(|c| c.chat_type == ChatType::Direct);
                    if is_direct {
                        let next = ws
                            .last_group_chat_id
                            .filter(|cid| ws.chats.iter().any(|c| c.id == *cid));
                        if let Some(cid) = next {
                            switch_chat = Some(cid);
                        } else {
                            save_active_draft_to_map(ws);
                            ws.selected_chat_id = None;
                            ws.clear_composer();
                        }
                    }
                } else if target == NavSection::Contacts {
                    let is_group = ws
                        .selected_chat_id
                        .and_then(|cid| ws.chats.iter().find(|c| c.id == cid))
                        .is_some_and(|c| c.chat_type != ChatType::Direct);
                    if is_group {
                        let next = ws
                            .last_direct_chat_id
                            .filter(|cid| ws.chats.iter().any(|c| c.id == *cid));
                        if let Some(cid) = next {
                            switch_chat = Some(cid);
                        } else {
                            save_active_draft_to_map(ws);
                            ws.selected_chat_id = None;
                            ws.clear_composer();
                        }
                    }
                }
            }
        }
        let mut tasks = Vec::new();
        if let Some(cid) = switch_chat {
            tasks.push(self.open_chat_preserving_drawer(cid, Some(target), false));
        }
        if section_changed {
            self.save_ui_state_now();
        }
        match target {
            NavSection::Contacts => {
                tasks.push(self.load_users_task());
                tasks.push(self.load_departments_task());
            }
            NavSection::Department => {
                tasks.push(self.load_users_task());
                tasks.push(self.load_departments_task());
                if let Some(did) = self.active_dept_id() {
                    tasks.push(self.load_kanban_cards_task(did));
                }
            }
            NavSection::Calls => {
                if let Screen::Workspace(ws) = &mut self.screen {
                    ws.unseen_missed_calls = 0;
                    ws.call_history_loading = true;
                    let filter = ws.call_history_filter;
                    tasks.push(self.load_call_history_task(filter, None));
                }
            }
            NavSection::Admin => {
                tasks.push(self.load_users_task());
                tasks.push(self.load_departments_task());
                if let Screen::Workspace(ws) = &self.screen
                    && ws.admin_section == AdminSection::AuditLog
                {
                    tasks.push(self.load_audit_logs_task(None));
                }
            }
            _ => {}
        }
        Task::batch(tasks)
    }

    pub(crate) fn view(&self) -> Element<'_, Action> {
        view_shell::render_app(self, &self.palette())
    }
}
