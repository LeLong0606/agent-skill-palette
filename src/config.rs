//! Portable configuration resolution and persistence.
//! Never embeds user-specific hardcoded paths.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub hotkey: String,
    pub invoke_prefix: String,
    pub target_processes: Vec<String>,
    pub extra_skill_dirs: Vec<String>,
    pub workspace_roots: Vec<String>,
    pub peek_exclude_processes: Vec<String>,
    pub filter_mode: String,
    pub skill_prefixes: Vec<String>,
    pub language: String,
    pub theme: String,
    pub show_non_invocable: bool,
    pub track_frecency: bool,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    pub aliases: HashMap<String, String>,
    pub auto_peek_line: bool,
    pub cursor_between_skill_and_flags: bool,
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
            workspace_roots: Vec::new(),
            peek_exclude_processes: Vec::new(),
            filter_mode: "all".to_string(),
            skill_prefixes: Vec::new(),
            language: "vi".to_string(),
            theme: "dark".to_string(),
            show_non_invocable: false,
            track_frecency: true,
            include: Vec::new(),
            exclude: Vec::new(),
            aliases: HashMap::new(),
            auto_peek_line: false,
            cursor_between_skill_and_flags: true,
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

    pub fn index_key(&self) -> IndexConfigKey {
        IndexConfigKey {
            extra_skill_dirs: self.extra_skill_dirs.clone(),
            filter_mode: self.filter_mode.clone(),
            skill_prefixes: self.skill_prefixes.clone(),
            show_non_invocable: self.show_non_invocable,
            include: self.include.clone(),
            exclude: self.exclude.clone(),
        }
    }
}

/// Subset of `AppConfig` fields that affect global skill discovery or filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexConfigKey {
    pub extra_skill_dirs: Vec<String>,
    pub filter_mode: String,
    pub skill_prefixes: Vec<String>,
    pub show_non_invocable: bool,
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

pub type FileStamp = (u128, u64);
type SelfWritePair = (Option<FileStamp>, Option<FileStamp>);
type SharedStateInner = (PathBuf, Option<FileStamp>, StateStore);

pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((modified, meta.len()))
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

pub fn try_load_config(path: &Path) -> Option<AppConfig> {
    let raw = fs::read_to_string(path).ok()?;
    let cleaned = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    serde_json::from_str::<AppConfig>(cleaned).ok()
}

pub fn load_or_create_config(path: &Path) -> AppConfig {
    if path.is_file() {
        // Never overwrite an existing config.json if reading or JSON parsing fails.
        return try_load_config(path).unwrap_or_default();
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

fn self_write_stamps() -> &'static Mutex<SelfWritePair> {
    static STAMPS: OnceLock<Mutex<SelfWritePair>> = OnceLock::new();
    STAMPS.get_or_init(|| Mutex::new((None, None)))
}

fn record_self_write_stamp(is_state: bool, stamp: Option<(u128, u64)>) {
    if let Ok(mut guard) = self_write_stamps().lock() {
        if is_state {
            guard.1 = stamp;
        } else {
            guard.0 = stamp;
        }
    }
}

pub fn is_expected_self_write(path: &Path, is_state: bool) -> bool {
    let Some(cur) = file_stamp(path) else {
        return false;
    };
    self_write_stamps()
        .lock()
        .map(|g| {
            let expected = if is_state { g.1 } else { g.0 };
            expected == Some(cur)
        })
        .unwrap_or(false)
}

fn to_wide_null(path: &Path) -> Vec<u16> {
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide
}

fn atomic_write_string(path: &Path, content: &str, is_state: bool) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!(
        ".{}.{stamp}.{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("data"),
        std::process::id()
    ));
    if fs::write(&tmp, content).is_ok() {
        let tmp_w = to_wide_null(&tmp);
        let dst_w = to_wide_null(path);
        let moved = unsafe {
            MoveFileExW(
                tmp_w.as_ptr(),
                dst_w.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            ) != 0
        };
        if !moved {
            let _ = fs::write(path, content);
            let _ = fs::remove_file(&tmp);
        }
        record_self_write_stamp(is_state, file_stamp(path));
    }
}

pub struct CachedConfig {
    path: PathBuf,
    last_stamp: Option<(u128, u64)>,
    cached: AppConfig,
}

impl CachedConfig {
    pub fn new(path: PathBuf, initial: AppConfig) -> Self {
        let last_stamp = file_stamp(&path);
        Self {
            path,
            last_stamp,
            cached: initial,
        }
    }

    pub fn load_if_changed(&mut self, force: bool) -> (AppConfig, bool) {
        let stamp = file_stamp(&self.path);
        if !force && stamp.is_some() && stamp == self.last_stamp {
            return (self.cached.clone(), false);
        }
        let next = if self.path.is_file() {
            let Some(parsed) = try_load_config(&self.path) else {
                self.last_stamp = stamp;
                return (self.cached.clone(), false);
            };
            parsed
        } else {
            load_or_create_config(&self.path)
        };
        let updated_stamp = file_stamp(&self.path);
        let changed = self.cached != next || force;
        self.cached = next.clone();
        self.last_stamp = updated_stamp;
        (next, changed)
    }

