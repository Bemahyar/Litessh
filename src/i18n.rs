use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct TextConfig {
    pub app_title: String,
    pub servers: String,
    pub add_server: String,
    pub edit_server: String,
    pub no_servers: String,
    pub empty_state: String,
    pub field_name: String,
    pub field_host: String,
    pub field_port: String,
    pub field_username: String,
    pub field_auth: String,
    pub auth_password: String,
    pub auth_key: String,
    pub field_password: String,
    pub field_key_path: String,
    pub field_passphrase: String,
    pub btn_save: String,
    pub btn_cancel: String,
    pub btn_delete: String,
    pub btn_theme_dark: String,
    pub btn_theme_light: String,
    pub btn_sidebar: String,
    pub status_connecting: String,
    pub status_connected: String,
    pub status_disconnected: String,
}

impl TextConfig {
    pub fn load() -> Self {
        let raw = include_str!("../assets/text.json");
        serde_json::from_str(raw).expect("invalid text.json")
    }
}
