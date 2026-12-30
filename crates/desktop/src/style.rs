//! Exact **`ВнутрьСеть`** visual palette, `Segoe UI` font weights, hover/pressed/focus styles, and components.

use iced::widget::{button, container, scrollable, text, text_input};
use iced::{Alignment, Border, Color, Element, Font, Length, Shadow, Vector, border, font};
use messenger_protocol::enums::{UiTheme, UserStatusType};

pub const APP_FONT: Font = Font::with_name("Segoe UI");

pub const fn font_bold() -> Font {
    Font {
        weight: font::Weight::Bold,
        ..APP_FONT
    }
}

pub const fn font_semibold() -> Font {
    Font {
        weight: font::Weight::Semibold,
        ..APP_FONT
    }
}

pub const fn font_medium() -> Font {
    Font {
        weight: font::Weight::Medium,
        ..APP_FONT
    }
}

pub const fn font_italic() -> Font {
    Font {
        style: font::Style::Italic,
        ..APP_FONT
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub is_light: bool,
    pub window_bg: Color,
    pub surface: Color,
    pub surface_alt: Color,
    pub surface_hover: Color,
    pub feed_bg: Color,
    pub input_bg: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub brand: Color,
    pub brand_hover: Color,
    pub brand_soft: Color,
    pub brand_text: Color,
    pub own_bubble: Color,
    pub own_text: Color,
    pub peer_bubble: Color,
    pub peer_text: Color,
    pub ok: Color,
    pub warn: Color,
    pub danger: Color,
    pub danger_hover: Color,
    pub purple: Color,
    pub pill_bg: Color,
    pub backdrop: Color,
}

pub const ACCENT_PRESETS: &[(u8, u8, u8)] = &[
    (0x25, 0x63, 0xeb), // Royal Blue
    (0x52, 0x88, 0xc1), // Telegram Blue
    (0x38, 0xbd, 0xf8), // Sky
    (0x3b, 0x7a, 0x4a), // Forest
    (0xa0, 0x51, 0x74), // Berry
    (0xb0, 0x6f, 0x2b), // Amber
    (0x87, 0x6e, 0xc4), // Lavender
    (0xb5, 0x53, 0x4b), // Coral
    (0xa8, 0x8e, 0x42), // Gold
];

pub fn format_hex(rgb: (u8, u8, u8)) -> String {
    format!("{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)
}

pub fn parse_hex(raw: &str) -> Option<(u8, u8, u8)> {
    let clean = raw.trim().trim_start_matches('#');
    if clean.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&clean[0..2], 16).ok()?;
    let g = u8::from_str_radix(&clean[2..4], 16).ok()?;
    let b = u8::from_str_radix(&clean[4..6], 16).ok()?;
    Some((r, g, b))
}

pub fn rgb_to_hsl(rgb: (u8, u8, u8)) -> (f32, f32, f32) {
    let red = f32::from(rgb.0) / 255.0;
    let green = f32::from(rgb.1) / 255.0;
    let blue = f32::from(rgb.2) / 255.0;
    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let lig = f32::midpoint(max, min);
    let delta = max - min;
    if delta < 1e-5 {
        return (0.0, 0.0, lig);
    }
    let sat = if lig > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };
    let hue = if (max - red).abs() < 1e-5 {
        let seg = (green - blue) / delta + if green < blue { 6.0 } else { 0.0 };
        seg * 60.0
    } else if (max - green).abs() < 1e-5 {
        ((blue - red) / delta + 2.0) * 60.0
    } else {
        ((red - green) / delta + 4.0) * 60.0
    };
    (
        hue.rem_euclid(360.0),
        sat.clamp(0.0, 1.0),
        lig.clamp(0.0, 1.0),
    )
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped 0..=255 RGB channel conversion from HSL"
)]
pub fn hsl_to_rgb(hue_deg: f32, sat_in: f32, lig_in: f32) -> (u8, u8, u8) {
    let hue = hue_deg.rem_euclid(360.0) / 360.0;
    let sat = sat_in.clamp(0.0, 1.0);
    let lig = lig_in.clamp(0.0, 1.0);
    if sat < 1e-5 {
        let gray = (lig * 255.0).round() as u8;
        return (gray, gray, gray);
    }
    let upper = if lig < 0.5 {
        lig * (1.0 + sat)
    } else {
        lig + sat - lig * sat
    };
    let lower = 2.0 * lig - upper;
    let chan = |t_raw: f32| {
        let mut temp = t_raw;
        if temp < 0.0 {
            temp += 1.0;
        }
        if temp > 1.0 {
            temp -= 1.0;
        }
        let val = if temp < 1.0 / 6.0 {
            lower + (upper - lower) * 6.0 * temp
        } else if temp < 0.5 {
            upper
        } else if temp < 2.0 / 3.0 {
            lower + (upper - lower) * (2.0 / 3.0 - temp) * 6.0
        } else {
            lower
        };
        (val.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    (chan(hue + 1.0 / 3.0), chan(hue), chan(hue - 1.0 / 3.0))
}

fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let k = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * k,
        g: a.g + (b.g - a.g) * k,
        b: a.b + (b.b - a.b) * k,
        a: 1.0,
    }
}

