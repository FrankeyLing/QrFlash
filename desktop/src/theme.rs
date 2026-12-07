//! 视觉样式：与 Android 端同一套深色配色，二维码区域保持纯白高对比。

use egui::{Color32, FontFamily, FontId, TextStyle, Visuals};

pub const BG: Color32 = Color32::from_rgb(0x0E, 0x11, 0x16);
pub const PANEL: Color32 = Color32::from_rgb(0x13, 0x18, 0x1F);
pub const SURFACE: Color32 = Color32::from_rgb(0x17, 0x1C, 0x22);
pub const SURFACE_HI: Color32 = Color32::from_rgb(0x20, 0x28, 0x32);
pub const EXTREME_BG: Color32 = Color32::from_rgb(0x0A, 0x0D, 0x12);
pub const BORDER: Color32 = Color32::from_rgb(0x2C, 0x36, 0x41);
pub const TEXT: Color32 = Color32::from_rgb(0xE7, 0xE9, 0xEC);
pub const MUTED: Color32 = Color32::from_rgb(0xB9, 0xC0, 0xC8);
pub const FAINT: Color32 = Color32::from_rgb(0x7E, 0x89, 0x95);
pub const ACCENT: Color32 = Color32::from_rgb(0x4F, 0xC3, 0xF7);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x10, 0x3A, 0x4D);
pub const GREEN: Color32 = Color32::from_rgb(0x62, 0xC4, 0x6B);
pub const GREEN_DARK: Color32 = Color32::from_rgb(0x10, 0x2B, 0x18);
pub const ERROR: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x80);
pub const ERROR_DARK: Color32 = Color32::from_rgb(0x3A, 0x17, 0x15);
pub const WARN: Color32 = Color32::from_rgb(0xFF, 0xD5, 0x4F);

pub fn install(ctx: &egui::Context) {
    let mut visuals = Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.window_stroke = egui::Stroke::new(1.0, BORDER);
    visuals.extreme_bg_color = Color32::from_rgb(0x0A, 0x0D, 0x12);
    visuals.faint_bg_color = SURFACE;
    visuals.override_text_color = Some(TEXT);
    visuals.hyperlink_color = ACCENT;
    visuals.selection.bg_fill = ACCENT_DARK;
    visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, MUTED);
    visuals.widgets.inactive.bg_fill = SURFACE_HI;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_HI;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x2A, 0x34, 0x41);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x2A, 0x34, 0x41);
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.active.bg_fill = Color32::from_rgb(0x31, 0x40, 0x4F);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(0x31, 0x40, 0x4F);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, Color32::WHITE);
    visuals.widgets.open.bg_fill = SURFACE_HI;
    visuals.widgets.open.weak_bg_fill = SURFACE_HI;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0, BORDER);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, TEXT);
    visuals.window_corner_radius = 14.into();
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, visuals);

    ctx.style_mut_of(egui::Theme::Dark, |style| {
    style.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(14.5, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(10.0, 10.0);
    style.spacing.button_padding = egui::vec2(14.0, 8.0);
    style.spacing.window_margin = egui::Margin::same(18);
    });
}

/// 简单可辨识的窗口图标：白底、三个定位角，像二维码的定位图案。
pub fn icon() -> egui::IconData {
    let size = 64u32;
    let mut rgba = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            let rounded = {
                let r = 14.0f32;
                let cx = (x as f32 - 31.5).abs();
                let cy = (y as f32 - 31.5).abs();
                let d = (cx - (31.5 - r)).max(0.0).hypot((cy - (31.5 - r)).max(0.0));
                d <= r
            };
            if rounded {
                rgba[i] = 0xF2;
                rgba[i + 1] = 0xF6;
                rgba[i + 2] = 0xFA;
                rgba[i + 3] = 255;
            }
        }
    }
    let dark = [0x0E, 0x1B, 0x26, 255];
    let light = [0xF2, 0xF6, 0xFA, 255];
    let mut fill = |x0: u32, y0: u32, side: u32, color: [u8; 4]| {
        for y in y0..y0 + side {
            for x in x0..x0 + side {
                let i = ((y * size + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&color);
            }
        }
    };
    // 三个定位角：黑框 + 白环 + 黑心，16px 下也能看出是二维码。
    for (x, y) in [(10, 10), (38, 10), (10, 38)] {
        fill(x, y, 16, dark);
        fill(x + 4, y + 4, 8, light);
        fill(x + 6, y + 6, 4, dark);
    }
    fill(40, 40, 8, dark);
    egui::IconData {
        rgba,
        width: size,
        height: size,
    }
}