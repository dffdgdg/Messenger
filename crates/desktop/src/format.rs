//! Text formatting matching **`ВнутрьСеть`** Russian UI strings, dates, and user resolution.

use std::collections::BTreeMap;

use chrono::{DateTime, Datelike as _, Local, NaiveDate, Timelike as _, Utc};
use messenger_protocol::chat::ChatDto;
use messenger_protocol::enums::{ChatType, SystemEventType, UiTheme, UserStatusType};
use messenger_protocol::ids::UserId;
use messenger_protocol::message::{MessageDto, PreviewAttachment};
use messenger_protocol::user::UserSummaryDto;

const MONTHS_NOM: &[&str] = &[
    "Январь",
    "Февраль",
    "Март",
    "Апрель",
    "Май",
    "Июнь",
    "Июль",
    "Август",
    "Сентябрь",
    "Октябрь",
    "Ноябрь",
    "Декабрь",
];

const MONTHS_GEN: &[&str] = &[
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];

pub fn format_display_name(user: &UserSummaryDto) -> String {
    let parts: Vec<&str> = [
        user.surname.as_deref(),
        user.name.as_deref(),
        user.midname.as_deref(),
    ]
    .into_iter()
    .flatten()
    .map(str::trim)
    .filter(|s| !s.is_empty())
    .collect();
    if parts.is_empty() {
        user.username.clone()
    } else {
        parts.join(" ")
    }
}

pub fn user_initials(user: Option<&UserSummaryDto>, fallback: &str) -> String {
    let source = user.map_or_else(|| fallback.to_owned(), format_display_name);
    let mut out = String::new();
    for part in source.split_whitespace().take(2) {
        if let Some(ch) = part.chars().next() {
            out.extend(ch.to_uppercase());
        }
    }
    if out.is_empty() { "?".to_owned() } else { out }
}

pub fn resolve_user_name(users: &BTreeMap<UserId, UserSummaryDto>, user_id: UserId) -> String {
    users
        .get(&user_id)
        .map_or_else(|| format!("#{user_id}"), format_display_name)
}

pub fn format_chat_title(chat: &ChatDto, users: &BTreeMap<UserId, UserSummaryDto>) -> String {
    if let Some(name) = &chat.name
        && !name.trim().is_empty()
    {
        return name.clone();
    }
    match chat.chat_type {
        ChatType::Direct => chat.peer_user_id.map_or_else(
            || format!("Диалог #{}", chat.id),
            |id| resolve_user_name(users, id),
        ),
        ChatType::Group => format!("Группа #{}", chat.id),
        ChatType::Department => format!("Отдел #{}", chat.id),
        ChatType::DepartmentHeads => "Руководители отделов".to_owned(),
    }
}

pub const fn format_status_label(status: UserStatusType) -> &'static str {
    match status {
        UserStatusType::Online => "В сети",
        UserStatusType::Away => "Отошёл",
        UserStatusType::Busy => "Занят",
        UserStatusType::DoNotDisturb => "Не беспокоить",
    }
}

pub const fn format_theme_label(theme: UiTheme) -> &'static str {
    match theme {
        UiTheme::Light => "Светлая",
        UiTheme::Dark => "Тёмная",
        UiTheme::Colored => "Цветная",
        UiTheme::System => "Системная",
    }
}

pub fn format_last_seen(user: &UserSummaryDto) -> String {
    if user.is_online {
        return format_status_label(user.status_type).to_owned();
    }
    user.last_online_at.map_or_else(
        || "не в сети".to_owned(),
        |ts| format!("был(а) {}", ts.with_timezone(&Local).format("%d.%m.%Y")),
    )
}

pub fn format_last_message_preview(
    chat: &ChatDto,
    me: UserId,
    users: &BTreeMap<UserId, UserSummaryDto>,
) -> String {
    let Some(lm) = &chat.last_message else {
        return "Нет сообщений".to_owned();
    };
    if lm.is_deleted {
        return "Сообщение удалено".to_owned();
    }
    let prefix = if lm.sender_id == Some(me) {
        "Вы: ".to_owned()
    } else if chat.chat_type != ChatType::Direct
        && let Some(sid) = lm.sender_id
    {
        format!("{}: ", resolve_user_name(users, sid))
    } else {
        String::new()
    };

    if let Some(ev) = lm.system_event_type {
        return format_system_event(ev, lm.sender_id, lm.target_user_id, users);
    }
    if let Some(text) = &lm.content {
        return truncate_chars(&format!("{prefix}{text}"), 34);
    }
    let att = match lm.attachment {
        PreviewAttachment::Files { .. } => "Вложение",
        PreviewAttachment::Voice => "Голосовое сообщение",
        PreviewAttachment::Poll => "Опрос",
        PreviewAttachment::None => "",
    };
    truncate_chars(&format!("{prefix}{att}"), 34)
}

/// Structured token inside a rendered system event pill so user names can be clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemSegment {
    Text(String),
    User(UserId, String),
}