impl Palette {
    #[expect(
        clippy::too_many_lines,
        reason = "palette definitions for Light, Dark, Colored, and System themes with custom accent"
    )]
    pub fn for_theme_with_accent(theme: UiTheme, accent_rgb: (u8, u8, u8)) -> Self {
        let brand = Color::from_rgb8(accent_rgb.0, accent_rgb.1, accent_rgb.2);
        let (ah, asat, alig) = rgb_to_hsl(accent_rgb);
        let hover_rgb = hsl_to_rgb(
            ah,
            asat,
            if matches!(theme, UiTheme::Dark | UiTheme::Colored) {
                (alig + 0.08).min(0.85)
            } else {
                (alig - 0.08).max(0.18)
            },
        );
        let brand_hover = Color::from_rgb8(hover_rgb.0, hover_rgb.1, hover_rgb.2);
        let bright_text_rgb = hsl_to_rgb(ah, asat.max(0.45), alig.max(0.68));
        let brand_text_dark =
            Color::from_rgb8(bright_text_rgb.0, bright_text_rgb.1, bright_text_rgb.2);

        match theme {
            UiTheme::Dark => Self {
                is_light: false,
                window_bg: Color::from_rgb8(0x0c, 0x13, 0x22),
                surface: Color::from_rgb8(0x13, 0x1c, 0x2e),
                surface_alt: Color::from_rgb8(0x1a, 0x24, 0x38),
                surface_hover: Color::from_rgb8(0x23, 0x31, 0x4b),
                feed_bg: Color::from_rgb8(0x0f, 0x17, 0x2a),
                input_bg: Color::from_rgb8(0x1a, 0x24, 0x38),
                border: Color::from_rgb8(0x28, 0x36, 0x4d),
                border_strong: Color::from_rgb8(0x3b, 0x4d, 0x6b),
                text_primary: Color::from_rgb8(0xf1, 0xf5, 0xf9),
                text_secondary: Color::from_rgb8(0xcb, 0xd5, 0xe1),
                text_muted: Color::from_rgb8(0x94, 0xa3, 0xb8),
                brand,
                brand_hover,
                brand_soft: Color { a: 0.24, ..brand },
                brand_text: brand_text_dark,
                own_bubble: brand,
                own_text: Color::WHITE,
                peer_bubble: Color::from_rgb8(0x1e, 0x29, 0x3b),
                peer_text: Color::from_rgb8(0xf1, 0xf5, 0xf9),
                ok: Color::from_rgb8(0x22, 0xc5, 0x5e),
                warn: Color::from_rgb8(0xf5, 0x9e, 0x0b),
                danger: Color::from_rgb8(0xef, 0x44, 0x44),
                danger_hover: Color::from_rgb8(0xdc, 0x26, 0x26),
                purple: Color::from_rgb8(0x7c, 0x3a, 0xed),
                pill_bg: Color::from_rgba(0.39, 0.45, 0.55, 0.28),
                backdrop: Color::from_rgba(0.0, 0.0, 0.0, 0.55),
            },
            UiTheme::Colored => {
                let win_base = mix_color(Color::from_rgb8(0x11, 0x18, 0x23), brand, 0.14);
                let surf_base = mix_color(Color::from_rgb8(0x17, 0x21, 0x2b), brand, 0.16);
                let alt_base = mix_color(Color::from_rgb8(0x1f, 0x2c, 0x3a), brand, 0.18);
                let hov_base = mix_color(Color::from_rgb8(0x27, 0x36, 0x46), brand, 0.20);
                let feed_base = mix_color(Color::from_rgb8(0x0e, 0x16, 0x21), brand, 0.12);
                let brd_base = mix_color(Color::from_rgb8(0x28, 0x38, 0x48), brand, 0.24);
                let brd_str = mix_color(Color::from_rgb8(0x3b, 0x4f, 0x64), brand, 0.28);
                Self {
                    is_light: false,
                    window_bg: win_base,
                    surface: surf_base,
                    surface_alt: alt_base,
                    surface_hover: hov_base,
                    feed_bg: feed_base,
                    input_bg: alt_base,
                    border: brd_base,
                    border_strong: brd_str,
                    text_primary: Color::from_rgb8(0xf4, 0xf7, 0xfb),
                    text_secondary: Color::from_rgb8(0xd4, 0xdd, 0xe8),
                    text_muted: Color::from_rgb8(0x9a, 0xaa, 0xbd),
                    brand,
                    brand_hover,
                    brand_soft: Color { a: 0.28, ..brand },
                    brand_text: brand_text_dark,
                    own_bubble: mix_color(Color::from_rgb8(0x1b, 0x2a, 0x3a), brand, 0.72),
                    own_text: Color::WHITE,
                    peer_bubble: alt_base,
                    peer_text: Color::from_rgb8(0xf4, 0xf7, 0xfb),
                    ok: Color::from_rgb8(0x22, 0xc5, 0x5e),
                    warn: Color::from_rgb8(0xf5, 0x9e, 0x0b),
                    danger: Color::from_rgb8(0xef, 0x44, 0x44),
                    danger_hover: Color::from_rgb8(0xdc, 0x26, 0x26),
                    purple: Color::from_rgb8(0x8b, 0x5c, 0xf6),
                    pill_bg: Color::from_rgba(0.42, 0.52, 0.65, 0.28),
                    backdrop: Color::from_rgba(0.0, 0.0, 0.0, 0.56),
                }
            }
            UiTheme::Light | UiTheme::System => Self {
                is_light: true,
                window_bg: Color::from_rgb8(0xf1, 0xf4, 0xf9),
                surface: Color::from_rgb8(0xff, 0xff, 0xff),
                surface_alt: Color::from_rgb8(0xf4, 0xf6, 0xfa),
                surface_hover: Color::from_rgb8(0xe9, 0xee, 0xf6),
                feed_bg: Color::from_rgb8(0xfb, 0xfc, 0xfe),
                input_bg: Color::from_rgb8(0xf1, 0xf4, 0xf9),
                border: Color::from_rgb8(0xe2, 0xe8, 0xf0),
                border_strong: Color::from_rgb8(0xcb, 0xd5, 0xe1),
                text_primary: Color::from_rgb8(0x0f, 0x17, 0x2a),
                text_secondary: Color::from_rgb8(0x33, 0x41, 0x55),
                text_muted: Color::from_rgb8(0x64, 0x74, 0x8b),
                brand,
                brand_hover,
                brand_soft: mix_color(Color::WHITE, brand, 0.14),
                brand_text: brand,
                own_bubble: mix_color(Color::WHITE, brand, 0.15),
                own_text: Color::from_rgb8(0x0f, 0x17, 0x2a),
                peer_bubble: Color::from_rgb8(0xf1, 0xf4, 0xf9),
                peer_text: Color::from_rgb8(0x0f, 0x17, 0x2a),
                ok: Color::from_rgb8(0x16, 0xa3, 0x4a),
                warn: Color::from_rgb8(0xd9, 0x77, 0x06),
                danger: Color::from_rgb8(0xdc, 0x26, 0x26),
                danger_hover: Color::from_rgb8(0xb9, 0x1c, 0x1c),
                purple: Color::from_rgb8(0x6d, 0x4a, 0xc7),
                pill_bg: Color::from_rgb8(0xe6, 0xeb, 0xf2),
                backdrop: Color::from_rgba(0.06, 0.09, 0.16, 0.34),
            },
        }
    }

    pub const fn status_color(self, is_online: bool, status: UserStatusType) -> Color {
        if !is_online {
            return self.text_muted;
        }
        match status {
            UserStatusType::Online => self.ok,
            UserStatusType::Away => self.warn,
            UserStatusType::Busy => self.danger,
            UserStatusType::DoNotDisturb => self.purple,
        }
    }
}

