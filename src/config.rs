//! Portable configuration resolution and persistence.
//! Never embeds user-specific hardcoded paths.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub hotkey: String,
    pub invoke_prefix: String,
    pub target_processes: Vec<String>,
    pub extra_skill_dirs: Vec<String>,
    pub filter_mode: String,
    pub skill_prefixes: Vec<String>,
    pub language: String,
    pub theme: String,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub auto_peek_line: bool,
    pub paste_delay_ms: u64,
    pub codex_auto_tab: bool,
    pub codex_char_delay_ms: u64,
    pub codex_tab_delay_ms: u64,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            hotkey: "Alt+M".to_string(),
            invoke_prefix: "/".to_string(),
            target_processes: vec![
                "Orca.exe".to_string(),
                "WindowsTerminal.exe".to_string(),
                "Code.exe".to_string(),
                "Cursor.exe".to_string(),
            ],
            extra_skill_dirs: Vec::new(),
            filter_mode: "all".to_string(),
            skill_prefixes: Vec::new(),
            language: "vi".to_string(),
            theme: "dark".to_string(),
            include: Vec::new(),
            exclude: Vec::new(),
            auto_peek_line: true,
            paste_delay_ms: 40,
            codex_auto_tab: false,
            codex_char_delay_ms: 18,
            codex_tab_delay_ms: 120,
        }
    }
}

impl AppConfig {
    pub fn normalized_prefix(&self) -> char {
        if self.invoke_prefix.trim() == "$" {
            '$'
        } else {
            '/'
        }
    }

    pub fn is_light_theme(&self) -> bool {
        self.theme.trim().eq_ignore_ascii_case("light")
    }
}

/// Resolve portable config path:
/// 1. `<exe_dir>/config.json` if it already exists or `<exe_dir>` is writable.
/// 2. Fallback to `%APPDATA%\agent-skill-palette\config.json`.
pub fn resolve_config_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let candidate = dir.join("config.json");
        if candidate.is_file() || is_dir_writable(dir) {
            return candidate;
        }
    }

    if let Ok(appdata) = std::env::var("APPDATA") {
        let dir = PathBuf::from(appdata).join("agent-skill-palette");
        let _ = fs::create_dir_all(&dir);
        return dir.join("config.json");
    }

    PathBuf::from("config.json")
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(".agent-skill-palette-write-test");
    match fs::OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

pub fn load_or_create_config(path: &Path) -> AppConfig {
    if path.is_file()
        && let Ok(raw) = fs::read_to_string(path)
        && let Ok(cfg) = serde_json::from_str::<AppConfig>(&raw)
    {
        return cfg;
    }

    let cfg = AppConfig::default();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(pretty) = serde_json::to_string_pretty(&cfg) {
        let _ = fs::write(path, format!("{pretty}\n"));
    }
    cfg
}

pub fn save_invoke_prefix(path: &Path, prefix: char) {
    let mut cfg = load_or_create_config(path);
    cfg.invoke_prefix = if prefix == '$' { "$" } else { "/" }.to_string();
    if let Ok(pretty) = serde_json::to_string_pretty(&cfg) {
        let _ = fs::write(path, format!("{pretty}\n"));
    }
}

pub fn save_language(path: &Path, use_vi: bool) {
    let mut cfg = load_or_create_config(path);
    cfg.language = if use_vi { "vi" } else { "en" }.to_string();
    if let Ok(pretty) = serde_json::to_string_pretty(&cfg) {
        let _ = fs::write(path, format!("{pretty}\n"));
    }
}

pub fn save_theme(path: &Path, is_light: bool) {
    let mut cfg = load_or_create_config(path);
    cfg.theme = if is_light { "light" } else { "dark" }.to_string();
    if let Ok(pretty) = serde_json::to_string_pretty(&cfg) {
        let _ = fs::write(path, format!("{pretty}\n"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_has_no_personal_paths() {
        let cfg = AppConfig::default();
        let json = serde_json::to_string(&cfg).expect("serialize default config");
        assert!(!json.contains("LONG"));
        assert!(!json.contains("F:\\"));
        assert_eq!(cfg.hotkey, "Alt+M");
        assert_eq!(cfg.normalized_prefix(), '/');
        assert!(cfg.skill_prefixes.is_empty());
        assert_eq!(
            cfg.target_processes,
            vec!["Orca.exe", "WindowsTerminal.exe", "Code.exe", "Cursor.exe"]
        );
    }
}
