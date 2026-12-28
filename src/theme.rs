use crate::config::ThemeMode;
use egui::{Color32, FontData, FontDefinitions, FontFamily, IconData, Rounding, Stroke, Visuals};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg_app: Color32,
    pub bg_sidebar: Color32,
    pub bg_card: Color32,
    pub bg_card_hover: Color32,
    pub bg_tab_active: Color32,
    pub bg_terminal: Color32,
    pub bg_input: Color32,
    pub bg_status: Color32,
    pub border: Color32,
    pub border_subtle: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub term_fg: Color32,
    pub cursor_bg: Color32,
    pub cursor_fg: Color32,
    pub selection_bg: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_text: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
    pub warn: Color32,
    pub err: Color32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Black => Self {
                bg_app: Color32::from_rgb(5, 5, 7),
                bg_sidebar: Color32::from_rgb(9, 9, 12),
                bg_card: Color32::from_rgb(16, 16, 21),
                bg_card_hover: Color32::from_rgb(24, 24, 32),
                bg_tab_active: Color32::from_rgb(20, 20, 27),
                bg_terminal: Color32::from_rgb(0, 0, 0),
                bg_input: Color32::from_rgb(13, 13, 18),
                bg_status: Color32::from_rgb(6, 6, 9),
                border: Color32::from_rgb(36, 36, 46),
                border_subtle: Color32::from_rgb(23, 23, 30),
                text_primary: Color32::from_rgb(242, 244, 248),
                text_secondary: Color32::from_rgb(136, 140, 154),
                term_fg: Color32::from_rgb(235, 238, 245),
                cursor_bg: Color32::from_rgb(10, 132, 255),
                cursor_fg: Color32::from_rgb(255, 255, 255),
                selection_bg: Color32::from_rgb(28, 66, 128),
                accent: Color32::from_rgb(10, 132, 255),
                accent_soft: Color32::from_rgb(15, 32, 58),
                accent_text: Color32::from_rgb(255, 255, 255),
                ok: Color32::from_rgb(48, 209, 88),
                ok_soft: Color32::from_rgb(16, 42, 26),
                warn: Color32::from_rgb(255, 214, 10),
                err: Color32::from_rgb(255, 69, 58),
            },
            ThemeMode::Dark => Self {
                bg_app: Color32::from_rgb(20, 22, 28),
                bg_sidebar: Color32::from_rgb(24, 26, 34),
                bg_card: Color32::from_rgb(31, 34, 44),
                bg_card_hover: Color32::from_rgb(40, 44, 56),
                bg_tab_active: Color32::from_rgb(36, 40, 52),
                bg_terminal: Color32::from_rgb(14, 16, 21),
                bg_input: Color32::from_rgb(26, 29, 38),
                bg_status: Color32::from_rgb(18, 20, 26),
                border: Color32::from_rgb(50, 54, 68),
                border_subtle: Color32::from_rgb(38, 41, 53),
                text_primary: Color32::from_rgb(240, 243, 249),
                text_secondary: Color32::from_rgb(148, 156, 174),
                term_fg: Color32::from_rgb(232, 236, 244),
                cursor_bg: Color32::from_rgb(59, 130, 246),
                cursor_fg: Color32::from_rgb(255, 255, 255),
                selection_bg: Color32::from_rgb(37, 84, 156),
                accent: Color32::from_rgb(59, 130, 246),
                accent_soft: Color32::from_rgb(26, 46, 78),
                accent_text: Color32::from_rgb(255, 255, 255),
                ok: Color32::from_rgb(34, 197, 94),
                ok_soft: Color32::from_rgb(22, 52, 36),
                warn: Color32::from_rgb(245, 158, 11),
                err: Color32::from_rgb(239, 68, 68),
            },
            ThemeMode::Light => Self {
                bg_app: Color32::from_rgb(244, 245, 248),
                bg_sidebar: Color32::from_rgb(250, 250, 252),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_card_hover: Color32::from_rgb(240, 245, 255),
                bg_tab_active: Color32::from_rgb(255, 255, 255),
                bg_terminal: Color32::from_rgb(255, 255, 255),
                bg_input: Color32::from_rgb(255, 255, 255),
                bg_status: Color32::from_rgb(242, 244, 248),
                border: Color32::from_rgb(222, 226, 235),
                border_subtle: Color32::from_rgb(235, 238, 245),
                text_primary: Color32::from_rgb(20, 23, 31),
                text_secondary: Color32::from_rgb(106, 114, 130),
                term_fg: Color32::from_rgb(22, 26, 36),
                cursor_bg: Color32::from_rgb(0, 122, 255),
                cursor_fg: Color32::from_rgb(255, 255, 255),
                selection_bg: Color32::from_rgb(191, 219, 254),
                accent: Color32::from_rgb(0, 122, 255),
                accent_soft: Color32::from_rgb(224, 238, 255),
                accent_text: Color32::from_rgb(255, 255, 255),
                ok: Color32::from_rgb(22, 163, 74),
                ok_soft: Color32::from_rgb(220, 252, 231),
                warn: Color32::from_rgb(217, 119, 6),
                err: Color32::from_rgb(220, 38, 38),
            },
        }
    }
}