pub fn surface_card<'a, M: 'a>(
    pal: &Palette,
    radius: f32,
    pad: u16,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let bg = pal.surface;
    let border_col = pal.border;
    container(content)
        .width(Length::Fill)
        .padding(pad)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(radius),
                width: 1.0,
                color: border_col,
            },
            ..Default::default()
        })
        .into()
}

pub fn soft_card<'a, M: 'a>(
    pal: &Palette,
    radius: f32,
    pad: u16,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let bg = pal.surface_alt;
    let border_col = pal.border;
    container(content)
        .width(Length::Fill)
        .padding(pad)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(radius),
                width: 1.0,
                color: border_col,
            },
            ..Default::default()
        })
        .into()
}

/// Thin modern scrollbar (`4px` translucent pill, invisible rail) matching Telegram's overlay bar.
pub fn styled_scroll<'a, M: 'a>(
    pal: &Palette,
    content: impl Into<Element<'a, M>>,
) -> scrollable::Scrollable<'a, M> {
    let p = *pal;
    scrollable(content)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(4.0)
                .scroller_width(4.0)
                .margin(1.0)
                .spacing(0.0),
        ))
        .style(move |_, status| thin_scrollbar_style(&p, status))
}

pub fn picker_row_style(pal: &Palette, selected: bool, status: button::Status) -> button::Style {
    let bg = if selected {
        pal.brand_soft
    } else if matches!(status, button::Status::Hovered) {
        pal.surface_hover
    } else {
        Color::TRANSPARENT
    };
    button::Style {
        background: Some(bg.into()),
        text_color: pal.text_primary,
        border: Border {
            radius: border::Radius::from(8.0),
            width: if selected { 1.0 } else { 0.0 },
            color: if selected {
                Color {
                    a: 0.45,
                    ..pal.brand
                }
            } else {
                Color::TRANSPARENT
            },
        },
        ..Default::default()
    }
}

