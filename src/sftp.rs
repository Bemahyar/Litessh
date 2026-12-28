use crate::ssh::ClientHandler;
use russh::client::Handle;
use russh_sftp::client::SftpSession;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

const MAX_EDIT_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Clone)]
pub struct RemoteEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size: u64,
    pub permissions: u32,
}

#[derive(Debug, Clone)]
pub struct EditorPayload {
    pub path: String,
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone, Default)]
pub struct FileManagerState {
    pub current_path: String,
    pub entries: Vec<RemoteEntry>,
    pub loading: bool,
    pub busy_message: Option<String>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub initialized: bool,
    pub pending_editor: Option<EditorPayload>,
}

pub enum SftpCommand {
    Init,
    List(String),
    Upload {
        local_paths: Vec<PathBuf>,
        remote_dir: String,
    },
    Download {
        remote_path: String,
        local_path: PathBuf,
    },
    CreateDir {
        parent_dir: String,
        name: String,
    },
    CreateFile {
        parent_dir: String,
        name: String,
    },
    Rename {
        parent_dir: String,
        old_path: String,
        new_name: String,
    },
    Delete {
        parent_dir: String,
        path: String,
        is_dir: bool,
    },
    ReadFile {
        path: String,
        name: String,
    },
    WriteFile {
        parent_dir: String,
        path: String,
        content: String,
    },
}

pub fn join_remote_path(dir: &str, name: &str) -> String {
    let trimmed = dir.trim_end_matches('/');
    if trimmed.is_empty() {
        format!("/{name}")
    } else {
        format!("{trimmed}/{name}")
    }
}

pub fn parent_remote_path(dir: &str) -> String {
    let trimmed = dir.trim_end_matches('/');
    if trimmed.is_empty() {
        return "/".to_string();
    }
    match trimmed.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(pos) => trimmed[..pos].to_string(),
    }
}