pub fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let ui_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ];
    for path in ui_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("sys_ui".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "sys_ui".to_owned());
            break;
        }
    }

    let mono_candidates = [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\CascadiaCode.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("sys_mono".to_owned(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .insert(0, "sys_mono".to_owned());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

pub fn build_window_icon() -> IconData {
    let size = 48u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);

    let seg_dist = |px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32| -> f32 {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let l2 = dx * dx + dy * dy;
        let t = (((px - x1) * dx + (py - y1) * dy) / l2).clamp(0.0, 1.0);
        let proj_x = x1 + t * dx;
        let proj_y = y1 + t * dy;
        ((px - proj_x).powi(2) + (py - proj_y).powi(2)).sqrt()
    };

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32;
            let fy = y as f32;
            let dx = ((fx - 23.5).abs() - 12.5).max(0.0);
            let dy = ((fy - 23.5).abs() - 12.5).max(0.0);
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 9.0 {
                let mut color = if dist > 7.8 {
                    [38u8, 38, 48, 255]
                } else {
                    [8u8, 8, 11, 255]
                };
                let d1 = seg_dist(fx, fy, 12.0, 16.0, 21.0, 24.0);
                let d2 = seg_dist(fx, fy, 21.0, 24.0, 12.0, 32.0);
                if d1.min(d2) <= 2.1 {
                    color = [10, 132, 255, 255];
                } else if (25..=36).contains(&x) && (29..=32).contains(&y) {
                    color = [242, 244, 248, 255];
                }
                rgba.extend_from_slice(&color);
            } else {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }

    IconData {
        rgba,
        width: size,
        height: size,
    }
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = Palette::for_mode(mode);
    let mut visuals = if mode.is_dark() {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.bg_app;
    visuals.window_fill = p.bg_sidebar;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_card;
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_rounding = Rounding::same(14.0);
    visuals.menu_rounding = Rounding::same(10.0);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_shadow.color = if mode.is_dark() {
        Color32::from_black_alpha(150)
    } else {
        Color32::from_black_alpha(28)
    };
    visuals.popup_shadow.color = visuals.window_shadow.color;

    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, p.accent_text);

    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);
    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);

    visuals.widgets.inactive.rounding = Rounding::same(8.0);
    visuals.widgets.inactive.weak_bg_fill = p.bg_card;
    visuals.widgets.inactive.bg_fill = p.bg_card;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);

    visuals.widgets.hovered.rounding = Rounding::same(8.0);
    visuals.widgets.hovered.weak_bg_fill = p.bg_card_hover;
    visuals.widgets.hovered.bg_fill = p.bg_card_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);

    visuals.widgets.active.rounding = Rounding::same(8.0);
    visuals.widgets.active.weak_bg_fill = p.accent;
    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.accent_text);

    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.button_padding = egui::vec2(10.0, 5.5);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.text_edit_width = 230.0;
        style.interaction.tooltip_delay = 0.35;
    });
}
