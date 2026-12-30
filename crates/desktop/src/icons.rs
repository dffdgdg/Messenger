//! Crisp `iced::widget::canvas` brand marks, vector UI icons, login backdrop, waveform, and theme previews.

use iced::widget::canvas::{self, Canvas, Frame, Geometry, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};
use messenger_protocol::enums::UiTheme;

/// Full-window login canvas matching **`ВнутрьСеть`**: soft `#EAF0F8` backdrop + translucent blue circles.
pub struct LoginBackdrop;

impl<M> canvas::Program<M> for LoginBackdrop {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let bg = Path::rectangle(Point::ORIGIN, bounds.size());
        frame.fill(&bg, Color::from_rgb8(0xea, 0xf0, 0xf8));

        let top_left = Path::circle(
            Point::new(bounds.width * 0.04, bounds.height * 0.08),
            bounds.height.max(400.0) * 0.34,
        );
        frame.fill(&top_left, Color::from_rgba(0.66, 0.80, 0.96, 0.28));

        let bottom_right = Path::circle(
            Point::new(bounds.width * 0.95, bounds.height * 0.98),
            bounds.height.max(400.0) * 0.36,
        );
        frame.fill(&bottom_right, Color::from_rgba(0.66, 0.80, 0.96, 0.28));

        vec![frame.into_geometry()]
    }
}

/// **`ВнутрьСеть`** speech-bubble logo mark with three white dots.
pub struct BrandLogo {
    pub size: f32,
}

impl<M> canvas::Program<M> for BrandLogo {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let cy = bounds.height / 2.0 - 1.5;
        let r = (self.size * 0.40).max(10.0);
        let brand = Color::from_rgb8(0x25, 0x63, 0xeb);

        let bubble = Path::new(|b| {
            let pts = [
                Point::new(cx, cy - r),
                Point::new(cx + r * 0.92, cy - r * 0.35),
                Point::new(cx + r * 0.76, cy + r * 0.62),
                Point::new(cx + r * 0.56, cy + r * 1.05),
                Point::new(cx + r * 0.10, cy + r * 0.78),
                Point::new(cx - r * 0.72, cy + r * 0.68),
                Point::new(cx - r * 0.94, cy - r * 0.25),
            ];
            b.move_to(pts[0]);
            for p in &pts[1..] {
                b.line_to(*p);
            }
            b.close();
        });
        frame.fill(&bubble, brand);

        let pill = Path::rounded_rectangle(
            Point::new(cx - r * 0.78, cy - r * 0.66),
            Size::new(r * 1.56, r * 1.32),
            (r * 0.52).into(),
        );
        frame.fill(&pill, brand);

        for dx in [-r * 0.34, 0.0, r * 0.34] {
            let dot = Path::circle(Point::new(cx + dx, cy), r * 0.115);
            frame.fill(&dot, Color::WHITE);
        }
        vec![frame.into_geometry()]
    }
}

pub fn brand_logo<'a, M: 'a>(size: f32) -> Element<'a, M> {
    Canvas::new(BrandLogo { size })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

/// Mini-window theme preview graphic shown in **Настройки → Внешний вид**.
pub struct ThemePreview {
    pub theme: UiTheme,
    pub accent: Color,
}

fn theme_preview_colors(mode: u8, acc: Color) -> (Color, Color, Color, Color, Color, Color, Color) {
    match mode {
        0 => (
            Color::from_rgb8(0xf1, 0xf5, 0xf9), // bg
            Color::from_rgb8(0xff, 0xff, 0xff), // header
            Color::from_rgb8(0xe2, 0xe8, 0xf0), // divider
            Color::from_rgb8(0xff, 0xff, 0xff), // peer bubble
            Color::from_rgb8(0xcb, 0xd5, 0xe1), // peer stroke / header bar
            Color {
                r: 1.0 + (acc.r - 1.0) * 0.24,
                g: 1.0 + (acc.g - 1.0) * 0.24,
                b: 1.0 + (acc.b - 1.0) * 0.24,
                a: 1.0,
            },
            Color::from_rgb8(0xff, 0xff, 0xff), // input bg
        ),
        1 => (
            Color::from_rgb8(0x11, 0x18, 0x22),
            Color::from_rgb8(0x19, 0x22, 0x30),
            Color::from_rgb8(0x24, 0x31, 0x42),
            Color::from_rgb8(0x22, 0x2e, 0x3f),
            Color::from_rgb8(0x31, 0x41, 0x55),
            acc,
            Color::from_rgb8(0x1b, 0x25, 0x34),
        ),
        _ => (
            Color {
                r: 0.07 + (acc.r - 0.07) * 0.22,
                g: 0.11 + (acc.g - 0.11) * 0.22,
                b: 0.18 + (acc.b - 0.18) * 0.22,
                a: 1.0,
            },
            Color {
                r: 0.11 + (acc.r - 0.11) * 0.26,
                g: 0.16 + (acc.g - 0.16) * 0.26,
                b: 0.25 + (acc.b - 0.25) * 0.26,
                a: 1.0,
            },
            Color {
                r: 0.17 + (acc.r - 0.17) * 0.30,
                g: 0.24 + (acc.g - 0.24) * 0.30,
                b: 0.35 + (acc.b - 0.35) * 0.30,
                a: 1.0,
            },
            Color {
                r: 0.14 + (acc.r - 0.14) * 0.28,
                g: 0.20 + (acc.g - 0.20) * 0.28,
                b: 0.30 + (acc.b - 0.30) * 0.28,
                a: 1.0,
            },
            Color {
                r: 0.22 + (acc.r - 0.22) * 0.34,
                g: 0.30 + (acc.g - 0.30) * 0.34,
                b: 0.42 + (acc.b - 0.42) * 0.34,
                a: 1.0,
            },
            Color {
                r: 0.10 + (acc.r - 0.10) * 0.78,
                g: 0.16 + (acc.g - 0.16) * 0.78,
                b: 0.24 + (acc.b - 0.24) * 0.78,
                a: 1.0,
            },
            Color {
                r: 0.12 + (acc.r - 0.12) * 0.24,
                g: 0.18 + (acc.g - 0.18) * 0.24,
                b: 0.27 + (acc.b - 0.27) * 0.24,
                a: 1.0,
            },
        ),
    }
}

