use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

const KEYRING_SERVICE: &str = "litessh";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthMethod {
    Password,
    KeyFile { path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerProfile {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth: AuthMethod,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    pub dark_mode: bool,
    pub servers: Vec<ServerProfile>,
}

impl AppConfig {
    fn file_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("litessh").join("servers.json")
    }

    pub fn load() -> Self {
        let path = Self::file_path();
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<Self>(&content) {
                return cfg;
            }
        }
        Self {
            dark_mode: true,
            servers: Vec::new(),
        }
    }

    pub fn save(&self) {
        let path = Self::file_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }

    pub fn save_secret(id: &str, secret: &str) {
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, id) {
            if secret.is_empty() {
                let _ = entry.delete_credential();
            } else {
                let _ = entry.set_password(secret);
            }
        }
    }

    pub fn load_secret(id: &str) -> String {
        keyring::Entry::new(KEYRING_SERVICE, id)
            .ok()
            .and_then(|e| e.get_password().ok())
            .unwrap_or_default()
    }

    pub fn delete_secret(id: &str) {
        if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, id) {
            let _ = entry.delete_credential();
        }
    }
}