pub fn selector_field_style(pal: &Palette, status: button::Status) -> button::Style {
    let border_col = if matches!(status, button::Status::Hovered) {
        pal.brand
    } else {
        pal.border_strong
    };
    button::Style {
        background: Some(pal.input_bg.into()),
        text_color: pal.text_primary,
        border: Border {
            radius: border::Radius::from(10.0),
            width: 1.0,
            color: border_col,
        },
        ..Default::default()
    }
}

fn thin_scrollbar_style(pal: &Palette, status: scrollable::Status) -> scrollable::Style {
    let base_alpha = if pal.is_light { 0.22 } else { 0.28 };
    let thumb_alpha = match status {
        scrollable::Status::Hovered {
            is_vertical_scrollbar_hovered: true,
            ..
        }
        | scrollable::Status::Dragged {
            is_vertical_scrollbar_dragged: true,
            ..
        } => 0.56,
        scrollable::Status::Hovered { .. } => 0.34,
        scrollable::Status::Active { .. } | scrollable::Status::Dragged { .. } => base_alpha,
    };
    let thumb_col = Color {
        a: thumb_alpha,
        ..pal.text_muted
    };
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: thumb_col.into(),
            border: Border {
                radius: border::Radius::from(999.0),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: pal.surface.into(),
            border: Border {
                radius: border::Radius::from(999.0),
                width: 1.0,
                color: pal.border,
            },
            shadow: Shadow::default(),
            icon: pal.text_muted,
        },
    }
}

pub fn resize_splitter<'a, M: Clone + 'a>(
    pal: &Palette,
    active: bool,
    on_press: M,
) -> Element<'a, M> {
    let line_col = if active { pal.brand } else { pal.border };
    let line = container(text(""))
        .width(Length::Fixed(if active { 2.0 } else { 1.0 }))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(line_col.into()),
            ..Default::default()
        });
    iced::widget::mouse_area(
        container(line)
            .width(Length::Fixed(5.0))
            .height(Length::Fill)
            .align_x(Alignment::Center),
    )
    .interaction(iced::mouse::Interaction::ResizingHorizontally)
    .on_press(on_press)
    .into()
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

