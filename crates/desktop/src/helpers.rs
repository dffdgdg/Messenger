//! Stateless chat sorting, scroll estimation, preferences, and OS utility helpers.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use iced::Task;
use iced::widget::operation;
use messenger_client_core::storage::{KeyringTokenStorage, MemoryTokenStorage, TokenStorage};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::enums::ChatType;
use messenger_protocol::ids::{ChatId, MessageId, UserId};
use messenger_protocol::message::MessageDto;
use uuid::Uuid;

use crate::CHAT_FEED_ID;
use crate::actions::Action;
use crate::types::Workspace;
use crate::{format, style, ui_state};

pub(crate) fn cache_path_for(user_id: UserId, profile: Option<&str>) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("messenger-rs");
    let tag = profile.unwrap_or("default");
    base.join(format!("cache_{tag}_{}.sqlite", user_id.get()))
}

pub(crate) fn downloads_dir() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        PathBuf::from(profile).join("Downloads")
    } else {
        std::env::temp_dir().join("messenger-rs-downloads")
    }
}

pub(crate) fn make_storage(profile: Option<&str>, remember_me: bool) -> Arc<dyn TokenStorage> {
    if profile.is_some() || !remember_me {
        Arc::new(MemoryTokenStorage::default())
    } else {
        Arc::new(KeyringTokenStorage)
    }
}

pub(crate) fn sort_chats_by_activity(chats: &mut [ChatDto]) {
    chats.sort_by(|a, b| {
        let ta = a
            .last_message
            .as_ref()
            .map_or(a.created_at, |lm| lm.created_at);
        let tb = b
            .last_message
            .as_ref()
            .map_or(b.created_at, |lm| lm.created_at);
        tb.cmp(&ta).then_with(|| b.id.cmp(&a.id))
    });
}

pub(crate) fn bump_chat_preview_with_message(chats: &mut [ChatDto], msg: &MessageDto) {
    if let Some(chat) = chats.iter_mut().find(|c| c.id == msg.chat_id) {
        let attachment = if !msg.files.is_empty() {
            messenger_protocol::message::PreviewAttachment::Files {
                count: u32::try_from(msg.files.len()).unwrap_or(u32::MAX),
            }
        } else if msg.voice.is_some() {
            messenger_protocol::message::PreviewAttachment::Voice
        } else if msg.poll.is_some() {
            messenger_protocol::message::PreviewAttachment::Poll
        } else {
            messenger_protocol::message::PreviewAttachment::None
        };
        chat.last_message = Some(messenger_protocol::message::MessagePreviewDto {
            id: msg.id,
            kind: msg.kind,
            sender_id: msg.sender_id,
            target_user_id: msg.target_user_id,
            system_event_type: msg.system_event_type,
            content: msg.content.clone(),
            attachment,
            is_deleted: msg.is_deleted,
            created_at: msg.created_at,
        });
    }
    sort_chats_by_activity(chats);
}

pub(crate) fn save_active_draft_to_map(ws: &mut Workspace) {
    if let Some(cid) = ws.selected_chat_id {
        if ws.composer_text.trim().is_empty() {
            ws.chat_drafts.remove(&cid);
        } else {
            ws.chat_drafts.insert(cid, ws.composer_text.clone());
        }
    }
}

