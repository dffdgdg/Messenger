//! Categorized emoji picker with Russian keyword search and recent emojis persistence.

use std::path::PathBuf;

use iced::widget::{button, column, container, row, text, text_input};
use iced::{Alignment, Border, Color, Element, Length, border};

use crate::icons::{self, IconKind};
use crate::style::{self, Palette};
use crate::{Action, Workspace};

const MAX_RECENT_EMOJIS: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum EmojiTab {
    Recent,
    #[default]
    Smileys,
    Gestures,
    Hearts,
    Work,
    Misc,
}

impl EmojiTab {
    pub const ALL: &[Self] = &[
        Self::Recent,
        Self::Smileys,
        Self::Gestures,
        Self::Hearts,
        Self::Work,
        Self::Misc,
    ];

    pub const fn icon_glyph(self) -> &'static str {
        match self {
            Self::Recent => "🕒",
            Self::Smileys => "😀",
            Self::Gestures => "👍",
            Self::Hearts => "❤️",
            Self::Work => "💼",
            Self::Misc => "☕",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Recent => "Недавние",
            Self::Smileys => "Смайлы",
            Self::Gestures => "Жесты",
            Self::Hearts => "Сердца и эмоции",
            Self::Work => "Работа",
            Self::Misc => "Разное",
        }
    }
}

struct EmojiEntry {
    glyph: &'static str,
    tab: EmojiTab,
    keywords: &'static str,
}