impl<M> canvas::Program<M> for ThemePreview {
    type State = ();

    #[expect(
        clippy::too_many_lines,
        reason = "canvas drawing routine for 4 theme miniature chat previews"
    )]
    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let width = bounds.width;
        let height = bounds.height;
        let acc = self.accent;
        let top_radius = iced::border::Radius {
            top_left: 9.0,
            top_right: 9.0,
            bottom_left: 0.0,
            bottom_right: 0.0,
        };

        let draw_base =
            |frame: &mut Frame, x: f32, seg_w: f32, mode: u8, rad: iced::border::Radius| {
                let (bg, header_bg, div, _, _, _, _) = theme_preview_colors(mode, acc);
                frame.fill(
                    &Path::rounded_rectangle(Point::new(x, 0.0), Size::new(seg_w, height), rad),
                    bg,
                );
                frame.fill(
                    &Path::rounded_rectangle(Point::new(x, 0.0), Size::new(seg_w, 14.0), rad),
                    header_bg,
                );
                frame.fill_rectangle(Point::new(x, 14.0), Size::new(seg_w, 1.0), div);
            };

        if self.theme == UiTheme::System {
            let mid = (width / 2.0).round();
            draw_base(
                &mut frame,
                0.0,
                mid,
                0,
                iced::border::Radius {
                    top_left: 9.0,
                    top_right: 0.0,
                    bottom_left: 0.0,
                    bottom_right: 0.0,
                },
            );
            draw_base(
                &mut frame,
                mid,
                width - mid,
                1,
                iced::border::Radius {
                    top_left: 0.0,
                    top_right: 9.0,
                    bottom_left: 0.0,
                    bottom_right: 0.0,
                },
            );
            let (_, _, _, peer_l, line_l, _, input_l) = theme_preview_colors(0, acc);
            let (_, _, _, _, line_r, own_r, input_r) = theme_preview_colors(1, acc);
            frame.fill(&Path::circle(Point::new(12.0, 7.0), 3.2), line_l);
            frame.fill(
                &Path::rounded_rectangle(Point::new(18.0, 5.2), Size::new(28.0, 3.6), 2.0.into()),
                line_l,
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(10.0, 21.0), Size::new(38.0, 9.0), 4.5.into()),
                peer_l,
            );
            frame.stroke(
                &Path::rounded_rectangle(Point::new(10.0, 21.0), Size::new(38.0, 9.0), 4.5.into()),
                Stroke::default().with_color(line_l).with_width(0.8),
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(10.0, 34.0), Size::new(48.0, 9.0), 4.5.into()),
                peer_l,
            );
            frame.stroke(
                &Path::rounded_rectangle(Point::new(10.0, 34.0), Size::new(48.0, 9.0), 4.5.into()),
                Stroke::default().with_color(line_l).with_width(0.8),
            );
            let own_x = (width - 52.0).max(mid + 6.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(own_x, 47.0),
                    Size::new((width - 10.0 - own_x).max(24.0), 10.0),
                    5.0.into(),
                ),
                own_r,
            );
            let left_bar_w = (mid - 8.0).max(10.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(8.0, height - 18.0),
                    Size::new(left_bar_w, 11.0),
                    iced::border::Radius {
                        top_left: 5.5,
                        bottom_left: 5.5,
                        top_right: 0.0,
                        bottom_right: 0.0,
                    },
                ),
                input_l,
            );
            let right_bar_w = (width - mid - 8.0).max(10.0);
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(mid, height - 18.0),
                    Size::new(right_bar_w, 11.0),
                    iced::border::Radius {
                        top_left: 0.0,
                        bottom_left: 0.0,
                        top_right: 5.5,
                        bottom_right: 5.5,
                    },
                ),
                input_r,
            );
            frame.fill(
                &Path::circle(Point::new(width - 14.5, height - 12.5), 3.4),
                acc,
            );
            frame.fill_rectangle(Point::new(mid - 0.5, 0.0), Size::new(1.0, height), line_r);
        } else {
            let mode = match self.theme {
                UiTheme::Light => 0,
                UiTheme::Dark => 1,
                _ => 2,
            };
            draw_base(&mut frame, 0.0, width, mode, top_radius);
            let (_, _, _, peer, line, own, input_bg) = theme_preview_colors(mode, acc);
            frame.fill(&Path::circle(Point::new(12.0, 7.0), 3.2), acc);
            frame.fill(
                &Path::rounded_rectangle(Point::new(19.0, 5.2), Size::new(34.0, 3.6), 2.0.into()),
                line,
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(10.0, 21.0), Size::new(42.0, 9.0), 4.5.into()),
                peer,
            );
            frame.fill(
                &Path::rounded_rectangle(Point::new(10.0, 34.0), Size::new(58.0, 9.0), 4.5.into()),
                peer,
            );
            if mode == 0 {
                frame.stroke(
                    &Path::rounded_rectangle(
                        Point::new(10.0, 21.0),
                        Size::new(42.0, 9.0),
                        4.5.into(),
                    ),
                    Stroke::default().with_color(line).with_width(0.8),
                );
                frame.stroke(
                    &Path::rounded_rectangle(
                        Point::new(10.0, 34.0),
                        Size::new(58.0, 9.0),
                        4.5.into(),
                    ),
                    Stroke::default().with_color(line).with_width(0.8),
                );
            }
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new((width - 60.0).max(16.0), 47.0),
                    Size::new(50.0, 10.0),
                    5.0.into(),
                ),
                own,
            );
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(8.0, height - 18.0),
                    Size::new((width - 16.0).max(16.0), 11.0),
                    5.5.into(),
                ),
                input_bg,
            );
            frame.fill(
                &Path::circle(Point::new(width - 14.5, height - 12.5), 3.4),
                acc,
            );
        }
        vec![frame.into_geometry()]
    }
}

