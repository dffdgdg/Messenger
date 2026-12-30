//! Windows/desktop system tray icon with dynamic unread badge and context menu.

use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

const ICON_SIZE: u32 = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ShowWindow,
    Quit,
}

pub struct TrayController {
    tray: TrayIcon,
    open_id: MenuId,
    quit_id: MenuId,
    profile_label: Option<String>,
    last_has_unread: bool,
    last_unread: u64,
    last_accent: (u8, u8, u8),
}

impl std::fmt::Debug for TrayController {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrayController")
            .field("last_unread", &self.last_unread)
            .field("last_accent", &self.last_accent)
            .finish_non_exhaustive()
    }
}

impl TrayController {
    pub fn try_new(accent_rgb: (u8, u8, u8), profile: Option<&str>) -> Option<Self> {
        let open_item = MenuItem::new("Открыть ВнутрьСеть", true, None);
        let quit_item = MenuItem::new("Выход", true, None);
        let open_id = open_item.id().clone();
        let quit_id = quit_item.id().clone();

        let menu = Menu::new();
        menu.append(&open_item).ok()?;
        menu.append(&PredefinedMenuItem::separator()).ok()?;
        menu.append(&quit_item).ok()?;

        let rgba = render_tray_icon_rgba(false, accent_rgb);
        let icon = Icon::from_rgba(rgba, ICON_SIZE, ICON_SIZE).ok()?;
        let profile_label = profile.map(str::to_owned);
        let tooltip = format_tooltip(0, profile_label.as_deref());

        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(tooltip)
            .with_icon(icon)
            .build()
            .ok()?;

        Some(Self {
            tray,
            open_id,
            quit_id,
            profile_label,
            last_has_unread: false,
            last_unread: 0,
            last_accent: accent_rgb,
        })
    }

    pub fn sync(&mut self, unread_count: u64, accent_rgb: (u8, u8, u8)) {
        let has_unread = unread_count > 0;
        if has_unread != self.last_has_unread || accent_rgb != self.last_accent {
            let rgba = render_tray_icon_rgba(has_unread, accent_rgb);
            if let Ok(icon) = Icon::from_rgba(rgba, ICON_SIZE, ICON_SIZE) {
                let _ = self.tray.set_icon(Some(icon));
            }
            self.last_has_unread = has_unread;
            self.last_accent = accent_rgb;
        }
        if unread_count != self.last_unread {
            let tip = format_tooltip(unread_count, self.profile_label.as_deref());
            let _ = self.tray.set_tooltip(Some(tip));
            self.last_unread = unread_count;
        }
    }

    pub fn poll(&self) -> Option<TrayAction> {
        let mut pending: Option<TrayAction> = None;

        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.quit_id {
                return Some(TrayAction::Quit);
            }
            if ev.id == self.open_id {
                pending = Some(TrayAction::ShowWindow);
            }
        }

        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            let restore = matches!(
                ev,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            );
            if restore {
                pending = Some(TrayAction::ShowWindow);
            }
        }

        pending
    }
}

fn format_tooltip(unread_count: u64, profile: Option<&str>) -> String {
    match (profile, unread_count) {
        (Some(p), 0) => format!("ВнутрьСеть — {p}"),
        (Some(p), n) => format!("ВнутрьСеть — {p} ({n} непроч.)"),
        (None, 0) => "ВнутрьСеть".to_owned(),
        (None, n) => format!("ВнутрьСеть — {n} непроч."),
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "procedural 32x32 RGBA tray icon rasterizer using bounded unit coordinates"
)]
pub fn render_tray_icon_rgba(has_unread: bool, accent: (u8, u8, u8)) -> Vec<u8> {
    let size = ICON_SIZE as usize;
    let mut buf = vec![0_u8; size * size * 4];

    let blend = |px: &mut [u8], r: u8, g: u8, b: u8, a: f32| {
        let alpha = a.clamp(0.0, 1.0);
        if alpha <= 0.001 {
            return;
        }
        let inv = 1.0 - alpha;
        let dst_a = f32::from(px[3]) / 255.0;
        let out_a = alpha + dst_a * inv;
        if out_a <= 0.001 {
            return;
        }
        let nr = (f32::from(r) * alpha + f32::from(px[0]) * dst_a * inv) / out_a;
        let ng = (f32::from(g) * alpha + f32::from(px[1]) * dst_a * inv) / out_a;
        let nb = (f32::from(b) * alpha + f32::from(px[2]) * dst_a * inv) / out_a;
        px[0] = nr.round().clamp(0.0, 255.0) as u8;
        px[1] = ng.round().clamp(0.0, 255.0) as u8;
        px[2] = nb.round().clamp(0.0, 255.0) as u8;
        px[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    };

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let idx = (y * size + x) * 4;
            let px = &mut buf[idx..idx + 4];

            // Rounded squircle base.
            let half = 14.0_f32;
            let rad = 7.0_f32;
            let dx = (fx - 16.0).abs() - (half - rad);
            let dy = (fy - 16.0).abs() - (half - rad);
            let sd_base = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad;
            let base_cov = (0.7 - sd_base).clamp(0.0, 1.0);
            blend(px, accent.0, accent.1, accent.2, base_cov);

            // White chat bubble silhouette inside squircle.
            let bx = (fx - 15.5) / 8.8;
            let by = (fy - 15.2) / 6.8;
            let sd_bubble = (bx.hypot(by) - 1.0) * 7.2;
            let bubble_cov = (0.7 - sd_bubble).clamp(0.0, 1.0);

            // Small bottom-left chat bubble tail triangle.
            let tail = (7.6..=13.0).contains(&fx)
                && (18.2..=23.6).contains(&fy)
                && (fx - 7.6) <= (23.6 - fy) * 0.92;
            let tail_cov = if tail { 1.0 } else { 0.0 };
            let fg_cov = bubble_cov.max(tail_cov);
            if base_cov > 0.05 {
                blend(px, 255, 255, 255, fg_cov * base_cov);
            }

            // Three small accent dots inside the bubble.
            for dot_x in [11.6_f32, 15.5_f32, 19.4_f32] {
                let d = (fx - dot_x).hypot(fy - 15.2) - 1.45;
                let dot_cov = (0.6 - d).clamp(0.0, 1.0);
                if dot_cov > 0.0 && fg_cov > 0.5 {
                    blend(px, accent.0, accent.1, accent.2, dot_cov);
                }
            }

            // Unread badge dot at top-right with crisp white ring.
            if has_unread {
                let d_badge = (fx - 24.5).hypot(fy - 7.5);
                let ring_cov = (7.2 - d_badge).clamp(0.0, 1.0);
                let red_cov = (5.4 - d_badge).clamp(0.0, 1.0);
                blend(px, 255, 255, 255, ring_cov);
                blend(px, 239, 68, 68, red_cov);
            }
        }
    }

    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_rgba_has_expected_size_and_badge_diff() {
        let plain = render_tray_icon_rgba(false, (109, 74, 199));
        let badged = render_tray_icon_rgba(true, (109, 74, 199));
        assert_eq!(plain.len(), 32 * 32 * 4);
        assert_eq!(badged.len(), 32 * 32 * 4);
        assert_ne!(plain, badged);
        // Badge center (x=24, y=7) should be bright red.
        let idx = (7 * 32 + 24) * 4;
        assert!(badged[idx] > 200 && badged[idx + 1] < 90 && badged[idx + 2] < 90);
    }
}