const EMOJI_CATALOG: &[EmojiEntry] = &[
    // Smileys
    EmojiEntry {
        glyph: "😀",
        tab: EmojiTab::Smileys,
        keywords: "улыбка радость привет смех",
    },
    EmojiEntry {
        glyph: "😃",
        tab: EmojiTab::Smileys,
        keywords: "улыбка веселье счастливый",
    },
    EmojiEntry {
        glyph: "😄",
        tab: EmojiTab::Smileys,
        keywords: "смех радость улыбка",
    },
    EmojiEntry {
        glyph: "😁",
        tab: EmojiTab::Smileys,
        keywords: "оскал улыбка зубы радость",
    },
    EmojiEntry {
        glyph: "😅",
        tab: EmojiTab::Smileys,
        keywords: "неловко пот улыбка",
    },
    EmojiEntry {
        glyph: "😂",
        tab: EmojiTab::Smileys,
        keywords: "смех слезы лол ржач",
    },
    EmojiEntry {
        glyph: "🤣",
        tab: EmojiTab::Smileys,
        keywords: "ржу смех слезы катаюсь",
    },
    EmojiEntry {
        glyph: "😊",
        tab: EmojiTab::Smileys,
        keywords: "стесняюсь улыбка мило",
    },
    EmojiEntry {
        glyph: "😇",
        tab: EmojiTab::Smileys,
        keywords: "ангел нимб добрый",
    },
    EmojiEntry {
        glyph: "🙂",
        tab: EmojiTab::Smileys,
        keywords: "слегка улыбка ок норма",
    },
    EmojiEntry {
        glyph: "😉",
        tab: EmojiTab::Smileys,
        keywords: "подмигнул хитро",
    },
    EmojiEntry {
        glyph: "😍",
        tab: EmojiTab::Smileys,
        keywords: "любовь влюблен сердечки супер",
    },
    EmojiEntry {
        glyph: "🥰",
        tab: EmojiTab::Smileys,
        keywords: "любовь забота сердечки",
    },
    EmojiEntry {
        glyph: "😘",
        tab: EmojiTab::Smileys,
        keywords: "поцелуй любовь чмок",
    },
    EmojiEntry {
        glyph: "😋",
        tab: EmojiTab::Smileys,
        keywords: "вкусно язык ням",
    },
    EmojiEntry {
        glyph: "😎",
        tab: EmojiTab::Smileys,
        keywords: "крутой очки класс",
    },
    EmojiEntry {
        glyph: "🤩",
        tab: EmojiTab::Smileys,
        keywords: "восторг звезды вау",
    },
    EmojiEntry {
        glyph: "🥳",
        tab: EmojiTab::Smileys,
        keywords: "праздник вечеринка торт ура",
    },
    EmojiEntry {
        glyph: "🤔",
        tab: EmojiTab::Smileys,
        keywords: "думаю вопрос сомнение",
    },
    EmojiEntry {
        glyph: "🤨",
        tab: EmojiTab::Smileys,
        keywords: "подозрительно бровь сомнение",
    },
    EmojiEntry {
        glyph: "😐",
        tab: EmojiTab::Smileys,
        keywords: "нейтрально покерфейс",
    },
    EmojiEntry {
        glyph: "😑",
        tab: EmojiTab::Smileys,
        keywords: "недоволен без эмоций",
    },
    EmojiEntry {
        glyph: "😏",
        tab: EmojiTab::Smileys,
        keywords: "ухмылка хитро",
    },
    EmojiEntry {
        glyph: "🙄",
        tab: EmojiTab::Smileys,
        keywords: "закатил глаза ну да",
    },
    EmojiEntry {
        glyph: "😴",
        tab: EmojiTab::Smileys,
        keywords: "спать устал сон",
    },
    EmojiEntry {
        glyph: "😮",
        tab: EmojiTab::Smileys,
        keywords: "ого удивлен рот",
    },
    EmojiEntry {
        glyph: "😲",
        tab: EmojiTab::Smileys,
        keywords: "шок удивление вау",
    },
    EmojiEntry {
        glyph: "😳",
        tab: EmojiTab::Smileys,
        keywords: "смущен краснею шок",
    },
    EmojiEntry {
        glyph: "😔",
        tab: EmojiTab::Smileys,
        keywords: "грустно печаль жаль",
    },
    EmojiEntry {
        glyph: "😢",
        tab: EmojiTab::Smileys,
        keywords: "слеза плачу грустно",
    },
    EmojiEntry {
        glyph: "😭",
        tab: EmojiTab::Smileys,
        keywords: "рыдаю плачу грусть",
    },
    EmojiEntry {
        glyph: "😤",
        tab: EmojiTab::Smileys,
        keywords: "злюсь пар выдох",
    },
    EmojiEntry {
        glyph: "😠",
        tab: EmojiTab::Smileys,
        keywords: "злость сердит",
    },
    EmojiEntry {
        glyph: "🤬",
        tab: EmojiTab::Smileys,
        keywords: "мат злой ругается",
    },
    EmojiEntry {
        glyph: "🤯",
        tab: EmojiTab::Smileys,
        keywords: "взрыв мозга шок",
    },
    EmojiEntry {
        glyph: "🥶",
        tab: EmojiTab::Smileys,
        keywords: "холодно мороз замерз",
    },
    EmojiEntry {
        glyph: "🥵",
        tab: EmojiTab::Smileys,
        keywords: "жарко пот",
    },
    EmojiEntry {
        glyph: "🤒",
        tab: EmojiTab::Smileys,
        keywords: "болею температура градусник",
    },
    EmojiEntry {
        glyph: "🤗",
        tab: EmojiTab::Smileys,
        keywords: "обнимашки объятия",
    },
    EmojiEntry {
        glyph: "🫡",
        tab: EmojiTab::Smileys,
        keywords: "честь понял принято",
    },
    // Gestures
    EmojiEntry {
        glyph: "👍",
        tab: EmojiTab::Gestures,
        keywords: "лайк ок хорошо супер да класс",
    },
    EmojiEntry {
        glyph: "👎",
        tab: EmojiTab::Gestures,
        keywords: "дизлайк плохо нет",
    },
    EmojiEntry {
        glyph: "👌",
        tab: EmojiTab::Gestures,
        keywords: "ок отлично норма",
    },
    EmojiEntry {
        glyph: "✌️",
        tab: EmojiTab::Gestures,
        keywords: "мир победа виктори",
    },
    EmojiEntry {
        glyph: "🤞",
        tab: EmojiTab::Gestures,
        keywords: "удача пальцы скрестил",
    },
    EmojiEntry {
        glyph: "🤟",
        tab: EmojiTab::Gestures,
        keywords: "рок люблю",
    },
    EmojiEntry {
        glyph: "👏",
        tab: EmojiTab::Gestures,
        keywords: "аплодисменты браво хлопаю",
    },
    EmojiEntry {
        glyph: "🙌",
        tab: EmojiTab::Gestures,
        keywords: "ура победа руки вверх",
    },
    EmojiEntry {
        glyph: "🙏",
        tab: EmojiTab::Gestures,
        keywords: "спасибо пожалуйста просьба",
    },
    EmojiEntry {
        glyph: "🤝",
        tab: EmojiTab::Gestures,
        keywords: "рукопожатие договорились сделка",
    },
    EmojiEntry {
        glyph: "💪",
        tab: EmojiTab::Gestures,
        keywords: "сила мощь молодец",
    },
    EmojiEntry {
        glyph: "👋",
        tab: EmojiTab::Gestures,
        keywords: "привет пока рука помахал",
    },
    EmojiEntry {
        glyph: "☝️",
        tab: EmojiTab::Gestures,
        keywords: "внимание важно палец вверх",
    },
    EmojiEntry {
        glyph: "👇",
        tab: EmojiTab::Gestures,
        keywords: "ниже смотри вниз",
    },
    EmojiEntry {
        glyph: "👉",
        tab: EmojiTab::Gestures,
        keywords: "вправо сюда",
    },
    EmojiEntry {
        glyph: "👈",
        tab: EmojiTab::Gestures,
        keywords: "влево туда",
    },
    EmojiEntry {
        glyph: "✍️",
        tab: EmojiTab::Gestures,
        keywords: "пишу заметка",
    },
    EmojiEntry {
        glyph: "🤷",
        tab: EmojiTab::Gestures,
        keywords: "не знаю пожимаю плечами",
    },
    EmojiEntry {
        glyph: "🤦",
        tab: EmojiTab::Gestures,
        keywords: "рука лицо фейспалм",
    },
    // Hearts & Effects
    EmojiEntry {
        glyph: "❤️",
        tab: EmojiTab::Hearts,
        keywords: "сердце любовь лайк красный",
    },
    EmojiEntry {
        glyph: "🧡",
        tab: EmojiTab::Hearts,
        keywords: "оранжевое сердце",
    },
    EmojiEntry {
        glyph: "💛",
        tab: EmojiTab::Hearts,
        keywords: "желтое сердце",
    },
    EmojiEntry {
        glyph: "💚",
        tab: EmojiTab::Hearts,
        keywords: "зеленое сердце",
    },
    EmojiEntry {
        glyph: "💙",
        tab: EmojiTab::Hearts,
        keywords: "синее сердце",
    },
    EmojiEntry {
        glyph: "💜",
        tab: EmojiTab::Hearts,
        keywords: "фиолетовое сердце",
    },
    EmojiEntry {
        glyph: "🤍",
        tab: EmojiTab::Hearts,
        keywords: "белое сердце",
    },
    EmojiEntry {
        glyph: "🖤",
        tab: EmojiTab::Hearts,
        keywords: "черное сердце",
    },
    EmojiEntry {
        glyph: "💔",
        tab: EmojiTab::Hearts,
        keywords: "разбитое сердце",
    },
    EmojiEntry {
        glyph: "💕",
        tab: EmojiTab::Hearts,
        keywords: "сердечки любовь",
    },
    EmojiEntry {
        glyph: "💖",
        tab: EmojiTab::Hearts,
        keywords: "искра сердце любовь",
    },
    EmojiEntry {
        glyph: "🔥",
        tab: EmojiTab::Hearts,
        keywords: "огонь топ круто жара",
    },
    EmojiEntry {
        glyph: "✨",
        tab: EmojiTab::Hearts,
        keywords: "блеск искры магия супер",
    },
    EmojiEntry {
        glyph: "⭐",
        tab: EmojiTab::Hearts,
        keywords: "звезда избранное рейтинг",
    },
    EmojiEntry {
        glyph: "🌟",
        tab: EmojiTab::Hearts,
        keywords: "сияние звезда",
    },
    EmojiEntry {
        glyph: "💯",
        tab: EmojiTab::Hearts,
        keywords: "сто процентов точно база",
    },
    EmojiEntry {
        glyph: "🎉",
        tab: EmojiTab::Hearts,
        keywords: "хлопушка праздник ура релиз",
    },
    EmojiEntry {
        glyph: "🎊",
        tab: EmojiTab::Hearts,
        keywords: "конфетти праздник",
    },
    EmojiEntry {
        glyph: "👀",
        tab: EmojiTab::Hearts,
        keywords: "глаза смотрю слежу",
    },
    EmojiEntry {
        glyph: "💥",
        tab: EmojiTab::Hearts,
        keywords: "бум взрыв",
    },
    // Work
    EmojiEntry {
        glyph: "✅",
        tab: EmojiTab::Work,
        keywords: "готово галочка да сделано ок",
    },
    EmojiEntry {
        glyph: "❌",
        tab: EmojiTab::Work,
        keywords: "нет крест ошибка отмена",
    },
    EmojiEntry {
        glyph: "⚠️",
        tab: EmojiTab::Work,
        keywords: "внимание предупреждение риск",
    },
    EmojiEntry {
        glyph: "ℹ️",
        tab: EmojiTab::Work,
        keywords: "инфо информация",
    },
    EmojiEntry {
        glyph: "🚀",
        tab: EmojiTab::Work,
        keywords: "ракета запуск релиз деплой",
    },
    EmojiEntry {
        glyph: "💡",
        tab: EmojiTab::Work,
        keywords: "идея лампа мысль",
    },
    EmojiEntry {
        glyph: "📌",
        tab: EmojiTab::Work,
        keywords: "закреп булавка важно",
    },
    EmojiEntry {
        glyph: "📎",
        tab: EmojiTab::Work,
        keywords: "скрепка файл вложение",
    },
    EmojiEntry {
        glyph: "📁",
        tab: EmojiTab::Work,
        keywords: "папка файлы",
    },
    EmojiEntry {
        glyph: "📅",
        tab: EmojiTab::Work,
        keywords: "календарь дата дедлайн",
    },
    EmojiEntry {
        glyph: "⏰",
        tab: EmojiTab::Work,
        keywords: "будильник время срок",
    },
    EmojiEntry {
        glyph: "📊",
        tab: EmojiTab::Work,
        keywords: "график отчет аналитика",
    },
    EmojiEntry {
        glyph: "📈",
        tab: EmojiTab::Work,
        keywords: "рост метрики график",
    },
    EmojiEntry {
        glyph: "💬",
        tab: EmojiTab::Work,
        keywords: "чат сообщение диалог",
    },
    EmojiEntry {
        glyph: "📞",
        tab: EmojiTab::Work,
        keywords: "звонок телефон созвон",
    },
    EmojiEntry {
        glyph: "🔔",
        tab: EmojiTab::Work,
        keywords: "уведомление колокольчик",
    },
    EmojiEntry {
        glyph: "🔒",
        tab: EmojiTab::Work,
        keywords: "замок защита доступ",
    },
    EmojiEntry {
        glyph: "🛠️",
        tab: EmojiTab::Work,
        keywords: "ремонт инструменты разработка фикс",
    },
    EmojiEntry {
        glyph: "🧪",
        tab: EmojiTab::Work,
        keywords: "тест эксперимент",
    },
    EmojiEntry {
        glyph: "🎯",
        tab: EmojiTab::Work,
        keywords: "цель точно задача",
    },
    // Misc
    EmojiEntry {
        glyph: "☕",
        tab: EmojiTab::Misc,
        keywords: "кофе перерыв утро",
    },
    EmojiEntry {
        glyph: "🍵",
        tab: EmojiTab::Misc,
        keywords: "чай перерыв",
    },
    EmojiEntry {
        glyph: "🍕",
        tab: EmojiTab::Misc,
        keywords: "пицца еда обед",
    },
    EmojiEntry {
        glyph: "🍔",
        tab: EmojiTab::Misc,
        keywords: "бургер еда обед",
    },
    EmojiEntry {
        glyph: "🎂",
        tab: EmojiTab::Misc,
        keywords: "торт день рождения праздник",
    },
    EmojiEntry {
        glyph: "🍎",
        tab: EmojiTab::Misc,
        keywords: "яблоко еда",
    },
    EmojiEntry {
        glyph: "☀️",
        tab: EmojiTab::Misc,
        keywords: "солнце погода тепло",
    },
    EmojiEntry {
        glyph: "🌙",
        tab: EmojiTab::Misc,
        keywords: "луна ночь",
    },
    EmojiEntry {
        glyph: "🌧️",
        tab: EmojiTab::Misc,
        keywords: "дождь погода",
    },
    EmojiEntry {
        glyph: "⚡",
        tab: EmojiTab::Misc,
        keywords: "молния быстро ток",
    },
    EmojiEntry {
        glyph: "🎁",
        tab: EmojiTab::Misc,
        keywords: "подарок праздник",
    },
    EmojiEntry {
        glyph: "🏆",
        tab: EmojiTab::Misc,
        keywords: "кубок победа награда",
    },
    EmojiEntry {
        glyph: "🎵",
        tab: EmojiTab::Misc,
        keywords: "музыка звук",
    },
    EmojiEntry {
        glyph: "🎧",
        tab: EmojiTab::Misc,
        keywords: "наушники звук созвон",
    },
    EmojiEntry {
        glyph: "🎮",
        tab: EmojiTab::Misc,
        keywords: "игры отдых",
    },
    EmojiEntry {
        glyph: "🚗",
        tab: EmojiTab::Misc,
        keywords: "машина дорога",
    },
    EmojiEntry {
        glyph: "🐱",
        tab: EmojiTab::Misc,
        keywords: "кот котик животное",
    },
    EmojiEntry {
        glyph: "🐶",
        tab: EmojiTab::Misc,
        keywords: "собака пес животное",
    },
    EmojiEntry {
        glyph: "🦊",
        tab: EmojiTab::Misc,
        keywords: "лиса животное",
    },
    EmojiEntry {
        glyph: "🐻",
        tab: EmojiTab::Misc,
        keywords: "медведь животное",
    },
    EmojiEntry {
        glyph: "🐼",
        tab: EmojiTab::Misc,
        keywords: "панда животное",
    },
    EmojiEntry {
        glyph: "🍕",
        tab: EmojiTab::Misc,
        keywords: "пицца еда обед",
    },
    EmojiEntry {
        glyph: "🍜",
        tab: EmojiTab::Misc,
        keywords: "рамен суп еда",
    },
    EmojiEntry {
        glyph: "🍵",
        tab: EmojiTab::Misc,
        keywords: "чай напиток отдых",
    },
    EmojiEntry {
        glyph: "🍿",
        tab: EmojiTab::Misc,
        keywords: "попкорн кино отдых",
    },
    EmojiEntry {
        glyph: "⚽",
        tab: EmojiTab::Misc,
        keywords: "футбол мяч спорт",
    },
    EmojiEntry {
        glyph: "🏀",
        tab: EmojiTab::Misc,
        keywords: "баскетбол мяч спорт",
    },
    EmojiEntry {
        glyph: "✈️",
        tab: EmojiTab::Misc,
        keywords: "самолет путешествие отпуск",
    },
    EmojiEntry {
        glyph: "🏠",
        tab: EmojiTab::Misc,
        keywords: "дом удаленка",
    },
    EmojiEntry {
        glyph: "🌟",
        tab: EmojiTab::Misc,
        keywords: "звезда супер блеск",
    },
    EmojiEntry {
        glyph: "🌈",
        tab: EmojiTab::Misc,
        keywords: "радуга погода",
    },
    EmojiEntry {
        glyph: "❄️",
        tab: EmojiTab::Misc,
        keywords: "снег зима мороз",
    },
    EmojiEntry {
        glyph: "🔔",
        tab: EmojiTab::Misc,
        keywords: "уведомление звонок колокольчик",
    },
    EmojiEntry {
        glyph: "🔕",
        tab: EmojiTab::Misc,
        keywords: "без звука тишина",
    },
    EmojiEntry {
        glyph: "🔒",
        tab: EmojiTab::Misc,
        keywords: "замок безопасность приватность",
    },
    EmojiEntry {
        glyph: "🔓",
        tab: EmojiTab::Misc,
        keywords: "открыто доступ",
    },
    EmojiEntry {
        glyph: "💡",
        tab: EmojiTab::Misc,
        keywords: "идея мысль лампочка",
    },
    EmojiEntry {
        glyph: "❓",
        tab: EmojiTab::Misc,
        keywords: "вопрос помощь",
    },
    EmojiEntry {
        glyph: "❗",
        tab: EmojiTab::Misc,
        keywords: "важно внимание восклицательный",
    },
];