pub fn theme_preview<'a, M: 'a>(theme: UiTheme, accent: Color) -> Element<'a, M> {
    Canvas::new(ThemePreview { theme, accent })
        .width(Length::Fill)
        .height(Length::Fixed(78.0))
        .into()
}

/// Multi-dot rainbow icon matching Telegram's custom accent color picker button.
pub struct RainbowSwatch;

impl<M> canvas::Program<M> for RainbowSwatch {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let cy = bounds.height / 2.0;
        let dots = [
            (0.0, -7.0, Color::from_rgb8(0xef, 0x44, 0x44)),
            (6.0, -3.5, Color::from_rgb8(0xf5, 0x9e, 0x0b)),
            (6.0, 3.5, Color::from_rgb8(0x22, 0xc5, 0x5e)),
            (0.0, 7.0, Color::from_rgb8(0x38, 0xbd, 0xf8)),
            (-6.0, 3.5, Color::from_rgb8(0x63, 0x66, 0xf1)),
            (-6.0, -3.5, Color::from_rgb8(0xec, 0x48, 0x99)),
            (0.0, 0.0, Color::from_rgb8(0xf8, 0xfa, 0xfc)),
        ];
        for (dx, dy, col) in dots {
            frame.fill(&Path::circle(Point::new(cx + dx, cy + dy), 2.7), col);
        }
        vec![frame.into_geometry()]
    }
}

pub fn rainbow_swatch<'a, M: 'a>() -> Element<'a, M> {
    Canvas::new(RainbowSwatch)
        .width(Length::Fixed(24.0))
        .height(Length::Fixed(24.0))
        .into()
}

/// Interactive 2D Hue × Saturation spectrum square matching Telegram's color picker.
pub struct SpectrumPicker<F> {
    pub hue: f32,
    pub sat: f32,
    pub lightness: f32,
    pub on_pick: F,
}

#[derive(Default)]
pub struct DragFlag {
    dragging: bool,
}

