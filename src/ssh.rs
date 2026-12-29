use crate::config::{AuthMethod, ServerProfile};
use crate::sftp::{run_sftp_worker, FileManagerState, SftpCommand};
use crate::terminal::{CellPos, Selection};
use async_trait::async_trait;
use russh::client;
use russh::ChannelMsg;
use russh_keys::key::PublicKey;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::runtime::Handle;
use tokio::sync::mpsc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionStatus {
    Connecting,
    Connected,
    Disconnected(String),
}

pub enum SshCommand {
    Input(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    Disconnect,
}

pub(crate) struct ClientHandler;

#[async_trait]
impl client::Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &PublicKey,
    ) -> Result<bool, Self::Error> {
        Ok(true)
    }
}

pub struct TerminalSession {
    pub profile: ServerProfile,
    pub parser: Arc<Mutex<vt100::Parser>>,
    pub status: Arc<Mutex<SessionStatus>>,
    pub tx: mpsc::UnboundedSender<SshCommand>,
    pub sftp_tx: mpsc::UnboundedSender<SftpCommand>,
    pub fm_state: Arc<Mutex<FileManagerState>>,
    pub last_size: (u16, u16),
    pub scrollback: usize,
    pub scroll_drift: Arc<AtomicUsize>,
    pub pointer_holding: Arc<AtomicBool>,
    pub right_click_armed: bool,
    pub wheel_accum: f32,
    pub auto_scroll_accum: f32,
    pub selection: Option<Selection>,
    pub anchor_cell: Option<CellPos>,
}

impl TerminalSession {
    pub fn connect(
        rt: &Handle,
        ctx: egui::Context,
        profile: ServerProfile,
        secret: String,
        rows: u16,
        cols: u16,
    ) -> Self {
        let parser = Arc::new(Mutex::new(vt100::Parser::new(rows, cols, 10000)));
        let status = Arc::new(Mutex::new(SessionStatus::Connecting));
        let fm_state = Arc::new(Mutex::new(FileManagerState::default()));
        let scroll_drift = Arc::new(AtomicUsize::new(0));
        let pointer_holding = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::unbounded_channel::<SshCommand>();
        let (sftp_tx, sftp_rx) = mpsc::unbounded_channel::<SftpCommand>();

        let parser_clone = Arc::clone(&parser);
        let status_clone = Arc::clone(&status);
        let fm_clone = Arc::clone(&fm_state);
        let drift_clone = Arc::clone(&scroll_drift);
        let hold_clone = Arc::clone(&pointer_holding);
        let profile_clone = profile.clone();

        rt.spawn(async move {
            let result = run_session(
                profile_clone,
                secret,
                rows,
                cols,
                Arc::clone(&parser_clone),
                Arc::clone(&status_clone),
                rx,
                sftp_rx,
                fm_clone,
                drift_clone,
                hold_clone,
                ctx.clone(),
            )
            .await;

            let reason = match result {
                Ok(()) => "Session closed".to_string(),
                Err(err) => err,
            };

            if let Ok(mut st) = status_clone.lock() {
                *st = SessionStatus::Disconnected(reason);
            }
            ctx.request_repaint();
        });

        Self {
            profile,
            parser,
            status,
            tx,
            sftp_tx,
            fm_state,
            last_size: (rows, cols),
            scrollback: 0,
            scroll_drift,
            pointer_holding,
            right_click_armed: false,
            wheel_accum: 0.0,
            auto_scroll_accum: 0.0,
            selection: None,
            anchor_cell: None,
        }
    }

    pub fn reconnect(&mut self, rt: &Handle, ctx: egui::Context, secret: String) {
        self.disconnect();
        let (rows, cols) = self.last_size;
        let fresh = Self::connect(rt, ctx, self.profile.clone(), secret, rows, cols);
        self.parser = fresh.parser;
        self.status = fresh.status;
        self.tx = fresh.tx;
        self.sftp_tx = fresh.sftp_tx;
        self.fm_state = fresh.fm_state;
        self.scrollback = 0;
        self.scroll_drift = fresh.scroll_drift;
        self.pointer_holding = fresh.pointer_holding;
        self.right_click_armed = false;
        self.wheel_accum = 0.0;
        self.auto_scroll_accum = 0.0;
        self.selection = None;
        self.anchor_cell = None;
    }

    pub fn send_input(&self, data: Vec<u8>) {
        let _ = self.tx.send(SshCommand::Input(data));
    }

    pub fn send_sftp(&self, cmd: SftpCommand) {
        let _ = self.sftp_tx.send(cmd);
    }

    pub fn resize(&mut self, rows: u16, cols: u16) {
        if self.last_size == (rows, cols) {
            return;
        }
        self.last_size = (rows, cols);
        self.selection = None;
        self.anchor_cell = None;
        if let Ok(mut p) = self.parser.lock() {
            p.set_size(rows, cols);
        }
        let _ = self.tx.send(SshCommand::Resize { cols, rows });
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(SshCommand::Disconnect);
    }