pub(crate) fn apply_chat_scroll_restore(ws: &mut Workspace, chat_id: ChatId) -> Task<Action> {
    let saved = ws.chat_scroll.get(&chat_id).copied();
    let current_last_id = ws.messages.last().map(|m| m.id.get());
    let target_y = ui_state::resolve_restore_scroll_y(saved, current_last_id, |anchor_id| {
        ws.messages
            .iter()
            .any(|m| m.id.get() == anchor_id)
            .then(|| estimate_message_scroll_y(&ws.messages, MessageId(anchor_id)))
    });
    if let Some(y) = target_y {
        ws.show_scroll_down = true;
        ws.scroll_restore_guard = Some((chat_id, Instant::now()));
        operation::snap_to(
            iced::widget::Id::new(CHAT_FEED_ID),
            iced::widget::scrollable::RelativeOffset { x: 0.0, y },
        )
    } else {
        ws.show_scroll_down = false;
        ws.scroll_restore_guard = None;
        operation::snap_to_end(iced::widget::Id::new(CHAT_FEED_ID))
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "approximate pixel heights for scroll-position estimation"
)]
pub(crate) fn estimate_message_heights(messages: &[MessageDto]) -> Vec<f32> {
    let mut prev_date = None;
    let mut prev_sender = None;
    let mut heights: Vec<f32> = Vec::with_capacity(messages.len());

    for m in messages {
        let date = m.created_at.with_timezone(&chrono::Local).date_naive();
        let mut h = 8.0_f32;
        if prev_date != Some(date) {
            h += 36.0;
            prev_date = Some(date);
            prev_sender = None;
        }
        if m.kind == messenger_protocol::enums::MessageKind::System {
            h += 30.0;
            prev_sender = None;
        } else {
            if prev_sender != m.sender_id {
                h += 18.0;
                prev_sender = m.sender_id;
            }
            h += 38.0;
            if m.reply_to.is_some() {
                h += 36.0;
            }
            if let Some(content) = &m.content {
                let nl = content.chars().filter(|&c| c == '\n').count() as f32;
                let wrapped = (content.chars().count() as f32 / 46.0).ceil().max(1.0);
                h += (wrapped + nl) * 19.0;
            }
            for f in &m.files {
                let is_img =
                    format::is_image_filename(&f.file_name) || f.content_type.starts_with("image/");
                h += if is_img { 200.0 } else { 62.0 };
            }
            if m.voice.is_some() {
                h += 44.0;
            }
            if let Some(poll) = &m.poll {
                h += 58.0 + (poll.options.len() as f32) * 38.0;
            }
        }
        heights.push(h);
    }
    heights
}

pub(crate) const VIRTUALIZE_THRESHOLD: usize = 120;
pub(crate) const VIRTUALIZE_OVERSCAN_PX: f32 = 900.0;
pub(crate) const VIRTUALIZE_HYSTERESIS_PX: f32 = 350.0;
pub(crate) const MAX_LOADED_MESSAGES: usize = 240;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HistoryMergeSummary {
    pub added_prefix: usize,
    pub trimmed_head: usize,
    pub trimmed_tail: usize,
}