impl<M, F> canvas::Program<M> for SpectrumPicker<F>
where
    F: Fn(f32, f32) -> M,
{
    type State = DragFlag;

    fn update(
        &self,
        state: &mut DragFlag,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let pick = |pos: Point| {
            let h = ((pos.x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 1.0) * 360.0;
            let s = (1.0 - (pos.y - bounds.y) / bounds.height.max(1.0)).clamp(0.0, 1.0);
            (self.on_pick)(h, s)
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_over(bounds) {
                    state.dragging = true;
                    return Some(canvas::Action::publish(pick(pos)).and_capture());
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.dragging = false;
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => {
                return Some(canvas::Action::publish(pick(*position)).and_capture());
            }
            _ => {}
        }
        None
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "grid cell coordinates mapped to spectrum width and height"
    )]
    fn draw(
        &self,
        _state: &DragFlag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cols = 36_u32;
        let rows = 20_u32;
        let cw = bounds.width / cols as f32;
        let ch = bounds.height / rows as f32;
        for gx in 0..cols {
            let hue = (gx as f32 + 0.5) / cols as f32 * 360.0;
            for gy in 0..rows {
                let sat = 1.0 - (gy as f32 + 0.5) / rows as f32;
                let (red, green, blue) =
                    crate::style::hsl_to_rgb(hue, sat, self.lightness.clamp(0.18, 0.85));
                frame.fill_rectangle(
                    Point::new(gx as f32 * cw, gy as f32 * ch),
                    Size::new(cw + 0.8, ch + 0.8),
                    Color::from_rgb8(red, green, blue),
                );
            }
        }
        let cx = (self.hue / 360.0).clamp(0.0, 1.0) * bounds.width;
        let cy = (1.0 - self.sat.clamp(0.0, 1.0)) * bounds.height;
        frame.stroke(
            &Path::circle(Point::new(cx, cy), 6.5),
            Stroke::default().with_color(Color::WHITE).with_width(2.0),
        );
        frame.stroke(
            &Path::circle(Point::new(cx, cy), 8.0),
            Stroke::default()
                .with_color(Color::from_rgba(0.0, 0.0, 0.0, 0.45))
                .with_width(1.2),
        );
        vec![frame.into_geometry()]
    }
}

/// Interactive lightness slider bar matching Telegram's color picker.
pub struct LightnessPicker<F> {
    pub hue: f32,
    pub sat: f32,
    pub lightness: f32,
    pub on_pick: F,
}

impl<M, F> canvas::Program<M> for LightnessPicker<F>
where
    F: Fn(f32) -> M,
{
    type State = DragFlag;

    fn update(
        &self,
        state: &mut DragFlag,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let pick = |pos: Point| {
            let l = ((pos.x - bounds.x) / bounds.width.max(1.0)).clamp(0.08, 0.92);
            (self.on_pick)(l)
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_over(bounds) {
                    state.dragging = true;
                    return Some(canvas::Action::publish(pick(pos)).and_capture());
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.dragging = false;
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => {
                return Some(canvas::Action::publish(pick(*position)).and_capture());
            }
            _ => {}
        }
        None
    }

    #[expect(
        clippy::cast_precision_loss,
        reason = "horizontal gradient slices mapped across slider width"
    )]
    fn draw(
        &self,
        _state: &DragFlag,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let steps = 48_u32;
        let sw = bounds.width / steps as f32;
        for i in 0..steps {
            let l = (i as f32 + 0.5) / steps as f32;
            let (r, g, b) = crate::style::hsl_to_rgb(self.hue, self.sat, l);
            frame.fill_rectangle(
                Point::new(i as f32 * sw, 4.0),
                Size::new(sw + 0.8, (bounds.height - 8.0).max(8.0)),
                Color::from_rgb8(r, g, b),
            );
        }
        let mx = self.lightness.clamp(0.0, 1.0) * bounds.width;
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(mx - 3.0, 1.0),
                Size::new(6.0, bounds.height - 2.0),
                3.0.into(),
            ),
            Color::WHITE,
        );
        frame.stroke(
            &Path::rounded_rectangle(
                Point::new(mx - 3.0, 1.0),
                Size::new(6.0, bounds.height - 2.0),
                3.0.into(),
            ),
            Stroke::default()
                .with_color(Color::from_rgba(0.0, 0.0, 0.0, 0.45))
                .with_width(1.2),
        );
        vec![frame.into_geometry()]
    }
}

/// Renders compact voice message amplitude bars (`0..=255`) with playback progress tint.
pub struct WaveformCanvas {
    pub peaks: Vec<u8>,
    pub played_color: Color,
    pub unplayed_color: Color,
    pub progress: f32,
}

impl<M> canvas::Program<M> for WaveformCanvas {
    type State = ();

    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "waveform bar count, coordinates, and interpolated amplitudes are bounded canvas values"
    )]
    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let step = 3.5_f32;
        let bar_w = 2.0_f32;
        let count = ((bounds.width + (step - bar_w)) / step).floor().max(8.0) as usize;
        let actual_step = if count > 1 {
            (bounds.width - bar_w) / (count - 1) as f32
        } else {
            step
        };
        let mid_y = bounds.height / 2.0;
        let max_bar_h = (bounds.height - 2.0).max(4.0);
        let prog = self.progress.clamp(0.0, 1.0);
        let denom = f32::from(self.peaks.iter().copied().max().unwrap_or(1)).max(42.0);

        for i in 0..count {
            let amp_norm = if self.peaks.is_empty() {
                let fake = ((i * 11 + 5) % 13) + 2;
                (fake as f32 / 15.0).clamp(0.08, 0.95)
            } else if self.peaks.len() == 1 {
                f32::from(self.peaks[0]) / denom
            } else {
                let pos = (i as f32 / (count.saturating_sub(1).max(1)) as f32)
                    * (self.peaks.len() - 1) as f32;
                let lo = pos.floor() as usize;
                let hi = (lo + 1).min(self.peaks.len() - 1);
                let frac = pos - lo as f32;
                let a = f32::from(self.peaks[lo]);
                let b = f32::from(self.peaks[hi]);
                (a + (b - a) * frac) / denom
            };
            let curved = amp_norm.clamp(0.0, 1.0).powf(0.75);
            let h = (curved * max_bar_h).max(2.4);
            let frac = (i as f32 + 0.5) / count as f32;
            let x = i as f32 * actual_step;
            let bar = Path::rounded_rectangle(
                Point::new(x, mid_y - h / 2.0),
                Size::new(bar_w, h),
                (bar_w / 2.0).into(),
            );
            let col = if frac <= prog {
                self.played_color
            } else {
                self.unplayed_color
            };
            frame.fill(&bar, col);
        }
        vec![frame.into_geometry()]
    }
}

