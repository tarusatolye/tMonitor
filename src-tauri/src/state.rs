//! Ayar modeli ve JSON kalıcılığı (Parla SettingsManager / Settings.swift karşılığı).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub const ALL: &str = "__ALL__";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct InputAlias {
    pub code: i32,
    pub name: String,
    pub enabled: bool,
}
impl Default for InputAlias {
    fn default() -> Self {
        Self { code: 0, name: String::new(), enabled: true }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DisplayProfile {
    pub id: String,
    pub custom_name: String,
    pub brightness: i32,
    pub contrast: i32,
    pub temperature: i32,
    pub last_input: i32,
    pub input_aliases: Vec<InputAlias>,
    /// Giriş kodu → klavye/farenin geçeceği kanal (1'den başlar); kayıt yoksa geçirilmez.
    pub input_channels: HashMap<i32, u8>,
}
impl Default for DisplayProfile {
    fn default() -> Self {
        Self {
            id: String::new(),
            custom_name: String::new(),
            brightness: 80,
            contrast: 50,
            temperature: 6500,
            last_input: 0,
            input_aliases: vec![],
            input_channels: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Preset {
    pub id: String,
    pub key: String,
    pub name: String,
    pub target: String,
    pub brightness: Option<i32>,
    pub contrast: Option<i32>,
    pub temperature: Option<i32>,
}
impl Default for Preset {
    fn default() -> Self {
        Self {
            id: String::new(),
            key: String::new(),
            name: String::new(),
            target: ALL.into(),
            brightness: None,
            contrast: None,
            temperature: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Schedule {
    pub id: String,
    pub enabled: bool,
    pub time: String,
    pub target: String,
    pub brightness: Option<i32>,
    pub contrast: Option<i32>,
    pub temperature: Option<i32>,
}
impl Default for Schedule {
    fn default() -> Self {
        Self {
            id: String::new(),
            enabled: true,
            time: "08:00".into(),
            target: ALL.into(),
            brightness: None,
            contrast: None,
            temperature: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppRule {
    pub id: String,
    pub enabled: bool,
    /// macOS: bundle id (org.videolan.vlc) · Windows: exe adı (vlc.exe)
    pub app_id: String,
    pub target: String,
    pub brightness: Option<i32>,
    pub contrast: Option<i32>,
    pub temperature: Option<i32>,
}
impl Default for AppRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            enabled: true,
            app_id: String::new(),
            target: ALL.into(),
            brightness: None,
            contrast: None,
            temperature: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub language: String,
    pub theme: String,
    pub start_at_login: bool,
    /// Açılışta ve günde bir otomatik güncelleme denetimi (kullanıcı kapatabilir).
    pub auto_update_check: bool,
    /// Son otomatik denetimin zamanı (ms, Unix); 0 = hiç.
    pub last_update_check: u64,
    pub shortcut_bright_up: String,
    pub shortcut_bright_down: String,
    pub shortcut_popup: String,
    /// Giriş değişince Logitech klavye ve fare de girişe atanan kanala geçer.
    pub peripheral_switch: bool,
    /// Geçişe katılmayan cihazların birim kimlikleri.
    pub peripherals_off: Vec<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "tr".into(),
            theme: "system".into(),
            start_at_login: false,
            auto_update_check: true,
            last_update_check: 0,
            shortcut_bright_up: String::new(),
            shortcut_bright_down: String::new(),
            shortcut_popup: String::new(),
            peripheral_switch: false,
            peripherals_off: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub settings: Settings,
    pub profiles: HashMap<String, DisplayProfile>,
    pub presets: Vec<Preset>,
    pub schedules: Vec<Schedule>,
    pub app_rules: Vec<AppRule>,
}

pub fn default_presets() -> Vec<Preset> {
    let mk = |key: &str, b: i32, c: Option<i32>, t: i32| Preset {
        id: key.to_string(),
        key: key.to_string(),
        name: String::new(), // boşsa arayüz yerelleştirilmiş adı kullanır
        target: ALL.into(),
        brightness: Some(b),
        contrast: c,
        temperature: Some(t),
    };
    vec![
        mk("movie", 25, Some(50), 3600),
        mk("daylight", 90, Some(50), 6500),
        mk("work", 70, Some(50), 5600),
        mk("night", 30, None, 3800),
    ]
}

impl Default for Config {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            profiles: HashMap::new(),
            presets: default_presets(),
            schedules: vec![],
            app_rules: vec![],
        }
    }
}

/// Windows'ta `portable.flag` exe yanındaysa veriler exe yanındaki `data` klasöründe tutulur.
pub fn is_portable() -> bool {
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                return dir.join("portable.flag").exists();
            }
        }
    }
    false
}

pub fn config_path() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if is_portable() {
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    return dir.join("data").join("config.json");
                }
            }
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("MonitorYoneticisi").join("config.json");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("MonitorYoneticisi")
                .join("config.json");
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("monitor-yoneticisi").join("config.json");
    }
    PathBuf::from("monitor-yoneticisi-config.json")
}

/// Eski ad (Parlaklık Yöneticisi) altında kalan ayar klasörünü yeni ada taşır (bir kez).
fn migrate_old_config() {
    let cur = config_path();
    if cur.exists() {
        return;
    }
    #[allow(unused_mut)]
    let mut old: Option<PathBuf> = None;
    #[cfg(target_os = "windows")]
    if let Ok(appdata) = std::env::var("APPDATA") {
        old = Some(PathBuf::from(appdata).join("ParlaklikYoneticisi").join("config.json"));
    }
    #[cfg(target_os = "macos")]
    if let Ok(home) = std::env::var("HOME") {
        old = Some(PathBuf::from(home).join("Library").join("Application Support").join("ParlaklikYoneticisi").join("config.json"));
    }
    if let Some(old) = old.filter(|o| o.exists()) {
        if let Some(parent) = cur.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::copy(&old, &cur);
    }
}

pub fn load_config() -> Config {
    migrate_old_config();
    if let Ok(raw) = fs::read_to_string(config_path()) {
        if let Ok(mut cfg) = serde_json::from_str::<Config>(&raw) {
            if cfg.presets.is_empty() {
                cfg.presets = default_presets();
            }
            return cfg;
        }
    }
    Config::default()
}

pub fn save_config(cfg: &Config) {
    let path = config_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(cfg) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

pub fn new_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("{:x}", n)
}
