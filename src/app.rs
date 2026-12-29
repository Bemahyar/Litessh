use crate::config::{AppConfig, AuthMethod, ServerProfile, Snippet, ThemeMode};
use crate::i18n::TextConfig;
use crate::sftp::{format_size, parent_remote_path, FileManagerState, SftpCommand};
use crate::ssh::{SessionStatus, TerminalSession};
use crate::terminal::{
    build_layout_job, scrollback_max, collect_input_bytes, extract_selected_text, format_paste_bytes, word_selection_at, CellPos,
    Selection,
};
use crate::theme::{apply_theme, load_system_fonts, Palette};
use egui::{
    pos2, Color32, Direction, FontId, Frame, Key, Layout, Margin, PointerButton, Rect, RichText,
    Rounding, Sense, Stroke, UiBuilder, Vec2,
};
use std::path::PathBuf;
use std::sync::mpsc as std_mpsc;
use std::time::{Duration, Instant};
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

enum FmDialog {
    NewFolder {
        parent_dir: String,
        name: String,
    },
    NewFile {
        parent_dir: String,
        name: String,
    },
    Rename {
        parent_dir: String,
        old_path: String,
        new_name: String,
    },
    ConfirmDelete {
        parent_dir: String,
        path: String,
        name: String,
        is_dir: bool,
    },
}

struct EditorState {
    session_idx: usize,
    parent_dir: String,
    path: String,
    name: String,
    content: String,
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
    FmNavigate(usize, String),
    FmUploadDialog(usize, String),
    FmDownloadDialog(usize, String, String),
    FmOpenEditor(usize, String, String),
    FmCdTerminal(usize, String),
    FmCopyPath(String),
    FmOpenDialog(FmDialog),
}

pub struct LiteSshApp {
    rt: Handle,
    text: TextConfig,
    config: AppConfig,
    sessions: Vec<TerminalSession>,
    active_tab: Option<usize>,
    show_sidebar: bool,
    show_files: bool,
    show_hidden_files: bool,
    show_modal: bool,
    show_palette: bool,
    palette_just_opened: bool,
    palette_query: String,
    new_snippet_name: String,
    new_snippet_cmd: String,
    server_search: String,
    fm_path_input: String,
    fm_last_synced_path: String,
    fm_last_session: Option<usize>,
    fm_filter: String,
    fm_dialog: Option<FmDialog>,
    editor: Option<EditorState>,
    toast: Option<(String, Instant)>,
    key_picker_tx: std_mpsc::Sender<String>,
    key_picker_rx: std_mpsc::Receiver<String>,
    form: ServerForm,
}

impl LiteSshApp {
    pub fn new(cc: &eframe::CreationContext<'_>, rt: Handle, text: TextConfig) -> Self {
        let config = AppConfig::load();
        load_system_fonts(&cc.egui_ctx);
        apply_theme(&cc.egui_ctx, config.theme_mode());
        let (key_picker_tx, key_picker_rx) = std_mpsc::channel();

        Self {
            rt,
            text,
            config,
            sessions: Vec::new(),
            active_tab: None,
            show_sidebar: true,
            show_files: false,
            show_hidden_files: true,
            show_modal: false,
            show_palette: false,
            palette_just_opened: false,
            palette_query: String::new(),
            new_snippet_name: String::new(),
            new_snippet_cmd: String::new(),
            server_search: String::new(),
            fm_path_input: String::new(),
            fm_last_synced_path: String::new(),
            fm_last_session: None,
            fm_filter: String::new(),
            fm_dialog: None,
            editor: None,
            toast: None,
            key_picker_tx,
            key_picker_rx,
            form: ServerForm::default(),
        }
    }

    fn any_overlay_open(&self) -> bool {
        self.show_modal
            || self.show_palette
            || self.fm_dialog.is_some()
            || self.editor.is_some()
    }

    fn set_toast(&mut self, msg: String) {
        self.toast = Some((msg, Instant::now()));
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

    fn toggle_files(&mut self) {
        self.show_files = !self.show_files;
        if self.show_files {
            self.ensure_fm_initialized();
        }
    }

    fn ensure_fm_initialized(&self) {
        if let Some(active_idx) = self.active_tab {
            if let Some(session) = self.sessions.get(active_idx) {
                let needs_init = session
                    .fm_state
                    .lock()
                    .map(|st| !st.initialized && !st.loading)
                    .unwrap_or(false);
                if needs_init {
                    session.send_sftp(SftpCommand::Init);
                }
            }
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

    fn delete_server_by_id(&mut self, id: &str) {
        if let Some(pos) = self.config.servers.iter().position(|s| s.id == id) {
            self.config.servers.remove(pos);
            AppConfig::delete_secret(id);
            self.config.save();
        }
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

    fn copy_to_system_clipboard(&mut self, ctx: &egui::Context, text: String) {
        if text.is_empty() {
            return;
        }
        if let Ok(mut cb) = arboard::Clipboard::new() {
            let _ = cb.set_text(text.clone());
        }
        ctx.copy_text(text);
        self.set_toast(self.text.toast_copied.clone());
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
                    if self.show_files {
                        self.ensure_fm_initialized();
                    }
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
                    if self.show_files {
                        self.ensure_fm_initialized();
                    }
                }
            }
            UiAction::CloseTab(idx) => {
                if idx < self.sessions.len() {
                    let session = self.sessions.remove(idx);
                    session.disconnect();
                    self.editor = None;
                    self.fm_dialog = None;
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
                    if self.show_files {
                        session.send_sftp(SftpCommand::Init);
                    }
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
                let extracted = self.sessions.get_mut(idx).and_then(|session| {
                    let sel = session.selection.take()?;
                    let mut p = session.parser.lock().ok()?;
                    Some(extract_selected_text(&mut p, sel))
                });
                if let Some(text) = extracted {
                    self.copy_to_system_clipboard(ctx, text);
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
                                let bp = session.parser.lock().map(|p| p.screen().bracketed_paste()).unwrap_or(false);
                                let bytes = format_paste_bytes(&text, bp);
                                if !bytes.is_empty() {
                                    session.send_input(bytes);
                                }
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
            UiAction::FmNavigate(idx, path) => {
                if let Some(session) = self.sessions.get(idx) {
                    session.send_sftp(SftpCommand::List(path));
                }
            }
            UiAction::FmUploadDialog(idx, remote_dir) => {
                if let Some(session) = self.sessions.get(idx) {
                    let tx = session.sftp_tx.clone();
                    std::thread::spawn(move || {
                        if let Some(paths) = rfd::FileDialog::new().pick_files() {
                            if !paths.is_empty() {
                                let _ = tx.send(SftpCommand::Upload {
                                    local_paths: paths,
                                    remote_dir,
                                });
                            }
                        }
                    });
                }
            }
            UiAction::FmDownloadDialog(idx, remote_path, name) => {
                if let Some(session) = self.sessions.get(idx) {
                    let tx = session.sftp_tx.clone();
                    std::thread::spawn(move || {
                        if let Some(local_path) =
                            rfd::FileDialog::new().set_file_name(&name).save_file()
                        {
                            let _ = tx.send(SftpCommand::Download {
                                remote_path,
                                local_path,
                            });
                        }
                    });
                }
            }
            UiAction::FmOpenEditor(idx, path, name) => {
                if let Some(session) = self.sessions.get(idx) {
                    session.send_sftp(SftpCommand::ReadFile { path, name });
                }
            }
            UiAction::FmCdTerminal(idx, path) => {
                if let Some(session) = self.sessions.get_mut(idx) {
                    let escaped = path.replace('\'', "'\\''");
                    let cmd = format!("cd '{escaped}'\r");
                    session.send_input(cmd.into_bytes());
                }
            }
            UiAction::FmCopyPath(path) => {
                self.copy_to_system_clipboard(ctx, path);
            }
            UiAction::FmOpenDialog(dialog) => {
                self.fm_dialog = Some(dialog);
            }
        }
    }
}

fn toolbar_toggle_btn(label: &str, active: bool, p: &Palette) -> egui::Button<'static> {
    let text = RichText::new(label.to_string())
        .color(if active { p.accent } else { p.text_secondary })
        .size(12.0);
    egui::Button::new(text)
        .fill(if active {
            p.accent_soft
        } else {
            Color32::TRANSPARENT
        })
        .stroke(if active {
            Stroke::new(1.0, p.accent_border)
        } else {
            Stroke::NONE
        })
        .rounding(Rounding::same(7.0))
        .min_size(Vec2::new(0.0, 26.0))
}

fn primary_btn(label: &str, p: &Palette, height: f32) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(label.to_string())
            .color(p.accent_text)
            .strong()
            .size(12.0),
    )
    .fill(p.accent)
    .stroke(Stroke::NONE)
    .rounding(Rounding::same(7.0))
    .min_size(Vec2::new(0.0, height))
}

fn ghost_action_btn(label: &str, color: Color32, height: f32) -> egui::Button<'static> {
    egui::Button::new(RichText::new(label.to_string()).color(color).size(11.5))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .rounding(Rounding::same(6.0))
        .min_size(Vec2::new(0.0, height))
}