/// Merges a newly fetched `before` (prepend) or `after` (append) page into `messages`,
/// deduplicating by id, keeping ascending id order, and enforcing the `max_len` sliding window.
pub(crate) fn merge_history_window(
    messages: &mut Vec<MessageDto>,
    incoming: Vec<MessageDto>,
    prepend: bool,
    max_len: usize,
) -> HistoryMergeSummary {
    let mut existing_ids: std::collections::BTreeSet<MessageId> =
        messages.iter().map(|m| m.id).collect();
    let mut unique: Vec<MessageDto> = incoming
        .into_iter()
        .filter(|m| existing_ids.insert(m.id))
        .collect();
    unique.sort_by_key(|m| m.id);

    let mut summary = HistoryMergeSummary {
        added_prefix: 0,
        trimmed_head: 0,
        trimmed_tail: 0,
    };

    if prepend {
        summary.added_prefix = unique.len();
        unique.append(messages);
        *messages = unique;
        if messages.len() > max_len {
            let extra = messages.len() - max_len;
            messages.truncate(max_len);
            summary.trimmed_tail = extra;
        }
    } else {
        messages.append(&mut unique);
        if messages.len() > max_len {
            let extra = messages.len() - max_len;
            messages.drain(0..extra);
            summary.trimmed_head = extra;
        }
    }

    summary
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VirtualWindow {
    pub start: usize,
    pub end: usize,
    pub top_spacer: f32,
    pub bottom_spacer: f32,
}

pub(crate) fn compute_prefix_offsets(messages: &[MessageDto]) -> Vec<f32> {
    let heights = estimate_message_heights(messages);
    let mut offsets = Vec::with_capacity(heights.len() + 1);
    offsets.push(0.0);
    let mut acc = 0.0_f32;
    for h in heights {
        acc += h;
        offsets.push(acc);
    }
    offsets
}

/// Computes the visible `[start, end)` message slice plus top/bottom spacer heights.
/// Falls back to rendering everything when `len <= VIRTUALIZE_THRESHOLD` or offsets are stale.
pub(crate) fn compute_virtual_window(
    offsets: &[f32],
    abs_y: f32,
    viewport_h: f32,
    sticky_bottom: bool,
    prev: Option<(usize, usize)>,
    force_index: Option<usize>,
) -> VirtualWindow {
    let len = offsets.len().saturating_sub(1);
    if len <= VIRTUALIZE_THRESHOLD {
        return VirtualWindow {
            start: 0,
            end: len,
            top_spacer: 0.0,
            bottom_spacer: 0.0,
        };
    }

    let total_h = offsets[len];
    let vh = viewport_h.max(300.0);

    let (start, end) = if let Some(fidx) = force_index.filter(|&i| i < len) {
        let center = offsets[fidx];
        let win_top = (center - vh * 0.5 - VIRTUALIZE_OVERSCAN_PX).max(0.0);
        let win_bot = (center + vh * 0.5 + VIRTUALIZE_OVERSCAN_PX).min(total_h);
        let s = offsets.partition_point(|&y| y < win_top).min(fidx);
        let e = offsets
            .partition_point(|&y| y < win_bot)
            .max(fidx + 1)
            .min(len);
        (s, e)
    } else if sticky_bottom {
        let win_top = (total_h - vh - VIRTUALIZE_OVERSCAN_PX * 1.5).max(0.0);
        let s = offsets
            .partition_point(|&y| y < win_top)
            .min(len.saturating_sub(1));
        (s, len)
    } else if let Some((ps, pe)) = prev
        && ps < pe
        && pe <= len
        && (ps == 0 || abs_y >= offsets[ps] + VIRTUALIZE_HYSTERESIS_PX)
        && (pe == len || abs_y + vh <= offsets[pe] - VIRTUALIZE_HYSTERESIS_PX)
    {
        (ps, pe)
    } else {
        let safe_y = abs_y.clamp(0.0, total_h);
        let win_top = (safe_y - VIRTUALIZE_OVERSCAN_PX).max(0.0);
        let win_bot = (safe_y + vh + VIRTUALIZE_OVERSCAN_PX).min(total_h);
        let s = offsets
            .partition_point(|&y| y < win_top)
            .min(len.saturating_sub(1));
        let e = offsets
            .partition_point(|&y| y < win_bot)
            .max(s + 1)
            .min(len);
        (s, e)
    };

    VirtualWindow {
        start,
        end,
        top_spacer: offsets[start].max(0.0),
        bottom_spacer: (total_h - offsets[end]).max(0.0),
    }
}

pub(crate) fn estimate_anchor_message_id(messages: &[MessageDto], rel_y: f32) -> Option<i64> {
    if messages.is_empty() {
        return None;
    }
    let heights = estimate_message_heights(messages);
    let total: f32 = heights.iter().sum();
    let viewport = 520.0_f32;
    let scrollable = (total - viewport).max(0.0);
    let target_px = scrollable * rel_y.clamp(0.0, 1.0) + viewport * 0.4;
    let mut acc = 0.0_f32;
    for (idx, h) in heights.iter().enumerate() {
        acc += *h;
        if acc >= target_px {
            return messages.get(idx).map(|m| m.id.get());
        }
    }
    messages.last().map(|m| m.id.get())
}

pub(crate) fn estimate_message_scroll_y(messages: &[MessageDto], target_id: MessageId) -> f32 {
    let Some(tidx) = messages.iter().position(|m| m.id == target_id) else {
        return 1.0;
    };
    let heights = estimate_message_heights(messages);
    let total: f32 = heights.iter().sum();
    let before: f32 = heights.iter().take(tidx).sum();
    let target_h = heights.get(tidx).copied().unwrap_or(60.0);
    let viewport = 520.0_f32;
    let scrollable = (total - viewport).max(1.0);
    let desired = (before + target_h * 0.5 - viewport * 0.4).max(0.0);
    (desired / scrollable).clamp(0.0, 1.0)
}

pub(crate) fn prefs_path_for(profile: Option<&str>) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("messenger-rs");
    let file = profile.map_or_else(
        || "accent_hex.txt".to_owned(),
        |p| format!("accent_hex_{p}.txt"),
    );
    base.join(file)
}

pub(crate) fn pick_chat_files_task() -> Task<Action> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(|| {
                rfd::FileDialog::new()
                    .set_title("Выберите файлы для отправки")
                    .add_filter("Все файлы", &["*"])
                    .add_filter("Изображения", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
                    .add_filter(
                        "Документы",
                        &[
                            "pdf", "doc", "docx", "xls", "xlsx", "txt", "csv", "zip", "rar", "7z",
                        ],
                    )
                    .pick_files()
                    .unwrap_or_default()
            })
            .await
            .unwrap_or_default()
        },
        Action::ChatFilesPicked,
    )
}

