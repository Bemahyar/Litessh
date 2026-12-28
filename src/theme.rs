use crate::config::ThemeMode;
use egui::{Color32, FontData, FontDefinitions, FontFamily, IconData, Rounding, Stroke, Visuals};

#[derive(Clone, Copy)]
pub struct Palette {
    pub bg_chrome: Color32,
    pub bg_sidebar: Color32,
    pub bg_terminal: Color32,
    pub bg_surface: Color32,
    pub bg_surface_hover: Color32,
    pub bg_surface_active: Color32,
    pub bg_input: Color32,
    pub divider: Color32,
    pub border: Color32,
    pub border_hover: Color32,
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub text_muted: Color32,
    pub term_fg: Color32,
    pub cursor_bg: Color32,
    pub cursor_fg: Color32,
    pub selection_bg: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub accent_border: Color32,
    pub accent_text: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
    pub warn: Color32,
    pub err: Color32,
    pub err_soft: Color32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        match mode {
            ThemeMode::Black => Self {
                bg_chrome: Color32::from_rgb(11, 11, 14),
                bg_sidebar: Color32::from_rgb(15, 16, 20),
                bg_terminal: Color32::from_rgb(7, 7, 9),
                bg_surface: Color32::from_rgb(22, 23, 29),
                bg_surface_hover: Color32::from_rgb(30, 32, 40),
                bg_surface_active: Color32::from_rgb(37, 40, 52),
                bg_input: Color32::from_rgb(18, 19, 25),
                divider: Color32::from_rgb(31, 33, 43),
                border: Color32::from_rgb(38, 41, 54),
                border_hover: Color32::from_rgb(56, 61, 79),
                text_primary: Color32::from_rgb(236, 238, 242),
                text_secondary: Color32::from_rgb(142, 147, 164),
                text_muted: Color32::from_rgb(91, 96, 112),
                term_fg: Color32::from_rgb(230, 233, 240),
                cursor_bg: Color32::from_rgb(91, 141, 239),
                cursor_fg: Color32::from_rgb(255, 255, 255),
                selection_bg: Color32::from_rgb(35, 62, 112),
                accent: Color32::from_rgb(91, 141, 239),
                accent_soft: Color32::from_rgb(23, 32, 52),
                accent_border: Color32::from_rgb(52, 78, 128),
                accent_text: Color32::from_rgb(255, 255, 255),
                ok: Color32::from_rgb(52, 211, 153),
                ok_soft: Color32::from_rgb(17, 41, 35),
                warn: Color32::from_rgb(251, 191, 36),
                err: Color32::from_rgb(248, 113, 113),
                err_soft: Color32::from_rgb(46, 22, 26),
            },
            ThemeMode::Dark => Self {
                bg_chrome: Color32::from_rgb(20, 24, 33),
                bg_sidebar: Color32::from_rgb(24, 29, 39),
                bg_terminal: Color32::from_rgb(17, 21, 29),
                bg_surface: Color32::from_rgb(31, 38, 51),
                bg_surface_hover: Color32::from_rgb(39, 48, 64),
                bg_surface_active: Color32::from_rgb(47, 58, 77),
                bg_input: Color32::from_rgb(26, 32, 44),
                divider: Color32::from_rgb(36, 44, 59),
                border: Color32::from_rgb(44, 53, 71),
                border_hover: Color32::from_rgb(62, 74, 99),
                text_primary: Color32::from_rgb(229, 233, 240),
                text_secondary: Color32::from_rgb(148, 160, 184),
                text_muted: Color32::from_rgb(99, 111, 136),
                term_fg: Color32::from_rgb(226, 231, 240),
                cursor_bg: Color32::from_rgb(108, 160, 246),
                cursor_fg: Color32::from_rgb(255, 255, 255),
                selection_bg: Color32::from_rgb(44, 72, 118),
                accent: Color32::from_rgb(108, 160, 246),
                accent_soft: Color32::from_rgb(31, 45, 70),
                accent_border: Color32::from_rgb(64, 94, 146),
                accent_text: Color32::from_rgb(255, 255, 255),
                ok: Color32::from_rgb(74, 222, 128),
                ok_soft: Color32::from_rgb(24, 51, 41),
                warn: Color32::from_rgb(251, 191, 36),
                err: Color32::from_rgb(248, 113, 113),
                err_soft: Color32::from_rgb(56, 28, 34),
            },
            ThemeMode::Light => Self {
                bg_chrome: Color32::from_rgb(243, 244, 247),
                bg_sidebar: Color32::from_rgb(248, 249, 251),
                bg_terminal: Color32::from_rgb(255, 255, 255),
                bg_surface: Color32::from_rgb(255, 255, 255),
                bg_surface_hover: Color32::from_rgb(239, 242, 248),
                bg_surface_active: Color32::from_rgb(229, 234, 244),
                bg_input: Color32::from_rgb(255, 255, 255),
                divider: Color32::from_rgb(228, 231, 238),
                border: Color32::from_rgb(220, 224, 233),
                border_hover: Color32::from_rgb(196, 202, 216),
                text_primary: Color32::from_rgb(17, 24, 39),
                text_secondary: Color32::from_rgb(107, 114, 128),
                text_muted: Color32::from_rgb(156, 163, 175),
                term_fg: Color32::from_rgb(22, 26, 36),
                cursor_bg: Color32::from_rgb(37, 99, 235),
                cursor_fg: Color32::from_rgb(255, 255, 255),
                selection_bg: Color32::from_rgb(219, 234, 254),
                accent: Color32::from_rgb(37, 99, 235),
                accent_soft: Color32::from_rgb(235, 242, 255),
                accent_border: Color32::from_rgb(176, 204, 252),
                accent_text: Color32::from_rgb(255, 255, 255),
                ok: Color32::from_rgb(16, 185, 129),
                ok_soft: Color32::from_rgb(225, 248, 239),
                warn: Color32::from_rgb(217, 119, 6),
                err: Color32::from_rgb(220, 38, 38),
                err_soft: Color32::from_rgb(254, 232, 232),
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
                    [42u8, 46, 60, 255]
                } else {
                    [13u8, 14, 19, 255]
                };
                let d1 = seg_dist(fx, fy, 12.0, 16.0, 21.0, 24.0);
                let d2 = seg_dist(fx, fy, 21.0, 24.0, 12.0, 32.0);
                if d1.min(d2) <= 2.1 {
                    color = [91, 141, 239, 255];
                } else if (25..=36).contains(&x) && (29..=32).contains(&y) {
                    color = [236, 238, 242, 255];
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

    visuals.panel_fill = p.bg_chrome;
    visuals.window_fill = p.bg_sidebar;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_surface;
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_rounding = Rounding::same(12.0);
    visuals.menu_rounding = Rounding::same(9.0);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_shadow.color = if mode.is_dark() {
        Color32::from_black_alpha(140)
    } else {
        Color32::from_black_alpha(26)
    };
    visuals.popup_shadow.color = visuals.window_shadow.color;

    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, p.accent_text);

    visuals.widgets.noninteractive.rounding = Rounding::same(7.0);
    visuals.widgets.noninteractive.bg_fill = p.bg_surface;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.divider);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text_primary);

    visuals.widgets.inactive.rounding = Rounding::same(7.0);
    visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    visuals.widgets.inactive.bg_fill = p.bg_surface;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, p.text_primary);

    visuals.widgets.hovered.rounding = Rounding::same(7.0);
    visuals.widgets.hovered.weak_bg_fill = p.bg_surface_hover;
    visuals.widgets.hovered.bg_fill = p.bg_surface_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.border_hover);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, p.text_primary);

    visuals.widgets.active.rounding = Rounding::same(7.0);
    visuals.widgets.active.weak_bg_fill = p.bg_surface_active;
    visuals.widgets.active.bg_fill = p.bg_surface_active;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.accent_border);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.text_primary);

    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.item_spacing = egui::vec2(6.0, 6.0);
        style.spacing.text_edit_width = 230.0;
        style.interaction.tooltip_delay = 0.35;
    });
}