pub fn recent_path_for(profile: Option<&str>) -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("messenger-rs");
    let file = profile.map_or_else(
        || "recent_emojis.txt".to_owned(),
        |p| format!("recent_emojis_{p}.txt"),
    );
    base.join(file)
}

pub fn load_recent(profile: Option<&str>) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(recent_path_for(profile)) else {
        return Vec::new();
    };
    raw.lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .take(MAX_RECENT_EMOJIS)
        .map(str::to_owned)
        .collect()
}

pub fn push_recent(profile: Option<&str>, list: &mut Vec<String>, glyph: &str) {
    list.retain(|item| item != glyph);
    list.insert(0, glyph.to_owned());
    list.truncate(MAX_RECENT_EMOJIS);
    let path = recent_path_for(profile);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, list.join("\n"));
}

fn normalize_ru(raw: &str) -> String {
    raw.trim().to_lowercase().replace('ё', "е")
}

fn search_emojis(raw_query: &str) -> Vec<&'static str> {
    let norm = normalize_ru(raw_query);
    let tokens: Vec<&str> = norm.split_whitespace().collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    EMOJI_CATALOG
        .iter()
        .filter(|e| {
            let kw = normalize_ru(e.keywords);
            let label = normalize_ru(e.tab.label());
            let extra = normalize_ru(extra_en_keywords(e.glyph));
            tokens.iter().all(|tok| {
                kw.contains(tok)
                    || label.contains(tok)
                    || extra.contains(tok)
                    || e.glyph.contains(tok)
            })
        })
        .map(|e| e.glyph)
        .collect()
}