pub fn waveform<'a, M: 'a>(
    peaks: &[u8],
    played_color: Color,
    unplayed_color: Color,
    progress: f32,
    width: f32,
) -> Element<'a, M> {
    Canvas::new(WaveformCanvas {
        peaks: peaks.to_vec(),
        played_color,
        unplayed_color,
        progress,
    })
    .width(Length::Fixed(width))
    .height(Length::Fixed(20.0))
    .into()
}

/// Interactive waveform bar that emits normalized seek fractions `0.0..=1.0` on click or drag.
pub struct InteractiveWaveformCanvas<F> {
    pub inner: WaveformCanvas,
    pub on_seek: F,
}

impl<M, F> canvas::Program<M> for InteractiveWaveformCanvas<F>
where
    F: Fn(f32) -> M,
{
    type State = DragFlag;

    fn update(
        &self,
        state: &mut DragFlag,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let pick = |pos: Point| {
            let frac = ((pos.x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 0.99);
            (self.on_seek)(frac)
        };
        match event {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(pos) = cursor.position_over(bounds) {
                    state.dragging = true;
                    return Some(canvas::Action::publish(pick(pos)).and_capture());
                }
            }
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.dragging = false;
            }
            canvas::Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => {
                return Some(canvas::Action::publish(pick(*position)).and_capture());
            }
            _ => {}
        }
        None
    }

    fn mouse_interaction(
        &self,
        state: &DragFlag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.dragging || cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &DragFlag,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        <WaveformCanvas as canvas::Program<M>>::draw(
            &self.inner,
            &(),
            renderer,
            theme,
            bounds,
            cursor,
        )
    }
}

pub fn interactive_waveform<'a, M: 'a, F>(
    peaks: &[u8],
    played_color: Color,
    unplayed_color: Color,
    progress: f32,
    width: f32,
    on_seek: F,
) -> Element<'a, M>
where
    F: Fn(f32) -> M + 'a,
{
    Canvas::new(InteractiveWaveformCanvas {
        inner: WaveformCanvas {
            peaks: peaks.to_vec(),
            played_color,
            unplayed_color,
            progress,
        },
        on_seek,
    })
    .width(Length::Fixed(width))
    .height(Length::Fixed(20.0))
    .into()
}

pub const FLUENT_ICON_FONT_BYTES: &[u8] =
    include_bytes!("../assets/fonts/FluentSystemIcons-Regular.ttf");

pub const FLUENT_ICON_FONT: iced::Font = iced::Font::with_name("FluentSystemIcons-Regular");

pub const FLUENT_FILLED_FONT_BYTES: &[u8] =
    include_bytes!("../assets/fonts/FluentSystemIcons-Filled.ttf");

pub const FLUENT_FILLED_FONT: iced::Font = iced::Font::with_name("FluentSystemIcons-Filled");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Chat,
    Contacts,
    Department,
    Profile,
    Settings,
    Admin,
    Menu,
    Search,
    ChevronLeft,
    ChevronRight,
    ChevronDown,
    Plus,
    Refresh,
    Phone,
    Hangup,
    Drawer,
    MoreVert,
    Pin,
    Bookmark,
    Clip,
    Send,
    Smile,
    Mic,
    MicOff,
    MicSpark,
    Close,
    Edit,
    Trash,
    Bell,
    BellOff,
    File,
    Photo,
    Poll,
    Lock,
    At,
    Check,
    CheckSquare,
    Warn,
    Group,
    Reply,
    Logout,
    Download,
    Play,
    Pause,
    Filter,
    WinMin,
    WinMax,
    WinRestore,
    WinClose,
    Copy,
    Forward,
    ArrowDown,
    Eye,
    EyeOff,
    Folder,
    Speaker,
    SpeakerMute,
}