    pub fn current(&self) -> &AppConfig {
        &self.cached
    }
}

fn mutate_existing_or_create_config(path: &Path, mutate: impl FnOnce(&mut AppConfig)) {
    let mut cfg = if path.is_file() {
        let Some(existing) = try_load_config(path) else {
            return;
        };
        existing
    } else {
        AppConfig::default()
    };
    mutate(&mut cfg);
    if let Ok(pretty) = serde_json::to_string_pretty(&cfg) {
        atomic_write_string(path, &format!("{pretty}\n"), false);
    }
}

pub fn save_invoke_prefix(path: &Path, prefix: char) {
    mutate_existing_or_create_config(path, |cfg| {
        cfg.invoke_prefix = if prefix == '$' { "$" } else { "/" }.to_string();
    });
}

pub fn save_language(path: &Path, use_vi: bool) {
    mutate_existing_or_create_config(path, |cfg| {
        cfg.language = if use_vi { "vi" } else { "en" }.to_string();
    });
}

pub fn save_theme(path: &Path, is_light: bool) {
    mutate_existing_or_create_config(path, |cfg| {
        cfg.theme = if is_light { "light" } else { "dark" }.to_string();
    });
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkillUsage {
    pub count: u32,
    pub last_used_secs: u64,
    pub pinned: bool,
}

/// Separate per-app state file (`state.json`) storing frecency and pins.
/// Never touches installed `SKILL.md` folders or `config.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StateStore {
    pub skills: HashMap<String, SkillUsage>,
}

pub fn resolve_state_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("state.json")
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl StateStore {
    pub fn load(path: &Path) -> Self {
        if path.is_file()
            && let Ok(raw) = fs::read_to_string(path)
        {
            let cleaned = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
            if let Ok(store) = serde_json::from_str::<StateStore>(cleaned) {
                return store;
            }
        }
        Self::default()
    }

    pub fn save(&self, path: &Path) {
        if let Ok(pretty) = serde_json::to_string_pretty(self) {
            atomic_write_string(path, &format!("{pretty}\n"), true);
        }
    }

    pub fn record_use(&mut self, skill_name: &str, now_secs: u64) {
        let entry = self.skills.entry(skill_name.to_string()).or_default();
        entry.count = entry.count.saturating_add(1);
        entry.last_used_secs = now_secs;
    }

    pub fn toggle_pin(&mut self, skill_name: &str) -> bool {
        let entry = self.skills.entry(skill_name.to_string()).or_default();
        entry.pinned = !entry.pinned;
        entry.pinned
    }

    pub fn is_pinned(&self, skill_name: &str) -> bool {
        self.skills
            .get(skill_name)
            .map(|u| u.pinned)
            .unwrap_or(false)
    }

    pub fn frecency_score(&self, skill_name: &str, now_secs: u64) -> i64 {
        let Some(u) = self.skills.get(skill_name) else {
            return 0;
        };
        if u.count == 0 {
            return 0;
        }
        let age = now_secs.saturating_sub(u.last_used_secs);
        let mult = if age < 3_600 {
            4
        } else if age < 86_400 {
            2
        } else if age < 604_800 {
            1
        } else {
            0
        };
        let base = u.count as i64;
        if mult == 0 { (base / 2).max(1) } else { base * mult }
    }
}

/// Thread-safe handle serializing all `state.json` mutations across UI and background threads.
#[derive(Clone)]
pub struct SharedStateStore {
    inner: Arc<Mutex<SharedStateInner>>,
    generation: Arc<AtomicU64>,
}

impl SharedStateStore {
    pub fn load_shared(path: &Path) -> Self {
        let stamp = file_stamp(path);
        let store = StateStore::load(path);
        Self {
            inner: Arc::new(Mutex::new((path.to_path_buf(), stamp, store))),
            generation: Arc::new(AtomicU64::new(1)),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub fn reload_if_changed(&self, force: bool) -> (StateStore, u64, bool) {
        let Ok(mut guard) = self.inner.lock() else {
            return (StateStore::default(), self.generation(), false);
        };
        let stamp = file_stamp(&guard.0);
        if !force && stamp.is_some() && stamp == guard.1 {
            return (guard.2.clone(), self.generation(), false);
        }
        let loaded = StateStore::load(&guard.0);
        guard.1 = file_stamp(&guard.0);
        guard.2 = loaded.clone();
        let next_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        (loaded, next_gen, true)
    }

    pub fn snapshot(&self) -> StateStore {
        self.inner
            .lock()
            .map(|g| g.2.clone())
            .unwrap_or_default()
    }

    pub fn toggle_pin(&self, skill_name: &str) -> (StateStore, u64) {
        let Ok(mut guard) = self.inner.lock() else {
            return (StateStore::default(), self.generation());
        };
        guard.2.toggle_pin(skill_name);
        let path = guard.0.clone();
        guard.2.save(&path);
        guard.1 = file_stamp(&path);
        let next_gen = self.generation.fetch_add(1, Ordering::AcqRel) + 1;
        (guard.2.clone(), next_gen)
    }

    pub fn record_use(&self, skill_name: &str, now_secs: u64) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.2.record_use(skill_name, now_secs);
            let path = guard.0.clone();
            guard.2.save(&path);
            guard.1 = file_stamp(&path);
            self.generation.fetch_add(1, Ordering::AcqRel);
        }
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
        assert!(!cfg.show_non_invocable);
        assert!(cfg.track_frecency);
        assert!(!cfg.auto_peek_line);
        assert_eq!(
            cfg.target_processes,
            vec!["Orca.exe", "WindowsTerminal.exe", "Code.exe", "Cursor.exe"]
        );
    }