fn extra_en_keywords(glyph: &str) -> &'static str {
    match glyph {
        "😀" | "😃" | "😄" | "😁" | "🙂" => "smile happy grin смайл смайлик",
        "😂" | "🤣" | "😅" => "lol laugh funny смешно смайл",
        "😍" | "🥰" | "😘" => "love heart kiss влюблен смайл",
        "😎" => "cool shades круто смайл",
        "🤔" => "think hmm вопрос смайл",
        "😢" | "😭" | "😔" => "sad cry tears слезы грусть смайл",
        "😠" | "🤬" | "😤" => "angry mad злость смайл",
        "👍" => "like ok thumbs up yes лайк палец",
        "👎" => "dislike thumbs down no дизлайк",
        "👌" => "ok okay nice отлично",
        "🙏" => "thanks please pray спасибо",
        "❤️" | "🧡" | "💛" | "💚" | "💙" | "💜" | "🤍" | "🖤" | "💕" | "💖" => {
            "heart love сердечко"
        }
        "🔥" => "fire hot lit топ",
        "✨" | "⭐" | "🌟" => "star sparkle звезда",
        "🎉" | "🎊" | "🥳" => "party celebrate ура",
        "✅" => "check done yes ок готово",
        "❌" => "no cross error ошибка",
        "🚀" => "rocket launch ship запуск",
        "☕" => "coffee morning кофе",
        _ => "",
    }
}

