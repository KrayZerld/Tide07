use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Mutex, RwLock};

use serde::{Deserialize, Deserializer, Serialize};
use tracing::warn;

pub use crate::shell::atomic_json::write_json_atomic;
use crate::shell::error::{AppError, AppResult};
use crate::shell::window_geometry::WindowGeometry;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

impl FromStr for ThemeMode {
    type Err = AppError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "system" => Ok(Self::System),
            "light" => Ok(Self::Light),
            "dark" => Ok(Self::Dark),
            _ => Err(AppError::InvalidInput(format!("不支持的主题模式: {s}"))),
        }
    }
}

fn deserialize_lenient_theme<'de, D>(deserializer: D) -> Result<ThemeMode, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    match value {
        None => Ok(ThemeMode::default()),
        Some(serde_json::Value::String(raw)) => match raw.parse::<ThemeMode>() {
            Ok(mode) => Ok(mode),
            Err(_) => {
                warn!(
                    theme = %raw,
                    "invalid theme in config.json; falling back to system"
                );
                Ok(ThemeMode::default())
            }
        },
        Some(other) => {
            warn!(
                theme = %other,
                "unexpected theme value in config.json; falling back to system"
            );
            Ok(ThemeMode::default())
        }
    }
}

pub fn default_ui_scale() -> f64 {
    1.0
}

/// Snap an arbitrary zoom factor to one of the supported lossless WebView presets (`1.0`, `1.1`, `1.2`).
pub fn sanitize_ui_scale(scale: f64) -> f64 {
    if !scale.is_finite() {
        return 1.0;
    }
    if scale >= 1.15 {
        1.2
    } else if scale >= 1.05 {
        1.1
    } else {
        1.0
    }
}

fn deserialize_lenient_ui_scale<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    match value {
        None => Ok(default_ui_scale()),
        Some(serde_json::Value::Number(n)) => {
            Ok(sanitize_ui_scale(n.as_f64().unwrap_or(default_ui_scale())))
        }
        Some(other) => {
            warn!(
                ui_scale = %other,
                "unexpected uiScale value in config.json; falling back to 1.0"
            );
            Ok(default_ui_scale())
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    /// "system" | "light" | "dark"
    #[serde(default, deserialize_with = "deserialize_lenient_theme")]
    pub theme: ThemeMode,
    /// Native WebView zoom preset (`1.0` | `1.1` | `1.2`)
    #[serde(
        default = "default_ui_scale",
        deserialize_with = "deserialize_lenient_ui_scale"
    )]
    pub ui_scale: f64,
    #[serde(default)]
    pub window_geometry: Option<WindowGeometry>,
    /// Persisted tunnel mode (`"rule"` | `"global"` | `"direct"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_mode: Option<String>,
    /// Legacy config.json compatibility only. Startup uses silent_start.
    #[serde(default)]
    pub resume_on_start: bool,
    /// When true, every launch starts headless in tray and auto-connects the proxy (subject to safety gates).
    #[serde(default)]
    pub silent_start: bool,
    /// Selected built-in service connectivity preset IDs (1..=8 items).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_check_ids: Option<Vec<String>>,
    /// Global IPv6 toggle for generated Concord configs (defaults to false to avoid broken dual-stack stalls).
    #[serde(default)]
    pub ipv6_enabled: bool,
    /// Personal always-DIRECT rules (normalized entries: `example.com`, `=exact.host`, or IP/CIDR).
    #[serde(default)]
    pub direct_rules: Vec<String>,
    /// Personal always-PROXY rules (normalized entries: `example.com`, `=exact.host`, or IP/CIDR).
    #[serde(default)]
    pub proxy_rules: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::default(),
            ui_scale: default_ui_scale(),
            window_geometry: None,
            proxy_mode: None,
            resume_on_start: false,
            silent_start: false,
            service_check_ids: None,
            ipv6_enabled: false,
            direct_rules: Vec::new(),
            proxy_rules: Vec::new(),
        }
    }
}