    #[test]
    fn index_config_key_ignores_ui_fields() {
        let a = AppConfig::default();
        let mut b = AppConfig {
            theme: "light".to_string(),
            language: "en".to_string(),
            invoke_prefix: "$".to_string(),
            ..AppConfig::default()
        };
        b.aliases.insert("x".into(), "/ship".into());
        assert_eq!(a.index_key(), b.index_key());

        b.extra_skill_dirs.push("C:\\skills".into());
        assert_ne!(a.index_key(), b.index_key());
    }

    #[test]
    fn cached_config_and_state_gen_track_changes() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cfg-cache-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.json");
        let cfg = AppConfig::default();
        fs::write(&cfg_path, serde_json::to_string_pretty(&cfg).unwrap()).unwrap();

        let mut cache = CachedConfig::new(cfg_path.clone(), cfg);
        let (_, changed_first) = cache.load_if_changed(false);
        assert!(!changed_first);

        save_theme(&cfg_path, true);
        let (reloaded, changed_after) = cache.load_if_changed(false);
        assert!(reloaded.is_light_theme());
        assert!(changed_after);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_store_records_usage_pins_and_decays_frecency() {
        let mut store = StateStore::default();
        let now = 1_700_000_000u64;
        store.record_use("code-review", now - 120);
        store.record_use("code-review", now - 60);
        store.record_use("old-skill", now - 900_000);
        store.record_use("old-skill", now - 800_000);

        assert!(store.frecency_score("code-review", now) > store.frecency_score("old-skill", now));
        assert!(!store.is_pinned("plan"));
        assert!(store.toggle_pin("plan"));
        assert!(store.is_pinned("plan"));
        assert!(!store.toggle_pin("plan"));
        assert!(!store.is_pinned("plan"));
    }

    #[test]
    fn load_or_create_config_preserves_corrupt_file_and_strips_bom() {
        let stamp = now_unix_secs();
        let dir = std::env::temp_dir().join(format!("cfg-safety-{stamp}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();

        let corrupt_path = dir.join("corrupt.json");
        let bad_json = "{ \"hotkey\": \"Alt+M\", bad syntax }";
        fs::write(&corrupt_path, bad_json).unwrap();
        let loaded = load_or_create_config(&corrupt_path);
        assert_eq!(loaded.hotkey, "Alt+M");
        assert_eq!(fs::read_to_string(&corrupt_path).unwrap(), bad_json);
        save_language(&corrupt_path, false);
        assert_eq!(fs::read_to_string(&corrupt_path).unwrap(), bad_json);

        let bom_path = dir.join("bom.json");
        fs::write(&bom_path, "\u{feff}{\"hotkey\":\"Alt+Shift+M\"}").unwrap();
        let bom_cfg = load_or_create_config(&bom_path);
        assert_eq!(bom_cfg.hotkey, "Alt+Shift+M");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn shared_state_store_serializes_pin_and_frecency_without_loss() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("state-sync-{stamp}"));
        fs::create_dir_all(&dir).unwrap();
        let state_path = dir.join("state.json");

        let shared = SharedStateStore::load_shared(&state_path);
        let s1 = shared.clone();
        let h1 = std::thread::spawn(move || {
            for _ in 0..5 {
                s1.record_use("alpha", 1_700_000_000);
            }
        });
        shared.toggle_pin("beta");
        h1.join().unwrap();

        let reloaded = StateStore::load(&state_path);
        assert!(reloaded.is_pinned("beta"));
        assert_eq!(reloaded.skills.get("alpha").map(|u| u.count), Some(5));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cached_config_retains_last_good_on_invalid_json() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cfg-last-good-{stamp}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = dir.join("config.json");

        let good = AppConfig {
            hotkey: "Ctrl+Alt+K".to_string(),
            theme: "light".to_string(),
            ..AppConfig::default()
        };
        fs::write(&cfg_path, serde_json::to_string_pretty(&good).unwrap()).unwrap();

        let mut cache = CachedConfig::new(cfg_path.clone(), good.clone());
        fs::write(&cfg_path, "{ \"hotkey\": \"Ctrl+Alt+K\", broken json").unwrap();

        let (loaded, changed) = cache.load_if_changed(false);
        assert!(!changed);
        assert_eq!(loaded, good);
        assert_eq!(cache.current(), &good);

        let (forced, forced_changed) = cache.load_if_changed(true);
        assert!(!forced_changed);
        assert_eq!(forced, good);

        let _ = fs::remove_dir_all(&dir);
    }
}