impl IconKind {
    /// Official Microsoft Fluent UI System Icons (`FluentSystemIcons-Regular`) codepoints.
    pub const fn fluent_glyph(self) -> &'static str {
        match self {
            Self::Chat => "\u{f287}",
            Self::Contacts => "\u{f5a9}",
            Self::Department => "\u{f58a}",
            Self::Profile => "\u{f5be}",
            Self::Settings => "\u{f6aa}",
            Self::Admin => "\u{ead4}",
            Self::Menu => "\u{f561}",
            Self::Search => "\u{f690}",
            Self::ChevronLeft => "\u{f2ab}",
            Self::ChevronRight => "\u{f2b1}",
            Self::ChevronDown => "\u{f2a4}",
            Self::Plus => "\u{f10a}",
            Self::Refresh => "\u{f191}",
            Self::Phone => "\u{e271}",
            Self::Hangup => "\u{f248}",
            Self::Drawer => "\u{e8be}",
            Self::MoreVert => "\u{f557}",
            Self::Pin => "\u{f602}",
            Self::Bookmark => "\u{f1f6}",
            Self::Clip => "\u{f1aa}",
            Self::Send => "\u{f69a}",
            Self::Smile => "\u{f3e1}",
            Self::Mic => "\u{e7fa}",
            Self::MicOff => "\u{f541}",
            Self::MicSpark => "\u{e815}",
            Self::Close | Self::WinClose => "\u{f36a}",
            Self::Edit => "\u{f3de}",
            Self::Trash => "\u{f34d}",
            Self::Bell => "\u{f115}",
            Self::BellOff => "\u{f119}",
            Self::File => "\u{f379}",
            Self::Photo => "\u{f489}",
            Self::Poll => "\u{f60d}",
            Self::Lock => "\u{e790}",
            Self::At => "\u{f53d}",
            Self::Check => "\u{f295}",
            Self::CheckSquare => "\u{f28e}",
            Self::Warn => "\u{f86a}",
            Self::Group => "\u{f5b9}",
            Self::Reply => "\u{f178}",
            Self::Logout => "\u{f6da}",
            Self::Download => "\u{f151}",
            Self::Play => "\u{f606}",
            Self::Pause => "\u{f5a2}",
            Self::Filter => "\u{f407}",
            Self::WinMin => "\u{ebd1}",
            Self::WinMax => "\u{e7ec}",
            Self::WinRestore => "\u{f78c}",
            Self::Copy => "\u{f32c}",
            Self::Forward => "\u{f158}",
            Self::ArrowDown => "\u{f149}",
            Self::Eye => "\u{e5f3}",
            Self::EyeOff => "\u{e5f6}",
            Self::Folder => "\u{f42f}",
            Self::Speaker => "\u{eb43}",
            Self::SpeakerMute => "\u{eb4b}",
        }
    }

    /// Official Microsoft Fluent UI System Icons (`FluentSystemIcons-Filled`) codepoints.
    pub const fn fluent_filled_glyph(self) -> &'static str {
        match self {
            Self::Chat => "\u{f287}",
            Self::Contacts => "\u{f5b3}",
            Self::Department => "\u{f594}",
            Self::Profile => "\u{f5c8}",
            Self::Settings => "\u{f6b3}",
            Self::Admin => "\u{eadd}",
            Self::Menu => "\u{f56b}",
            Self::Search => "\u{f69a}",
            Self::ChevronLeft => "\u{f2ab}",
            Self::ChevronRight => "\u{f2b1}",
            Self::ChevronDown => "\u{f2a4}",
            Self::Plus => "\u{f10a}",
            Self::Refresh => "\u{f191}",
            Self::Phone => "\u{e285}",
            Self::Hangup => "\u{f248}",
            Self::Drawer => "\u{e8d0}",
            Self::MoreVert => "\u{f561}",
            Self::Pin => "\u{f60c}",
            Self::Bookmark => "\u{f1f6}",
            Self::Clip => "\u{f1aa}",
            Self::Send => "\u{f6a3}",
            Self::Smile => "\u{f3e0}",
            Self::Mic => "\u{e808}",
            Self::MicOff => "\u{f54b}",
            Self::MicSpark => "\u{e823}",
            Self::Close | Self::WinClose => "\u{f36a}",
            Self::Edit => "\u{f3dd}",
            Self::Trash => "\u{f34d}",
            Self::Bell => "\u{f115}",
            Self::BellOff => "\u{f119}",
            Self::File => "\u{f379}",
            Self::Photo => "\u{f490}",
            Self::Poll => "\u{f617}",
            Self::Lock => "\u{e79e}",
            Self::At => "\u{f547}",
            Self::Check => "\u{f295}",
            Self::CheckSquare => "\u{f28e}",
            Self::Warn => "\u{f882}",
            Self::Group => "\u{f5c3}",
            Self::Reply => "\u{f178}",
            Self::Logout => "\u{f6e3}",
            Self::Download => "\u{f151}",
            Self::Play => "\u{f610}",
            Self::Pause => "\u{f5ac}",
            Self::Filter => "\u{f406}",
            Self::WinMin => "\u{ebcb}",
            Self::WinMax => "\u{e7fa}",
            Self::WinRestore => "\u{f7a4}",
            Self::Copy => "\u{f32c}",
            Self::Forward => "\u{f158}",
            Self::ArrowDown => "\u{f149}",
            Self::Eye => "\u{e600}",
            Self::EyeOff => "\u{e603}",
            Self::Folder => "\u{f433}",
            Self::Speaker => "\u{eb4c}",
            Self::SpeakerMute => "\u{eb54}",
        }
    }
}

pub fn icon<'a, M: 'a>(kind: IconKind, size: f32, color: Color) -> Element<'a, M> {
    icon_state(kind, size, color, false)
}

pub fn icon_filled<'a, M: 'a>(kind: IconKind, size: f32, color: Color) -> Element<'a, M> {
    icon_state(kind, size, color, true)
}

pub fn icon_state<'a, M: 'a>(
    kind: IconKind,
    size: f32,
    color: Color,
    filled: bool,
) -> Element<'a, M> {
    let (glyph, font) = if filled {
        (kind.fluent_filled_glyph(), FLUENT_FILLED_FONT)
    } else {
        (kind.fluent_glyph(), FLUENT_ICON_FONT)
    };
    iced::widget::container(
        iced::widget::text(glyph)
            .font(font)
            .size(size)
            .line_height(1.0)
            .color(color),
    )
    .width(Length::Fixed(size))
    .height(Length::Fixed(size))
    .align_x(iced::Alignment::Center)
    .align_y(iced::Alignment::Center)
    .into()
}