    pub fn status(&self) -> SessionStatus {
        self.status
            .lock()
            .map(|s| s.clone())
            .unwrap_or(SessionStatus::Disconnected("Unknown".to_string()))
    }
}

async fn run_session(
    profile: ServerProfile,
    secret: String,
    rows: u16,
    cols: u16,
    parser: Arc<Mutex<vt100::Parser>>,
    status: Arc<Mutex<SessionStatus>>,
    mut rx: mpsc::UnboundedReceiver<SshCommand>,
    sftp_rx: mpsc::UnboundedReceiver<SftpCommand>,
    fm_state: Arc<Mutex<FileManagerState>>,
    scroll_drift: Arc<AtomicUsize>,
    pointer_holding: Arc<AtomicBool>,
    ctx: egui::Context,
) -> Result<(), String> {
    let mut cfg = client::Config::default();
    cfg.keepalive_interval = Some(Duration::from_secs(30));
    cfg.keepalive_max = 3;

    let addr = (profile.host.as_str(), profile.port);
    let mut handle = tokio::time::timeout(
        Duration::from_secs(15),
        client::connect(Arc::new(cfg), addr, ClientHandler),
    )
    .await
    .map_err(|_| "Connection timed out".to_string())?
    .map_err(|e| format!("Connection failed: {e}"))?;

    let authed = match &profile.auth {
        AuthMethod::Password => handle
            .authenticate_password(profile.username.clone(), secret.clone())
            .await
            .map_err(|e| format!("Auth error: {e}"))?,
        AuthMethod::KeyFile { path } => {
            let pass = if secret.is_empty() {
                None
            } else {
                Some(secret.as_str())
            };
            let key_pair = russh_keys::load_secret_key(path, pass)
                .map_err(|e| format!("Key load error: {e}"))?;
            handle
                .authenticate_publickey(profile.username.clone(), Arc::new(key_pair))
                .await
                .map_err(|e| format!("Key auth error: {e}"))?
        }
    };

    if !authed {
        return Err("Authentication rejected".to_string());
    }

    let handle = Arc::new(handle);

    let mut channel = handle
        .channel_open_session()
        .await
        .map_err(|e| format!("Channel open error: {e}"))?;

    channel
        .request_pty(
            false,
            "xterm-256color",
            cols as u32,
            rows as u32,
            0,
            0,
            &[],
        )
        .await
        .map_err(|e| format!("PTY request error: {e}"))?;

    channel
        .request_shell(false)
        .await
        .map_err(|e| format!("Shell request error: {e}"))?;

    let sftp_handle = Arc::clone(&handle);
    let sftp_ctx = ctx.clone();
    let sftp_task = tokio::spawn(async move {
        run_sftp_worker(sftp_handle, sftp_rx, fm_state, sftp_ctx).await;
    });

    if let Ok(mut st) = status.lock() {
        *st = SessionStatus::Connected;
    }
    ctx.request_repaint();

    loop {
        tokio::select! {
            msg = channel.wait() => {
                match msg {
                    Some(ChannelMsg::Data { ref data })
                    | Some(ChannelMsg::ExtendedData { ref data, .. }) => {
                        if let Ok(mut p) = parser.lock() {
                            let prev_sb = p.screen().scrollback();
                            let hold = pointer_holding.load(Ordering::Relaxed);
                            p.set_scrollback(usize::MAX);
                            let prev_max = p.screen().scrollback();
                            p.set_scrollback(prev_sb);
                            p.process(data);
                            p.set_scrollback(usize::MAX);
                            let new_max = p.screen().scrollback();
                            let delta = new_max.saturating_sub(prev_max);
                            if prev_sb > 0 || hold {
                                p.set_scrollback((prev_sb + delta).min(new_max));
                            } else {
                                p.set_scrollback(0);
                            }
                            if delta > 0 {
                                scroll_drift.fetch_add(delta, Ordering::Relaxed);
                            }
                        }
                        ctx.request_repaint();
                    }
                    Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => {
                        break;
                    }
                    _ => {}
                }
            }
            cmd = rx.recv() => {
                match cmd {
                    Some(SshCommand::Input(bytes)) => {
                        if channel.data(&bytes[..]).await.is_err() {
                            break;
                        }
                    }
                    Some(SshCommand::Resize { cols, rows }) => {
                        let _ = channel.window_change(cols as u32, rows as u32, 0, 0).await;
                    }
                    Some(SshCommand::Disconnect) | None => {
                        let _ = channel.eof().await;
                        let _ = channel.close().await;
                        break;
                    }
                }
            }
        }
    }

    sftp_task.abort();
    Ok(())
}