fn subtle_btn(label: &str, p: &Palette, height: f32) -> egui::Button<'static> {
    egui::Button::new(
        RichText::new(label.to_string())
            .color(p.text_primary)
            .size(11.5),
    )
    .fill(p.bg_surface)
    .stroke(Stroke::new(1.0, p.border))
    .rounding(Rounding::same(7.0))
    .min_size(Vec2::new(0.0, height))
}

fn draw_vdivider(ui: &mut egui::Ui, p: &Palette, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(8.0, height), Sense::hover());
    ui.painter().vline(
        rect.center().x,
        (rect.top() + 2.0)..=(rect.bottom() - 2.0),
        Stroke::new(1.0, p.divider),
    );
}

fn server_initials(name: &str) -> String {
    let chars: Vec<char> = name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect();
    if chars.is_empty() {
        "S".to_string()
    } else if chars.len() == 1 {
        name.chars().take(2).collect::<String>().to_uppercase()
    } else {
        chars.into_iter().collect::<String>().to_uppercase()
    }
}

fn draw_entry_icon(painter: &egui::Painter, rect: Rect, is_dir: bool, is_symlink: bool, p: &Palette) {
    if is_dir {
        let base = Rect::from_min_max(
            pos2(rect.left() + 1.0, rect.top() + 4.0),
            pos2(rect.right() - 1.0, rect.bottom() - 2.0),
        );
        let tab = Rect::from_min_max(
            pos2(rect.left() + 1.0, rect.top() + 2.0),
            pos2(rect.left() + 7.5, rect.top() + 5.0),
        );
        painter.rect_filled(tab, Rounding::same(2.0), p.accent);
        painter.rect_filled(base, Rounding::same(2.5), p.accent);
    } else {
        let doc = Rect::from_min_max(
            pos2(rect.left() + 3.0, rect.top() + 1.5),
            pos2(rect.right() - 3.0, rect.bottom() - 1.5),
        );
        let stroke_col = if is_symlink { p.warn } else { p.text_secondary };
        painter.rect_stroke(doc, Rounding::same(2.0), Stroke::new(1.2, stroke_col));
        painter.hline(
            (doc.left() + 2.5)..=(doc.right() - 2.5),
            doc.top() + 4.5,
            Stroke::new(1.0, stroke_col),
        );
        painter.hline(
            (doc.left() + 2.5)..=(doc.right() - 4.0),
            doc.top() + 8.0,
            Stroke::new(1.0, stroke_col),
        );
    }
}