fn emoji_section_rows(count: usize) -> usize {
    count.div_ceil(8)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded emoji catalog row counts for pixel scroll offset estimation"
)]
pub(crate) fn tab_scroll_offset(has_recent: bool, recent_count: usize, target: EmojiTab) -> f32 {
    const HEADER_H: f32 = 22.0;
    const ROW_H: f32 = 38.0;
    const VIEW_H: f32 = 282.0;

    let mut sections: Vec<(EmojiTab, usize)> = Vec::with_capacity(6);
    if has_recent && recent_count > 0 {
        sections.push((EmojiTab::Recent, recent_count));
    }
    for &tab in EmojiTab::ALL {
        if tab == EmojiTab::Recent {
            continue;
        }
        let cnt = EMOJI_CATALOG.iter().filter(|e| e.tab == tab).count();
        if cnt > 0 {
            sections.push((tab, cnt));
        }
    }

    let total_h: f32 = sections
        .iter()
        .map(|(_, c)| HEADER_H + emoji_section_rows(*c) as f32 * ROW_H)
        .sum();
    let max_scroll = (total_h - VIEW_H).max(0.0);
    if max_scroll <= 1.0 {
        return 0.0;
    }

    let mut y = 0.0_f32;
    for (tab, cnt) in sections {
        if tab == target {
            return (y / max_scroll).clamp(0.0, 1.0);
        }
        y += HEADER_H + emoji_section_rows(cnt) as f32 * ROW_H;
    }
    0.0
}