pub fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub async fn run_sftp_worker(
    handle: Arc<Handle<ClientHandler>>,
    mut rx: mpsc::UnboundedReceiver<SftpCommand>,
    state: Arc<Mutex<FileManagerState>>,
    ctx: egui::Context,
) {
    let mut sftp: Option<SftpSession> = None;

    while let Some(cmd) = rx.recv().await {
        if sftp.is_none() {
            set_busy(&state, &ctx, "Opening SFTP...");
            match open_sftp(&handle).await {
                Ok(session) => {
                    sftp = Some(session);
                }
                Err(err) => {
                    set_error(&state, &ctx, err);
                    continue;
                }
            }
        }

        let Some(client) = sftp.as_ref() else {
            continue;
        };

        match cmd {
            SftpCommand::Init => {
                set_busy(&state, &ctx, "Loading...");
                let start_path = client
                    .canonicalize(".")
                    .await
                    .unwrap_or_else(|_| "/".to_string());
                refresh_dir(client, start_path.as_str(), &state, &ctx, None).await;
            }
            SftpCommand::List(path) => {
                set_busy(&state, &ctx, "Loading...");
                let target = if path.trim().is_empty() {
                    "/".to_string()
                } else {
                    path.trim().to_string()
                };
                refresh_dir(client, target.as_str(), &state, &ctx, None).await;
            }
            SftpCommand::Upload {
                local_paths,
                remote_dir,
            } => {
                let target_dir = resolve_dir(client, remote_dir.as_str()).await;
                let total = local_paths.len();
                let mut uploaded = 0usize;
                let mut last_err: Option<String> = None;

                for (i, local_path) in local_paths.iter().enumerate() {
                    let Some(file_name) = local_path.file_name().and_then(|n| n.to_str()) else {
                        continue;
                    };
                    set_busy(
                        &state,
                        &ctx,
                        &format!("Uploading ({}/{}) {}...", i + 1, total, file_name),
                    );
                    let remote_path = join_remote_path(target_dir.as_str(), file_name);
                    match upload_one(client, local_path, remote_path.as_str()).await {
                        Ok(()) => uploaded += 1,
                        Err(e) => {
                            last_err = Some(e);
                            break;
                        }
                    }
                }

                if let Some(err) = last_err {
                    set_error(&state, &ctx, err);
                } else {
                    let msg = if uploaded == 1 {
                        "Uploaded 1 file.".to_string()
                    } else {
                        format!("Uploaded {uploaded} files.")
                    };
                    refresh_dir(client, target_dir.as_str(), &state, &ctx, Some(msg)).await;
                }
            }
            SftpCommand::Download {
                remote_path,
                local_path,
            } => {
                let name = remote_path
                    .rsplit('/')
                    .next()
                    .unwrap_or(remote_path.as_str())
                    .to_string();
                set_busy(&state, &ctx, &format!("Downloading {name}..."));
                match download_one(client, remote_path.as_str(), &local_path).await {
                    Ok(()) => {
                        set_notice(&state, &ctx, format!("Saved {name}."));
                    }
                    Err(err) => {
                        set_error(&state, &ctx, err);
                    }
                }
            }
            SftpCommand::CreateDir { parent_dir, name } => {
                let clean = name.trim();
                if clean.is_empty() {
                    continue;
                }
                let target = join_remote_path(parent_dir.as_str(), clean);
                set_busy(&state, &ctx, "Creating folder...");
                match client.create_dir(target.as_str()).await {
                    Ok(()) => {
                        refresh_dir(
                            client,
                            parent_dir.as_str(),
                            &state,
                            &ctx,
                            Some(format!("Created {clean}.")),
                        )
                        .await;
                    }
                    Err(e) => set_error(&state, &ctx, format!("Create folder failed: {e}")),
                }
            }
            SftpCommand::CreateFile { parent_dir, name } => {
                let clean = name.trim();
                if clean.is_empty() {
                    continue;
                }
                let target = join_remote_path(parent_dir.as_str(), clean);
                set_busy(&state, &ctx, "Creating file...");
                match create_empty_file(client, target.as_str()).await {
                    Ok(()) => {
                        refresh_dir(
                            client,
                            parent_dir.as_str(),
                            &state,
                            &ctx,
                            Some(format!("Created {clean}.")),
                        )
                        .await;
                    }
                    Err(err) => set_error(&state, &ctx, err),
                }
            }
            SftpCommand::Rename {
                parent_dir,
                old_path,
                new_name,
            } => {
                let clean = new_name.trim();
                if clean.is_empty() {
                    continue;
                }
                let new_path = join_remote_path(parent_dir.as_str(), clean);
                set_busy(&state, &ctx, "Renaming...");
                match client.rename(old_path.as_str(), new_path.as_str()).await {
                    Ok(()) => {
                        refresh_dir(
                            client,
                            parent_dir.as_str(),
                            &state,
                            &ctx,
                            Some(format!("Renamed to {clean}.")),
                        )
                        .await;
                    }
                    Err(e) => set_error(&state, &ctx, format!("Rename failed: {e}")),
                }
            }
            SftpCommand::Delete {
                parent_dir,
                path,
                is_dir,
            } => {
                set_busy(&state, &ctx, "Deleting...");
                let res = if is_dir {
                    remove_dir_recursive(client, path.as_str()).await
                } else {
                    client
                        .remove_file(path.as_str())
                        .await
                        .map_err(|e| format!("Delete failed: {e}"))
                };
                match res {
                    Ok(()) => {
                        refresh_dir(
                            client,
                            parent_dir.as_str(),
                            &state,
                            &ctx,
                            Some("Deleted.".to_string()),
                        )
                        .await;
                    }
                    Err(err) => set_error(&state, &ctx, err),
                }
            }
            SftpCommand::ReadFile { path, name } => {
                set_busy(&state, &ctx, &format!("Opening {name}..."));
                match read_text_file(client, path.as_str()).await {
                    Ok(content) => {
                        if let Ok(mut st) = state.lock() {
                            st.loading = false;
                            st.busy_message = None;
                            st.error = None;
                            st.pending_editor = Some(EditorPayload {
                                path,
                                name,
                                content,
                            });
                        }
                        ctx.request_repaint();
                    }
                    Err(err) => set_error(&state, &ctx, err),
                }
            }
            SftpCommand::WriteFile {
                parent_dir,
                path,
                content,
            } => {
                set_busy(&state, &ctx, "Saving file...");
                match write_text_file(client, path.as_str(), content.as_str()).await {
                    Ok(()) => {
                        let name = path.rsplit('/').next().unwrap_or(path.as_str());
                        refresh_dir(
                            client,
                            parent_dir.as_str(),
                            &state,
                            &ctx,
                            Some(format!("Saved {name}.")),
                        )
                        .await;
                    }
                    Err(err) => set_error(&state, &ctx, err),
                }
            }
        }
    }
}