const fn shadow_alpha(pal: &Palette, light_a: f32, dark_a: f32) -> f32 {
    if pal.is_light { light_a } else { dark_a }
}

pub fn elevated_card<'a, M: 'a>(
    pal: &Palette,
    width: f32,
    radius: f32,
    pad: u16,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let bg = pal.surface;
    let border_col = pal.border_strong;
    let sa = shadow_alpha(pal, 0.13, 0.44);
    container(content)
        .width(Length::Fixed(width))
        .padding(pad)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(radius),
                width: 1.0,
                color: border_col,
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, sa),
                offset: Vector::new(0.0, 12.0),
                blur_radius: 36.0,
            },
            ..Default::default()
        })
        .into()
}

pub fn modal_card<'a, M: 'a>(
    pal: &Palette,
    width: f32,
    pad: u16,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    elevated_card(pal, width, 16.0, pad, content)
}

pub fn divider_h<'a, M: 'a>(pal: &Palette) -> Element<'a, M> {
    let col = pal.border;
    container(text(""))
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(move |_| container::Style {
            background: Some(col.into()),
            ..Default::default()
        })
        .into()
}

pub fn divider_v<'a, M: 'a>(pal: &Palette) -> Element<'a, M> {
    let col = pal.border;
    container(text(""))
        .width(Length::Fixed(1.0))
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(col.into()),
            ..Default::default()
        })
        .into()
}

