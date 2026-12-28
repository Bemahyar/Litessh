use crate::config::{AppConfig, AuthMethod, ServerProfile, Snippet};
use crate::i18n::TextConfig;
use crate::ssh::{SessionStatus, TerminalSession};
use crate::terminal::{
    build_layout_job, collect_input_bytes, extract_selected_text, CellPos, Selection,
};
use crate::theme::{apply_theme, Palette};
use egui::{Color32, FontId, Frame, Key, Margin, PointerButton, RichText, Rounding, Stroke, Vec2};
use tokio::runtime::Handle;
use uuid::Uuid;

struct ServerForm {
    editing_id: Option<String>,
    name: String,
    host: String,
    port: String,
    username: String,
    use_key: bool,
    password: String,
    key_path: String,
    passphrase: String,
}

impl Default for ServerForm {
    fn default() -> Self {
        Self {
            editing_id: None,
            name: String::new(),
            host: String::new(),
            port: "22".to_string(),
            username: "root".to_string(),
            use_key: false,
            password: String::new(),
            key_path: String::new(),
            passphrase: String::new(),
        }
    }
}

enum UiAction {
    Connect(usize),
    EditServer(usize),
    DeleteServer(usize),
    SelectTab(usize),
    CloseTab(usize),
    ReconnectTab(usize),
    RunCommand(String),
    DeleteSnippet(String),
    CopySelection(usize),
    PasteClipboard(usize),
    ClearTerminal(usize),
}

pub struct LiteSshApp {
    rt: Handle,
    text: TextConfig,
    config: AppConfig,
    sessions: Vec<TerminalSession>,
    active_tab: Option<usize>,
    show_sidebar: bool,
    show_modal: bool,
    show_palette: bool,
    palette_just_opened: bool,
    palette_query: String,
    new_snippet_name: String,
    new_snippet_cmd: String,
    server_search: String,
    hovered_server: Option<usize>,
    form: ServerForm,
}

impl LiteSshApp {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: Handle, text: TextConfig) -> Self {
        let config = AppConfig::load();
        apply_theme(&cc.egui_ctx, config.dark_mode);

