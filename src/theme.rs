use crate::config::ThemeMode;
use egui::{
    pos2, Color32, FontData, FontDefinitions, FontFamily, IconData, Margin, Pos2, Rect, Rounding,
    Shape, Stroke, Visuals,
};

const SQUIRCLE_SCALE: f32 = 1.8408964;

pub fn squircle_points(rect: Rect, radius: f32) -> Vec<Pos2> {
    let rr = (radius * SQUIRCLE_SCALE)
        .min(rect.width() * 0.5)
        .min(rect.height() * 0.5);
    if rr <= 0.5 {
        return vec![
            rect.left_top(),
            rect.right_top(),
            rect.right_bottom(),
            rect.left_bottom(),
        ];
    }
    let steps: usize = 7;
    let mut pts = Vec::with_capacity((steps + 1) * 4);
    let (x0, y0, x1, y1) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    for corner in 0..4 {
        for i in 0..=steps {
            let t = (i as f32 / steps as f32) * std::f32::consts::FRAC_PI_2;
            let u = t.cos().max(0.0).sqrt();
            let v = t.sin().max(0.0).sqrt();
            let pt = match corner {
                0 => pos2(x1 - rr + rr * v, y0 + rr - rr * u),
                1 => pos2(x1 - rr + rr * u, y1 - rr + rr * v),
                2 => pos2(x0 + rr - rr * v, y1 - rr + rr * u),
                _ => pos2(x0 + rr - rr * u, y0 + rr - rr * v),
            };
            pts.push(pt);
        }
    }
    pts
}

pub fn squircle_shape(rect: Rect, radius: f32, fill: Color32, stroke: Stroke) -> Shape {
    Shape::convex_polygon(squircle_points(rect, radius), fill, stroke)
}

pub fn draw_squircle(
    painter: &egui::Painter,
    rect: Rect,
    radius: f32,
    fill: Color32,
    stroke: Stroke,
) {
    painter.add(squircle_shape(rect, radius, fill, stroke));
}

pub fn squircle_card<R>(
    ui: &mut egui::Ui,
    radius: f32,
    fill: Color32,
    stroke: Stroke,
    margin: Margin,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let bg_idx = ui.painter().add(Shape::Noop);
    let inner = egui::Frame::none().inner_margin(margin).show(ui, add_contents);
    ui.painter()
        .set(bg_idx, squircle_shape(inner.response.rect, radius, fill, stroke));
    inner
}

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
    pub purple: Color32,
    pub cyan: Color32,
}

impl Palette {
    pub fn for_mode(mode: ThemeMode) -> Self {
        let rgb = Color32::from_rgb;
        match mode {
            ThemeMode::Black => Self {
                bg_chrome: rgb(8, 9, 12), bg_sidebar: rgb(14, 15, 19), bg_terminal: rgb(10, 11, 14),
                bg_surface: rgb(21, 22, 28), bg_surface_hover: rgb(29, 31, 39), bg_surface_active: rgb(35, 38, 50),
                bg_input: rgb(17, 18, 24), divider: rgb(30, 32, 42), border: rgb(36, 39, 51), border_hover: rgb(56, 61, 79),
                text_primary: rgb(236, 238, 242), text_secondary: rgb(142, 147, 164), text_muted: rgb(91, 96, 112),
                term_fg: rgb(230, 233, 240), cursor_bg: rgb(91, 141, 239), cursor_fg: Color32::WHITE,
                selection_bg: rgb(35, 62, 112), accent: rgb(91, 141, 239), accent_soft: rgb(23, 32, 52),
                accent_border: rgb(52, 78, 128), accent_text: Color32::WHITE, ok: rgb(52, 211, 153),
                ok_soft: rgb(17, 41, 35), warn: rgb(251, 191, 36), err: rgb(248, 113, 113),
                err_soft: rgb(46, 22, 26), purple: rgb(167, 139, 250), cyan: rgb(56, 189, 248),
            },
            ThemeMode::Dark => Self {
                bg_chrome: rgb(16, 20, 28), bg_sidebar: rgb(23, 28, 38), bg_terminal: rgb(19, 23, 32),
                bg_surface: rgb(31, 38, 51), bg_surface_hover: rgb(39, 48, 64), bg_surface_active: rgb(47, 58, 77),
                bg_input: rgb(26, 32, 44), divider: rgb(36, 44, 59), border: rgb(44, 53, 71), border_hover: rgb(62, 74, 99),
                text_primary: rgb(229, 233, 240), text_secondary: rgb(148, 160, 184), text_muted: rgb(99, 111, 136),
                term_fg: rgb(226, 231, 240), cursor_bg: rgb(108, 160, 246), cursor_fg: Color32::WHITE,
                selection_bg: rgb(44, 72, 118), accent: rgb(108, 160, 246), accent_soft: rgb(31, 45, 70),
                accent_border: rgb(64, 94, 146), accent_text: Color32::WHITE, ok: rgb(74, 222, 128),
                ok_soft: rgb(24, 51, 41), warn: rgb(251, 191, 36), err: rgb(248, 113, 113),
                err_soft: rgb(56, 28, 34), purple: rgb(192, 132, 252), cyan: rgb(56, 189, 248),
            },
            ThemeMode::Light => Self {
                bg_chrome: rgb(238, 240, 245), bg_sidebar: rgb(249, 250, 252), bg_terminal: Color32::WHITE,
                bg_surface: Color32::WHITE, bg_surface_hover: rgb(239, 242, 248), bg_surface_active: rgb(229, 234, 244),
                bg_input: Color32::WHITE, divider: rgb(224, 228, 236), border: rgb(216, 221, 231), border_hover: rgb(192, 199, 214),
                text_primary: rgb(17, 24, 39), text_secondary: rgb(107, 114, 128), text_muted: rgb(156, 163, 175),
                term_fg: rgb(22, 26, 36), cursor_bg: rgb(37, 99, 235), cursor_fg: Color32::WHITE,
                selection_bg: rgb(219, 234, 254), accent: rgb(37, 99, 235), accent_soft: rgb(235, 242, 255),
                accent_border: rgb(176, 204, 252), accent_text: Color32::WHITE, ok: rgb(16, 185, 129),
                ok_soft: rgb(225, 248, 239), warn: rgb(217, 119, 6), err: rgb(220, 38, 38),
                err_soft: rgb(254, 232, 232), purple: rgb(124, 58, 237), cyan: rgb(2, 132, 199),
            },
        }
    }
}