pub fn format_system_event_parts(
    ev: SystemEventType,
    sender_id: Option<UserId>,
    target_user_id: Option<UserId>,
    users: &BTreeMap<UserId, UserSummaryDto>,
) -> Vec<SystemSegment> {
    let actor_seg = sender_id.map(|id| SystemSegment::User(id, resolve_user_name(users, id)));
    let target_seg = target_user_id.map(|id| SystemSegment::User(id, resolve_user_name(users, id)));
    let mut parts = Vec::new();
    match ev {
        SystemEventType::ChatCreated => parts.push(SystemSegment::Text("Чат создан".to_owned())),
        SystemEventType::MemberAdded => {
            parts.push(SystemSegment::Text("Добавлен(а):".to_owned()));
            if let Some(t) = target_seg {
                parts.push(t);
            }
        }
        SystemEventType::MemberRemoved => {
            parts.push(SystemSegment::Text("Удалён(а):".to_owned()));
            if let Some(t) = target_seg {
                parts.push(t);
            }
        }
        SystemEventType::MemberLeft => {
            if let Some(t) = target_seg {
                parts.push(t);
            }
            parts.push(SystemSegment::Text("вышел(ла) из чата".to_owned()));
        }
        SystemEventType::RoleChanged => {
            parts.push(SystemSegment::Text("Роль изменена:".to_owned()));
            if let Some(t) = target_seg {
                parts.push(t);
            }
        }
        SystemEventType::CallStarted => {
            if let Some(a) = actor_seg {
                parts.push(a);
            }
            parts.push(SystemSegment::Text("начал(а) звонок".to_owned()));
        }
        SystemEventType::CallEnded => {
            if let Some(a) = actor_seg {
                parts.push(a);
            }
            parts.push(SystemSegment::Text("завершил(а) звонок".to_owned()));
        }
        SystemEventType::MessagePinned => {
            if let Some(a) = actor_seg {
                parts.push(a);
            }
            parts.push(SystemSegment::Text("закрепил(а) сообщение".to_owned()));
        }
        SystemEventType::MessageUnpinned => {
            if let Some(a) = actor_seg {
                parts.push(a);
            }
            parts.push(SystemSegment::Text("открепил(а) сообщение".to_owned()));
        }
        SystemEventType::ChatAvatarUpdated => {
            parts.push(SystemSegment::Text("Аватар чата обновлён".to_owned()));
        }
    }
    parts
}

