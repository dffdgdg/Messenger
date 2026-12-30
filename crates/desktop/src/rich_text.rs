//! Inline message parser for clickable `http(s)` links, `@username` mentions, and composer autocomplete.

use std::collections::BTreeMap;

use iced::widget::{button, column, container, rich_text, row, space, span, text};
use iced::{Alignment, Border, Color, Element, Font, Length, border};
use messenger_protocol::ids::UserId;
use messenger_protocol::user::UserSummaryDto;

use crate::style;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RichSegment {
    Plain(String),
    Url(String),
    Mention(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineLink {
    Url(String),
    User(UserId),
}

/// Parses plain text into plain runs, `http(s)://` URLs, and `@username` tokens.
pub fn parse_rich_segments(input: &str) -> Vec<RichSegment> {
    let mut out = Vec::new();
    let mut plain_buf = String::new();
    let mut rest = input;

    while !rest.is_empty() {
        let prev_char = plain_buf.chars().next_back();
        if let Some(url_len) = match_http_url_prefix(rest) {
            let raw_url = &rest[..url_len];
            let trimmed = trim_url_trailing_punct(raw_url);
            if trimmed.len() > "https://".len().min(trimmed.len()) && trimmed.contains('.') {
                if !plain_buf.is_empty() {
                    out.push(RichSegment::Plain(std::mem::take(&mut plain_buf)));
                }
                out.push(RichSegment::Url(trimmed.to_owned()));
                rest = &rest[trimmed.len()..];
                continue;
            }
        }
        if rest.starts_with('@')
            && prev_char.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '"' | '«'))
            && let Some(len) = match_mention_prefix(rest)
        {
            if !plain_buf.is_empty() {
                out.push(RichSegment::Plain(std::mem::take(&mut plain_buf)));
            }
            out.push(RichSegment::Mention(rest[1..len].to_owned()));
            rest = &rest[len..];
            continue;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        plain_buf.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    if !plain_buf.is_empty() {
        out.push(RichSegment::Plain(plain_buf));
    }
    out
}

/// Returns the trailing `@query` token when the user is actively typing a mention in the composer.
pub fn active_mention_query(composer_text: &str) -> Option<&str> {
    let at_idx = composer_text.rfind('@')?;
    if at_idx > 0 {
        let before = composer_text[..at_idx].chars().next_back()?;
        if !before.is_whitespace() && !matches!(before, '(' | '[' | '"' | '«') {
            return None;
        }
    }
    let after = &composer_text[at_idx + 1..];
    if after.len() > 32
        || after
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')))
    {
        return None;
    }
    Some(after)
}

/// Replaces the trailing `@query` token with `@username `.
pub fn apply_mention(composer_text: &str, username: &str) -> String {
    let Some(at_idx) = composer_text.rfind('@') else {
        return format!("{composer_text}@{username} ");
    };
    let mut next = String::with_capacity(at_idx + username.len() + 2);
    next.push_str(&composer_text[..at_idx]);
    next.push('@');
    next.push_str(username);
    next.push(' ');
    next
}

/// Returns `true` when the text contains fenced code blocks or `> ` quote lines.
pub fn has_block_markdown(input: &str) -> bool {
    input.contains("```") || input.lines().any(|l| l.starts_with("> "))
}

/// Returns `true` when the text contains URLs, mentions, or Markdown syntax.
pub fn has_rich_formatting(input: &str, users: &BTreeMap<UserId, UserSummaryDto>) -> bool {
    has_interactive_links(input, users)
        || has_block_markdown(input)
        || input.contains("**")
        || input.contains("~~")
        || input.contains('`')
        || input.contains('*')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    Paragraph(String),
    Quote(String),
    CodeBlock { lang: Option<String>, code: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdInline {
    Plain(String),
    Bold(String),
    Italic(String),
    Strike(String),
    Code(String),
    Url(String),
    Mention(String),
}

pub fn parse_markdown_blocks(input: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let mut lines = input.lines().peekable();
    let mut para_buf: Vec<&str> = Vec::new();
    let mut quote_buf: Vec<&str> = Vec::new();

    let flush_para = |buf: &mut Vec<&str>, out: &mut Vec<MdBlock>| {
        if !buf.is_empty() {
            out.push(MdBlock::Paragraph(buf.join("\n")));
            buf.clear();
        }
    };
    let flush_quote = |buf: &mut Vec<&str>, out: &mut Vec<MdBlock>| {
        if !buf.is_empty() {
            out.push(MdBlock::Quote(buf.join("\n")));
            buf.clear();
        }
    };

    while let Some(line) = lines.next() {
        let trimmed = line.trim_start();
        if let Some(after_fence) = trimmed.strip_prefix("```") {
            flush_para(&mut para_buf, &mut blocks);
            flush_quote(&mut quote_buf, &mut blocks);
            let lang_str = after_fence.trim();
            let lang = (!lang_str.is_empty()).then(|| lang_str.to_owned());
            let mut code_lines = Vec::new();
            for cl in lines.by_ref() {
                if cl.trim_start().starts_with("```") {
                    break;
                }
                code_lines.push(cl);
            }
            blocks.push(MdBlock::CodeBlock {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }
        if let Some(q) = line.strip_prefix("> ") {
            flush_para(&mut para_buf, &mut blocks);
            quote_buf.push(q);
            continue;
        }
        flush_quote(&mut quote_buf, &mut blocks);
        para_buf.push(line);
    }
    flush_para(&mut para_buf, &mut blocks);
    flush_quote(&mut quote_buf, &mut blocks);
    blocks
}

pub fn parse_inline_markdown(input: &str) -> Vec<MdInline> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut rest = input;

    while !rest.is_empty() {
        let prev_char = plain.chars().next_back();
        if let Some(inner) = rest
            .strip_prefix('`')
            .and_then(|s| s.split_once('`').map(|(a, _)| a))
            && !inner.is_empty()
        {
            if !plain.is_empty() {
                out.push(MdInline::Plain(std::mem::take(&mut plain)));
            }
            out.push(MdInline::Code(inner.to_owned()));
            rest = &rest[inner.len() + 2..];
            continue;
        }
        if let Some(inner) = rest
            .strip_prefix("**")
            .and_then(|s| s.split_once("**").map(|(a, _)| a))
            && !inner.is_empty()
        {
            if !plain.is_empty() {
                out.push(MdInline::Plain(std::mem::take(&mut plain)));
            }
            out.push(MdInline::Bold(inner.to_owned()));
            rest = &rest[inner.len() + 4..];
            continue;
        }
        if let Some(inner) = rest
            .strip_prefix("~~")
            .and_then(|s| s.split_once("~~").map(|(a, _)| a))
            && !inner.is_empty()
        {
            if !plain.is_empty() {
                out.push(MdInline::Plain(std::mem::take(&mut plain)));
            }
            out.push(MdInline::Strike(inner.to_owned()));
            rest = &rest[inner.len() + 4..];
            continue;
        }
        if let Some(inner) = rest
            .strip_prefix('*')
            .filter(|s| !s.starts_with('*') && !s.starts_with(char::is_whitespace))
            .and_then(|s| s.split_once('*').map(|(a, _)| a))
            && !inner.is_empty()
            && !inner.ends_with(char::is_whitespace)
        {
            if !plain.is_empty() {
                out.push(MdInline::Plain(std::mem::take(&mut plain)));
            }
            out.push(MdInline::Italic(inner.to_owned()));
            rest = &rest[inner.len() + 2..];
            continue;
        }
        if let Some(url_len) = match_http_url_prefix(rest) {
            let raw_url = &rest[..url_len];
            let trimmed = trim_url_trailing_punct(raw_url);
            if trimmed.len() > "https://".len().min(trimmed.len()) && trimmed.contains('.') {
                if !plain.is_empty() {
                    out.push(MdInline::Plain(std::mem::take(&mut plain)));
                }
                out.push(MdInline::Url(trimmed.to_owned()));
                rest = &rest[trimmed.len()..];
                continue;
            }
        }
        if rest.starts_with('@')
            && prev_char.is_none_or(|c| c.is_whitespace() || matches!(c, '(' | '[' | '"' | '«'))
            && let Some(len) = match_mention_prefix(rest)
        {
            if !plain.is_empty() {
                out.push(MdInline::Plain(std::mem::take(&mut plain)));
            }
            out.push(MdInline::Mention(rest[1..len].to_owned()));
            rest = &rest[len..];
            continue;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        plain.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    if !plain.is_empty() {
        out.push(MdInline::Plain(plain));
    }
    out
}

/// Renders a message body with Markdown blocks (code blocks with Copy button, quotes) and inline formatting.
#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "theme-aware Markdown message renderer supporting links, mentions, code blocks, and quotes"
)]
pub fn render_markdown_message<'a, M: Clone + 'a>(
    input: &str,
    users: &BTreeMap<UserId, UserSummaryDto>,
    text_color: Color,
    link_color: Color,
    on_dark_own: bool,
    is_light_theme: bool,
    brand_color: Color,
    size: f32,
    on_link: impl Fn(InlineLink) -> M + Copy + 'a,
    on_copy_code: impl Fn(String) -> M + 'a,
) -> Element<'a, M> {
    let blocks = parse_markdown_blocks(input);
    let inline_code_bg = if on_dark_own {
        Color::from_rgba(0.0, 0.0, 0.0, 0.24)
    } else if is_light_theme {
        Color::from_rgba(0.06, 0.09, 0.16, 0.08)
    } else {
        Color::from_rgba(1.0, 1.0, 1.0, 0.12)
    };
    let code_block_bg = if on_dark_own {
        Color::from_rgba(0.0, 0.0, 0.0, 0.28)
    } else if is_light_theme {
        Color::from_rgba(0.06, 0.09, 0.16, 0.06)
    } else {
        Color::from_rgba(0.02, 0.03, 0.06, 0.45)
    };
    let quote_bg = if on_dark_own {
        Color::from_rgba(1.0, 1.0, 1.0, 0.14)
    } else {
        Color {
            a: if is_light_theme { 0.08 } else { 0.13 },
            ..brand_color
        }
    };
    let quote_bar = if on_dark_own {
        Color::from_rgba(1.0, 1.0, 1.0, 0.90)
    } else {
        brand_color
    };
    let meta_muted = if on_dark_own {
        Color::from_rgba(1.0, 1.0, 1.0, 0.78)
    } else {
        Color {
            a: 0.72,
            ..text_color
        }
    };

    let render_inline_para = |text_str: String| -> Element<'a, M> {
        let items = parse_inline_markdown(&text_str);
        let mut spans = Vec::with_capacity(items.len());
        for item in items {
            match item {
                MdInline::Plain(s) => spans.push(span(s).color(text_color).size(size)),
                MdInline::Bold(s) => {
                    spans.push(
                        span(s)
                            .color(text_color)
                            .font(style::font_bold())
                            .size(size),
                    );
                }
                MdInline::Italic(s) => spans.push(
                    span(s)
                        .color(text_color)
                        .font(style::font_italic())
                        .size(size),
                ),
                MdInline::Strike(s) => {
                    spans.push(span(s).color(text_color).strikethrough(true).size(size));
                }
                MdInline::Code(s) => spans.push(
                    span(format!(" {s} "))
                        .color(text_color)
                        .font(Font::MONOSPACE)
                        .background(inline_code_bg)
                        .size((size - 0.5).max(11.0)),
                ),
                MdInline::Url(url) => spans.push(
                    span(url.clone())
                        .color(link_color)
                        .underline(true)
                        .size(size)
                        .link(InlineLink::Url(url)),
                ),
                MdInline::Mention(username) => {
                    let label = format!("@{username}");
                    if let Some(uid) = find_user_by_username(users, &username) {
                        spans.push(
                            span(label)
                                .color(link_color)
                                .size(size)
                                .link(InlineLink::User(uid)),
                        );
                    } else {
                        spans.push(span(label).color(text_color).size(size));
                    }
                }
            }
        }
        rich_text(spans).on_link_click(on_link).into()
    };

    if blocks.len() == 1
        && let MdBlock::Paragraph(p) = &blocks[0]
    {
        return render_inline_para(p.clone());
    }

    let mut col = column![].spacing(6);
    for block in blocks {
        match block {
            MdBlock::Paragraph(p) => {
                col = col.push(render_inline_para(p));
            }
            MdBlock::Quote(q) => {
                col = col.push(
                    container(
                        row![
                            container(space::vertical())
                                .width(Length::Fixed(3.0))
                                .height(Length::Fixed(20.0))
                                .style(move |_| container::Style {
                                    background: Some(quote_bar.into()),
                                    border: Border {
                                        radius: border::Radius::from(2.0),
                                        ..Default::default()
                                    },
                                    ..Default::default()
                                }),
                            render_inline_para(q),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .padding([5, 8])
                    .style(move |_| container::Style {
                        background: Some(quote_bg.into()),
                        border: Border {
                            radius: border::Radius::from(6.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                );
            }
            MdBlock::CodeBlock { lang, code } => {
                let copy_msg = on_copy_code(code.clone());
                let header = row![
                    text(lang.unwrap_or_else(|| "code".to_owned()))
                        .size(10)
                        .font(Font::MONOSPACE)
                        .color(meta_muted),
                    space::horizontal(),
                    button(text("Копировать").size(10).color(meta_muted))
                        .padding([2, 6])
                        .style(move |_, status| button::Style {
                            background: matches!(
                                status,
                                button::Status::Hovered | button::Status::Pressed
                            )
                            .then_some(inline_code_bg.into()),
                            border: Border {
                                radius: border::Radius::from(5.0),
                                ..Default::default()
                            },
                            text_color: meta_muted,
                            ..Default::default()
                        })
                        .on_press(copy_msg),
                ]
                .align_y(Alignment::Center);
                col = col.push(
                    container(
                        column![
                            header,
                            text(code)
                                .size((size - 1.0).max(11.0))
                                .font(Font::MONOSPACE)
                                .color(text_color),
                        ]
                        .spacing(4),
                    )
                    .width(Length::Fill)
                    .padding([7, 10])
                    .style(move |_| container::Style {
                        background: Some(code_block_bg.into()),
                        border: Border {
                            radius: border::Radius::from(8.0),
                            ..Default::default()
                        },
                        ..Default::default()
                    }),
                );
            }
        }
    }
    col.into()
}

/// Returns `true` when the text contains at least one clickable URL or known user mention.
pub fn has_interactive_links(input: &str, users: &BTreeMap<UserId, UserSummaryDto>) -> bool {
    parse_rich_segments(input).iter().any(|seg| match seg {
        RichSegment::Url(_) => true,
        RichSegment::Mention(name) => find_user_by_username(users, name).is_some(),
        RichSegment::Plain(_) => false,
    })
}

/// Returns `true` when the text contains an `@username` mention matching `username` (case-insensitive).
pub fn mentions_username(input: &str, username: &str) -> bool {
    let target = username.trim();
    if target.is_empty() {
        return false;
    }
    parse_rich_segments(input)
        .iter()
        .any(|seg| matches!(seg, RichSegment::Mention(name) if name.eq_ignore_ascii_case(target)))
}

pub fn find_user_by_username(
    users: &BTreeMap<UserId, UserSummaryDto>,
    username: &str,
) -> Option<UserId> {
    users
        .values()
        .find(|u| u.username.eq_ignore_ascii_case(username))
        .map(|u| u.id)
}

fn match_http_url_prefix(rest: &str) -> Option<usize> {
    if !(rest.starts_with("https://") || rest.starts_with("http://")) {
        return None;
    }
    let end = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
        .unwrap_or(rest.len());
    Some(end)
}

fn trim_url_trailing_punct(raw: &str) -> &str {
    raw.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']'])
}

fn match_mention_prefix(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    if bytes.first() != Some(&b'@') {
        return None;
    }
    let mut len = 1usize;
    while len < bytes.len() && len <= 33 {
        let b = bytes[len];
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.') {
            len += 1;
        } else {
            break;
        }
    }
    let handle = rest[1..len].trim_end_matches('.');
    (handle.len() >= 2).then_some(handle.len() + 1)
}

#[cfg(test)]
mod tests {
    use super::{RichSegment, active_mention_query, apply_mention, parse_rich_segments};

    #[test]
    fn parses_urls_mentions_and_ignores_emails() {
        let segs = parse_rich_segments(
            "Привет @alice, глянь https://example.com/doc?a=1. И email test@mail.ru не трогаем!",
        );
        assert!(segs.contains(&RichSegment::Mention("alice".to_owned())));
        assert!(segs.contains(&RichSegment::Url("https://example.com/doc?a=1".to_owned())));
        assert!(!segs.contains(&RichSegment::Mention("mail.ru".to_owned())));
    }

    #[test]
    fn detects_and_applies_composer_mentions() {
        assert_eq!(active_mention_query("Привет @al"), Some("al"));
        assert_eq!(active_mention_query("@"), Some(""));
        assert_eq!(active_mention_query("mail@host.ru"), None);
        assert_eq!(active_mention_query("Привет @alice "), None);
        assert_eq!(apply_mention("Привет @al", "alice"), "Привет @alice ");
    }

    #[test]
    fn parses_markdown_blocks_and_inline_spans() {
        use super::{MdBlock, MdInline, parse_inline_markdown, parse_markdown_blocks};

        let blocks = parse_markdown_blocks("Текст\n> цитата\n```rust\nlet x = 1;\n```\nФинал");
        assert_eq!(
            blocks,
            vec![
                MdBlock::Paragraph("Текст".to_owned()),
                MdBlock::Quote("цитата".to_owned()),
                MdBlock::CodeBlock {
                    lang: Some("rust".to_owned()),
                    code: "let x = 1;".to_owned(),
                },
                MdBlock::Paragraph("Финал".to_owned()),
            ]
        );

        let inline = parse_inline_markdown("**жирный** *курсив* ~~нет~~ `cmd` @alice");
        assert_eq!(
            inline,
            vec![
                MdInline::Bold("жирный".to_owned()),
                MdInline::Plain(" ".to_owned()),
                MdInline::Italic("курсив".to_owned()),
                MdInline::Plain(" ".to_owned()),
                MdInline::Strike("нет".to_owned()),
                MdInline::Plain(" ".to_owned()),
                MdInline::Code("cmd".to_owned()),
                MdInline::Plain(" ".to_owned()),
                MdInline::Mention("alice".to_owned()),
            ]
        );
    }
}