pub fn load_system_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    for path in [r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("sys_ui".to_owned(), FontData::from_owned(bytes));
            fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "sys_ui".to_owned());
            break;
        }
    }
    for path in [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\CascadiaCode.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("sys_mono".to_owned(), FontData::from_owned(bytes));
            fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "sys_mono".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);
}

pub fn build_window_icon() -> IconData {
    let size = 48u32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    let seg_dist = |px: f32, py: f32, x1: f32, y1: f32, x2: f32, y2: f32| -> f32 {
        let (dx, dy) = (x2 - x1, y2 - y1);
        let t = (((px - x1) * dx + (py - y1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        ((px - (x1 + t * dx)).powi(2) + (py - (y1 + t * dy)).powi(2)).sqrt()
    };
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32, y as f32);
            let nx = ((fx - 23.5) / 21.5).abs();
            let ny = ((fy - 23.5) / 21.5).abs();
            let d4 = (nx.powi(4) + ny.powi(4)).powf(0.25);
            if d4 <= 1.0 {
                let mut color = if d4 > 0.94 { [42u8, 46, 60, 255] } else { [13u8, 14, 19, 255] };
                if seg_dist(fx, fy, 12.0, 16.0, 21.0, 24.0).min(seg_dist(fx, fy, 21.0, 24.0, 12.0, 32.0)) <= 2.1 {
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
    IconData { rgba, width: size, height: size }
}

pub fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
    let p = Palette::for_mode(mode);
    let mut visuals = if mode.is_dark() { Visuals::dark() } else { Visuals::light() };
    visuals.panel_fill = p.bg_chrome;
    visuals.window_fill = p.bg_sidebar;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_surface;
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_rounding = Rounding::same(16.0);
    visuals.menu_rounding = Rounding::same(11.0);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_shadow.color = if mode.is_dark() { Color32::from_black_alpha(150) } else { Color32::from_black_alpha(26) };
    visuals.popup_shadow.color = visuals.window_shadow.color;
    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, p.accent_text);

    for (w, weak, fill, stroke) in [
        (&mut visuals.widgets.noninteractive, p.bg_surface, p.bg_surface, p.divider),
        (&mut visuals.widgets.inactive, Color32::TRANSPARENT, p.bg_surface, p.border),
        (&mut visuals.widgets.hovered, p.bg_surface_hover, p.bg_surface_hover, p.border_hover),
        (&mut visuals.widgets.active, p.bg_surface_active, p.bg_surface_active, p.accent_border),
    ] {
        w.rounding = Rounding::same(9.0);
        w.weak_bg_fill = weak;
        w.bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.fg_stroke = Stroke::new(1.0, p.text_primary);
    }

    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.item_spacing = egui::vec2(6.0, 6.0);
        s.spacing.text_edit_width = 230.0;
        s.interaction.tooltip_delay = 0.35;
    });
}