async fn open_sftp(handle: &Handle<ClientHandler>) -> Result<SftpSession, String> {
    let channel = handle
        .channel_open_session()
        .await
        .map_err(|e| format!("SFTP channel error: {e}"))?;
    channel
        .request_subsystem(true, "sftp")
        .await
        .map_err(|e| format!("SFTP subsystem error: {e}"))?;
    SftpSession::new(channel.into_stream())
        .await
        .map_err(|e| format!("SFTP init error: {e}"))
}

async fn resolve_dir(client: &SftpSession, dir: &str) -> String {
    if !dir.trim().is_empty() {
        return dir.trim().to_string();
    }
    client
        .canonicalize(".")
        .await
        .unwrap_or_else(|_| "/".to_string())
}

async fn refresh_dir(
    client: &SftpSession,
    path: &str,
    state: &Arc<Mutex<FileManagerState>>,
    ctx: &egui::Context,
    notice: Option<String>,
) {
    let resolved = client
        .canonicalize(path)
        .await
        .unwrap_or_else(|_| path.to_string());

    match list_entries(client, resolved.as_str()).await {
        Ok(entries) => {
            if let Ok(mut st) = state.lock() {
                st.current_path = resolved;
                st.entries = entries;
                st.loading = false;
                st.busy_message = None;
                st.error = None;
                st.notice = notice;
                st.initialized = true;
            }
        }
        Err(err) => {
            if let Ok(mut st) = state.lock() {
                st.loading = false;
                st.busy_message = None;
                st.error = Some(err);
                st.initialized = true;
            }
        }
    }
    ctx.request_repaint();
}

async fn list_entries(client: &SftpSession, path: &str) -> Result<Vec<RemoteEntry>, String> {
    let dir = client
        .read_dir(path)
        .await
        .map_err(|e| format!("Cannot read {path}: {e}"))?;

    let mut items = Vec::new();
    for entry in dir {
        let name = entry.file_name();
        if name == "." || name == ".." {
            continue;
        }
        let full_path = join_remote_path(path, name.as_str());
        let ft = entry.file_type();
        let is_symlink = ft.is_symlink();
        let mut is_dir = ft.is_dir();
        let meta = entry.metadata();
        let mut size = meta.size.unwrap_or(0);
        let permissions = meta.permissions.unwrap_or(0);

        if is_symlink {
            if let Ok(target_meta) = client.metadata(full_path.as_str()).await {
                let mode = target_meta.permissions.unwrap_or(0);
                if (mode & 0o170000) == 0o040000 {
                    is_dir = true;
                }
                if let Some(s) = target_meta.size {
                    size = s;
                }
            }
        }

        items.push(RemoteEntry {
            name,
            path: full_path,
            is_dir,
            is_symlink,
            size,
            permissions,
        });
    }

    items.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(items)
}

async fn upload_one(
    client: &SftpSession,
    local_path: &PathBuf,
    remote_path: &str,
) -> Result<(), String> {
    let mut local = tokio::fs::File::open(local_path)
        .await
        .map_err(|e| format!("Read local file failed: {e}"))?;
    let mut remote = client
        .create(remote_path)
        .await
        .map_err(|e| format!("Create remote file failed: {e}"))?;
    tokio::io::copy(&mut local, &mut remote)
        .await
        .map_err(|e| format!("Upload error: {e}"))?;
    remote
        .flush()
        .await
        .map_err(|e| format!("Flush error: {e}"))?;
    remote
        .shutdown()
        .await
        .map_err(|e| format!("Close remote error: {e}"))?;
    Ok(())
}