fn push_emoji_group<'a>(
    mut col: iced::widget::Column<'a, Action>,
    pal: &Palette,
    label: &'static str,
    items: &[String],
) -> iced::widget::Column<'a, Action> {
    col = col.push(
        container(
            text(label)
                .size(10)
                .font(style::font_semibold())
                .color(pal.text_muted),
        )
        .padding(iced::Padding {
            top: 6.0,
            right: 2.0,
            bottom: 4.0,
            left: 2.0,
        }),
    );
    for chunk in items.chunks(8) {
        let mut r = row![].spacing(2).width(Length::Fill);
        for glyph in chunk {
            let p_em = *pal;
            let g_clone = glyph.clone();
            r = r.push(
                button(
                    container(text(glyph.clone()).size(19))
                        .width(Length::Fixed(34.0))
                        .height(Length::Fixed(34.0))
                        .align_x(Alignment::Center)
                        .align_y(Alignment::Center),
                )
                .padding(0)
                .style(move |_, status| style::ghost_button_style(&p_em, status))
                .on_press(Action::InsertEmoji(g_clone)),
            );
        }
        col = col.push(r);
    }
    col
}

#[expect(
    clippy::too_many_lines,
    reason = "Iced layout builder for full grouped searchable emoji picker popup"
)]
pub fn render_emoji_picker<'a>(ws: &'a Workspace, pal: &Palette) -> Element<'a, Action> {
    let p_in = *pal;
    let p_close = *pal;
    let query = ws.emoji_search.trim().to_lowercase();

    let mut tabs_row = row![]
        .spacing(2)
        .width(Length::Fill)
        .align_y(Alignment::Center);
    for &tab in EmojiTab::ALL {
        let active = query.is_empty() && ws.emoji_tab == tab;
        let bg = if active {
            pal.brand_soft
        } else {
            Color::TRANSPARENT
        };
        let hover_bg = if active {
            pal.brand_soft
        } else {
            pal.surface_hover
        };
        let bcol = if active {
            Color {
                a: 0.45,
                ..pal.brand
            }
        } else {
            Color::TRANSPARENT
        };
        tabs_row = tabs_row.push(
            button(
                container(text(tab.icon_glyph()).size(15))
                    .width(Length::Fill)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 4])
            .style(move |_, status| button::Style {
                background: Some(
                    if matches!(status, button::Status::Hovered) {
                        hover_bg
                    } else {
                        bg
                    }
                    .into(),
                ),
                border: Border {
                    radius: border::Radius::from(8.0),
                    width: 1.0,
                    color: bcol,
                },
                ..Default::default()
            })
            .on_press(Action::SetEmojiTab(tab)),
        );
    }

    let grid: Element<'a, Action> = if query.is_empty() {
        let mut col = column![].spacing(3).width(Length::Fill);
        if !ws.recent_emojis.is_empty() {
            col = push_emoji_group(col, pal, EmojiTab::Recent.label(), &ws.recent_emojis);
        }
        for &tab in EmojiTab::ALL {
            if tab == EmojiTab::Recent {
                continue;
            }
            let items: Vec<String> = EMOJI_CATALOG
                .iter()
                .filter(|e| e.tab == tab)
                .map(|e| e.glyph.to_owned())
                .collect();
            if !items.is_empty() {
                col = push_emoji_group(col, pal, tab.label(), &items);
            }
        }
        container(
            style::styled_scroll(pal, col)
                .id(iced::widget::Id::new(crate::EMOJI_SCROLL_ID))
                .height(Length::Shrink),
        )
        .width(Length::Fill)
        .max_height(282.0)
        .into()
    } else {
        let found: Vec<String> = search_emojis(&query)
            .into_iter()
            .map(str::to_owned)
            .collect();
        if found.is_empty() {
            container(text("Смайлики не найдены").size(12).color(pal.text_muted))
                .width(Length::Fill)
                .padding([28, 12])
                .align_x(Alignment::Center)
                .into()
        } else {
            let col = push_emoji_group(
                column![].spacing(3).width(Length::Fill),
                pal,
                "Результаты поиска",
                &found,
            );
            container(
                style::styled_scroll(pal, col)
                    .id(iced::widget::Id::new(crate::EMOJI_SCROLL_ID))
                    .height(Length::Shrink),
            )
            .width(Length::Fill)
            .max_height(282.0)
            .into()
        }
    };

    let surface = pal.surface;
    let border_col = pal.border_strong;
    let shadow_alpha = if pal.is_light { 0.14 } else { 0.44 };

    container(
        column![
            row![
                text_input("Поиск смайлика...", &ws.emoji_search)
                    .on_input(Action::EmojiSearchChanged)
                    .padding([7, 10])
                    .size(12)
                    .style(move |_, status| style::search_input_style(&p_in, status)),
                button(icons::icon(IconKind::Close, 14.0, pal.text_muted))
                    .padding(6)
                    .style(move |_, status| style::ghost_button_style(&p_close, status))
                    .on_press(Action::ToggleEmojiPicker),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            tabs_row,
            style::divider_h(pal),
            grid,
        ]
        .spacing(8)
        .width(Length::Fill),
    )
    .width(Length::Fixed(332.0))
    .padding(10)
    .style(move |_| container::Style {
        background: Some(surface.into()),
        border: Border {
            radius: border::Radius::from(14.0),
            width: 1.0,
            color: border_col,
        },
        shadow: iced::Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, shadow_alpha),
            offset: iced::Vector::new(0.0, 8.0),
            blur_radius: 22.0,
        },
        ..Default::default()
    })
    .into()
}