/// Pulsing status indicator dot with a soft expanding halo ring.
pub struct PulseDot {
    pub color: Color,
    pub phase: f32,
}

impl<M> canvas::Program<M> for PulseDot {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let cy = bounds.height / 2.0;
        let wave = f32::midpoint(self.phase.sin(), 1.0); // 0..=1
        let max_r = (bounds.width.min(bounds.height) / 2.0).max(3.0);
        let core_r = max_r * (0.46 + 0.08 * wave);
        let halo_r = max_r * (0.58 + 0.40 * wave);
        frame.fill(
            &Path::circle(Point::new(cx, cy), halo_r),
            Color {
                a: 0.34 * (1.0 - wave * 0.72),
                ..self.color
            },
        );
        frame.fill(&Path::circle(Point::new(cx, cy), core_r), self.color);
        vec![frame.into_geometry()]
    }
}

pub fn pulse_dot<'a, M: 'a>(color: Color, size: f32, phase: f32) -> Element<'a, M> {
    Canvas::new(PulseDot { color, phase })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

/// Three bouncing dots indicating active typing in a chat header or feed.
pub struct TypingDots {
    pub color: Color,
    pub phase: f32,
}

impl<M> canvas::Program<M> for TypingDots {
    type State = ();

    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded 3-dot typing indicator index"
    )]
    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cy = bounds.height * 0.56;
        let step = bounds.width / 3.0;
        let amp = (bounds.height * 0.24).max(1.5);
        for i in 0..3_usize {
            let t = (self.phase * 1.4 - (i as f32) * 0.85).sin();
            let lift = t.max(0.0);
            let cx = step * (i as f32 + 0.5);
            let r = (2.1 + lift * 0.55).min(step * 0.35);
            frame.fill(
                &Path::circle(Point::new(cx, cy - lift * amp), r),
                Color {
                    a: 0.45 + lift * 0.55,
                    ..self.color
                },
            );
        }
        vec![frame.into_geometry()]
    }
}

pub fn typing_dots<'a, M: 'a>(color: Color, phase: f32, width: f32, height: f32) -> Element<'a, M> {
    Canvas::new(TypingDots { color, phase })
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

/// Soft concentric halo emblem displayed on the empty chat workspace card.
pub struct EmptyChatEmblem {
    pub brand: Color,
    pub soft: Color,
}

impl<M> canvas::Program<M> for EmptyChatEmblem {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width / 2.0;
        let cy = bounds.height / 2.0;
        let r = bounds.width.min(bounds.height) / 2.0;
        frame.fill(
            &Path::circle(Point::new(cx, cy), r),
            Color {
                a: 0.28,
                ..self.soft
            },
        );
        frame.fill(
            &Path::circle(Point::new(cx, cy), r * 0.72),
            Color {
                a: 0.55,
                ..self.soft
            },
        );
        frame.fill(&Path::circle(Point::new(cx, cy), r * 0.48), self.brand);
        let bubble = Path::rounded_rectangle(
            Point::new(cx - r * 0.25, cy - r * 0.18),
            Size::new(r * 0.50, r * 0.34),
            (r * 0.12).into(),
        );
        frame.fill(&bubble, Color::WHITE);
        let tail = Path::new(|b| {
            b.move_to(Point::new(cx - r * 0.14, cy + r * 0.13));
            b.line_to(Point::new(cx - r * 0.22, cy + r * 0.26));
            b.line_to(Point::new(cx - r * 0.02, cy + r * 0.15));
            b.close();
        });
        frame.fill(&tail, Color::WHITE);
        for dx in [-0.11_f32, 0.0, 0.11] {
            frame.fill(
                &Path::circle(Point::new(cx + dx * r, cy - r * 0.01), r * 0.036),
                self.brand,
            );
        }
        vec![frame.into_geometry()]
    }
}

pub fn empty_chat_emblem<'a, M: 'a>(brand: Color, soft: Color, size: f32) -> Element<'a, M> {
    Canvas::new(EmptyChatEmblem { brand, soft })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

struct PollProgressBar {
    fraction: f32,
    track: Color,
    fill: Color,
}

impl<M> canvas::Program<M> for PollProgressBar {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let h = bounds.height.max(1.0);
        let r = h / 2.0;
        let track = Path::rounded_rectangle(Point::ORIGIN, Size::new(bounds.width, h), r.into());
        frame.fill(&track, self.track);
        let frac = self.fraction.clamp(0.0, 1.0);
        if frac > 0.0 {
            let fill_w = (bounds.width * frac).max(h).min(bounds.width);
            let bar = Path::rounded_rectangle(Point::ORIGIN, Size::new(fill_w, h), r.into());
            frame.fill(&bar, self.fill);
        }
        vec![frame.into_geometry()]
    }
}