pub(crate) fn pick_avatar_file_task() -> Task<Action> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(|| {
                rfd::FileDialog::new()
                    .set_title("Выберите фото для аватара")
                    .add_filter("Изображения", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])
                    .pick_file()
            })
            .await
            .ok()
            .flatten()
        },
        Action::AvatarFilePicked,
    )
}

pub(crate) fn known_chat_members(ws: &Workspace, chat_id: ChatId) -> Option<BTreeSet<UserId>> {
    if let Some(cached) = ws.chat_members_cache.get(&chat_id) {
        return Some(cached.clone());
    }
    if ws.selected_chat_id == Some(chat_id) && !ws.chat_members.is_empty() {
        return Some(ws.chat_members.iter().map(|m| m.user_id).collect());
    }
    if let Some(chat) = ws.chats.iter().find(|c| c.id == chat_id)
        && chat.chat_type == ChatType::Direct
    {
        let mut set = BTreeSet::new();
        set.insert(ws.user.id);
        if let Some(peer) = chat.peer_user_id {
            set.insert(peer);
        }
        return Some(set);
    }
    None
}

pub(crate) fn parse_ru_date(raw: &str, end_of_day: bool) -> Option<chrono::DateTime<chrono::Utc>> {
    use chrono::TimeZone as _;

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let naive = chrono::NaiveDate::parse_from_str(trimmed, "%d.%m.%Y")
        .or_else(|_| chrono::NaiveDate::parse_from_str(trimmed, "%Y-%m-%d"))
        .ok()?;
    let time = if end_of_day {
        chrono::NaiveTime::from_hms_opt(23, 59, 59)?
    } else {
        chrono::NaiveTime::from_hms_opt(0, 0, 0)?
    };
    let local_dt = naive.and_time(time);
    chrono::Local
        .from_local_datetime(&local_dt)
        .single()
        .map(|dt| dt.with_timezone(&chrono::Utc))
}

pub(crate) fn load_accent_pref(profile: Option<&str>) -> (u8, u8, u8) {
    let path = prefs_path_for(profile);
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| style::parse_hex(&raw))
        .unwrap_or(style::ACCENT_PRESETS[0])
}

pub(crate) fn save_accent_pref(profile: Option<&str>, rgb: (u8, u8, u8)) {
    let path = prefs_path_for(profile);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, style::format_hex(rgb));
}

pub(crate) fn audio_prefs_path_for(profile: Option<&str>) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("messenger-rs");
    let file = profile.map_or_else(
        || "audio_devices.txt".to_owned(),
        |p| format!("audio_devices_{p}.txt"),
    );
    base.join(file)
}

pub(crate) fn load_audio_pref(profile: Option<&str>) -> (Option<String>, Option<String>) {
    let Ok(raw) = std::fs::read_to_string(audio_prefs_path_for(profile)) else {
        return (None, None);
    };
    let mut lines = raw.lines();
    let inp = lines
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let out = lines
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    (inp, out)
}

pub(crate) fn save_audio_pref(profile: Option<&str>, input: Option<&str>, output: Option<&str>) {
    let path = audio_prefs_path_for(profile);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let text = format!("{}\n{}\n", input.unwrap_or(""), output.unwrap_or(""));
    let _ = std::fs::write(path, text);
}

pub(crate) fn unique_download_path(dir: &std::path::Path, safe_name: &str) -> PathBuf {
    let candidate = dir.join(safe_name);
    if !candidate.exists() {
        return candidate;
    }
    let path = std::path::Path::new(safe_name);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(safe_name);
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    for idx in 1..1000 {
        let name = if ext.is_empty() {
            format!("{stem} ({idx})")
        } else {
            format!("{stem} ({idx}).{ext}")
        };
        let next = dir.join(name);
        if !next.exists() {
            return next;
        }
    }
    candidate
}

pub(crate) fn open_local_path(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &path.display().to_string()])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}

