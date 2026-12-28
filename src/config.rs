use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

const KEYRING_SERVICE: &str = "litessh";

fn default_dark_mode() -> bool {
    true
}

fn default_font_size() -> f32 {
    14.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Black,
    Dark,
    Light,
}

impl ThemeMode {
    pub fn is_dark(self) -> bool {
        self != ThemeMode::Light
    }

    pub fn next(self) -> Self {
        match self {
            ThemeMode::Black => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Black,
        }
    }
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snippet {
    pub id: String,
    pub name: String,
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub theme: Option<ThemeMode>,
    #[serde(default = "default_dark_mode")]
    pub dark_mode: bool,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default)]
    pub servers: Vec<ServerProfile>,
    #[serde(default)]
    pub snippets: Vec<Snippet>,
    #[serde(default)]
    pub snippets_initialized: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: Some(ThemeMode::Black),
            dark_mode: true,
            font_size: 14.0,
            servers: Vec::new(),
            snippets: Self::default_snippets(),
            snippets_initialized: true,
        }
    }
}

impl AppConfig {
    fn default_snippets() -> Vec<Snippet> {
        vec![
            Snippet {
                id: Uuid::new_v4().to_string(),
                name: "System Monitor".to_string(),
                command: "htop".to_string(),
            },
            Snippet {
                id: Uuid::new_v4().to_string(),
                name: "Disk Space".to_string(),
                command: "df -h".to_string(),
            },
            Snippet {
                id: Uuid::new_v4().to_string(),
                name: "Memory Usage".to_string(),
                command: "free -h".to_string(),
            },
            Snippet {
                id: Uuid::new_v4().to_string(),
                name: "Open Ports".to_string(),
                command: "ss -tulpn".to_string(),
            },
        ]
    }

    pub fn theme_mode(&self) -> ThemeMode {
        if let Some(t) = self.theme {
            t
        } else if self.dark_mode {
            ThemeMode::Black
        } else {
            ThemeMode::Light
        }
    }

    pub fn cycle_theme(&mut self) -> ThemeMode {
        let next = self.theme_mode().next();
        self.theme = Some(next);
        self.dark_mode = next.is_dark();
        self.save();
        next
    }

    fn file_path() -> PathBuf {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        base.join("litessh").join("servers.json")
    }

    pub fn load() -> Self {
        let path = Self::file_path();
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<Self>(&content) {
                cfg.font_size = cfg.font_size.clamp(11.0, 22.0);
                if cfg.theme.is_none() {
                    cfg.theme = Some(if cfg.dark_mode {
                        ThemeMode::Black
                    } else {
                        ThemeMode::Light
                    });
                }
                if !cfg.snippets_initialized {
                    cfg.snippets = Self::default_snippets();
                    cfg.snippets_initialized = true;
                }
                return cfg;
            }
        }
        Self::default()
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