pub fn primary_button(pal: &Palette, active: bool, status: button::Status) -> button::Style {
    let bg = if !active {
        pal.surface_hover
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        pal.brand_hover
    } else {
        pal.brand
    };
    button::Style {
        background: Some(bg.into()),
        text_color: if active { Color::WHITE } else { pal.text_muted },
        border: Border {
            radius: border::Radius::from(10.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

pub fn danger_button(pal: &Palette, status: button::Status) -> button::Style {
    let bg = if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        pal.danger_hover
    } else {
        pal.danger
    };
    button::Style {
        background: Some(bg.into()),
        text_color: Color::WHITE,
        border: Border {
            radius: border::Radius::from(10.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

pub fn outline_button(pal: &Palette, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => pal.surface_hover,
        _ => pal.surface,
    };
    button::Style {
        background: Some(bg.into()),
        text_color: pal.text_secondary,
        border: Border {
            radius: border::Radius::from(10.0),
            width: 1.0,
            color: pal.border_strong,
        },
        ..Default::default()
    }
}

pub fn nav_item_style(pal: &Palette, active: bool, status: button::Status) -> button::Style {
    let bg = if active {
        if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            pal.brand_hover
        } else {
            pal.brand
        }
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        pal.surface_hover
    } else {
        Color::TRANSPARENT
    };
    let shadow = if active {
        Shadow {
            color: Color {
                a: shadow_alpha(pal, 0.28, 0.36),
                ..pal.brand
            },
            offset: Vector::new(0.0, 3.0),
            blur_radius: 12.0,
        }
    } else {
        Shadow::default()
    };
    button::Style {
        background: Some(bg.into()),
        text_color: if active {
            Color::WHITE
        } else if matches!(status, button::Status::Hovered) {
            pal.text_primary
        } else {
            pal.text_muted
        },
        border: Border {
            radius: border::Radius::from(12.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        shadow,
        ..Default::default()
    }
}

pub fn list_item_style(pal: &Palette, active: bool, status: button::Status) -> button::Style {
    let bg = if active {
        if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            pal.brand_hover
        } else {
            pal.brand
        }
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        pal.surface_hover
    } else {
        Color::TRANSPARENT
    };
    let shadow = if active {
        Shadow {
            color: Color {
                a: shadow_alpha(pal, 0.22, 0.30),
                ..pal.brand
            },
            offset: Vector::new(0.0, 2.0),
            blur_radius: 10.0,
        }
    } else {
        Shadow::default()
    };
    button::Style {
        background: Some(bg.into()),
        text_color: if active {
            Color::WHITE
        } else {
            pal.text_primary
        },
        border: Border {
            radius: border::Radius::from(10.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        shadow,
        ..Default::default()
    }
}

pub fn subnav_style(pal: &Palette, active: bool, status: button::Status) -> button::Style {
    let bg = if active {
        pal.brand_soft
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        pal.surface_hover
    } else {
        Color::TRANSPARENT
    };
    button::Style {
        background: Some(bg.into()),
        text_color: if active {
            pal.brand_text
        } else {
            pal.text_secondary
        },
        border: Border {
            radius: border::Radius::from(10.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

pub fn ghost_button_style(pal: &Palette, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => pal.surface_hover,
        button::Status::Pressed => pal.border,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(bg.into()),
        text_color: pal.text_secondary,
        border: Border {
            radius: border::Radius::from(8.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

pub fn window_btn_style(pal: &Palette, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => pal.surface_hover,
        button::Status::Pressed => pal.border_strong,
        _ => Color::TRANSPARENT,
    };
    button::Style {
        background: Some(bg.into()),
        text_color: pal.text_primary,
        border: Border {
            radius: border::Radius::from(0.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

pub fn window_close_style(pal: &Palette, status: button::Status) -> button::Style {
    let (bg, fg) = match status {
        button::Status::Hovered => (Color::from_rgb8(0xe8, 0x11, 0x23), Color::WHITE),
        button::Status::Pressed => (Color::from_rgb8(0xc4, 0x2b, 0x1c), Color::WHITE),
        _ => (Color::TRANSPARENT, pal.text_primary),
    };
    button::Style {
        background: Some(bg.into()),
        text_color: fg,
        border: Border {
            radius: border::Radius::from(0.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    }
}

pub fn search_input_style(pal: &Palette, status: text_input::Status) -> text_input::Style {
    let border_col = match status {
        text_input::Status::Focused { .. } => pal.brand,
        text_input::Status::Hovered => pal.border_strong,
        _ => pal.border,
    };
    text_input::Style {
        background: pal.input_bg.into(),
        border: Border {
            radius: border::Radius::from(10.0),
            width: 1.0,
            color: border_col,
        },
        icon: pal.text_muted,
        placeholder: pal.text_muted,
        value: pal.text_primary,
        selection: pal.brand_soft,
    }
}

pub fn login_input_style(pal: &Palette, status: text_input::Status) -> text_input::Style {
    let border_col = match status {
        text_input::Status::Focused { .. } => pal.brand,
        text_input::Status::Hovered => pal.text_muted,
        _ => pal.border_strong,
    };
    text_input::Style {
        background: pal.surface.into(),
        border: Border {
            radius: border::Radius::from(8.0),
            width: if matches!(status, text_input::Status::Focused { .. }) {
                1.5
            } else {
                1.0
            },
            color: border_col,
        },
        icon: pal.text_muted,
        placeholder: pal.text_muted,
        value: pal.text_primary,
        selection: pal.brand_soft,
    }
}

pub fn borderless_editor_style(pal: &Palette) -> iced::widget::text_editor::Style {
    iced::widget::text_editor::Style {
        background: Color::TRANSPARENT.into(),
        border: Border {
            radius: border::Radius::from(0.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        placeholder: pal.text_muted,
        value: pal.text_primary,
        selection: pal.brand_soft,
    }
}

pub fn floating_pill_style(pal: &Palette) -> container::Style {
    container::Style {
        background: Some(pal.surface.into()),
        border: Border {
            radius: border::Radius::from(999.0),
            width: 1.0,
            color: pal.border_strong,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, shadow_alpha(pal, 0.14, 0.46)),
            offset: Vector::new(0.0, 6.0),
            blur_radius: 22.0,
        },
        ..Default::default()
    }
}

pub fn soft_pill_box(pal: &Palette) -> container::Style {
    container::Style {
        background: Some(pal.surface.into()),
        border: Border {
            radius: border::Radius::from(10.0),
            width: 1.0,
            color: pal.border,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, shadow_alpha(pal, 0.07, 0.28)),
            offset: Vector::new(0.0, 2.0),
            blur_radius: 10.0,
        },
        ..Default::default()
    }
}

pub fn composer_pill_style(pal: &Palette) -> container::Style {
    container::Style {
        background: Some(pal.surface.into()),
        border: Border {
            radius: border::Radius::from(24.0),
            width: 1.0,
            color: pal.border_strong,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, shadow_alpha(pal, 0.08, 0.34)),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

pub fn call_tile_style(pal: &Palette) -> container::Style {
    container::Style {
        background: Some(
            if pal.is_light {
                Color::from_rgb8(0xe9, 0xee, 0xf4)
            } else {
                pal.surface_alt
            }
            .into(),
        ),
        border: Border {
            radius: border::Radius::from(14.0),
            width: 1.0,
            color: pal.border,
        },
        ..Default::default()
    }
}

pub fn pill_badge<'a, M: 'a>(label: String, bg: Color, fg: Color) -> Element<'a, M> {
    container(text(label).size(11).font(font_semibold()).color(fg))
        .padding([2, 8])
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(999.0),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        })
        .into()
}

pub fn system_pill<'a, M: 'a>(pal: &Palette, label: String) -> Element<'a, M> {
    let fg = pal.text_secondary;
    let bg = pal.surface;
    let bcol = pal.border;
    let sa = shadow_alpha(pal, 0.05, 0.22);
    container(text(label).size(11).font(font_medium()).color(fg))
        .padding([4, 12])
        .style(move |_| container::Style {
            background: Some(bg.into()),
            border: Border {
                radius: border::Radius::from(999.0),
                width: 1.0,
                color: bcol,
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, sa),
                offset: Vector::new(0.0, 1.0),
                blur_radius: 6.0,
            },
            ..Default::default()
        })
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BubbleState {
    Normal,
    Pending,
    Failed,
    Highlighted,
}

pub fn bubble_style(
    pal: &Palette,
    is_own: bool,
    is_tail: bool,
    state: BubbleState,
) -> container::Style {
    let bg = match state {
        BubbleState::Failed => Color::from_rgba(0.86, 0.15, 0.15, 0.14),
        BubbleState::Highlighted => pal.brand_soft,
        BubbleState::Pending if is_own => Color {
            a: 0.72,
            ..pal.own_bubble
        },
        _ if is_own => pal.own_bubble,
        _ => pal.peer_bubble,
    };
    let border_col = match state {
        BubbleState::Failed => pal.danger,
        BubbleState::Highlighted => pal.brand,
        _ if pal.is_light && !is_own => pal.border,
        _ => Color::TRANSPARENT,
    };
    let border_w = match state {
        BubbleState::Highlighted => 1.5,
        BubbleState::Failed => 1.0,
        _ if pal.is_light && !is_own => 1.0,
        _ => 0.0,
    };
    let radius = if is_tail && is_own {
        border::radius(14.0).bottom_right(4.0)
    } else if is_tail {
        border::radius(14.0).bottom_left(4.0)
    } else {
        border::Radius::from(14.0)
    };
    let shadow = if state == BubbleState::Highlighted {
        Shadow {
            color: Color {
                a: shadow_alpha(pal, 0.28, 0.42),
                ..pal.brand
            },
            offset: Vector::new(0.0, 2.0),
            blur_radius: 14.0,
        }
    } else if pal.is_light {
        Shadow {
            color: Color::from_rgba(0.06, 0.09, 0.16, 0.06),
            offset: Vector::new(0.0, 1.5),
            blur_radius: 6.0,
        }
    } else {
        Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.20),
            offset: Vector::new(0.0, 1.0),
            blur_radius: 4.0,
        }
    };
    container::Style {
        background: Some(bg.into()),
        border: Border {
            radius,
            width: border_w,
            color: border_col,
        },
        shadow,
        ..Default::default()
    }
}

pub fn icon_search_input_style(pal: &Palette, status: text_input::Status) -> text_input::Style {
    let border_col = match status {
        text_input::Status::Focused { .. } => pal.brand,
        text_input::Status::Hovered => pal.border_strong,
        _ => pal.border,
    };
    text_input::Style {
        background: pal.input_bg.into(),
        border: Border {
            radius: border::Radius::from(10.0),
            width: if matches!(status, text_input::Status::Focused { .. }) {
                1.5
            } else {
                1.0
            },
            color: border_col,
        },
        icon: pal.text_muted,
        placeholder: pal.text_muted,
        value: pal.text_primary,
        selection: pal.brand_soft,
    }
}

pub fn action_pill_style(pal: &Palette) -> container::Style {
    container::Style {
        background: Some(pal.surface.into()),
        border: Border {
            radius: border::Radius::from(10.0),
            width: 1.0,
            color: pal.border_strong,
        },
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, shadow_alpha(pal, 0.12, 0.40)),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 14.0,
        },
        ..Default::default()
    }
}

pub fn group_avatar<'a, M: 'a>(size: f32, tint: Color) -> Element<'a, M> {
    container(crate::icons::icon_filled(
        crate::icons::IconKind::Group,
        size * 0.54,
        Color::WHITE,
    ))
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(tint.into()),
        border: Border {
            radius: border::Radius::from(size / 2.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    })
    .into()
}

pub fn avatar_circle<'a, M: 'a>(
    initials: String,
    handle: Option<&iced::widget::image::Handle>,
    size: f32,
    tint: Color,
) -> Element<'a, M> {
    if let Some(img) = handle {
        return container(
            iced::widget::image(img.clone())
                .width(Length::Fixed(size))
                .height(Length::Fixed(size)),
        )
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .clip(true)
        .style(move |_| container::Style {
            border: Border {
                radius: border::Radius::from(size / 2.0),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        })
        .into();
    }
    let font_size = (size * 0.36).max(11.0);
    container(
        text(initials)
            .size(font_size)
            .font(font_semibold())
            .color(Color::WHITE),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(Alignment::Center)
    .align_y(Alignment::Center)
    .style(move |_| container::Style {
        background: Some(tint.into()),
        border: Border {
            radius: border::Radius::from(size / 2.0),
            width: 0.0,
            color: Color::TRANSPARENT,
        },
        ..Default::default()
    })
    .into()
}

pub fn status_dot_ringed<'a, M: 'a>(color: Color, ring: Color, size: f32) -> Element<'a, M> {
    container(text(""))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: Border {
                radius: border::Radius::from(size / 2.0),
                width: 2.0,
                color: ring,
            },
            ..Default::default()
        })
        .into()
}

pub fn status_dot<'a, M: 'a>(color: Color, size: f32) -> Element<'a, M> {
    container(text(""))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: Border {
                radius: border::Radius::from(size / 2.0),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
            ..Default::default()
        })
        .into()
}

pub fn toggle_switch<'a, M: Clone + 'a>(
    pal: &Palette,
    enabled: bool,
    on_press: M,
) -> Element<'a, M> {
    let track_bg = if enabled {
        pal.purple
    } else {
        pal.border_strong
    };
    let thumb = container(text(""))
        .width(Length::Fixed(14.0))
        .height(Length::Fixed(14.0))
        .style(|_| container::Style {
            background: Some(Color::WHITE.into()),
            border: Border {
                radius: border::Radius::from(999.0),
                ..Default::default()
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.14),
                offset: Vector::new(0.0, 1.0),
                blur_radius: 2.0,
            },
            ..Default::default()
        });
    let inner = if enabled {
        iced::widget::row![iced::widget::space::horizontal(), thumb]
    } else {
        iced::widget::row![thumb, iced::widget::space::horizontal()]
    };

    button(inner.align_y(Alignment::Center))
        .width(Length::Fixed(40.0))
        .height(Length::Fixed(22.0))
        .padding([4, 4])
        .style(move |_, status| {
            let col = if matches!(status, button::Status::Hovered) {
                Color {
                    a: 0.88,
                    ..track_bg
                }
            } else {
                track_bg
            };
            button::Style {
                background: Some(col.into()),
                border: Border {
                    radius: border::Radius::from(999.0),
                    width: 0.0,
                    color: Color::TRANSPARENT,
                },
                ..Default::default()
            }
        })
        .on_press(on_press)
        .into()
}

pub fn user_tint(user_id: i64) -> Color {
    const TINTS: &[Color] = &[
        Color::from_rgb8(0x5b, 0x57, 0xb7),
        Color::from_rgb8(0x4f, 0x46, 0xe5),
        Color::from_rgb8(0x25, 0x63, 0xeb),
        Color::from_rgb8(0x0d, 0x94, 0x88),
        Color::from_rgb8(0x7c, 0x3a, 0xed),
        Color::from_rgb8(0x02, 0x84, 0xc7),
    ];
    let idx = usize::try_from(user_id.rem_euclid(6)).unwrap_or(0);
    TINTS[idx]
}