pub(crate) async fn read_clipboard_image_png() -> Option<PathBuf> {
    tokio::task::spawn_blocking(|| {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt as _;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let dir = std::env::temp_dir().join("messenger-rs-clip");
            if std::fs::create_dir_all(&dir).is_err() {
                return None;
            }
            let out = dir.join(format!("paste_{}.png", Uuid::new_v4().simple()));
            let script = concat!(
                "Add-Type -AssemblyName System.Windows.Forms; ",
                "Add-Type -AssemblyName System.Drawing; ",
                "if ([System.Windows.Forms.Clipboard]::ContainsImage()) { ",
                "$img = [System.Windows.Forms.Clipboard]::GetImage(); ",
                "$img.Save($env:MESSENGER_PASTE_OUT, [System.Drawing.Imaging.ImageFormat]::Png); ",
                "$img.Dispose(); exit 0 } else { exit 2 }"
            );
            let status = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-STA", "-Command", script])
                .env("MESSENGER_PASTE_OUT", &out)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .ok()?;
            if status.success() && out.exists() {
                Some(out)
            } else {
                let _ = std::fs::remove_file(&out);
                None
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            None
        }
    })
    .await
    .ok()
    .flatten()
}

pub(crate) fn is_in_quiet_hours(
    enabled: bool,
    start_hour: u8,
    end_hour: u8,
    current_hour: u8,
) -> bool {
    if !enabled {
        return false;
    }
    let s = start_hour % 24;
    let e = end_hour % 24;
    let h = current_hour % 24;
    if s == e {
        return false;
    }
    if s < e {
        h >= s && h < e
    } else {
        h >= s || h < e
    }
}

pub(crate) struct ToastPayload {
    pub tag: String,
    pub group: String,
    pub title: String,
    pub body: String,
    pub attribution: Option<String>,
    /// Set `true` when our own `SoundEngine` already played a cue so Windows stays silent.
    pub silent: bool,
}

static TOAST_COOLDOWNS: std::sync::OnceLock<
    std::sync::Mutex<std::collections::HashMap<String, std::time::Instant>>,
> = std::sync::OnceLock::new();
static ACTIVE_TOAST_PROCS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub(crate) fn notify_windows_toast(payload: ToastPayload) {
    #[cfg(target_os = "windows")]
    {
        use std::sync::atomic::Ordering;
        use std::time::{Duration, Instant};

        const MAX_CONCURRENT_TOASTS: u32 = 4;
        const TAG_COOLDOWN: Duration = Duration::from_millis(1500);

        let now = Instant::now();
        let map =
            TOAST_COOLDOWNS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
        if let Ok(mut guard) = map.lock() {
            if let Some(prev) = guard.get(&payload.tag)
                && now.duration_since(*prev) < TAG_COOLDOWN
            {
                return;
            }
            if guard.len() > 64 {
                guard.retain(|_, ts| now.duration_since(*ts) < Duration::from_secs(30));
            }
            guard.insert(payload.tag.clone(), now);
        }
        if ACTIVE_TOAST_PROCS.load(Ordering::Relaxed) >= MAX_CONCURRENT_TOASTS {
            return;
        }
        ACTIVE_TOAST_PROCS.fetch_add(1, Ordering::Relaxed);

        let _ = std::thread::Builder::new()
            .name("win-toast".to_owned())
            .spawn(move || {
                use std::os::windows::process::CommandExt as _;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let script = concat!(
                    "$ErrorActionPreference='SilentlyContinue'; ",
                    "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType=WindowsRuntime] > $null; ",
                    "[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType=WindowsRuntime] > $null; ",
                    "$t=[System.Security.SecurityElement]::Escape($env:M_TOAST_TITLE); ",
                    "$b=[System.Security.SecurityElement]::Escape($env:M_TOAST_BODY); ",
                    "$a=[System.Security.SecurityElement]::Escape($env:M_TOAST_ATTR); ",
                    "$attrXml=if($a){ \"<text placement='attribution'>$a</text>\" } else { '' }; ",
                    "$audioXml=if($env:M_TOAST_SILENT -eq '1'){ \"<audio silent='true'/>\" } else { '' }; ",
                    "$xml=New-Object Windows.Data.Xml.Dom.XmlDocument; ",
                    "$xml.LoadXml(\"<toast><visual><binding template='ToastGeneric'><text>$t</text><text>$b</text>$attrXml</binding></visual>$audioXml</toast>\"); ",
                    "$toast=[Windows.UI.Notifications.ToastNotification]::new($xml); ",
                    "if($env:M_TOAST_TAG){ $toast.Tag=$env:M_TOAST_TAG }; ",
                    "if($env:M_TOAST_GROUP){ $toast.Group=$env:M_TOAST_GROUP }; ",
                    "[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('ВнутрьСеть').Show($toast)"
                );
                let _ = std::process::Command::new("powershell.exe")
                    .args(["-NoProfile", "-NonInteractive", "-Command", script])
                    .env("M_TOAST_TITLE", payload.title)
                    .env("M_TOAST_BODY", payload.body)
                    .env("M_TOAST_ATTR", payload.attribution.unwrap_or_default())
                    .env("M_TOAST_TAG", payload.tag)
                    .env("M_TOAST_GROUP", payload.group)
                    .env("M_TOAST_SILENT", if payload.silent { "1" } else { "0" })
                    .creation_flags(CREATE_NO_WINDOW)
                    .status();
                ACTIVE_TOAST_PROCS.fetch_sub(1, Ordering::Relaxed);
            });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = payload;
    }
}