        Self {
            rt,
            text,
            config,
            sessions: Vec::new(),
            active_tab: None,
            show_sidebar: true,
            show_modal: false,
            show_palette: false,
            palette_just_opened: false,
            palette_query: String::new(),
            new_snippet_name: String::new(),
            new_snippet_cmd: String::new(),
            server_search: String::new(),
            hovered_server: None,
            form: ServerForm::default(),
        }
    }

    fn open_new_modal(&mut self) {
        self.form = ServerForm::default();
        self.show_modal = true;
        self.show_palette = false;
    }

    fn open_edit_modal(&mut self, idx: usize) {
        if let Some(srv) = self.config.servers.get(idx) {
            let secret = AppConfig::load_secret(&srv.id);
            let (use_key, key_path, password, passphrase) = match &srv.auth {
                AuthMethod::Password => (false, String::new(), secret, String::new()),
                AuthMethod::KeyFile { path } => (true, path.clone(), String::new(), secret),
            };
            self.form = ServerForm {
                editing_id: Some(srv.id.clone()),
                name: srv.name.clone(),
                host: srv.host.clone(),
                port: srv.port.to_string(),
                username: srv.username.clone(),
                use_key,
                password,
                key_path,
                passphrase,
            };
            self.show_modal = true;
            self.show_palette = false;
        }
    }

    fn toggle_palette(&mut self) {
        self.show_palette = !self.show_palette;
        if self.show_palette {
            self.palette_query.clear();
            self.palette_just_opened = true;
        }
    }

    fn save_form(&mut self) {
        let host = self.form.host.trim().to_string();
        let username = self.form.username.trim().to_string();
        if host.is_empty() || username.is_empty() {
            return;
        }

        let name = if self.form.name.trim().is_empty() {
            host.clone()
        } else {
            self.form.name.trim().to_string()
        };
        let port = self.form.port.trim().parse::<u16>().unwrap_or(22);

        let (auth, secret) = if self.form.use_key {
            (
                AuthMethod::KeyFile {
                    path: self.form.key_path.trim().to_string(),
                },
                self.form.passphrase.clone(),
            )
        } else {
            (AuthMethod::Password, self.form.password.clone())
        };

        let id = self
            .form
            .editing_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let profile = ServerProfile {
            id: id.clone(),
            name,
            host,
            port,
            username,
            auth,
        };

        AppConfig::save_secret(&id, &secret);

        if let Some(pos) = self.config.servers.iter().position(|s| s.id == id) {
            self.config.servers[pos] = profile;
        } else {
            self.config.servers.push(profile);
        }

        self.config.save();
        self.show_modal = false;
    }

    fn add_snippet(&mut self) {
        let cmd = self.new_snippet_cmd.trim().to_string();
        if cmd.is_empty() {
            return;
        }
        let name = if self.new_snippet_name.trim().is_empty() {
            cmd.clone()
        } else {
            self.new_snippet_name.trim().to_string()
        };
        self.config.snippets.push(Snippet {
            id: Uuid::new_v4().to_string(),
            name,
            command: cmd,
        });
        self.config.save();
        self.new_snippet_name.clear();
        self.new_snippet_cmd.clear();
    }

    fn adjust_font(&mut self, delta: f32) {
        self.config.font_size = (self.config.font_size + delta).clamp(11.0, 22.0);
        self.config.save();
    }

    fn handle_action(&mut self, ctx: &egui::Context, action: UiAction) {
        match action {
            UiAction::Connect(idx) => {
                if let Some(profile) = self.config.servers.get(idx).cloned() {
                    let secret = AppConfig::load_secret(&profile.id);
                    let session =
                        TerminalSession::connect(&self.rt, ctx.clone(), profile, secret, 32, 100);
                    self.sessions.push(session);
                    self.active_tab = Some(self.sessions.len() - 1);
                }
            }
            UiAction::EditServer(idx) => {
                self.open_edit_modal(idx);
            }
            UiAction::DeleteServer(idx) => {
                if idx < self.config.servers.len() {
                    let removed = self.config.servers.remove(idx);
                    AppConfig::delete_secret(&removed.id);
                    self.config.save();
                }
            }
            UiAction::SelectTab(idx) => {
                if idx < self.sessions.len() {
                    self.active_tab = Some(idx);
                }
            }
            UiAction::CloseTab(idx) => {
                if idx < self.sessions.len() {
                    let session = self.sessions.remove(idx);
                    session.disconnect();
                    if self.sessions.is_empty() {
                        self.active_tab = None;
                    } else if let Some(active) = self.active_tab {
                        if active >= self.sessions.len() {
                            self.active_tab = Some(self.sessions.len() - 1);
                        }
                    }
                }
            }
            UiAction::ReconnectTab(idx) => {
                if let Some(session) = self.sessions.get_mut(idx) {
                    let secret = AppConfig::load_secret(&session.profile.id);
                    session.reconnect(&self.rt, ctx.clone(), secret);
                }
            }
            UiAction::RunCommand(cmd) => {
                if let Some(active_idx) = self.active_tab {
                    if let Some(session) = self.sessions.get_mut(active_idx) {
                        if session.scrollback != 0 {
                            session.scrollback = 0;
                            if let Ok(mut p) = session.parser.lock() {
                                p.set_scrollback(0);
                            }
                        }
                        let mut bytes = cmd.into_bytes();
                        bytes.push(b'\r');
                        session.send_input(bytes);
                    }
                }
                self.show_palette = false;
            }
            UiAction::DeleteSnippet(id) => {
                self.config.snippets.retain(|s| s.id != id);
                self.config.save();
            }
            UiAction::CopySelection(idx) => {
                if let Some(session) = self.sessions.get_mut(idx) {
                    if let Some(sel) = session.selection.take() {
                        if let Ok(p) = session.parser.lock() {
                            let selected = extract_selected_text(p.screen(), sel);
                            if !selected.is_empty() {
                                ctx.copy_text(selected);
                            }
                        }
                    }
                }
            }
            UiAction::PasteClipboard(idx) => {
                if let Some(session) = self.sessions.get_mut(idx) {
                    if let Ok(mut clipboard) = arboard::Clipboard::new() {
                        if let Ok(text) = clipboard.get_text() {
                            if !text.is_empty() {
                                session.selection = None;
                                if session.scrollback != 0 {
                                    session.scrollback = 0;
                                    if let Ok(mut parser) = session.parser.lock() {
                                        parser.set_scrollback(0);
                                    }
                                }
                                let normalized = text.replace("\r\n", "\r").replace('\n', "\r");
                                session.send_input(normalized.into_bytes());
                            }
                        }
                    }
                }
            }
            UiAction::ClearTerminal(idx) => {
                if let Some(session) = self.sessions.get(idx) {
                    session.send_input(vec![0x0c]);
                }
            }
        }
    }
}

