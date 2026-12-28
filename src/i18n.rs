use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct TextConfig {
    pub app_title: String,
    pub servers: String,
    pub search_servers: String,
    pub add_server: String,
    pub edit_server: String,
    pub no_servers: String,
    pub no_matches: String,
    pub empty_title: String,
    pub empty_subtitle: String,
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
    pub btn_commands: String,
    pub btn_reconnect: String,
    pub btn_copy: String,
    pub btn_clear: String,
    pub status_connecting: String,
    pub status_connected: String,
    pub status_disconnected: String,
    pub palette_title: String,
    pub palette_hint: String,
    pub palette_empty: String,
    pub snippet_name: String,
    pub snippet_cmd: String,
    pub btn_add_snippet: String,
    pub hint_shortcuts: String,
}

impl TextConfig {
    pub fn load() -> Self {
        let raw = include_str!("../assets/text.json");
        serde_json::from_str(raw).expect("invalid text.json")
    }
}