pub(crate) fn open_external_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

pub(crate) fn reveal_local_path(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer.exe")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(parent) = path.parent() {
            let _ = std::process::Command::new("xdg-open").arg(parent).spawn();
        }
    }
}

#[cfg(test)]
mod responsive_layout_tests {
    use crate::types::{LayoutInput, ResponsiveLayout, compute_responsive_layout};

    fn layout(width: f32, narrow_show_list: bool, saved_collapsed: bool) -> ResponsiveLayout {
        compute_responsive_layout(LayoutInput {
            window_width: width,
            has_selected_chat: true,
            narrow_show_list,
            saved_drawer_open: true,
            saved_list_collapsed: saved_collapsed,
            saved_list_width: 300.0,
        })
    }

    #[test]
    fn hides_panels_progressively_and_restores_saved_state() {
        let wide = layout(1280.0, false, false);
        assert!(wide.show_rail && wide.show_list && wide.show_chat && wide.show_drawer);
        assert!(!wide.show_back_button);
        assert!((wide.effective_list_width - 300.0).abs() < f32::EPSILON);

        // Medium width hides drawer first while keeping list + feed.
        let med = layout(900.0, false, false);
        assert!(med.show_rail && med.show_list && med.show_chat);
        assert!(!med.show_drawer && !med.can_show_drawer);

        // With collapsed list (68px strip), drawer fits at 900px.
        let med_collapsed = layout(900.0, false, true);
        assert!(med_collapsed.show_drawer && med_collapsed.can_show_drawer);

        // Narrow width hides list when chat is selected and exposes Back button.
        let narrow = layout(640.0, false, false);
        assert!(narrow.show_rail && !narrow.show_list && narrow.show_chat);
        assert!(narrow.show_back_button && !narrow.show_drawer);

        // Extra narrow hides rail as well -> pure chat feed.
        let tiny_feed = layout(400.0, false, false);
        assert!(!tiny_feed.show_rail && !tiny_feed.show_list && tiny_feed.show_chat);
        assert!(tiny_feed.show_back_button && tiny_feed.compact_window);

        // Back button shows full-width chat list without losing selected chat.
        let tiny_list = layout(400.0, true, false);
        assert!(!tiny_list.show_rail && tiny_list.show_list && !tiny_list.show_chat);
        assert!(tiny_list.list_full_width);

        // Stretching back restores exact previous panel layout.
        let restored = layout(1280.0, true, false);
        assert_eq!(restored, wide);
    }

