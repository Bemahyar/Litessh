use crate::config::{AppConfig, AuthMethod, ServerProfile};
use crate::i18n::TextConfig;
use crate::ssh::{SessionStatus, TerminalSession};
use crate::terminal::{build_layout_job, collect_input_bytes};
use egui::{Color32, FontId, Frame, Margin, RichText, Rounding, Stroke, Vec2};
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
}

pub struct LiteSshApp {
    rt: Handle,
    text: TextConfig,
    config: AppConfig,
    sessions: Vec<TerminalSession>,
    active_tab: Option<usize>,
    show_sidebar: bool,
    show_modal: bool,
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
            form: ServerForm::default(),
        }
    }

    fn open_new_modal(&mut self) {
        self.form = ServerForm::default();
        self.show_modal = true;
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

    fn handle_action(&mut self, ctx: &egui::Context, action: UiAction) {
        match action {
            UiAction::Connect(idx) => {
                if let Some(profile) = self.config.servers.get(idx).cloned() {
                    let secret = AppConfig::load_secret(&profile.id);
                    let session = TerminalSession::connect(
                        &self.rt,
                        ctx.clone(),
                        profile,
                        secret,
                        32,
                        100,
                    );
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
        }
    }
}

impl eframe::App for LiteSshApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut pending_action: Option<UiAction> = None;

        let panel_bg = if self.config.dark_mode {
            Color32::from_rgb(24, 24, 28)
        } else {
            Color32::from_rgb(242, 242, 246)
        };
        let term_bg = if self.config.dark_mode {
            Color32::from_rgb(16, 16, 19)
        } else {
            Color32::from_rgb(252, 252, 254)
        };
        let term_fg = if self.config.dark_mode {
            Color32::from_rgb(228, 228, 234)
        } else {
            Color32::from_rgb(28, 28, 34)
        };
        let cursor_bg = if self.config.dark_mode {
            Color32::from_rgb(228, 228, 234)
        } else {
            Color32::from_rgb(28, 28, 34)
        };
        let cursor_fg = term_bg;

        egui::TopBottomPanel::top("top_bar")
            .frame(Frame::none().fill(panel_bg).inner_margin(Margin::symmetric(10.0, 6.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(&self.text.btn_sidebar).clicked() {
                        self.show_sidebar = !self.show_sidebar;
                    }

                    ui.separator();

                    for (idx, session) in self.sessions.iter().enumerate() {
                        let is_active = self.active_tab == Some(idx);
                        let status_color = match session.status() {
                            SessionStatus::Connected => Color32::from_rgb(76, 198, 120),
                            SessionStatus::Connecting => Color32::from_rgb(230, 192, 85),
                            SessionStatus::Disconnected(_) => Color32::from_rgb(224, 82, 82),
                        };

                        let tab_bg = if is_active {
                            if self.config.dark_mode {
                                Color32::from_rgb(42, 42, 48)
                            } else {
                                Color32::from_rgb(220, 220, 228)
                            }
                        } else {
                            Color32::TRANSPARENT
                        };

                        Frame::none()
                            .fill(tab_bg)
                            .rounding(Rounding::same(6.0))
                            .inner_margin(Margin::symmetric(8.0, 4.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let (dot_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                                    ui.painter().circle_filled(dot_rect.center(), 3.5, status_color);

                                    if ui
                                        .add(
                                            egui::Label::new(RichText::new(&session.title).size(13.0))
                                                .sense(egui::Sense::click()),
                                        )
                                        .clicked()
                                    {
                                        pending_action = Some(UiAction::SelectTab(idx));
                                    }

                                    if ui
                                        .add(egui::Button::new(RichText::new("x").size(11.0)).frame(false))
                                        .clicked()
                                    {
                                        pending_action = Some(UiAction::CloseTab(idx));
                                    }
                                });
                            });
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let theme_label = if self.config.dark_mode {
                            &self.text.btn_theme_light
                        } else {
                            &self.text.btn_theme_dark
                        };
                        if ui.button(theme_label).clicked() {
                            self.config.dark_mode = !self.config.dark_mode;
                            apply_theme(ctx, self.config.dark_mode);
                            self.config.save();
                        }
                    });
                });
            });

        if self.show_sidebar {
            egui::SidePanel::left("sidebar")
                .default_width(220.0)
                .resizable(false)
                .frame(Frame::none().fill(panel_bg).inner_margin(Margin::same(10.0)))
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&self.text.servers).strong().size(14.0));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("+").clicked() {
                                self.open_new_modal();
                            }
                        });
                    });

                    ui.add_space(8.0);

                    if self.config.servers.is_empty() {
                        ui.label(RichText::new(&self.text.no_servers).weak().size(12.0));
                    } else {
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            for (idx, srv) in self.config.servers.iter().enumerate() {
                                let card_bg = if self.config.dark_mode {
                                    Color32::from_rgb(32, 32, 38)
                                } else {
                                    Color32::from_rgb(255, 255, 255)
                                };
                                let border = if self.config.dark_mode {
                                    Color32::from_rgb(46, 46, 54)
                                } else {
                                    Color32::from_rgb(224, 224, 232)
                                };

                                Frame::none()
                                    .fill(card_bg)
                                    .stroke(Stroke::new(1.0, border))
                                    .rounding(Rounding::same(8.0))
                                    .inner_margin(Margin::same(8.0))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        let resp = ui
                                            .vertical(|ui| {
                                                ui.label(RichText::new(&srv.name).strong().size(13.0));
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{}@{}:{}",
                                                        srv.username, srv.host, srv.port
                                                    ))
                                                    .weak()
                                                    .size(11.0),
                                                );
                                            })
                                            .response
                                            .interact(egui::Sense::click());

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
                    }
                });
        }

        egui::CentralPanel::default()
            .frame(Frame::none().fill(term_bg).inner_margin(Margin::same(10.0)))
            .show(ctx, |ui| {
                let Some(active_idx) = self.active_tab else {
                    ui.centered_and_justified(|ui| {
                        ui.label(RichText::new(&self.text.empty_state).weak().size(14.0));
                    });
                    return;
                };

                let Some(session) = self.sessions.get_mut(active_idx) else {
                    return;
                };

                let font_id = FontId::monospace(14.0);
                let char_w = ui.fonts(|f| f.glyph_width(&font_id, 'M')).max(6.0);
                let row_h = ui.fonts(|f| f.row_height(&font_id)).max(12.0);
                let avail = ui.available_size();

                let cols = ((avail.x / char_w).floor() as u16).max(20);
                let rows = (((avail.y - 22.0).max(row_h) / row_h).floor() as u16).max(5);
                session.resize(rows, cols);

                if !self.show_modal && !ctx.wants_keyboard_input() {
                    let bytes = collect_input_bytes(ctx);
                    if !bytes.is_empty() {
                        if session.scrollback != 0 {
                            session.scrollback = 0;
                            if let Ok(mut p) = session.parser.lock() {
                                p.set_scrollback(0);
                            }
                        }
                        session.send_input(bytes);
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
                        if let Ok(mut p) = session.parser.lock() {
                            p.set_scrollback(session.scrollback);
                            session.scrollback = p.screen().scrollback();
                        }
                    }
                }

                let status = session.status();
                if let SessionStatus::Disconnected(reason) = &status {
                    ui.label(
                        RichText::new(format!("{}: {}", self.text.status_disconnected, reason))
                            .color(Color32::from_rgb(224, 82, 82))
                            .size(12.0),
                    );
                } else if status == SessionStatus::Connecting {
                    ui.label(
                        RichText::new(&self.text.status_connecting)
                            .color(Color32::from_rgb(230, 192, 85))
                            .size(12.0),
                    );
                }

                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if let Ok(p) = session.parser.lock() {
                    let job = build_layout_job(
                        p.screen(),
                        font_id,
                        term_fg,
                        term_bg,
                        cursor_bg,
                        cursor_fg,
                    );
                    ui.label(job);
                }
            });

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
                    ui.set_min_width(300.0);
                    egui::Grid::new("server_form_grid")
                        .num_columns(2)
                        .spacing([10.0, 8.0])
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

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if ui.button(&self.text.btn_save).clicked() {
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

fn apply_theme(ctx: &egui::Context, dark: bool) {
    let mut visuals = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.window_rounding = Rounding::same(10.0);
    visuals.widgets.noninteractive.rounding = Rounding::same(6.0);
    visuals.widgets.inactive.rounding = Rounding::same(6.0);
    visuals.widgets.hovered.rounding = Rounding::same(6.0);
    visuals.widgets.active.rounding = Rounding::same(6.0);
    ctx.set_visuals(visuals);
}