/// Returns the trailing `:shortcode` query (at least 2 chars) when typing in the composer.
/// Ignores URLs (`https:`) and clock times (`12:30`).
pub(crate) fn active_shortcode_query(composer_text: &str) -> Option<&str> {
    let colon_idx = composer_text.rfind(':')?;
    if colon_idx > 0 {
        let before = composer_text[..colon_idx].chars().next_back()?;
        if !before.is_whitespace() && !matches!(before, '(' | '[' | '"' | '«') {
            return None;
        }
    }
    let after = &composer_text[colon_idx + 1..];
    if after.chars().count() < 2
        || after.len() > 24
        || after
            .chars()
            .any(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-')))
    {
        return None;
    }
    Some(after)
}

/// Replaces the trailing `:shortcode` token with the chosen emoji glyph followed by a space.
pub(crate) fn apply_shortcode(composer_text: &str, emoji: &str) -> String {
    let Some(colon_idx) = composer_text.rfind(':') else {
        return format!("{composer_text}{emoji} ");
    };
    let mut next = String::with_capacity(colon_idx + emoji.len() + 1);
    next.push_str(&composer_text[..colon_idx]);
    next.push_str(emoji);
    next.push(' ');
    next
}

/// Returns up to `limit` matching `(glyph, label)` suggestions for `:shortcode:` autocomplete.
pub(crate) fn search_shortcodes(query: &str, limit: usize) -> Vec<(&'static str, &'static str)> {
    let q = query.trim().to_lowercase().replace('ё', "е");
    if q.len() < 2 {
        return Vec::new();
    }
    EMOJI_CATALOG
        .iter()
        .filter(|e| {
            e.keywords
                .to_lowercase()
                .replace('ё', "е")
                .split_whitespace()
                .any(|kw| kw.starts_with(&q) || kw.contains(&q))
                || matches!(
                    (e.glyph, q.as_str()),
                    ("😀", "smile" | "happy")
                        | ("😂", "lol" | "joy" | "haha")
                        | ("❤️", "heart" | "love")
                        | ("👍", "like" | "thumbsup" | "ok")
                        | ("🔥", "fire" | "hot" | "lit")
                        | ("🚀", "rocket" | "ship")
                        | ("✅", "check" | "done")
                        | ("🎉", "party" | "tada")
                        | ("😢", "cry" | "sad")
                        | ("👋", "wave" | "hi")
                )
        })
        .take(limit)
        .map(|e| (e.glyph, e.keywords.split_whitespace().next().unwrap_or("")))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_search_handles_ru_yo_category_and_english() {
        assert!(search_emojis("слёзы").contains(&"😂"));
        assert!(search_emojis("смайл").contains(&"😀"));
        assert!(search_emojis("лайк").contains(&"👍"));
        assert!(search_emojis("сердце").contains(&"❤️"));
        assert!(search_emojis("огонь").contains(&"🔥"));
        assert!(search_emojis("fire").contains(&"🔥"));
        assert!(search_emojis("smile").contains(&"😀"));
        assert!(search_emojis("сердце зеленое").contains(&"💚"));
        assert_eq!(search_emojis("   "), Vec::<&str>::new());
    }

    #[test]
    fn shortcode_detects_searches_and_applies() {
        assert_eq!(active_shortcode_query("привет :огонь"), Some("огонь"));
        assert_eq!(active_shortcode_query(":fi"), Some("fi"));
        assert_eq!(active_shortcode_query(":f"), None);
        assert_eq!(active_shortcode_query("https://example.com"), None);
        assert_eq!(active_shortcode_query("встреча в 12:30"), None);
        assert_eq!(apply_shortcode("привет :fi", "🔥"), "привет 🔥 ");
        assert!(search_shortcodes("ого", 6).iter().any(|(g, _)| *g == "🔥"));
        assert!(search_shortcodes("fire", 6).iter().any(|(g, _)| *g == "🔥"));
    }
}