    #[test]
    #[expect(
        clippy::cast_precision_loss,
        reason = "synthetic pixel offsets for bounded 10,000-message test fixture"
    )]
    fn virtual_window_handles_short_and_large_feeds_with_hysteresis() {
        use super::{VIRTUALIZE_THRESHOLD, compute_virtual_window};

        // Short chat renders everything without spacers.
        let short: Vec<f32> = (0..=50).map(|i| i as f32 * 60.0).collect();
        let sw = compute_virtual_window(&short, 0.0, 600.0, true, None, None);
        assert_eq!((sw.start, sw.end), (0, 50));
        assert!(sw.top_spacer.abs() < f32::EPSILON && sw.bottom_spacer.abs() < f32::EPSILON);

        // Large 10,000-message chat renders only a bounded slice.
        let n = 10_000_usize;
        assert!(n > VIRTUALIZE_THRESHOLD);
        let offsets: Vec<f32> = (0..=n).map(|i| i as f32 * 60.0).collect();
        let total = offsets[n];

        let bottom = compute_virtual_window(&offsets, total - 600.0, 600.0, true, None, None);
        assert_eq!(bottom.end, n);
        assert!(bottom.start > 9_800 && bottom.top_spacer > 0.0);
        assert!(bottom.bottom_spacer.abs() < f32::EPSILON);

        let mid_y = 300_000.0;
        let mid = compute_virtual_window(&offsets, mid_y, 600.0, false, None, None);
        assert!(mid.start > 0 && mid.end < n);
        assert!(mid.end - mid.start < 80);
        assert!(mid.top_spacer > 0.0 && mid.bottom_spacer > 0.0);

        // Tiny scroll inside overscan buffer reuses exact previous window.
        let mid_same = compute_virtual_window(
            &offsets,
            mid_y + 120.0,
            600.0,
            false,
            Some((mid.start, mid.end)),
            None,
        );
        assert_eq!((mid_same.start, mid_same.end), (mid.start, mid.end));

        // Force index (jump to message) always keeps the target inside the window.
        let jumped = compute_virtual_window(&offsets, 0.0, 600.0, false, None, Some(1_234));
        assert!(jumped.start <= 1_234 && 1_234 < jumped.end);

        // Top of feed starts at 0 with zero top spacer.
        let top = compute_virtual_window(&offsets, 0.0, 600.0, false, None, None);
        assert_eq!(top.start, 0);
        assert!(top.top_spacer.abs() < f32::EPSILON && top.bottom_spacer > 0.0);
    }

    #[test]
    fn quiet_hours_handles_overnight_and_same_day_ranges() {
        use super::is_in_quiet_hours;

        assert!(!is_in_quiet_hours(false, 22, 8, 23));
        assert!(is_in_quiet_hours(true, 22, 8, 22));
        assert!(is_in_quiet_hours(true, 22, 8, 23));
        assert!(is_in_quiet_hours(true, 22, 8, 0));
        assert!(is_in_quiet_hours(true, 22, 8, 7));
        assert!(!is_in_quiet_hours(true, 22, 8, 8));
        assert!(!is_in_quiet_hours(true, 22, 8, 15));

        assert!(is_in_quiet_hours(true, 9, 17, 12));
        assert!(!is_in_quiet_hours(true, 9, 17, 17));
        assert!(!is_in_quiet_hours(true, 10, 10, 10));
    }

    #[test]
    fn merge_history_window_dedups_orders_and_trims_sliding_window() {
        use messenger_protocol::enums::MessageKind;
        use messenger_protocol::ids::{ChatId, MessageId, UserId};
        use messenger_protocol::message::MessageDto;

        let make = |id: i64| MessageDto {
            id: MessageId(id),
            chat_id: ChatId(1),
            kind: MessageKind::User,
            sender_id: Some(UserId(1)),
            target_user_id: None,
            system_event_type: None,
            content: Some(format!("m{id}")),
            reply_to: None,
            forwarded_from_id: None,
            root_forwarded_from_id: None,
            is_deleted: false,
            created_at: chrono::Utc::now(),
            edited_at: None,
            pinned_at: None,
            pinned_by_user_id: None,
            is_silent: false,
            reply_count: 0,
            files: Vec::new(),
            voice: None,
            poll: None,
            reactions: Vec::new(),
        };

        let mut msgs = vec![make(10), make(11), make(12), make(13)];
        let prep =
            super::merge_history_window(&mut msgs, vec![make(9), make(8), make(10)], true, 5);
        assert_eq!(prep.added_prefix, 2);
        assert_eq!(prep.trimmed_head, 0);
        assert_eq!(prep.trimmed_tail, 1);
        assert_eq!(
            msgs.iter().map(|m| m.id.get()).collect::<Vec<_>>(),
            vec![8, 9, 10, 11, 12]
        );

        let app =
            super::merge_history_window(&mut msgs, vec![make(12), make(14), make(13)], false, 5);
        assert_eq!(app.added_prefix, 0);
        assert_eq!(app.trimmed_head, 2);
        assert_eq!(app.trimmed_tail, 0);
        assert_eq!(
            msgs.iter().map(|m| m.id.get()).collect::<Vec<_>>(),
            vec![10, 11, 12, 13, 14]
        );
    }
}