pub fn poll_progress_bar<'a, M: 'a>(
    fraction: f32,
    track: Color,
    fill: Color,
    height: f32,
) -> Element<'a, M> {
    Canvas::new(PollProgressBar {
        fraction,
        track,
        fill,
    })
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .into()
}

struct ReadTicks {
    is_read: bool,
    color: Color,
}

impl<M> canvas::Program<M> for ReadTicks {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width((h * 0.125).clamp(1.25, 1.8))
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);

        if self.is_read {
            let first = Path::new(|b| {
                b.move_to(Point::new(w * 0.06, h * 0.54));
                b.line_to(Point::new(w * 0.28, h * 0.78));
                b.line_to(Point::new(w * 0.63, h * 0.26));
            });
            frame.stroke(&first, stroke);
            let second = Path::new(|b| {
                b.move_to(Point::new(w * 0.40, h * 0.56));
                b.line_to(Point::new(w * 0.58, h * 0.78));
                b.line_to(Point::new(w * 0.94, h * 0.26));
            });
            frame.stroke(&second, stroke);
        } else {
            let single = Path::new(|b| {
                b.move_to(Point::new(w * 0.20, h * 0.54));
                b.line_to(Point::new(w * 0.44, h * 0.78));
                b.line_to(Point::new(w * 0.86, h * 0.26));
            });
            frame.stroke(&single, stroke);
        }
        vec![frame.into_geometry()]
    }
}

/// Crisp single (`✓`) or double (`✓✓`) read receipt checkmark rendered cleanly on canvas.
pub fn read_ticks<'a, M: 'a>(is_read: bool, color: Color, height: f32) -> Element<'a, M> {
    let width = if is_read {
        (height * 1.24).round()
    } else {
        (height * 0.92).round()
    };
    Canvas::new(ReadTicks { is_read, color })
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

struct ClockGlyph {
    color: Color,
}

impl<M> canvas::Program<M> for ClockGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let cx = bounds.width * 0.5;
        let cy = bounds.height * 0.5;
        let r = (bounds.width.min(bounds.height) * 0.42).max(2.0);
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width((r * 0.24).clamp(1.2, 1.8))
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);
        frame.stroke(&Path::circle(Point::new(cx, cy), r), stroke);
        let hands = Path::new(|b| {
            b.move_to(Point::new(cx, cy - r * 0.52));
            b.line_to(Point::new(cx, cy));
            b.line_to(Point::new(cx + r * 0.44, cy + r * 0.16));
        });
        frame.stroke(&hands, stroke);
        vec![frame.into_geometry()]
    }
}

/// Crisp vector clock icon for scheduled messages (font-independent).
pub fn clock_icon<'a, M: 'a>(size: f32, color: Color) -> Element<'a, M> {
    Canvas::new(ClockGlyph { color })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

struct CallArrowGlyph {
    direction: messenger_protocol::call::CallHistoryDirection,
    color: Color,
}

impl<M> canvas::Program<M> for CallArrowGlyph {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        use messenger_protocol::call::CallHistoryDirection;
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width((w.min(h) * 0.13).clamp(1.25, 1.85))
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);

        match self.direction {
            CallHistoryDirection::Outgoing => {
                let line = Path::line(
                    Point::new(w * 0.22, h * 0.78),
                    Point::new(w * 0.78, h * 0.22),
                );
                frame.stroke(&line, stroke);
                let head = Path::new(|b| {
                    b.move_to(Point::new(w * 0.44, h * 0.22));
                    b.line_to(Point::new(w * 0.78, h * 0.22));
                    b.line_to(Point::new(w * 0.78, h * 0.56));
                });
                frame.stroke(&head, stroke);
            }
            CallHistoryDirection::Incoming => {
                let line = Path::line(
                    Point::new(w * 0.78, h * 0.22),
                    Point::new(w * 0.22, h * 0.78),
                );
                frame.stroke(&line, stroke);
                let head = Path::new(|b| {
                    b.move_to(Point::new(w * 0.22, h * 0.44));
                    b.line_to(Point::new(w * 0.22, h * 0.78));
                    b.line_to(Point::new(w * 0.56, h * 0.78));
                });
                frame.stroke(&head, stroke);
            }
            CallHistoryDirection::Missed => {
                let bounce = Path::new(|b| {
                    b.move_to(Point::new(w * 0.18, h * 0.28));
                    b.line_to(Point::new(w * 0.50, h * 0.74));
                    b.line_to(Point::new(w * 0.82, h * 0.28));
                });
                frame.stroke(&bounce, stroke);
                let head = Path::new(|b| {
                    b.move_to(Point::new(w * 0.54, h * 0.28));
                    b.line_to(Point::new(w * 0.82, h * 0.28));
                    b.line_to(Point::new(w * 0.82, h * 0.56));
                });
                frame.stroke(&head, stroke);
            }
        }
        vec![frame.into_geometry()]
    }
}

/// Crisp directional arrow for incoming, outgoing, and missed call rows.
pub fn call_direction_icon<'a, M: 'a>(
    direction: messenger_protocol::call::CallHistoryDirection,
    size: f32,
    color: Color,
) -> Element<'a, M> {
    Canvas::new(CallArrowGlyph { direction, color })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}