/// Thread-safe JSON configuration store persisted under Tauri `app_data_dir`.
/// Uses an `RwLock` for non-blocking reads and a dedicated `write_lock` to serialize
/// disk writes without blocking concurrent `get()` callers during `fsync`.
pub struct ConfigStore {
    path: PathBuf,
    state: RwLock<AppConfig>,
    write_lock: Mutex<()>,
    writable: bool,
}

impl ConfigStore {
    pub fn load_from_dir(app_data_dir: PathBuf) -> Self {
        let path = app_data_dir.join("config.json");
        let (config, needs_save, writable) = match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<AppConfig>(&raw) {
                Ok(parsed) => (parsed, false, true),
                Err(err) => {
                    warn!(
                        %err,
                        path = %path.display(),
                        "invalid config.json; backing up before resetting to defaults"
                    );
                    let backup_path = path.with_extension("json.corrupt");
                    let backed_up = match fs::copy(&path, &backup_path) {
                        Ok(_) => true,
                        Err(copy_err) => {
                            warn!(
                                err = %copy_err,
                                backup = %backup_path.display(),
                                "failed to back up corrupt config.json; keeping disk file untouched"
                            );
                            false
                        }
                    };
                    (AppConfig::default(), backed_up, backed_up)
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                (AppConfig::default(), true, true)
            }
            Err(err) => {
                warn!(
                    %err,
                    path = %path.display(),
                    "failed to read config.json; keeping disk file untouched"
                );
                (AppConfig::default(), false, false)
            }
        };

        let store = Self {
            path,
            state: RwLock::new(config),
            write_lock: Mutex::new(()),
            writable,
        };
        if needs_save {
            if let Err(err) = store.save_current() {
                warn!(
                    %err,
                    path = %store.path.display(),
                    "failed to persist initialized config.json"
                );
            }
        }
        store
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn get(&self) -> AppConfig {
        self.state
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn update<F>(&self, mutate: F) -> AppResult<AppConfig>
    where
        F: FnOnce(&mut AppConfig),
    {
        if !self.writable {
            return Err(AppError::Internal(
                "原始配置读取或备份失败，本次运行已暂停写入".into(),
            ));
        }
        let _write_guard = self
            .write_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut next = self.get();
        mutate(&mut next);
        write_json_atomic(&self.path, &next)?;
        *self
            .state
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = next.clone();
        Ok(next)
    }

    fn save_current(&self) -> AppResult<()> {
        let _write_guard = self
            .write_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let snapshot = self.get();
        write_json_atomic(&self.path, &snapshot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::window_geometry::NormalBounds;
    use tempfile::TempDir;

    #[test]
    fn legacy_resume_does_not_enable_silent_start() {
        let config: AppConfig = serde_json::from_str(r#"{"resumeOnStart":true}"#).unwrap();
        assert!(config.resume_on_start);
        assert!(!config.silent_start);
    }

    #[test]
    fn persists_config_atomically_and_parses_theme_mode() {
        let dir = TempDir::new().expect("temp dir");
        let store = ConfigStore::load_from_dir(dir.path().to_path_buf());
        assert_eq!(store.get().theme, ThemeMode::System);

        let updated = store
            .update(|cfg| {
                cfg.theme = ThemeMode::Dark;
                cfg.window_geometry = Some(WindowGeometry::from_bounds(
                    Some(NormalBounds {
                        width: 1280,
                        height: 800,
                        x: 100,
                        y: 100,
                    }),
                    false,
                ));
            })
            .expect("update config");
        assert_eq!(updated.theme, ThemeMode::Dark);

        let reloaded = ConfigStore::load_from_dir(dir.path().to_path_buf());
        assert_eq!(reloaded.get().theme, ThemeMode::Dark);
        assert_eq!(
            reloaded.get().window_geometry.expect("geometry").width,
            Some(1280)
        );

        assert_eq!(
            "light".parse::<ThemeMode>().expect("parse light"),
            ThemeMode::Light
        );
        let err = "invalid-theme"
            .parse::<ThemeMode>()
            .expect_err("invalid theme should fail");
        assert_eq!(err.code(), "INVALID_INPUT");
    }

    #[test]
    fn falls_back_invalid_theme_without_dropping_window_geometry() {
        let dir = TempDir::new().expect("temp dir");
        let config_path = dir.path().join("config.json");
        let raw = r#"{
            "theme": "neon",
            "windowGeometry": {
                "width": 1280,
                "height": 800,
                "x": 100,
                "y": 120,
                "maximized": false
            }
        }"#;
        fs::write(&config_path, raw).expect("write config with invalid theme");

        let store = ConfigStore::load_from_dir(dir.path().to_path_buf());
        let cfg = store.get();
        assert_eq!(cfg.theme, ThemeMode::System);
        assert_eq!(
            cfg.window_geometry.expect("preserved geometry").width,
            Some(1280)
        );
        assert!(!config_path.with_extension("json.corrupt").exists());

        // Non-string theme value should also fall back leniently without corrupting config.
        let parsed: AppConfig =
            serde_json::from_str(r#"{"theme": 42}"#).expect("lenient non-string theme");
        assert_eq!(parsed.theme, ThemeMode::System);
    }

    #[test]
    fn deserializes_legacy_numeric_window_geometry() {
        let legacy_json = r#"{
            "theme": "dark",
            "windowGeometry": {
                "width": 1280,
                "height": 800,
                "x": 100,
                "y": 120,
                "maximized": true
            }
        }"#;
        let parsed: AppConfig = serde_json::from_str(legacy_json).expect("parse legacy config");
        let geom = parsed.window_geometry.expect("window geometry");
        assert_eq!(
            geom.normal_bounds(),
            Some(NormalBounds {
                width: 1280,
                height: 800,
                x: 100,
                y: 120,
            })
        );
        assert!(geom.maximized);
    }

    #[test]
    fn keeps_memory_unchanged_when_disk_persist_fails() {
        let dir = TempDir::new().expect("temp dir");
        let store = ConfigStore::load_from_dir(dir.path().to_path_buf());
        store
            .update(|cfg| cfg.theme = ThemeMode::Dark)
            .expect("initial update");

        // Replace config.json with a directory to deterministically fail atomic rename.
        fs::remove_file(store.path()).expect("remove config file");
        fs::create_dir(store.path()).expect("create blocking directory");

        let err = store.update(|cfg| cfg.theme = ThemeMode::Light);
        assert!(err.is_err());
        assert_eq!(store.get().theme, ThemeMode::Dark);

        // Ensure failed atomic write leaves no leftover .tmp files behind.
        let leftover_tmps: Vec<_> = fs::read_dir(dir.path())
            .expect("read temp dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftover_tmps.is_empty());
    }

    #[test]
    fn backs_up_corrupt_config_before_resetting_to_defaults() {
        let dir = TempDir::new().expect("temp dir");
        let config_path = dir.path().join("config.json");
        let corrupt_raw = "{ invalid json";
        fs::write(&config_path, corrupt_raw).expect("write corrupt config");

        let store = ConfigStore::load_from_dir(dir.path().to_path_buf());
        assert_eq!(store.get().theme, ThemeMode::System);

        let backup_path = config_path.with_extension("json.corrupt");
        assert_eq!(
            fs::read_to_string(&backup_path).expect("read corrupt backup"),
            corrupt_raw
        );
        let reset_raw = fs::read_to_string(&config_path).expect("read reset config");
        let parsed: AppConfig = serde_json::from_str(&reset_raw).expect("valid reset json");
        assert_eq!(parsed.theme, ThemeMode::System);
    }

    #[test]
    fn does_not_overwrite_disk_when_read_fails_with_non_not_found_error() {
        let dir = TempDir::new().expect("temp dir");
        let config_path = dir.path().join("config.json");
        // Create a directory at config.json so read_to_string fails with a non-NotFound I/O error.
        fs::create_dir(&config_path).expect("create blocking directory");

        let store = ConfigStore::load_from_dir(dir.path().to_path_buf());
        assert_eq!(store.get().theme, ThemeMode::System);
        assert!(store.update(|cfg| cfg.theme = ThemeMode::Light).is_err());
        assert!(config_path.is_dir());
        assert!(!config_path.with_extension("json.corrupt").exists());
    }

    #[test]
    fn keeps_corrupt_config_untouched_when_backup_fails() {
        let dir = TempDir::new().expect("temp dir");
        let config_path = dir.path().join("config.json");
        let backup_path = config_path.with_extension("json.corrupt");
        let corrupt_raw = "{ invalid json";
        fs::write(&config_path, corrupt_raw).expect("write corrupt config");
        // Block the backup destination with a directory so fs::copy fails deterministically.
        fs::create_dir(&backup_path).expect("create blocking backup directory");

        let store = ConfigStore::load_from_dir(dir.path().to_path_buf());
        assert_eq!(store.get().theme, ThemeMode::System);
        assert!(store.update(|cfg| cfg.theme = ThemeMode::Light).is_err());
        assert_eq!(store.get().theme, ThemeMode::System);
        assert_eq!(
            fs::read_to_string(&config_path).expect("read original corrupt config"),
            corrupt_raw
        );
    }

    #[test]
    fn sanitizes_ui_scale_to_supported_presets() {
        assert_eq!(sanitize_ui_scale(f64::NAN), 1.0);
        assert_eq!(sanitize_ui_scale(0.5), 1.0);
        assert_eq!(sanitize_ui_scale(1.0), 1.0);
        assert_eq!(sanitize_ui_scale(1.08), 1.1);
        assert_eq!(sanitize_ui_scale(1.1), 1.1);
        assert_eq!(sanitize_ui_scale(1.18), 1.2);
        assert_eq!(sanitize_ui_scale(2.5), 1.2);
    }

    #[test]
    fn deserializes_missing_null_and_invalid_ui_scale_leniently() {
        let missing: AppConfig = serde_json::from_str(r#"{"theme":"dark"}"#).expect("missing");
        assert_eq!(missing.ui_scale, 1.0);

        let null_val: AppConfig =
            serde_json::from_str(r#"{"theme":"dark","uiScale":null}"#).expect("null");
        assert_eq!(null_val.ui_scale, 1.0);

        let bad_type: AppConfig =
            serde_json::from_str(r#"{"theme":"dark","uiScale":"big"}"#).expect("string");
        assert_eq!(bad_type.ui_scale, 1.0);

        let snapped: AppConfig =
            serde_json::from_str(r#"{"theme":"dark","uiScale":1.19}"#).expect("snapped");
        assert_eq!(snapped.ui_scale, 1.2);
    }

    #[test]
    fn persists_proxy_mode_and_ignores_legacy_subscription_url() {
        let dir = TempDir::new().expect("temp dir");
        let legacy_path = dir.path().join("config.json");
        fs::write(
            &legacy_path,
            r#"{"theme":"dark","subscriptionUrl":"https://secret.example.com/?token=abc","proxyMode":"global"}"#,
        )
        .expect("write legacy config");

        let store = ConfigStore::load_from_dir(dir.path().to_path_buf());
        let loaded = store.get();
        assert_eq!(loaded.proxy_mode.as_deref(), Some("global"));

        // Serialized IPC payload must never contain legacy subscriptionUrl credentials.
        let serialized = serde_json::to_string(&loaded).expect("serialize AppConfig");
        assert!(!serialized.contains("subscriptionUrl"));
        assert!(!serialized.contains("secret.example.com"));
    }
}