pub fn format_system_event(
    ev: SystemEventType,
    sender_id: Option<UserId>,
    target_user_id: Option<UserId>,
    users: &BTreeMap<UserId, UserSummaryDto>,
) -> String {
    format_system_event_parts(ev, sender_id, target_user_id, users)
        .into_iter()
        .map(|seg| match seg {
            SystemSegment::Text(s) | SystemSegment::User(_, s) => s,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn format_time_hm(ts: DateTime<Utc>) -> String {
    ts.with_timezone(&Local).format("%H:%M").to_string()
}

pub fn format_date_dmy(ts: DateTime<Utc>) -> String {
    ts.with_timezone(&Local).format("%d.%m.%Y").to_string()
}

pub fn format_time_hm_short(ts: DateTime<Utc>) -> String {
    let local = ts.with_timezone(&Local);
    format!("{}:{:02}", local.hour(), local.minute())
}

pub fn message_local_date(ts: DateTime<Utc>) -> NaiveDate {
    ts.with_timezone(&Local).date_naive()
}

pub fn format_date_separator(date: NaiveDate) -> String {
    let today = Local::now().date_naive();
    if date == today {
        return "Сегодня".to_owned();
    }
    if today.pred_opt() == Some(date) {
        return "Вчера".to_owned();
    }
    let idx = usize::try_from(date.month0()).unwrap_or(0);
    let month = MONTHS_GEN.get(idx).copied().unwrap_or("");
    format!("{} {month}", date.day())
}

pub fn format_file_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    if bytes >= MB {
        format!("{}.{} МБ", bytes / MB, ((bytes % MB) * 10) / MB)
    } else if bytes >= KB {
        format!("{}.{} КБ", bytes / KB, ((bytes % KB) * 10) / KB)
    } else {
        format!("{bytes} Б")
    }
}

pub fn format_duration_ms(ms: u32) -> String {
    let total = ms / 1000;
    format!("{}:{:02}", total / 60, total % 60)
}

pub fn format_voice_duration_ms(ms: u32) -> String {
    let total = ms / 1000;
    format!("{:02}:{:02}", total / 60, total % 60)
}

pub fn format_elapsed_secs(secs: u64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    let s = secs % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn format_chat_list_time(ts: DateTime<Utc>) -> String {
    let local = ts.with_timezone(&Local);
    let today = Local::now().date_naive();
    if local.date_naive() == today {
        return local.format("%H:%M").to_string();
    }
    let idx = usize::try_from(local.month0()).unwrap_or(0);
    let month = MONTHS_GEN.get(idx).copied().unwrap_or("");
    format!("{} {month}", local.day())
}

pub fn format_message_body(msg: &MessageDto) -> String {
    if msg.is_deleted {
        return "Сообщение удалено".to_owned();
    }
    if let Some(content) = &msg.content {
        return content.clone();
    }
    if !msg.files.is_empty() || msg.voice.is_some() {
        return String::new();
    }
    if msg.forwarded_from_id.is_some() {
        return "Пересланное сообщение".to_owned();
    }
    String::new()
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

/// Formats a Russian count with proper plural declension (e.g. `4 участника`, `10 участников`).
pub fn ru_plural(count: u64, one: &'static str, few: &'static str, many: &'static str) -> String {
    let mod100 = count % 100;
    let mod10 = count % 10;
    let word = if (11..=14).contains(&mod100) {
        many
    } else if mod10 == 1 {
        one
    } else if (2..=4).contains(&mod10) {
        few
    } else {
        many
    };
    format!("{count} {word}")
}

/// Rounds a poll option percentage to the nearest integer in `0..=100`.
pub const fn format_poll_pct(votes: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    let rounded = (votes.saturating_mul(100).saturating_add(total / 2)) / total;
    if rounded > 100 { 100 } else { rounded }
}

/// Conservative single-line pixel width estimate for `Segoe UI` body text.
pub fn estimate_line_px(text: &str, font_size: f32) -> f32 {
    let mut sum = 0.0_f32;
    for ch in text.chars() {
        let factor = if ch.is_whitespace() {
            0.30
        } else if matches!(
            ch,
            'i' | 'l' | 't' | 'f' | 'j' | 'r' | 'I' | '.' | ',' | ':' | ';' | '!' | '\'' | '|'
        ) {
            0.32
        } else if matches!(
            ch,
            'W' | 'M'
                | 'Ж'
                | 'Ш'
                | 'Щ'
                | 'Ю'
                | 'Ф'
                | 'Ы'
                | 'М'
                | 'w'
                | 'm'
                | 'ш'
                | 'щ'
                | 'ж'
                | 'ю'
                | 'ы'
        ) {
            0.78
        } else if ch.is_uppercase() {
            0.66
        } else {
            0.57
        };
        sum += factor * font_size;
    }
    sum
}

/// Truncates single-line chat/contact text smoothly based on available pixel width.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped positive pixel width converted to character budget"
)]
pub fn truncate_for_px(text: &str, available_px: f32, avg_char_px: f32) -> String {
    let single = text.replace(['\r', '\n'], " ");
    let safe_char_px = avg_char_px.max(4.0);
    let budget = (available_px.max(12.0) / safe_char_px).floor() as usize;
    truncate_chars(&single, budget.max(3))
}

pub fn format_month_year(ts: DateTime<Utc>) -> String {
    let local = ts.with_timezone(&Local);
    let idx = usize::try_from(local.month0()).unwrap_or(0);
    let month = MONTHS_NOM.get(idx).copied().unwrap_or("");
    format!("{month} {} г.", local.year())
}

pub fn format_date_time_ru(ts: DateTime<Utc>) -> String {
    let local = ts.with_timezone(&Local);
    let idx = usize::try_from(local.month0()).unwrap_or(0);
    let month = MONTHS_GEN.get(idx).copied().unwrap_or("");
    format!(
        "{} {month} {} в {}",
        local.day(),
        local.year(),
        local.format("%H:%M")
    )
}

/// Returns `true` when the filename has a supported raster image extension.
pub fn is_image_filename(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    )
}

pub fn is_gif_file(file_name: &str, content_type: &str) -> bool {
    content_type.eq_ignore_ascii_case("image/gif")
        || file_name
            .rsplit('.')
            .next()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("gif"))
}

/// Returns `true` when the filename is a plain-text/code/log file suitable for in-app preview.
pub fn is_text_preview_filename(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "txt"
            | "md"
            | "log"
            | "json"
            | "toml"
            | "yaml"
            | "yml"
            | "rs"
            | "py"
            | "cs"
            | "js"
            | "ts"
            | "css"
            | "sql"
            | "csv"
            | "ini"
            | "xml"
            | "cfg"
            | "conf"
    )
}

/// Returns an RGB tile color matching Telegram's shared-files drawer palette.
pub fn file_tile_rgb(file_name: &str, content_type: &str) -> (u8, u8, u8) {
    let ext = file_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if content_type.starts_with("image/") || content_type.starts_with("video/") {
        return (0x7c, 0x3a, 0xed);
    }
    if content_type.starts_with("audio/")
        || matches!(ext.as_str(), "ogg" | "mp3" | "wav" | "m4a" | "flac")
    {
        return (0xd9, 0x77, 0x06);
    }
    match ext.as_str() {
        "csv" | "xls" | "xlsx" | "ods" => (0x16, 0xa3, 0x4a),
        "doc" | "docx" | "txt" | "md" | "rtf" | "log" | "json" => (0x25, 0x63, 0xeb),
        "zip" | "rar" | "7z" | "tar" | "gz" | "pdf" | "ba2" | "exe" => (0xdc, 0x4c, 0x57),
        _ => (0x4f, 0x6b, 0x99),
    }
}