async fn download_one(
    client: &SftpSession,
    remote_path: &str,
    local_path: &PathBuf,
) -> Result<(), String> {
    let mut remote = client
        .open(remote_path)
        .await
        .map_err(|e| format!("Open remote file failed: {e}"))?;
    let mut local = tokio::fs::File::create(local_path)
        .await
        .map_err(|e| format!("Create local file failed: {e}"))?;
    tokio::io::copy(&mut remote, &mut local)
        .await
        .map_err(|e| format!("Download error: {e}"))?;
    local
        .flush()
        .await
        .map_err(|e| format!("Flush local error: {e}"))?;
    Ok(())
}

async fn create_empty_file(client: &SftpSession, path: &str) -> Result<(), String> {
    let mut remote = client
        .create(path)
        .await
        .map_err(|e| format!("Create file failed: {e}"))?;
    remote
        .shutdown()
        .await
        .map_err(|e| format!("Close file failed: {e}"))?;
    Ok(())
}

async fn read_text_file(client: &SftpSession, path: &str) -> Result<String, String> {
    let remote = client
        .open(path)
        .await
        .map_err(|e| format!("Open file failed: {e}"))?;
    let mut buf = Vec::new();
    let mut limited = remote.take(MAX_EDIT_BYTES + 1);
    limited
        .read_to_end(&mut buf)
        .await
        .map_err(|e| format!("Read file failed: {e}"))?;
    if buf.len() as u64 > MAX_EDIT_BYTES {
        return Err("File is larger than 1 MB. Download it instead.".to_string());
    }
    String::from_utf8(buf).map_err(|_| "Binary file cannot be opened in text editor.".to_string())
}

async fn write_text_file(client: &SftpSession, path: &str, content: &str) -> Result<(), String> {
    let mut remote = client
        .create(path)
        .await
        .map_err(|e| format!("Write file failed: {e}"))?;
    remote
        .write_all(content.as_bytes())
        .await
        .map_err(|e| format!("Write failed: {e}"))?;
    remote
        .flush()
        .await
        .map_err(|e| format!("Flush failed: {e}"))?;
    remote
        .shutdown()
        .await
        .map_err(|e| format!("Close failed: {e}"))?;
    Ok(())
}

async fn remove_dir_recursive(client: &SftpSession, root: &str) -> Result<(), String> {
    let mut stack = vec![root.to_string()];
    let mut dirs_to_remove = Vec::new();

    while let Some(dir) = stack.pop() {
        dirs_to_remove.push(dir.clone());
        let entries = client
            .read_dir(dir.as_str())
            .await
            .map_err(|e| format!("Read dir failed: {e}"))?;
        for entry in entries {
            let name = entry.file_name();
            if name == "." || name == ".." {
                continue;
            }
            let full = join_remote_path(dir.as_str(), name.as_str());
            if entry.file_type().is_dir() {
                stack.push(full);
            } else {
                client
                    .remove_file(full.as_str())
                    .await
                    .map_err(|e| format!("Delete file failed: {e}"))?;
            }
        }
    }

    for dir in dirs_to_remove.into_iter().rev() {
        client
            .remove_dir(dir.as_str())
            .await
            .map_err(|e| format!("Delete folder failed: {e}"))?;
    }

    Ok(())
}

fn set_busy(state: &Arc<Mutex<FileManagerState>>, ctx: &egui::Context, msg: &str) {
    if let Ok(mut st) = state.lock() {
        st.loading = true;
        st.busy_message = Some(msg.to_string());
        st.error = None;
    }
    ctx.request_repaint();
}

fn set_error(state: &Arc<Mutex<FileManagerState>>, ctx: &egui::Context, err: String) {
    if let Ok(mut st) = state.lock() {
        st.loading = false;
        st.busy_message = None;
        st.error = Some(err);
    }
    ctx.request_repaint();
}

fn set_notice(state: &Arc<Mutex<FileManagerState>>, ctx: &egui::Context, msg: String) {
    if let Ok(mut st) = state.lock() {
        st.loading = false;
        st.busy_message = None;
        st.error = None;
        st.notice = Some(msg);
    }
    ctx.request_repaint();
}