impl eframe::App for LiteSshApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Ok(picked) = self.key_picker_rx.try_recv() {
            self.form.key_path = picked;
        }

        let theme_mode = self.config.theme_mode();
        let p = Palette::for_mode(theme_mode);
        let mut pending_action: Option<UiAction> = None;

        if let Some((_, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(2) {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }

        let is_dragging_files = ctx.input(|i| !i.raw.hovered_files.is_empty());

        if let Some(active_idx) = self.active_tab {
            let dropped: Vec<PathBuf> = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|f| f.path.clone())
                    .collect()
            });
            if !dropped.is_empty() {
                if let Some(session) = self.sessions.get(active_idx) {
                    let remote_dir = session
                        .fm_state
                        .lock()
                        .map(|st| st.current_path.clone())
                        .unwrap_or_default();
                    self.show_files = true;
                    session.send_sftp(SftpCommand::Upload {
                        local_paths: dropped,
                        remote_dir,
                    });
                }
            }

            if let Some(session) = self.sessions.get(active_idx) {
                if let Ok(mut st) = session.fm_state.lock() {
                    if let Some(payload) = st.pending_editor.take() {
                        let parent_dir = if st.current_path.is_empty() {
                            parent_remote_path(&payload.path)
                        } else {
                            st.current_path.clone()
                        };
                        self.editor = Some(EditorState {
                            session_idx: active_idx,
                            parent_dir,
                            path: payload.path,
                            name: payload.name,
                            content: payload.content,
                        });
                    }
                }
            }
        }

        let (
            toggle_palette,
            toggle_sidebar,
            toggle_files,
            zoom_in,
            zoom_out,
            zoom_reset,
            esc_pressed,
            save_pressed,
        ) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl;
            let shift = i.modifiers.shift;
            (
                ctrl && !shift && i.key_pressed(Key::K),
                ctrl && !shift && i.key_pressed(Key::B),
                ctrl && shift && i.key_pressed(Key::E),
                ctrl && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)),
                ctrl && i.key_pressed(Key::Minus),
                ctrl && i.key_pressed(Key::Num0),
                i.key_pressed(Key::Escape),
                ctrl && !shift && i.key_pressed(Key::S),
            )
        });

        if toggle_palette && !self.show_modal && self.editor.is_none() {
            self.toggle_palette();
        }
        if toggle_sidebar && !self.any_overlay_open() {
            self.show_sidebar = !self.show_sidebar;
        }
        if toggle_files && !self.show_modal && self.editor.is_none() {
            self.toggle_files();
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

        let mut theme_clicked = false;

        egui::TopBottomPanel::top("top_bar")
            .exact_height(42.0)
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(12.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    if ui
                        .add(toolbar_toggle_btn(
                            &self.text.btn_sidebar,
                            self.show_sidebar,
                            &p,
                        ))
                        .clicked()
                    {
                        self.show_sidebar = !self.show_sidebar;
                    }

                    draw_vdivider(ui, &p, 20.0);

                    let right_controls_w = 236.0;
                    let tabs_w = (ui.available_width() - right_controls_w).max(60.0);

                    ui.allocate_ui_with_layout(
                        Vec2::new(tabs_w, 28.0),
                        Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            egui::ScrollArea::horizontal()
                                .id_salt("tabs_scroll")
                                .show(ui, |ui| {
                                    ui.horizontal_centered(|ui| {
                                        for (idx, session) in self.sessions.iter().enumerate() {
                                            let is_active = self.active_tab == Some(idx);
                                            let status_color = match session.status() {
                                                SessionStatus::Connected => p.ok,
                                                SessionStatus::Connecting => p.warn,
                                                SessionStatus::Disconnected(_) => p.err,
                                            };

                                            let tab_bg = if is_active {
                                                p.bg_surface
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            let tab_stroke = if is_active {
                                                Stroke::new(1.0, p.border)
                                            } else {
                                                Stroke::NONE
                                            };

                                            crate::theme::squircle_card(ui, 8.0, tab_bg, tab_stroke, Margin::symmetric(10.0, 0.0), |ui| {
                                                    ui.set_height(26.0);
                                                    ui.horizontal_centered(|ui| {
                                                        let (dot_rect, _) = ui.allocate_exact_size(
                                                            Vec2::splat(7.0),
                                                            Sense::hover(),
                                                        );
                                                        ui.painter().circle_filled(
                                                            dot_rect.center(),
                                                            3.2,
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
                                                                    .size(12.0),
                                                            )
                                                            .sense(Sense::click()),
                                                        );
                                                        if tab_resp.clicked() {
                                                            pending_action =
                                                                Some(UiAction::SelectTab(idx));
                                                        }
                                                        tab_resp.context_menu(|ui| {
                                                            if ui
                                                                .button(&self.text.btn_clear)
                                                                .clicked()
                                                            {
                                                                pending_action =
                                                                    Some(UiAction::ClearTerminal(
                                                                        idx,
                                                                    ));
                                                                ui.close_menu();
                                                            }
                                                            if ui
                                                                .button(&self.text.btn_reconnect)
                                                                .clicked()
                                                            {
                                                                pending_action =
                                                                    Some(UiAction::ReconnectTab(
                                                                        idx,
                                                                    ));
                                                                ui.close_menu();
                                                            }
                                                        });

                                                        ui.add_space(2.0);
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new("×")
                                                                        .color(p.text_muted)
                                                                        .size(13.0),
                                                                )
                                                                .frame(false),
                                                            )
                                                            .clicked()
                                                        {
                                                            pending_action =
                                                                Some(UiAction::CloseTab(idx));
                                                        }
                                                    });
                                                });
                                        }
                                    });
                                });
                        },
                    );

                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        let theme_label = match theme_mode {
                            ThemeMode::Black => &self.text.theme_black,
                            ThemeMode::Dark => &self.text.theme_dark,
                            ThemeMode::Light => &self.text.theme_light,
                        };
                        if ui
                            .add(subtle_btn(theme_label, &p, 26.0))
                            .on_hover_text("Obsidian / Slate / Light")
                            .clicked()
                        {
                            theme_clicked = true;
                        }

                        if ui
                            .add(toolbar_toggle_btn(&self.text.btn_files, self.show_files, &p))
                            .clicked()
                        {
                            self.toggle_files();
                        }

                        if ui
                            .add(toolbar_toggle_btn(
                                &self.text.btn_commands,
                                self.show_palette,
                                &p,
                            ))
                            .clicked()
                        {
                            self.toggle_palette();
                        }
                    });
                });
            });

        if theme_clicked {
            let next = self.config.cycle_theme();
            apply_theme(ctx, next);
        }

        let mut font_delta = 0.0f32;

        egui::TopBottomPanel::bottom("status_bar")
            .exact_height(30.0)
            .show_separator_line(false)
            .frame(
                Frame::none()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin::symmetric(12.0, 0.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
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
                                ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dot_rect.center(), 3.2, status_color);

                            ui.label(
                                RichText::new(status_text)
                                    .color(p.text_primary)
                                    .size(11.5),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "·  {}@{}:{}",
                                    session.profile.username,
                                    session.profile.host,
                                    session.profile.port
                                ))
                                .color(p.text_secondary)
                                .size(11.5),
                            );

                            if session.scrollback > 0 {
                                ui.label(
                                    RichText::new(format!("·  Scroll +{}", session.scrollback))
                                        .color(p.accent)
                                        .size(11.5),
                                );
                            }

                            if let Some((toast_msg, _)) = &self.toast {
                                ui.label(
                                    RichText::new(format!("·  {toast_msg}"))
                                        .color(p.ok)
                                        .strong()
                                        .size(11.5),
                                );
                            }

                            let has_sel = session.selection.is_some();

                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(ghost_action_btn("+", p.text_secondary, 22.0))
                                    .clicked()
                                {
                                    font_delta = 1.0;
                                }
                                ui.label(
                                    RichText::new(format!("{}px", self.config.font_size as u16))
                                        .color(p.text_muted)
                                        .size(11.0),
                                );
                                if ui
                                    .add(ghost_action_btn("-", p.text_secondary, 22.0))
                                    .clicked()
                                {
                                    font_delta = -1.0;
                                }

                                draw_vdivider(ui, &p, 16.0);

                                if ui
                                    .add(ghost_action_btn(&self.text.btn_clear, p.text_secondary, 22.0))
                                    .clicked()
                                {
                                    pending_action = Some(UiAction::ClearTerminal(active_idx));
                                }
                                if ui
                                    .add(ghost_action_btn(&self.text.btn_paste, p.text_secondary, 22.0))
                                    .clicked()
                                {
                                    pending_action = Some(UiAction::PasteClipboard(active_idx));
                                }
                                if ui
                                    .add_enabled(
                                        has_sel,
                                        ghost_action_btn(
                                            &self.text.btn_copy,
                                            if has_sel { p.accent } else { p.text_muted },
                                            22.0,
                                        ),
                                    )
                                    .clicked()
                                {
                                    pending_action = Some(UiAction::CopySelection(active_idx));
                                }
                            });
                        }
                    } else {
                        if let Some((toast_msg, _)) = &self.toast {
                            ui.label(RichText::new(toast_msg).color(p.ok).strong().size(11.5));
                            ui.label(RichText::new("·").color(p.text_muted).size(11.5));
                        }
                        ui.label(
                            RichText::new(&self.text.hint_shortcuts)
                                .color(p.text_muted)
                                .size(11.5),
                        );
                    }
                });
            });

        if font_delta.abs() > 0.0 {
            self.adjust_font(font_delta);
        }

        if self.show_sidebar {
            let active_profile_id = self
                .active_tab
                .and_then(|i| self.sessions.get(i))
                .map(|s| s.profile.id.clone());

            egui::SidePanel::left("sidebar")
                .default_width(262.0)
                .min_width(220.0)
                .max_width(350.0)
                .resizable(true)
                .show_separator_line(false)
                .frame(
                    Frame::none()
                        .fill(p.bg_chrome)
                        .inner_margin(Margin { left: 8.0, right: 4.0, top: 4.0, bottom: 4.0 }),
                )
                .show(ctx, |ui| {
                    let panel_card_rect = ui.available_rect_before_wrap();
                    crate::theme::draw_squircle(ui.painter(), panel_card_rect, 12.0, p.bg_sidebar, Stroke::new(1.0, p.border));
                    let inner_rect = panel_card_rect.shrink2(Vec2::splat(12.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect).layout(Layout::top_down(egui::Align::LEFT)), |ui| {
                    ui.horizontal(|ui| {
                        ui.set_height(26.0);
                        ui.label(
                            RichText::new(&self.text.servers)
                                .color(p.text_muted)
                                .strong()
                                .size(11.0),
                        );
                        if !self.config.servers.is_empty() {
                            Frame::none()
                                .fill(p.bg_surface)
                                .rounding(Rounding::same(5.0))
                                .inner_margin(Margin::symmetric(5.0, 1.0))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("{}", self.config.servers.len()))
                                            .color(p.text_secondary)
                                            .size(10.5),
                                    );
                                });
                        }
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(primary_btn(&self.text.new_server_short, &p, 24.0))
                                .clicked()
                            {
                                self.open_new_modal();
                            }
                        });
                    });

                    ui.add_space(10.0);

                    if self.config.servers.len() > 2 || !self.server_search.is_empty() {
                        ui.add_sized(
                            [ui.available_width(), 28.0],
                            egui::TextEdit::singleline(&mut self.server_search)
                                .hint_text(&self.text.search_servers),
                        );
                        ui.add_space(8.0);
                    }

                    let query = self.server_search.trim().to_lowercase();

                    if self.config.servers.is_empty() {
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new(&self.text.no_servers)
                                .color(p.text_muted)
                                .size(12.0),
                        );
                    } else {
                        let mut shown = 0usize;
                        egui::ScrollArea::vertical()
                            .id_salt("servers_scroll")
                            .show(ui, |ui| {
                                let card_w = ui.available_width();
                                for (idx, srv) in self.config.servers.iter().enumerate() {
                                    if !query.is_empty() {
                                        let hay =
                                            format!("{} {} {}", srv.name, srv.host, srv.username)
                                                .to_lowercase();
                                        if !hay.contains(&query) {
                                            continue;
                                        }
                                    }
                                    shown += 1;

                                    let is_connected = self.sessions.iter().any(|s| {
                                        s.profile.id == srv.id
                                            && s.status() == SessionStatus::Connected
                                    });
                                    let is_selected = active_profile_id.as_deref() == Some(srv.id.as_str());

                                    let (card_rect, _) =
                                        ui.allocate_exact_size(Vec2::new(card_w, 54.0), Sense::hover());

                                    let click_rect = Rect::from_min_max(
                                        card_rect.min,
                                        pos2(card_rect.right() - 34.0, card_rect.bottom()),
                                    );
                                    let menu_rect = Rect::from_min_max(
                                        pos2(card_rect.right() - 32.0, card_rect.center().y - 13.0),
                                        pos2(card_rect.right() - 6.0, card_rect.center().y + 13.0),
                                    );

                                    let card_resp = ui.interact(
                                        click_rect,
                                        ui.id().with(("srv_card", idx)),
                                        Sense::click(),
                                    );
                                    let is_hovered = card_resp.hovered()
                                        || ui.rect_contains_pointer(menu_rect);

                                    let card_bg = if is_selected {
                                        p.bg_surface_active
                                    } else if is_hovered {
                                        p.bg_surface_hover
                                    } else {
                                        p.bg_surface
                                    };
                                    let card_border = if is_selected {
                                        p.accent_border
                                    } else if is_hovered {
                                        p.border_hover
                                    } else {
                                        p.border
                                    };

                                    let painter = ui.painter();
                                    crate::theme::draw_squircle(painter, card_rect, 10.0, card_bg, Stroke::new(1.0, card_border));

                                    let avatar_rect = Rect::from_min_size(
                                        pos2(card_rect.left() + 10.0, card_rect.center().y - 16.0),
                                        Vec2::splat(32.0),
                                    );
                                    crate::theme::draw_squircle(painter, avatar_rect, 8.0, if is_selected {
                                            p.accent_soft
                                        } else {
                                            p.bg_chrome
                                        }, Stroke::NONE);
                                    painter.text(
                                        avatar_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        server_initials(&srv.name),
                                        FontId::proportional(11.5),
                                        if is_selected {
                                            p.accent
                                        } else {
                                            p.text_primary
                                        },
                                    );

                                    if is_connected {
                                        let dot_center =
                                            pos2(avatar_rect.right() - 1.5, avatar_rect.bottom() - 1.5);
                                        painter.circle_filled(dot_center, 5.0, card_bg);
                                        painter.circle_filled(dot_center, 3.5, p.ok);
                                    }

                                    let text_rect = Rect::from_min_max(
                                        pos2(avatar_rect.right() + 10.0, card_rect.center().y - 16.0),
                                        pos2(card_rect.right() - 34.0, card_rect.center().y + 16.0),
                                    );
                                    ui.allocate_new_ui(
                                        UiBuilder::new()
                                            .max_rect(text_rect)
                                            .layout(Layout::top_down(egui::Align::LEFT)),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&srv.name)
                                                        .color(p.text_primary)
                                                        .strong()
                                                        .size(13.0),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(format!(
                                                        "{}@{}",
                                                        srv.username, srv.host
                                                    ))
                                                    .color(p.text_secondary)
                                                    .size(11.0),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                        },
                                    );

                                    ui.allocate_new_ui(
                                        UiBuilder::new().max_rect(menu_rect).layout(
                                            Layout::centered_and_justified(Direction::LeftToRight),
                                        ),
                                        |ui| {
                                            let dots_btn = egui::Button::new(
                                                RichText::new("···")
                                                    .color(if is_hovered {
                                                        p.text_primary
                                                    } else {
                                                        p.text_muted
                                                    })
                                                    .size(13.0),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE)
                                            .rounding(Rounding::same(6.0))
                                            .min_size(Vec2::splat(24.0));

                                            egui::menu::menu_custom_button(ui, dots_btn, |ui| {
                                                if ui.button(&self.text.edit_server).clicked() {
                                                    pending_action =
                                                        Some(UiAction::EditServer(idx));
                                                    ui.close_menu();
                                                }
                                                if ui
                                                    .button(
                                                        RichText::new(&self.text.btn_delete)
                                                            .color(p.err),
                                                    )
                                                    .clicked()
                                                {
                                                    pending_action =
                                                        Some(UiAction::DeleteServer(idx));
                                                    ui.close_menu();
                                                }
                                            });
                                        },
                                    );

                                    if card_resp.clicked() {
                                        pending_action = Some(UiAction::Connect(idx));
                                    }
                                    card_resp.context_menu(|ui| {
                                        if ui.button(&self.text.edit_server).clicked() {
                                            pending_action = Some(UiAction::EditServer(idx));
                                            ui.close_menu();
                                        }
                                        if ui
                                            .button(
                                                RichText::new(&self.text.btn_delete).color(p.err),
                                            )
                                            .clicked()
                                        {
                                            pending_action = Some(UiAction::DeleteServer(idx));
                                            ui.close_menu();
                                        }
                                    });

                                    ui.add_space(6.0);
                                }
                            });

                        if shown == 0 {
                            ui.label(
                                RichText::new(&self.text.no_matches)
                                    .color(p.text_muted)
                                    .size(12.0),
                            );
                        }
                    }
                
                    });
                });
        }

        if self.show_files {
            egui::SidePanel::right("file_manager")
                .default_width(376.0)
                .min_width(296.0)
                .max_width(560.0)
                .resizable(true)
                .show_separator_line(false)
                .frame(
                    Frame::none()
                        .fill(p.bg_chrome)
                        .inner_margin(Margin { left: 4.0, right: 8.0, top: 4.0, bottom: 4.0 }),
                )
                .show(ctx, |ui| {
                    let fm_card_rect = ui.available_rect_before_wrap();
                    crate::theme::draw_squircle(ui.painter(), fm_card_rect, 12.0, p.bg_sidebar, Stroke::new(1.0, p.border));
                    let inner_rect = fm_card_rect.shrink2(Vec2::splat(12.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect).layout(Layout::top_down(egui::Align::LEFT)), |ui| {
                    let Some(active_idx) = self.active_tab else {
                        ui.label(
                            RichText::new(&self.text.fm_title)
                                .color(p.text_muted)
                                .strong()
                                .size(11.0),
                        );
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new(&self.text.empty_subtitle)
                                .color(p.text_secondary)
                                .size(12.0),
                        );
                        return;
                    };

                    let fm_snap: FileManagerState = self
                        .sessions
                        .get(active_idx)
                        .and_then(|s| s.fm_state.lock().ok().map(|g| g.clone()))
                        .unwrap_or_default();

                    if !fm_snap.initialized && !fm_snap.loading {
                        if let Some(session) = self.sessions.get(active_idx) {
                            session.send_sftp(SftpCommand::Init);
                        }
                    }

                    if self.fm_last_session != Some(active_idx)
                        || self.fm_last_synced_path != fm_snap.current_path
                    {
                        self.fm_path_input = fm_snap.current_path.clone();
                        self.fm_last_synced_path = fm_snap.current_path.clone();
                        self.fm_last_session = Some(active_idx);
                    }

                    let current_dir = if fm_snap.current_path.is_empty() {
                        "/".to_string()
                    } else {
                        fm_snap.current_path.clone()
                    };

                    ui.horizontal(|ui| {
                        ui.set_height(26.0);
                        ui.label(
                            RichText::new(&self.text.fm_title)
                                .color(p.text_muted)
                                .strong()
                                .size(11.0),
                        );
                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(primary_btn(&self.text.fm_upload, &p, 24.0))
                                .clicked()
                            {
                                pending_action =
                                    Some(UiAction::FmUploadDialog(active_idx, current_dir.clone()));
                            }
                            if ui
                                .add(ghost_action_btn(&self.text.fm_new_folder, p.text_secondary, 24.0))
                                .clicked()
                            {
                                pending_action =
                                    Some(UiAction::FmOpenDialog(FmDialog::NewFolder {
                                        parent_dir: current_dir.clone(),
                                        name: String::new(),
                                    }));
                            }
                            if ui
                                .add(ghost_action_btn(&self.text.fm_new_file, p.text_secondary, 24.0))
                                .clicked()
                            {
                                pending_action =
                                    Some(UiAction::FmOpenDialog(FmDialog::NewFile {
                                        parent_dir: current_dir.clone(),
                                        name: String::new(),
                                    }));
                            }
                        });
                    });

                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        if ui.add(subtle_btn(&self.text.fm_up, &p, 26.0)).clicked() {
                            let up = parent_remote_path(&current_dir);
                            pending_action = Some(UiAction::FmNavigate(active_idx, up));
                        }
                        if ui
                            .add(subtle_btn(&self.text.fm_refresh, &p, 26.0))
                            .clicked()
                        {
                            pending_action =
                                Some(UiAction::FmNavigate(active_idx, current_dir.clone()));
                        }
                        if ui
                            .add(toolbar_toggle_btn(".*", self.show_hidden_files, &p))
                            .on_hover_text("Toggle hidden files")
                            .clicked()
                        {
                            self.show_hidden_files = !self.show_hidden_files;
                        }

                        let path_resp = ui.add_sized(
                            [ui.available_width(), 26.0],
                            egui::TextEdit::singleline(&mut self.fm_path_input)
                                .font(FontId::monospace(11.5)),
                        );
                        if path_resp.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)) {
                            pending_action = Some(UiAction::FmNavigate(
                                active_idx,
                                self.fm_path_input.clone(),
                            ));
                        }
                    });

                    ui.add_space(6.0);
                    ui.add_sized(
                        [ui.available_width(), 28.0],
                        egui::TextEdit::singleline(&mut self.fm_filter)
                            .hint_text(&self.text.fm_filter),
                    );
                    ui.add_space(6.0);

                    if let Some(busy) = &fm_snap.busy_message {
                        ui.label(RichText::new(busy).color(p.warn).size(11.5));
                        ui.add_space(4.0);
                    } else if let Some(err) = &fm_snap.error {
                        ui.label(RichText::new(err).color(p.err).size(11.5));
                        ui.add_space(4.0);
                    } else if let Some(notice) = &fm_snap.notice {
                        ui.label(RichText::new(notice).color(p.ok).size(11.5));
                        ui.add_space(4.0);
                    }

                    let filter = self.fm_filter.trim().to_lowercase();
                    let mut visible_count = 0usize;

                    if fm_snap.loading && fm_snap.entries.is_empty() {
                        ui.label(
                            RichText::new(&self.text.fm_loading)
                                .color(p.text_muted)
                                .size(12.0),
                        );
                    } else {
                        let list_h = (ui.available_height() - 26.0).max(80.0);
                        egui::ScrollArea::vertical()
                            .id_salt("fm_entries_scroll")
                            .max_height(list_h)
                            .show(ui, |ui| {
                                let row_w = ui.available_width();
                                for (row_idx, entry) in fm_snap.entries.iter().enumerate() {
                                    if !self.show_hidden_files && entry.name.starts_with('.') {
                                        continue;
                                    }
                                    if !filter.is_empty()
                                        && !entry.name.to_lowercase().contains(&filter)
                                    {
                                        continue;
                                    }
                                    visible_count += 1;

                                    let (row_rect, _) =
                                        ui.allocate_exact_size(Vec2::new(row_w, 34.0), Sense::hover());

                                    let click_rect = Rect::from_min_max(
                                        row_rect.min,
                                        pos2(row_rect.right() - 32.0, row_rect.bottom()),
                                    );
                                    let menu_rect = Rect::from_min_max(
                                        pos2(row_rect.right() - 30.0, row_rect.center().y - 12.0),
                                        pos2(row_rect.right() - 4.0, row_rect.center().y + 12.0),
                                    );

                                    let row_resp = ui.interact(
                                        click_rect,
                                        ui.id().with(("fm_row", row_idx)),
                                        Sense::click(),
                                    );
                                    let is_hovered = row_resp.hovered()
                                        || ui.rect_contains_pointer(menu_rect);

                                    if is_hovered {
                                        ui.painter().rect_filled(
                                            row_rect,
                                            Rounding::same(7.0),
                                            p.bg_surface_hover,
                                        );
                                    }

                                    let icon_rect = Rect::from_min_size(
                                        pos2(row_rect.left() + 8.0, row_rect.center().y - 8.0),
                                        Vec2::splat(16.0),
                                    );
                                    draw_entry_icon(
                                        ui.painter(),
                                        icon_rect,
                                        entry.is_dir,
                                        entry.is_symlink,
                                        &p,
                                    );

                                    let size_w = if entry.is_dir { 0.0 } else { 58.0 };
                                    let name_rect = Rect::from_min_max(
                                        pos2(icon_rect.right() + 8.0, row_rect.top()),
                                        pos2(row_rect.right() - 34.0 - size_w, row_rect.bottom()),
                                    );
                                    ui.allocate_new_ui(
                                        UiBuilder::new()
                                            .max_rect(name_rect)
                                            .layout(Layout::left_to_right(egui::Align::Center)),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(&entry.name)
                                                        .color(p.text_primary)
                                                        .size(12.5),
                                                )
                                                .truncate()
                                                .selectable(false),
                                            );
                                        },
                                    );

                                    if !entry.is_dir {
                                        let size_rect = Rect::from_min_max(
                                            pos2(name_rect.right() + 4.0, row_rect.top()),
                                            pos2(row_rect.right() - 34.0, row_rect.bottom()),
                                        );
                                        ui.allocate_new_ui(
                                            UiBuilder::new()
                                                .max_rect(size_rect)
                                                .layout(Layout::right_to_left(egui::Align::Center)),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(format_size(entry.size))
                                                        .color(p.text_muted)
                                                        .size(10.5),
                                                );
                                            },
                                        );
                                    }

                                    ui.allocate_new_ui(
                                        UiBuilder::new().max_rect(menu_rect).layout(
                                            Layout::centered_and_justified(Direction::LeftToRight),
                                        ),
                                        |ui| {
                                            let dots_btn = egui::Button::new(
                                                RichText::new("···")
                                                    .color(if is_hovered {
                                                        p.text_primary
                                                    } else {
                                                        p.text_muted
                                                    })
                                                    .size(12.5),
                                            )
                                            .fill(Color32::TRANSPARENT)
                                            .stroke(Stroke::NONE)
                                            .rounding(Rounding::same(6.0))
                                            .min_size(Vec2::splat(22.0));

                                            egui::menu::menu_custom_button(ui, dots_btn, |ui| {
                                                if entry.is_dir {
                                                    if ui
                                                        .button(&self.text.fm_cd_terminal)
                                                        .clicked()
                                                    {
                                                        pending_action =
                                                            Some(UiAction::FmCdTerminal(
                                                                active_idx,
                                                                entry.path.clone(),
                                                            ));
                                                        ui.close_menu();
                                                    }
                                                } else {
                                                    if ui.button(&self.text.fm_edit).clicked() {
                                                        pending_action =
                                                            Some(UiAction::FmOpenEditor(
                                                                active_idx,
                                                                entry.path.clone(),
                                                                entry.name.clone(),
                                                            ));
                                                        ui.close_menu();
                                                    }
                                                    if ui.button(&self.text.fm_download).clicked() {
                                                        pending_action =
                                                            Some(UiAction::FmDownloadDialog(
                                                                active_idx,
                                                                entry.path.clone(),
                                                                entry.name.clone(),
                                                            ));
                                                        ui.close_menu();
                                                    }
                                                }
                                                if ui.button(&self.text.fm_copy_path).clicked() {
                                                    pending_action = Some(UiAction::FmCopyPath(
                                                        entry.path.clone(),
                                                    ));
                                                    ui.close_menu();
                                                }
                                                if ui.button(&self.text.fm_rename).clicked() {
                                                    pending_action = Some(UiAction::FmOpenDialog(
                                                        FmDialog::Rename {
                                                            parent_dir: current_dir.clone(),
                                                            old_path: entry.path.clone(),
                                                            new_name: entry.name.clone(),
                                                        },
                                                    ));
                                                    ui.close_menu();
                                                }
                                                ui.separator();
                                                if ui
                                                    .button(
                                                        RichText::new(&self.text.btn_delete)
                                                            .color(p.err),
                                                    )
                                                    .clicked()
                                                {
                                                    pending_action = Some(UiAction::FmOpenDialog(
                                                        FmDialog::ConfirmDelete {
                                                            parent_dir: current_dir.clone(),
                                                            path: entry.path.clone(),
                                                            name: entry.name.clone(),
                                                            is_dir: entry.is_dir,
                                                        },
                                                    ));
                                                    ui.close_menu();
                                                }
                                            });
                                        },
                                    );

                                    if row_resp.clicked() {
                                        if entry.is_dir {
                                            pending_action = Some(UiAction::FmNavigate(
                                                active_idx,
                                                entry.path.clone(),
                                            ));
                                        } else {
                                            pending_action = Some(UiAction::FmOpenEditor(
                                                active_idx,
                                                entry.path.clone(),
                                                entry.name.clone(),
                                            ));
                                        }
                                    }

                                    row_resp.context_menu(|ui| {
                                        if entry.is_dir {
                                            if ui.button(&self.text.fm_cd_terminal).clicked() {
                                                pending_action = Some(UiAction::FmCdTerminal(
                                                    active_idx,
                                                    entry.path.clone(),
                                                ));
                                                ui.close_menu();
                                            }
                                        } else {
                                            if ui.button(&self.text.fm_edit).clicked() {
                                                pending_action = Some(UiAction::FmOpenEditor(
                                                    active_idx,
                                                    entry.path.clone(),
                                                    entry.name.clone(),
                                                ));
                                                ui.close_menu();
                                            }
                                            if ui.button(&self.text.fm_download).clicked() {
                                                pending_action = Some(UiAction::FmDownloadDialog(
                                                    active_idx,
                                                    entry.path.clone(),
                                                    entry.name.clone(),
                                                ));
                                                ui.close_menu();
                                            }
                                        }
                                        if ui.button(&self.text.fm_copy_path).clicked() {
                                            pending_action =
                                                Some(UiAction::FmCopyPath(entry.path.clone()));
                                            ui.close_menu();
                                        }
                                        if ui.button(&self.text.fm_rename).clicked() {
                                            pending_action =
                                                Some(UiAction::FmOpenDialog(FmDialog::Rename {
                                                    parent_dir: current_dir.clone(),
                                                    old_path: entry.path.clone(),
                                                    new_name: entry.name.clone(),
                                                }));
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui
                                            .button(
                                                RichText::new(&self.text.btn_delete).color(p.err),
                                            )
                                            .clicked()
                                        {
                                            pending_action = Some(UiAction::FmOpenDialog(
                                                FmDialog::ConfirmDelete {
                                                    parent_dir: current_dir.clone(),
                                                    path: entry.path.clone(),
                                                    name: entry.name.clone(),
                                                    is_dir: entry.is_dir,
                                                },
                                            ));
                                            ui.close_menu();
                                        }
                                    });
                                }
                            });

                        if visible_count == 0 && !fm_snap.loading {
                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(&self.text.fm_empty)
                                    .color(p.text_muted)
                                    .size(12.0),
                            );
                        }
                    }

                    ui.with_layout(Layout::bottom_up(egui::Align::LEFT), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("{visible_count} items"))
                                    .color(p.text_muted)
                                    .size(11.0),
                            );
                            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(ghost_action_btn(&self.text.fm_cd_terminal, p.accent, 20.0))
                                    .clicked()
                                {
                                    pending_action = Some(UiAction::FmCdTerminal(
                                        active_idx,
                                        current_dir.clone(),
                                    ));
                                }
                            });
                        });
                    });
                
                    });
                });
        }

        let overlay_open = self.any_overlay_open();
        let mut open_new_server_modal = false;

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(p.bg_chrome)
                    .inner_margin(Margin {
                        left: if self.show_sidebar { 4.0 } else { 8.0 },
                        right: if self.show_files { 4.0 } else { 8.0 },
                        top: 4.0,
                        bottom: 4.0,
                    }),
            )
            .show(ctx, |ui| {
                let term_card_rect = ui.available_rect_before_wrap();
                crate::theme::draw_squircle(ui.painter(), term_card_rect, 14.0, p.bg_terminal, Stroke::new(1.0, p.border));
                let inner_rect = term_card_rect.shrink2(Vec2::new(14.0, 12.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_rect).layout(Layout::top_down(egui::Align::LEFT)), |ui| {
                let Some(active_idx) = self.active_tab else {
                    ui.vertical_centered(|ui| {
                        ui.add_space((ui.available_height() * 0.20).max(24.0));
                        crate::theme::squircle_card(ui, 16.0, p.bg_sidebar, Stroke::new(1.0, p.border), Margin::symmetric(28.0, 26.0), |ui| {
                                ui.set_width(360.0);
                                ui.vertical_centered(|ui| {
                                    let (badge_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
                                    crate::theme::draw_squircle(ui.painter(), badge_rect, 11.0, p.accent_soft, Stroke::NONE);
                                    ui.painter().text(
                                        badge_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        ">_",
                                        FontId::monospace(18.0),
                                        p.accent,
                                    );

                                    ui.add_space(12.0);
                                    ui.label(
                                        RichText::new(&self.text.empty_title)
                                            .color(p.text_primary)
                                            .strong()
                                            .size(19.0),
                                    );
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(&self.text.empty_subtitle)
                                            .color(p.text_secondary)
                                            .size(12.5),
                                    );

                                    if !self.config.servers.is_empty() {
                                        ui.add_space(20.0);
                                        ui.with_layout(
                                            Layout::top_down(egui::Align::LEFT),
                                            |ui| {
                                                ui.label(
                                                    RichText::new(&self.text.quick_connect)
                                                        .color(p.text_muted)
                                                        .strong()
                                                        .size(10.5),
                                                );
                                                ui.add_space(6.0);
                                                let w = ui.available_width();
                                                for (idx, srv) in
                                                    self.config.servers.iter().enumerate().take(4)
                                                {
                                                    if ui
                                                        .add_sized(
                                                            [w, 34.0],
                                                            subtle_btn(
                                                                &format!(
                                                                    "{}   ·   {}@{}",
                                                                    srv.name,
                                                                    srv.username,
                                                                    srv.host
                                                                ),
                                                                &p,
                                                                34.0,
                                                            ),
                                                        )
                                                        .clicked()
                                                    {
                                                        pending_action =
                                                            Some(UiAction::Connect(idx));
                                                    }
                                                    ui.add_space(4.0);
                                                }
                                            },
                                        );
                                    }

                                    ui.add_space(14.0);
                                    let btn_w = ui.available_width();
                                    if ui
                                        .add_sized(
                                            [btn_w, 34.0],
                                            primary_btn(
                                                &format!("+  {}", self.text.add_server),
                                                &p,
                                                34.0,
                                            ),
                                        )
                                        .clicked()
                                    {
                                        open_new_server_modal = true;
                                    }
                                });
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
                    banner_height = 42.0;
                    crate::theme::squircle_card(ui, 10.0, p.err_soft, Stroke::new(1.0, p.err), Margin::symmetric(12.0, 6.0), |ui| {
                            ui.horizontal_centered(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{}: {}",
                                        self.text.status_disconnected, reason
                                    ))
                                    .color(p.err)
                                    .size(12.0),
                                );
                                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(primary_btn(&self.text.btn_reconnect, &p, 24.0))
                                        .clicked()
                                    {
                                        pending_action = Some(UiAction::ReconnectTab(active_idx));
                                    }
                                });
                            });
                        });
                    ui.add_space(6.0);
                } else if status == SessionStatus::Connecting {
                    banner_height = 24.0;
                    ui.label(
                        RichText::new(&self.text.status_connecting)
                            .color(p.warn)
                            .size(12.0),
                    );
                }

                let drift = session.scroll_drift.swap(0, std::sync::atomic::Ordering::Relaxed);
                if drift > 0 {
                    let d = drift as i32;
                    if let Some(sel) = &mut session.selection {
                        sel.start.line -= d;
                        sel.end.line -= d;
                    }
                    if let Some(anc) = &mut session.anchor_cell {
                        anc.line -= d;
                    }
                }

                let max_sb = if let Ok(mut parser) = session.parser.lock() {
                    session.scrollback = parser.screen().scrollback();
                    scrollback_max(&mut parser)
                } else {
                    0
                };

                let font_id = FontId::monospace(self.config.font_size);
                let char_w = ui.fonts(|f| f.glyph_width(&font_id, 'M')).max(6.0);
                let row_h = ui.fonts(|f| f.row_height(&font_id)).max(12.0);
                let avail_rect = ui.available_rect_before_wrap();
                let sb_track_w = 12.0;
                let term_area_w = (avail_rect.width() - sb_track_w - 4.0).max(80.0);
                let term_area_h = avail_rect.height().max(row_h);

                let cols = ((term_area_w / char_w).floor() as u16).max(20);
                let rows = ((term_area_h / row_h).floor() as u16).max(5);
                session.resize(rows, cols);

                let term_viewport = egui::Rect::from_min_size(
                    avail_rect.min,
                    Vec2::new(term_area_w, (rows as f32) * row_h),
                );
                let sb_rect = egui::Rect::from_min_max(
                    egui::pos2(avail_rect.right() - sb_track_w, term_viewport.top()),
                    egui::pos2(avail_rect.right(), term_viewport.bottom()),
                );

                let to_row_col = |pos: egui::Pos2| -> (u16, u16) {
                    let col = ((pos.x - term_viewport.left()) / char_w)
                        .floor()
                        .clamp(0.0, cols.saturating_sub(1) as f32) as u16;
                    let row = ((pos.y - term_viewport.top()) / row_h)
                        .floor()
                        .clamp(0.0, rows.saturating_sub(1) as f32) as u16;
                    (row, col)
                };
                let to_cell = |pos: egui::Pos2, sb: usize| -> CellPos {
                    let (row, col) = to_row_col(pos);
                    CellPos {
                        line: (row as i32) - (sb as i32),
                        col,
                    }
                };

                let (
                    scroll_y,
                    shift_held,
                    primary_down,
                    sec_pressed,
                    sec_released,
                    sec_down,
                    latest_pos,
                    dt,
                    pg_up,
                    pg_dn,
                ) = ctx.input(|i| {
                    (
                        i.raw_scroll_delta.y,
                        i.modifiers.shift,
                        i.pointer.primary_down(),
                        i.pointer.button_pressed(PointerButton::Secondary),
                        i.pointer.button_released(PointerButton::Secondary),
                        i.pointer.secondary_down(),
                        i.pointer.hover_pos().or_else(|| i.pointer.latest_pos()),
                        i.stable_dt.clamp(0.001, 0.05),
                        i.modifiers.shift && i.key_pressed(egui::Key::PageUp),
                        i.modifiers.shift && i.key_pressed(egui::Key::PageDown),
                    )
                });

                let pointer_in_term = latest_pos
                    .map(|pos| term_card_rect.contains(pos))
                    .unwrap_or(false);
                if overlay_open {
                    session.right_click_armed = false;
                } else {
                    if sec_pressed && pointer_in_term {
                        session.right_click_armed = true;
                    }
                    if sec_released {
                        if session.right_click_armed && pointer_in_term {
                            pending_action = Some(UiAction::PasteClipboard(active_idx));
                        }
                        session.right_click_armed = false;
                    } else if !sec_down {
                        session.right_click_armed = false;
                    }
                }
                session.pointer_holding.store(
                    !overlay_open
                        && ((primary_down && (pointer_in_term || session.selection.is_some()))
                            || session.right_click_armed),
                    std::sync::atomic::Ordering::Relaxed,
                );

                if !overlay_open && !ctx.wants_keyboard_input() {
                    if pg_up || pg_dn {
                        let page = (rows as usize).saturating_sub(2).max(1);
                        let next_sb = if pg_up {
                            session.scrollback.saturating_add(page)
                        } else {
                            session.scrollback.saturating_sub(page)
                        };
                        if let Ok(mut parser) = session.parser.lock() {
                            parser.set_scrollback(next_sb);
                            session.scrollback = parser.screen().scrollback();
                        }
                    }

                    let bp = session
                        .parser
                        .lock()
                        .map(|p| p.screen().bracketed_paste())
                        .unwrap_or(false);
                    let input = collect_input_bytes(ctx, session.selection.is_some(), bp);
                    if input.copy_requested {
                        pending_action = Some(UiAction::CopySelection(active_idx));
                    }
                    if !input.bytes.is_empty() {
                        session.selection = None;
                        session.wheel_accum = 0.0;
                        session.auto_scroll_accum = 0.0;
                        if session.scrollback != 0 {
                            session.scrollback = 0;
                            if let Ok(mut parser) = session.parser.lock() {
                                parser.set_scrollback(0);
                            }
                        }
                        session.send_input(input.bytes);
                    }

                    if pointer_in_term && scroll_y.abs() > 0.01 {
                        let lines_per_px = if shift_held { 0.35 } else { 0.16 };
                        session.wheel_accum += scroll_y * lines_per_px;
                        let whole = session.wheel_accum.trunc() as isize;
                        if whole != 0 {
                            session.wheel_accum -= whole as f32;
                            let next_sb = if whole > 0 {
                                session.scrollback.saturating_add(whole as usize)
                            } else {
                                session.scrollback.saturating_sub((-whole) as usize)
                            };
                            if let Ok(mut parser) = session.parser.lock() {
                                parser.set_scrollback(next_sb);
                                session.scrollback = parser.screen().scrollback();
                            }
                            if primary_down {
                                if let Some(pos) = latest_pos {
                                    let cell = to_cell(pos, session.scrollback);
                                    if let Some(sel) = &mut session.selection {
                                        sel.end = cell;
                                    }
                                }
                            }
                        }
                    }
                }

                if max_sb > 0 && !overlay_open {
                    let sb_resp = ui.interact(
                        sb_rect,
                        ui.id().with(("term_sb", active_idx)),
                        Sense::click_and_drag(),
                    );
                    let total_lines = (max_sb + rows as usize) as f32;
                    let thumb_h = ((rows as f32 / total_lines) * sb_rect.height())
                        .clamp(28.0, sb_rect.height());
                    let track_span = (sb_rect.height() - thumb_h).max(1.0);

                    if sb_resp.dragged_by(PointerButton::Primary) || sb_resp.clicked() {
                        if let Some(pos) = sb_resp.interact_pointer_pos() {
                            let rel = ((pos.y - sb_rect.top() - thumb_h * 0.5) / track_span)
                                .clamp(0.0, 1.0);
                            let target_sb = ((1.0 - rel) * max_sb as f32).round() as usize;
                            if let Ok(mut parser) = session.parser.lock() {
                                parser.set_scrollback(target_sb);
                                session.scrollback = parser.screen().scrollback();
                            }
                        }
                    }

                    let ratio_from_top = 1.0 - (session.scrollback as f32 / max_sb as f32);
                    let thumb_top = sb_rect.top() + ratio_from_top * track_span;
                    let thumb_rect = egui::Rect::from_min_size(
                        egui::pos2(sb_rect.left() + 3.0, thumb_top),
                        Vec2::new(sb_rect.width() - 6.0, thumb_h),
                    );
                    let thumb_col = if sb_resp.dragged() {
                        p.accent
                    } else if sb_resp.hovered() {
                        p.text_secondary
                    } else {
                        p.border_hover
                    };
                    ui.painter().rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(sb_rect.left() + 4.0, sb_rect.top()),
                            egui::pos2(sb_rect.right() - 4.0, sb_rect.bottom()),
                        ),
                        Rounding::same(3.0),
                        p.bg_chrome,
                    );
                    ui.painter().rect_filled(thumb_rect, Rounding::same(3.5), thumb_col);
                }

                let term_resp = ui
                    .interact(
                        term_viewport,
                        ui.id().with(("term_view", active_idx)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Text);

                if !overlay_open {
                    if term_resp.double_clicked() {
                        if let Some(pos) = term_resp.interact_pointer_pos() {
                            let (row, col) = to_row_col(pos);
                            if let Ok(parser) = session.parser.lock() {
                                session.selection = word_selection_at(parser.screen(), row, col);
                                if let Some(sel) = session.selection {
                                    session.anchor_cell = Some(sel.start);
                                }
                            }
                        }
                    } else if term_resp.drag_started_by(PointerButton::Primary) {
                        if let Some(pos) = term_resp.interact_pointer_pos() {
                            let cell = to_cell(pos, session.scrollback);
                            if shift_held {
                                let start = session
                                    .selection
                                    .map(|s| s.start)
                                    .or(session.anchor_cell)
                                    .unwrap_or(cell);
                                session.selection = Some(Selection { start, end: cell });
                            } else {
                                session.anchor_cell = Some(cell);
                                session.selection = Some(Selection { start: cell, end: cell });
                            }
                            session.auto_scroll_accum = 0.0;
                        }
                    } else if term_resp.dragged_by(PointerButton::Primary) {
                        if let Some(pos) = latest_pos.or_else(|| term_resp.interact_pointer_pos()) {
                            let edge_zone = (row_h * 1.5).clamp(18.0, 32.0);
                            let top_trigger = term_viewport.top() + edge_zone;
                            let bot_trigger = term_viewport.bottom() - edge_zone;
                            let mut speed_lps: f32 = 0.0;

                            if pos.y < top_trigger {
                                let depth = (top_trigger - pos.y) / edge_zone;
                                speed_lps = (6.0 + depth * 18.0).clamp(6.0, 48.0);
                            } else if pos.y > bot_trigger {
                                let depth = (pos.y - bot_trigger) / edge_zone;
                                speed_lps = -(6.0 + depth * 18.0).clamp(6.0, 48.0);
                            }

                            if speed_lps != 0.0 {
                                session.auto_scroll_accum += speed_lps * dt;
                                let step = session.auto_scroll_accum.trunc() as isize;
                                if step != 0 {
                                    session.auto_scroll_accum -= step as f32;
                                    let next_sb = if step > 0 {
                                        session.scrollback.saturating_add(step as usize)
                                    } else {
                                        session.scrollback.saturating_sub((-step) as usize)
                                    };
                                    if let Ok(mut parser) = session.parser.lock() {
                                        parser.set_scrollback(next_sb);
                                        session.scrollback = parser.screen().scrollback();
                                    }
                                }
                                ctx.request_repaint();
                            } else {
                                session.auto_scroll_accum = 0.0;
                            }

                            let cell = to_cell(pos, session.scrollback);
                            if let Some(sel) = &mut session.selection {
                                sel.end = cell;
                            } else {
                                let start = session.anchor_cell.unwrap_or(cell);
                                session.selection = Some(Selection { start, end: cell });
                            }
                        }
                    } else if term_resp.clicked() {
                        if let Some(pos) = term_resp.interact_pointer_pos() {
                            let cell = to_cell(pos, session.scrollback);
                            if shift_held {
                                let start = session
                                    .selection
                                    .map(|s| s.start)
                                    .or(session.anchor_cell)
                                    .unwrap_or(cell);
                                session.selection = Some(Selection { start, end: cell });
                            } else {
                                session.anchor_cell = Some(cell);
                                session.selection = None;
                            }
                        } else {
                            session.selection = None;
                        }
                        session.auto_scroll_accum = 0.0;
                    }
                }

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
                        theme_mode.is_dark(),
                    )
                } else {
                    egui::text::LayoutJob::default()
                };
                let galley = ui.fonts(|f| f.layout_job(job));
                ui.painter_at(term_viewport).galley(term_viewport.min, galley, p.term_fg);
            
                });
            });

        if open_new_server_modal {
            self.open_new_modal();
        }

        if is_dragging_files && self.active_tab.is_some() {
            egui::Area::new(egui::Id::new("drop_overlay"))
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    crate::theme::squircle_card(ui, 14.0, p.bg_sidebar, Stroke::new(1.5, p.accent), Margin::symmetric(28.0, 20.0), |ui| {
                            ui.label(
                                RichText::new(&self.text.drop_upload_hint)
                                    .color(p.text_primary)
                                    .strong()
                                    .size(14.5),
                            );
                        });
                });
        }

        if let Some(mut dialog) = self.fm_dialog.take() {
            let mut keep_open = true;
            let mut close_dialog = false;
            let mut submit_cmd: Option<SftpCommand> = None;

            let title = match &dialog {
                FmDialog::NewFolder { .. } => self.text.fm_new_folder.clone(),
                FmDialog::NewFile { .. } => self.text.fm_new_file.clone(),
                FmDialog::Rename { .. } => self.text.fm_rename.clone(),
                FmDialog::ConfirmDelete { .. } => self.text.btn_delete.clone(),
            };

            egui::Window::new(title)
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(300.0);
                    match &mut dialog {
                        FmDialog::NewFolder { parent_dir, name } => {
                            ui.label(&self.text.fm_folder_name);
                            let r = ui.add_sized(
                                [ui.available_width(), 28.0],
                                egui::TextEdit::singleline(name),
                            );
                            let enter = r.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if enter || ui.add(primary_btn(&self.text.btn_save, &p, 28.0)).clicked()
                                {
                                    submit_cmd = Some(SftpCommand::CreateDir {
                                        parent_dir: parent_dir.clone(),
                                        name: name.clone(),
                                    });
                                    close_dialog = true;
                                }
                                if ui.add(subtle_btn(&self.text.btn_cancel, &p, 28.0)).clicked() {
                                    close_dialog = true;
                                }
                            });
                        }
                        FmDialog::NewFile { parent_dir, name } => {
                            ui.label(&self.text.fm_file_name);
                            let r = ui.add_sized(
                                [ui.available_width(), 28.0],
                                egui::TextEdit::singleline(name),
                            );
                            let enter = r.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if enter || ui.add(primary_btn(&self.text.btn_save, &p, 28.0)).clicked()
                                {
                                    submit_cmd = Some(SftpCommand::CreateFile {
                                        parent_dir: parent_dir.clone(),
                                        name: name.clone(),
                                    });
                                    close_dialog = true;
                                }
                                if ui.add(subtle_btn(&self.text.btn_cancel, &p, 28.0)).clicked() {
                                    close_dialog = true;
                                }
                            });
                        }
                        FmDialog::Rename {
                            parent_dir,
                            old_path,
                            new_name,
                        } => {
                            ui.label(&self.text.fm_new_name);
                            let r = ui.add_sized(
                                [ui.available_width(), 28.0],
                                egui::TextEdit::singleline(new_name),
                            );
                            let enter = r.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter));
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if enter || ui.add(primary_btn(&self.text.btn_save, &p, 28.0)).clicked()
                                {
                                    submit_cmd = Some(SftpCommand::Rename {
                                        parent_dir: parent_dir.clone(),
                                        old_path: old_path.clone(),
                                        new_name: new_name.clone(),
                                    });
                                    close_dialog = true;
                                }
                                if ui.add(subtle_btn(&self.text.btn_cancel, &p, 28.0)).clicked() {
                                    close_dialog = true;
                                }
                            });
                        }
                        FmDialog::ConfirmDelete {
                            parent_dir,
                            path,
                            name,
                            is_dir,
                        } => {
                            ui.label(&self.text.fm_confirm_delete);
                            ui.add_space(4.0);
                            ui.label(RichText::new(name.as_str()).monospace().strong());
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(&self.text.btn_delete)
                                                .color(Color32::WHITE)
                                                .strong()
                                                .size(12.0),
                                        )
                                        .fill(p.err)
                                        .stroke(Stroke::NONE)
                                        .rounding(Rounding::same(7.0))
                                        .min_size(Vec2::new(0.0, 28.0)),
                                    )
                                    .clicked()
                                {
                                    submit_cmd = Some(SftpCommand::Delete {
                                        parent_dir: parent_dir.clone(),
                                        path: path.clone(),
                                        is_dir: *is_dir,
                                    });
                                    close_dialog = true;
                                }
                                if ui.add(subtle_btn(&self.text.btn_cancel, &p, 28.0)).clicked() {
                                    close_dialog = true;
                                }
                            });
                        }
                    }
                });

            if let Some(cmd) = submit_cmd {
                if let Some(active_idx) = self.active_tab {
                    if let Some(session) = self.sessions.get(active_idx) {
                        session.send_sftp(cmd);
                    }
                }
            }
            if keep_open && !close_dialog {
                self.fm_dialog = Some(dialog);
            }
        }

        if let Some(mut ed) = self.editor.take() {
            let mut keep_open = true;
            let mut close_ed = false;
            let mut do_save = save_pressed;

            egui::Window::new(format!("{}  ·  {}", ed.name, ed.path))
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(true)
                .default_size([660.0, 480.0])
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    let editor_h = (ui.available_height() - 40.0).max(160.0);
                    egui::ScrollArea::both()
                        .id_salt("file_editor_scroll")
                        .max_height(editor_h)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut ed.content)
                                    .font(FontId::monospace(13.0))
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(24),
                            );
                        });

                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(primary_btn(&self.text.editor_save, &p, 28.0)).clicked() {
                            do_save = true;
                        }
                        if ui.add(subtle_btn(&self.text.editor_close, &p, 28.0)).clicked() {
                            close_ed = true;
                        }
                    });
                });

            if do_save {
                if let Some(session) = self.sessions.get(ed.session_idx) {
                    session.send_sftp(SftpCommand::WriteFile {
                        parent_dir: ed.parent_dir.clone(),
                        path: ed.path.clone(),
                        content: ed.content.clone(),
                    });
                }
            }

            if keep_open && !close_ed {
                self.editor = Some(ed);
            }
        }

        if self.show_palette {
            let mut close_palette = false;
            let mut add_new_snippet = false;

            egui::Area::new(egui::Id::new("command_palette"))
                .anchor(egui::Align2::CENTER_TOP, Vec2::new(0.0, 52.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    crate::theme::squircle_card(ui, 14.0, p.bg_sidebar, Stroke::new(1.0, p.border), Margin::same(14.0), |ui| {
                            ui.set_width(460.0);

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&self.text.palette_title)
                                        .color(p.text_primary)
                                        .strong()
                                        .size(13.5),
                                );
                                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("×")
                                                    .color(p.text_secondary)
                                                    .size(14.0),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        close_palette = true;
                                    }
                                });
                            });

                            ui.add_space(8.0);
                            let search_resp = ui.add_sized(
                                [ui.available_width(), 30.0],
                                egui::TextEdit::singleline(&mut self.palette_query)
                                    .hint_text(&self.text.palette_hint),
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
                                        .color(p.text_muted)
                                        .size(12.0),
                                );
                            } else {
                                egui::ScrollArea::vertical()
                                    .id_salt("palette_scroll")
                                    .max_height(210.0)
                                    .show(ui, |ui| {
                                        let w = ui.available_width();
                                        for (s_idx, snip) in matches.iter().enumerate() {
                                            let (rect, _) = ui.allocate_exact_size(
                                                Vec2::new(w, 44.0),
                                                Sense::hover(),
                                            );
                                            let click_r = Rect::from_min_max(
                                                rect.min,
                                                pos2(rect.right() - 28.0, rect.bottom()),
                                            );
                                            let del_r = Rect::from_min_max(
                                                pos2(rect.right() - 26.0, rect.center().y - 11.0),
                                                pos2(rect.right() - 4.0, rect.center().y + 11.0),
                                            );
                                            let r = ui.interact(
                                                click_r,
                                                ui.id().with(("snip", s_idx)),
                                                Sense::click(),
                                            );
                                            let hov = r.hovered() || ui.rect_contains_pointer(del_r);
                                            crate::theme::draw_squircle(ui.painter(), rect, 8.0, if hov { p.bg_surface_hover } else { p.bg_surface }, Stroke::new(1.0, p.border));

                                            let txt_r = Rect::from_min_max(
                                                pos2(rect.left() + 10.0, rect.center().y - 15.0),
                                                pos2(rect.right() - 30.0, rect.center().y + 15.0),
                                            );
                                            ui.allocate_new_ui(
                                                UiBuilder::new()
                                                    .max_rect(txt_r)
                                                    .layout(Layout::top_down(egui::Align::LEFT)),
                                                |ui| {
                                                    ui.spacing_mut().item_spacing.y = 1.0;
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&snip.name)
                                                                .color(p.text_primary)
                                                                .strong()
                                                                .size(12.5),
                                                        )
                                                        .truncate()
                                                        .selectable(false),
                                                    );
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&snip.command)
                                                                .color(p.text_secondary)
                                                                .monospace()
                                                                .size(11.0),
                                                        )
                                                        .truncate()
                                                        .selectable(false),
                                                    );
                                                },
                                            );

                                            if r.clicked() {
                                                pending_action = Some(UiAction::RunCommand(
                                                    snip.command.clone(),
                                                ));
                                            }

                                            ui.allocate_new_ui(
                                                UiBuilder::new().max_rect(del_r).layout(
                                                    Layout::centered_and_justified(
                                                        Direction::LeftToRight,
                                                    ),
                                                ),
                                                |ui| {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new("×")
                                                                    .color(p.text_muted)
                                                                    .size(13.0),
                                                            )
                                                            .frame(false),
                                                        )
                                                        .clicked()
                                                    {
                                                        pending_action =
                                                            Some(UiAction::DeleteSnippet(
                                                                snip.id.clone(),
                                                            ));
                                                    }
                                                },
                                            );

                                            ui.add_space(5.0);
                                        }
                                    });
                            }

                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(6.0);

                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [130.0, 28.0],
                                    egui::TextEdit::singleline(&mut self.new_snippet_name)
                                        .hint_text(&self.text.snippet_name),
                                );
                                ui.add_sized(
                                    [250.0, 28.0],
                                    egui::TextEdit::singleline(&mut self.new_snippet_cmd)
                                        .hint_text(&self.text.snippet_cmd),
                                );
                                if ui
                                    .add(primary_btn(&self.text.btn_add_snippet, &p, 28.0))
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
            let editing_id = self.form.editing_id.clone();
            let modal_title = if editing_id.is_some() {
                self.text.edit_server.clone()
            } else {
                self.text.add_server.clone()
            };

            let mut keep_open = self.show_modal;
            let mut should_save = false;
            let mut should_cancel = false;
            let mut should_delete = false;
            let mut browse_key = false;

            egui::Window::new(modal_title)
                .open(&mut keep_open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_min_width(360.0);
                    ui.add_space(4.0);
                    egui::Grid::new("server_form_grid")
                        .num_columns(2)
                        .spacing([12.0, 10.0])
                        .show(ui, |ui| {
                            ui.label(&self.text.field_name);
                            ui.add_sized(
                                [230.0, 28.0],
                                egui::TextEdit::singleline(&mut self.form.name)
                                    .hint_text("My Server"),
                            );
                            ui.end_row();

                            ui.label(&self.text.field_host);
                            ui.add_sized(
                                [230.0, 28.0],
                                egui::TextEdit::singleline(&mut self.form.host)
                                    .hint_text("192.168.1.10"),
                            );
                            ui.end_row();

                            ui.label(&self.text.field_port);
                            ui.add_sized(
                                [230.0, 28.0],
                                egui::TextEdit::singleline(&mut self.form.port),
                            );
                            ui.end_row();

                            ui.label(&self.text.field_username);
                            ui.add_sized(
                                [230.0, 28.0],
                                egui::TextEdit::singleline(&mut self.form.username)
                                    .hint_text("root"),
                            );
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
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        [162.0, 28.0],
                                        egui::TextEdit::singleline(&mut self.form.key_path),
                                    );
                                    if ui
                                        .add(subtle_btn(&self.text.btn_browse, &p, 28.0))
                                        .clicked()
                                    {
                                        browse_key = true;
                                    }
                                });
                                ui.end_row();

                                ui.label(&self.text.field_passphrase);
                                ui.add_sized(
                                    [230.0, 28.0],
                                    egui::TextEdit::singleline(&mut self.form.passphrase)
                                        .password(true)
                                        .hint_text("Optional"),
                                );
                                ui.end_row();
                            } else {
                                ui.label(&self.text.field_password);
                                ui.add_sized(
                                    [230.0, 28.0],
                                    egui::TextEdit::singleline(&mut self.form.password)
                                        .password(true),
                                );
                                ui.end_row();
                            }
                        });

                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        if editing_id.is_some() {
                            if ui
                                .add(ghost_action_btn(&self.text.btn_delete, p.err, 28.0))
                                .clicked()
                            {
                                should_delete = true;
                            }
                        }

                        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(primary_btn(&self.text.btn_save, &p, 28.0)).clicked() {
                                should_save = true;
                            }
                            if ui.add(subtle_btn(&self.text.btn_cancel, &p, 28.0)).clicked() {
                                should_cancel = true;
                            }
                        });
                    });
                });

            self.show_modal = keep_open && !should_cancel;
            if browse_key {
                let tx = self.key_picker_tx.clone();
                std::thread::spawn(move || {
                    if let Some(path) = rfd::FileDialog::new().pick_file() {
                        let _ = tx.send(path.to_string_lossy().to_string());
                    }
                });
            }
            if should_delete {
                if let Some(id) = editing_id {
                    self.delete_server_by_id(&id);
                }
            } else if should_save {
                self.save_form();
            }
        }

        if let Some(action) = pending_action {
            self.handle_action(ctx, action);
        }
    }
}
