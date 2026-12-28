use egui::{Color32, Rounding, Stroke, Visuals};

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
    pub text_primary: Color32,
    pub text_secondary: Color32,
    pub term_fg: Color32,
    pub cursor_bg: Color32,
    pub cursor_fg: Color32,
    pub selection_bg: Color32,
    pub accent: Color32,
    pub accent_text: Color32,
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
}

impl Palette {
    pub fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                bg_app: Color32::from_rgb(20, 20, 24),
                bg_sidebar: Color32::from_rgb(24, 24, 29),
                bg_card: Color32::from_rgb(33, 33, 40),
                bg_card_hover: Color32::from_rgb(43, 43, 52),
                bg_tab_active: Color32::from_rgb(40, 40, 49),
                bg_terminal: Color32::from_rgb(15, 15, 19),
                bg_input: Color32::from_rgb(28, 28, 34),
                bg_status: Color32::from_rgb(22, 22, 27),
                border: Color32::from_rgb(48, 48, 58),
                text_primary: Color32::from_rgb(238, 238, 244),
                text_secondary: Color32::from_rgb(146, 146, 160),
                term_fg: Color32::from_rgb(230, 232, 238),
                cursor_bg: Color32::from_rgb(10, 132, 255),
                cursor_fg: Color32::from_rgb(255, 255, 255),
                selection_bg: Color32::from_rgb(38, 79, 138),
                accent: Color32::from_rgb(10, 132, 255),
                accent_text: Color32::from_rgb(255, 255, 255),
                ok: Color32::from_rgb(48, 209, 88),
                warn: Color32::from_rgb(255, 214, 10),
                err: Color32::from_rgb(255, 69, 58),
            }
        } else {
            Self {
                bg_app: Color32::from_rgb(242, 242, 247),
                bg_sidebar: Color32::from_rgb(246, 246, 250),
                bg_card: Color32::from_rgb(255, 255, 255),
                bg_card_hover: Color32::from_rgb(234, 238, 248),
                bg_tab_active: Color32::from_rgb(255, 255, 255),
                bg_terminal: Color32::from_rgb(252, 252, 254),
                bg_input: Color32::from_rgb(255, 255, 255),
                bg_status: Color32::from_rgb(238, 238, 244),
                border: Color32::from_rgb(218, 218, 228),
                text_primary: Color32::from_rgb(28, 28, 34),
                text_secondary: Color32::from_rgb(112, 112, 126),
                term_fg: Color32::from_rgb(28, 28, 34),
                cursor_bg: Color32::from_rgb(0, 122, 255),
                cursor_fg: Color32::from_rgb(255, 255, 255),
                selection_bg: Color32::from_rgb(180, 213, 255),
                accent: Color32::from_rgb(0, 122, 255),
                accent_text: Color32::from_rgb(255, 255, 255),
                ok: Color32::from_rgb(40, 180, 80),
                warn: Color32::from_rgb(218, 152, 12),
                err: Color32::from_rgb(224, 58, 52),
            }
        }
    }
}

pub fn apply_theme(ctx: &egui::Context, dark: bool) {
    let p = Palette::for_mode(dark);
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };

    visuals.panel_fill = p.bg_app;
    visuals.window_fill = p.bg_sidebar;
    visuals.extreme_bg_color = p.bg_input;
    visuals.faint_bg_color = p.bg_card;
    visuals.override_text_color = Some(p.text_primary);
    visuals.window_rounding = Rounding::same(12.0);
    visuals.window_stroke = Stroke::new(1.0, p.border);
    visuals.window_shadow.color = if dark {
        Color32::from_black_alpha(110)
    } else {
        Color32::from_black_alpha(35)
    };

    visuals.selection.bg_fill = p.accent;
    visuals.selection.stroke = Stroke::new(1.0, p.accent_text);

    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);
    visuals.widgets.noninteractive.bg_fill = p.bg_card;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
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
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.text_edit_width = 220.0;
    });
}