impl eframe::App for LiteSshApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let p = Palette::for_mode(self.config.dark_mode);
        let mut pending_action: Option<UiAction> = None;

        let (toggle_palette, toggle_sidebar, zoom_in, zoom_out, zoom_reset, esc_pressed) =
            ctx.input(|i| {
                let ctrl = i.modifiers.ctrl;
                (
                    ctrl && i.key_pressed(Key::K),
                    ctrl && i.key_pressed(Key::B),
                    ctrl && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)),
                    ctrl && i.key_pressed(Key::Minus),
                    ctrl && i.key_pressed(Key::Num0),
                    i.key_pressed(Key::Escape),
                )
            });

        if toggle_palette && !self.show_modal {
            self.toggle_palette();
        }
        if toggle_sidebar && !self.show_modal && !self.show_palette {
            self.show_sidebar = !self.show_sidebar;
        }
        if zoom_in {
            self.adjust_font(1.0);
        }
        if zoom_out {
            self.adjust_font(-1.0);
        }
        if zoom_reset {
            self.config.font_size = 14.0;
            self.config.save();
        }
        if esc_pressed && self.show_palette {
            self.show_palette = false;
        }

        egui::TopBottomPanel::top("top_bar")
            .frame(
                Frame::none()
                    .fill(p.bg_app)
                    .inner_margin(Margin::symmetric(12.0, 8.0)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(RichText::new(&self.text.btn_sidebar).size(12.5))
                                .fill(if self.show_sidebar {
                                    p.bg_tab_active
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::new(1.0, p.border))
                                .rounding(Rounding::same(8.0)),
                        )
                        .clicked()
                    {
                        self.show_sidebar = !self.show_sidebar;
                    }

                    ui.add_space(4.0);

                    egui::ScrollArea::horizontal()
                        .id_salt("tabs_scroll")
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for (idx, session) in self.sessions.iter().enumerate() {
                                    let is_active = self.active_tab == Some(idx);
                                    let status_color = match session.status() {
                                        SessionStatus::Connected => p.ok,
                                        SessionStatus::Connecting => p.warn,
                                        SessionStatus::Disconnected(_) => p.err,
                                    };

                                    let tab_bg = if is_active {
                                        p.bg_tab_active
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    let tab_stroke = if is_active {
                                        Stroke::new(1.0, p.border)
                                    } else {
                                        Stroke::NONE
                                    };

                                    Frame::none()
                                        .fill(tab_bg)
                                        .stroke(tab_stroke)
                                        .rounding(Rounding::same(8.0))
                                        .inner_margin(Margin::symmetric(10.0, 4.0))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let (dot_rect, _) = ui.allocate_exact_size(
                                                    Vec2::splat(8.0),
                                                    egui::Sense::hover(),
                                                );
                                                ui.painter().circle_filled(
                                                    dot_rect.center(),
                                                    3.5,
                                                    status_color,
                                                );

                                                let title_color = if is_active {
                                                    p.text_primary
                                                } else {
                                                    p.text_secondary
                                                };
                                                let tab_resp = ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&session.profile.name)
                                                            .color(title_color)
                                                            .size(12.5),
                                                    )
                                                    .sense(egui::Sense::click()),
                                                );
                                                if tab_resp.clicked() {
                                                    pending_action = Some(UiAction::SelectTab(idx));
                                                }
                                                tab_resp.context_menu(|ui| {
                                                    if ui.button(&self.text.btn_clear).clicked() {
                                                        pending_action =
                                                            Some(UiAction::ClearTerminal(idx));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button(&self.text.btn_reconnect).clicked()
                                                    {
                                                        pending_action =
                                                            Some(UiAction::ReconnectTab(idx));
                                                        ui.close_menu();
                                                    }
                                                });

                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("x")
                                                                .color(p.text_secondary)
                                                                .size(11.0),
                                                        )
                                                        .frame(false),
                                                    )
                                                    .clicked()
                                                {
                                                    pending_action = Some(UiAction::CloseTab(idx));
                                                }
                                            });
                                        });
                                }
                            });
                        });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let theme_label = if self.config.dark_mode {
                            &self.text.btn_theme_light
                        } else {
                            &self.text.btn_theme_dark
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(theme_label).size(12.0))
                                    .fill(p.bg_card)
                                    .stroke(Stroke::new(1.0, p.border))
                                    .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            self.config.dark_mode = !self.config.dark_mode;
                            apply_theme(ctx, self.config.dark_mode);
                            self.config.save();
                        }

                        if ui
                            .add(
                                egui::Button::new(RichText::new("A+").size(12.0))
                                    .fill(p.bg_card)
                                    .stroke(Stroke::new(1.0, p.border))
                                    .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            self.adjust_font(1.0);
                        }

                        if ui
                            .add(
                                egui::Button::new(RichText::new("A-").size(12.0))
                                    .fill(p.bg_card)
                                    .stroke(Stroke::new(1.0, p.border))
                                    .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            self.adjust_font(-1.0);
                        }

                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(&self.text.btn_commands).size(12.0),
                                )
                                .fill(if self.show_palette {
                                    p.accent
                                } else {
                                    p.bg_card
                                })
                                .stroke(Stroke::new(1.0, p.border))
                                .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            self.toggle_palette();
                        }
                    });
                });

                ui.painter().hline(
                    rect.x_range(),
                    rect.bottom() + 8.0,
                    Stroke::new(1.0, p.border),
                );
            });

        egui::TopBottomPanel::bottom("status_bar")
            .frame(
                Frame::none()
                    .fill(p.bg_status)
                    .inner_margin(Margin::symmetric(12.0, 5.0)),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                ui.painter().hline(
                    rect.x_range(),
                    rect.top() - 5.0,
                    Stroke::new(1.0, p.border),
                );

                ui.horizontal(|ui| {
                    if let Some(active_idx) = self.active_tab {
                        if let Some(session) = self.sessions.get(active_idx) {
                            let (status_color, status_text) = match session.status() {
                                SessionStatus::Connected => {
                                    (p.ok, self.text.status_connected.clone())
                                }
                                SessionStatus::Connecting => {
                                    (p.warn, self.text.status_connecting.clone())
                                }
                                SessionStatus::Disconnected(_) => {
                                    (p.err, self.text.status_disconnected.clone())
                                }
                            };

                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                            ui.painter()
                                .circle_filled(dot_rect.center(), 3.5, status_color);

                            ui.label(
                                RichText::new(format!(
                                    "{}  |  {}@{}:{}",
                                    status_text,
                                    session.profile.username,
                                    session.profile.host,
                                    session.profile.port
                                ))
                                .color(p.text_secondary)
                                .size(11.5),
                            );

                            if session.selection.is_some() {
                                ui.separator();
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(&self.text.btn_copy)
                                                .color(p.accent_text)
                                                .size(11.0),
                                        )
                                        .fill(p.accent)
                                        .stroke(Stroke::NONE)
                                        .rounding(Rounding::same(5.0)),
                                    )
                                    .clicked()
                                {
                                    pending_action = Some(UiAction::CopySelection(active_idx));
                                }
                            }

                            if session.scrollback > 0 {
                                ui.separator();
                                ui.label(
                                    RichText::new(format!("Scroll +{}", session.scrollback))
                                        .color(p.accent)
                                        .size(11.5),
                                );
                            }

                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}x{}  |  {}pt",
                                            session.last_size.1,
                                            session.last_size.0,
                                            self.config.font_size as u16
                                        ))
                                        .color(p.text_secondary)
                                        .size(11.5),
                                    );
                                },
                            );
                        }
                    } else {
                        ui.label(
                            RichText::new(&self.text.hint_shortcuts)
                                .color(p.text_secondary)
                                .size(11.5),
                        );
                    }
                });
            });

        if self.show_sidebar {
            egui::SidePanel::left("sidebar")
                .default_width(244.0)
                .min_width(200.0)
                .max_width(340.0)
                .resizable(true)
                .frame(
                    Frame::none()
                        .fill(p.bg_sidebar)
                        .inner_margin(Margin::same(12.0)),
                )
                .show(ctx, |ui| {
                    let rect = ui.max_rect();
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&self.text.servers)
                                .color(p.text_primary)
                                .strong()
                                .size(14.5),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("+")
                                            .color(p.accent_text)
                                            .strong()
                                            .size(14.0),
                                    )
                                    .fill(p.accent)
                                    .stroke(Stroke::NONE)
                                    .rounding(Rounding::same(8.0)),
                                )
                                .clicked()
                            {
                                self.open_new_modal();
                            }
                        });
                    });

                    ui.add_space(8.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.server_search)
                            .hint_text(&self.text.search_servers)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(10.0);

                    let query = self.server_search.trim().to_lowercase();
                    let mut next_hover: Option<usize> = None;

                    if self.config.servers.is_empty() {
                        ui.label(
                            RichText::new(&self.text.no_servers)
                                .color(p.text_secondary)
                                .size(12.5),
                        );
                    } else {
                        let mut shown = 0usize;
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for (idx, srv) in self.config.servers.iter().enumerate() {
                                if !query.is_empty() {
                                    let hay = format!("{} {} {}", srv.name, srv.host, srv.username)
                                        .to_lowercase();
                                    if !hay.contains(&query) {
                                        continue;
                                    }
                                }
                                shown += 1;

                                let is_hovered = self.hovered_server == Some(idx);
                                let card_bg = if is_hovered { p.bg_card_hover } else { p.bg_card };
                                let card_border = if is_hovered { p.accent } else { p.border };

                                let is_connected = self.sessions.iter().any(|s| {
                                    s.profile.id == srv.id
                                        && s.status() == SessionStatus::Connected
                                });

                                Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0, card_border))
                                    .rounding(Rounding::same(10.0))
                                    .inner_margin(Margin::symmetric(10.0, 9.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let resp = ui
                                            .vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    if is_connected {
                                                        let (d, _) = ui.allocate_exact_size(
                                                            Vec2::splat(7.0),
                                                            egui::Sense::hover(),
                                                        );
                                                        ui.painter().circle_filled(
                                                            d.center(),
                                                            3.2,
                                                            p.ok,
                                                        );
                                                    }
                                                    ui.label(
                                                        RichText::new(&srv.name)
                                                            .color(p.text_primary)
                                                            .strong()
                                                            .size(13.5),
                                                    );
                                                });
                                                ui.add_space(2.0);
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{}@{}:{}",
                                                        srv.username, srv.host, srv.port
                                                    ))
                                                    .color(p.text_secondary)
                                                    .size(11.5),
                                                );
                                            })
                                            .response
                                            .interact(egui::Sense::click());

                                        if resp.hovered() {
                                            next_hover = Some(idx);
                                        }
                                        if resp.clicked() {
                                            pending_action = Some(UiAction::Connect(idx));
                                        }

                                        resp.context_menu(|ui| {
                                            if ui.button(&self.text.edit_server).clicked() {
                                                pending_action = Some(UiAction::EditServer(idx));
                                                ui.close_menu();
                                            }
                                            if ui.button(&self.text.btn_delete).clicked() {
                                                pending_action = Some(UiAction::DeleteServer(idx));
                                                ui.close_menu();
                                            }
                                        });
                                    });

                                ui.add_space(6.0);
                            }
                        });

                        if shown == 0 {
                            ui.label(
                                RichText::new(&self.text.no_matches)
                                    .color(p.text_secondary)
                                    .size(12.5),
                            );
                        }
                    }

                    self.hovered_server = next_hover;
                    ui.painter().vline(
                        rect.right() + 12.0,
                        rect.y_range(),
                        Stroke::new(1.0, p.border),
                    );
                });
        }

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(p.bg_terminal)
                    .inner_margin(Margin::same(12.0)),
            )
            .show(ctx, |ui| {
                let Some(active_idx) = self.active_tab else {
                    ui.centered_and_justified(|ui| {
                        ui.vertical_centered(|ui| {
                            ui.add_space(ui.available_height() * 0.34);
                            ui.label(
                                RichText::new(&self.text.empty_title)
                                    .color(p.text_primary)
                                    .strong()
                                    .size(18.0),
                            );
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(&self.text.empty_subtitle)
                                    .color(p.text_secondary)
                                    .size(13.0),
                            );
                        });
                    });
                    return;
                };

                let Some(session) = self.sessions.get_mut(active_idx) else {
                    return;
                };

                let status = session.status();
                let mut banner_height = 0.0;
                if let SessionStatus::Disconnected(reason) = &status {
                    banner_height = 36.0;
                    Frame::none()
                        .fill(p.bg_card)
                        .stroke(Stroke::new(1.0, p.err))
                        .rounding(Rounding::same(8.0))
                        .inner_margin(Margin::symmetric(10.0, 6.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        self.text.status_disconnected, reason
                                    ))
                                    .color(p.err)
                                    .size(12.5),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(&self.text.btn_reconnect)
                                                        .color(p.accent_text)
                                                        .size(12.0),
                                                )
                                                .fill(p.accent)
                                                .stroke(Stroke::NONE)
                                                .rounding(Rounding::same(6.0)),
                                            )
                                            .clicked()
                                        {
                                            pending_action =
                                                Some(UiAction::ReconnectTab(active_idx));
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(6.0);
                } else if status == SessionStatus::Connecting {
                    banner_height = 24.0;
                    ui.label(
                        RichText::new(&self.text.status_connecting)
                            .color(p.warn)
                            .size(12.5),
                    );
                }

                let font_id = FontId::monospace(self.config.font_size);
                let char_w = ui.fonts(|f| f.glyph_width(&font_id, 'M')).max(6.0);
                let row_h = ui.fonts(|f| f.row_height(&font_id)).max(12.0);
                let avail = ui.available_size();

                let cols = ((avail.x / char_w).floor() as u16).max(20);
                let rows =
                    (((avail.y - banner_height).max(row_h) / row_h).floor() as u16).max(5);
                session.resize(rows, cols);

                if !self.show_modal && !self.show_palette && !ctx.wants_keyboard_input() {
                    let input = collect_input_bytes(ctx);
                    if input.copy_requested {
                        pending_action = Some(UiAction::CopySelection(active_idx));
                    }
                    if !input.bytes.is_empty() {
                        session.selection = None;
                        if session.scrollback != 0 {
                            session.scrollback = 0;
                            if let Ok(mut parser) = session.parser.lock() {
                                parser.set_scrollback(0);
                            }
                        }
                        session.send_input(input.bytes);
                    }

                    let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
                    if scroll_y.abs() > 0.1 {
                        let lines = (scroll_y / 20.0).round() as isize;
                        if lines > 0 {
                            session.scrollback = session.scrollback.saturating_add(lines as usize);
                        } else {
                            session.scrollback =
                                session.scrollback.saturating_sub((-lines) as usize);
                        }
                        if let Ok(mut parser) = session.parser.lock() {
                            parser.set_scrollback(session.scrollback);
                            session.scrollback = parser.screen().scrollback();
                        }
                    }
                }

                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let job = if let Ok(parser) = session.parser.lock() {
                    build_layout_job(
                        parser.screen(),
                        font_id,
                        p.term_fg,
                        p.bg_terminal,
                        p.cursor_bg,
                        p.cursor_fg,
                        session.selection,
                        p.selection_bg,
                        self.config.dark_mode,
                    )
                } else {
                    egui::text::LayoutJob::default()
                };

                let term_resp = ui.add(
                    egui::Label::new(job)
                        .selectable(false)
                        .sense(egui::Sense::click_and_drag()),
                );

                let origin = term_resp.rect.min;
                let pos_to_cell = |pos: egui::Pos2| -> CellPos {
                    let col = ((pos.x - origin.x) / char_w)
                        .floor()
                        .clamp(0.0, cols.saturating_sub(1) as f32)
                        as u16;
                    let row = ((pos.y - origin.y) / row_h)
                        .floor()
                        .clamp(0.0, rows.saturating_sub(1) as f32)
                        as u16;
                    CellPos { row, col }
                };

                if !self.show_modal && !self.show_palette {
                    if term_resp.secondary_clicked() {
                        pending_action = Some(UiAction::PasteClipboard(active_idx));
                    } else if term_resp.drag_started_by(PointerButton::Primary) {
                        if let Some(pos) = term_resp.interact_pointer_pos() {
                            let cell = pos_to_cell(pos);
                            session.selection = Some(Selection {
                                start: cell,
                                end: cell,
                            });
                        }
                    } else if term_resp.dragged_by(PointerButton::Primary) {
                        if let Some(pos) = term_resp.interact_pointer_pos() {
                            let cell = pos_to_cell(pos);
                            if let Some(sel) = &mut session.selection {
                                sel.end = cell;
                            }
                        }
                    } else if term_resp.clicked() {
                        session.selection = None;
                    }
                }
            });

        if self.show_palette {
            let mut close_palette = false;
            let mut add_new_snippet = false;

            egui::Area::new(egui::Id::new("command_palette"))
                .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 56.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    Frame::none()
                        .fill(p.bg_sidebar)
                        .stroke(Stroke::new(1.0, p.border))
                        .rounding(Rounding::same(12.0))
                        .inner_margin(Margin::same(14.0))
                        .show(ui, |ui| {
                            ui.set_width(460.0);

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&self.text.palette_title)
                                        .color(p.text_primary)
                                        .strong()
                                        .size(14.0),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("x")
                                                        .color(p.text_secondary)
                                                        .size(12.0),
                                                )
                                                .frame(false),
                                            )
                                            .clicked()
                                        {
                                            close_palette = true;
                                        }
                                    },
                                );
                            });

                            ui.add_space(8.0);
                            let search_resp = ui.add(
                                egui::TextEdit::singleline(&mut self.palette_query)
                                    .hint_text(&self.text.palette_hint)
                                    .desired_width(f32::INFINITY),
                            );
                            if self.palette_just_opened {
                                search_resp.request_focus();
                                self.palette_just_opened = false;
                            }

                            let q = self.palette_query.trim().to_lowercase();
                            let matches: Vec<Snippet> = self
                                .config
                                .snippets
                                .iter()
                                .filter(|s| {
                                    q.is_empty()
                                        || s.name.to_lowercase().contains(&q)
                                        || s.command.to_lowercase().contains(&q)
                                })
                                .cloned()
                                .collect();

                            if search_resp.lost_focus()
                                && ctx.input(|i| i.key_pressed(Key::Enter))
                            {
                                if let Some(first) = matches.first() {
                                    pending_action =
                                        Some(UiAction::RunCommand(first.command.clone()));
                                } else if !self.palette_query.trim().is_empty() {
                                    pending_action = Some(UiAction::RunCommand(
                                        self.palette_query.trim().to_string(),
                                    ));
                                }
                            }

                            ui.add_space(8.0);
                            if matches.is_empty() {
                                ui.label(
                                    RichText::new(&self.text.palette_empty)
                                        .color(p.text_secondary)
                                        .size(12.0),
                                );
                            } else {
                                egui::ScrollArea::vertical()
                                    .max_height(210.0)
                                    .show(ui, |ui| {
                                        for snip in &matches {
                                            Frame::none()
                                                .fill(p.bg_card)
                                                .stroke(Stroke::new(1.0, p.border))
                                                .rounding(Rounding::same(8.0))
                                                .inner_margin(Margin::symmetric(10.0, 6.0))
                                                .show(ui, |ui| {
                                                    ui.horizontal(|ui| {
                                                        let item_resp = ui
                                                            .vertical(|ui| {
                                                                ui.label(
                                                                    RichText::new(&snip.name)
                                                                        .color(p.text_primary)
                                                                        .strong()
                                                                        .size(12.5),
                                                                );
                                                                ui.label(
                                                                    RichText::new(&snip.command)
                                                                        .color(p.text_secondary)
                                                                        .monospace()
                                                                        .size(11.5),
                                                                );
                                                            })
                                                            .response
                                                            .interact(egui::Sense::click());

                                                        if item_resp.clicked() {
                                                            pending_action = Some(
                                                                UiAction::RunCommand(
                                                                    snip.command.clone(),
                                                                ),
                                                            );
                                                        }

                                                        ui.with_layout(
                                                            egui::Layout::right_to_left(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                if ui
                                                                    .add(
                                                                        egui::Button::new(
                                                                            RichText::new("x")
                                                                                .color(
                                                                                    p.text_secondary,
                                                                                )
                                                                                .size(11.0),
                                                                        )
                                                                        .frame(false),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    pending_action = Some(
                                                                        UiAction::DeleteSnippet(
                                                                            snip.id.clone(),
                                                                        ),
                                                                    );
                                                                }
                                                            },
                                                        );
                                                    });
                                                });
                                            ui.add_space(5.0);
                                        }
                                    });
                            }

                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);

                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_snippet_name)
                                        .hint_text(&self.text.snippet_name)
                                        .desired_width(130.0),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.new_snippet_cmd)
                                        .hint_text(&self.text.snippet_cmd)
                                        .desired_width(245.0),
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(&self.text.btn_add_snippet)
                                                .color(p.accent_text)
                                                .size(12.0),
                                        )
                                        .fill(p.accent)
                                        .stroke(Stroke::NONE)
                                        .rounding(Rounding::same(8.0)),
                                    )
                                    .clicked()
                                {
                                    add_new_snippet = true;
                                }
                            });
                        });
                });

            if close_palette {
                self.show_palette = false;
            }
            if add_new_snippet {
                self.add_snippet();
            }
        }

        if self.show_modal {
            let modal_title = if self.form.editing_id.is_some() {
                self.text.edit_server.clone()
            } else {
                self.text.add_server.clone()
            };

            let mut keep_open = self.show_modal;
            let mut should_save = false;
            let mut should_cancel = false;

            egui::Window::new(modal_title)
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(340.0);
                    ui.add_space(4.0);
                    egui::Grid::new("server_form_grid")
                        .num_columns(2)
                        .spacing([12.0, 10.0])
                        .show(ui, |ui| {
                            ui.label(&self.text.field_name);
                            ui.text_edit_singleline(&mut self.form.name);
                            ui.end_row();

                            ui.label(&self.text.field_host);
                            ui.text_edit_singleline(&mut self.form.host);
                            ui.end_row();

                            ui.label(&self.text.field_port);
                            ui.text_edit_singleline(&mut self.form.port);
                            ui.end_row();

                            ui.label(&self.text.field_username);
                            ui.text_edit_singleline(&mut self.form.username);
                            ui.end_row();

                            ui.label(&self.text.field_auth);
                            ui.horizontal(|ui| {
                                ui.radio_value(
                                    &mut self.form.use_key,
                                    false,
                                    &self.text.auth_password,
                                );
                                ui.radio_value(
                                    &mut self.form.use_key,
                                    true,
                                    &self.text.auth_key,
                                );
                            });
                            ui.end_row();

                            if self.form.use_key {
                                ui.label(&self.text.field_key_path);
                                ui.text_edit_singleline(&mut self.form.key_path);
                                ui.end_row();

                                ui.label(&self.text.field_passphrase);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.form.passphrase)
                                        .password(true),
                                );
                                ui.end_row();
                            } else {
                                ui.label(&self.text.field_password);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.form.password)
                                        .password(true),
                                );
                                ui.end_row();
                            }
                        });

                    ui.add_space(14.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(&self.text.btn_save)
                                        .color(p.accent_text)
                                        .strong(),
                                )
                                .fill(p.accent)
                                .stroke(Stroke::NONE)
                                .rounding(Rounding::same(8.0)),
                            )
                            .clicked()
                        {
                            should_save = true;
                        }
                        if ui.button(&self.text.btn_cancel).clicked() {
                            should_cancel = true;
                        }
                    });
                });

            self.show_modal = keep_open && !should_cancel;
            if should_save {
                self.save_form();
            }
        }

        if let Some(action) = pending_action {
            self.handle_action(ctx, action);
        }
    }
}
