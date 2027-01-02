//! Cross-platform core business settings shared between desktop and mobile hosts.
//!
//! Desktop-only UI preferences (`window_geometry`, `ui_scale`, `silent_start`) stay in
//! `src-tauri/src/shell/config.rs`, while Android persists `CoreSettings` directly inside
//! `noBackupFilesDir/data/core_settings.json`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::atomic_json::write_json_atomic;
use crate::diagnostics::DEFAULT_SERVICE_IDS;
use crate::error::AppResult;
use crate::ipc::protocol::TunnelMode;

fn default_service_check_ids() -> Vec<String> {
    DEFAULT_SERVICE_IDS
        .iter()
        .map(|s| (*s).to_string())
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreSettings {
    #[serde(default = "default_tunnel_mode")]
    pub proxy_mode: TunnelMode,
    #[serde(default)]
    pub ipv6_enabled: bool,
    #[serde(default = "default_service_check_ids")]
    pub service_check_ids: Vec<String>,
    #[serde(default)]
    pub direct_rules: Vec<String>,
    #[serde(default)]
    pub proxy_rules: Vec<String>,
    #[serde(default)]
    pub bypass_apps: Vec<String>,
    #[serde(default)]
    pub always_proxy_apps: Vec<String>,
}

fn default_tunnel_mode() -> TunnelMode {
    TunnelMode::Rule
}

impl Default for CoreSettings {
    fn default() -> Self {
        Self {
            proxy_mode: TunnelMode::Rule,
            ipv6_enabled: false,
            service_check_ids: default_service_check_ids(),
            direct_rules: Vec::new(),
            proxy_rules: Vec::new(),
            bypass_apps: Vec::new(),
            always_proxy_apps: Vec::new(),
        }
    }
}

pub struct CoreSettingsStore {
    path: PathBuf,
    settings: RwLock<CoreSettings>,
    write_lock: Mutex<()>,
}

impl CoreSettingsStore {
    pub fn load(path: PathBuf) -> Self {
        let loaded = match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<CoreSettings>(&raw) {
                Ok(cfg) => cfg,
                Err(err) => {
                    warn!(%err, path = %path.display(), "invalid core_settings.json; falling back to defaults");
                    CoreSettings::default()
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => CoreSettings::default(),
            Err(err) => {
                warn!(%err, path = %path.display(), "failed reading core_settings.json; using defaults");
                CoreSettings::default()
            }
        };

        Self {
            path,
            settings: RwLock::new(loaded),
            write_lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn get(&self) -> CoreSettings {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn update<F>(&self, mutate: F) -> AppResult<CoreSettings>
    where
        F: FnOnce(&mut CoreSettings),
    {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = self.get();
        mutate(&mut next);
        write_json_atomic(&self.path, &next)?;
        *self.settings.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_and_reloads_core_settings_atomically() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("core_settings.json");
        let store = CoreSettingsStore::load(path.clone());
        assert_eq!(store.get().proxy_mode, TunnelMode::Rule);
        assert!(!store.get().ipv6_enabled);

        store
            .update(|s| {
                s.proxy_mode = TunnelMode::Global;
                s.ipv6_enabled = true;
                s.direct_rules.push("example.cn".to_string());
            })
            .unwrap();

        let reloaded = CoreSettingsStore::load(path);
        assert_eq!(reloaded.get().proxy_mode, TunnelMode::Global);
        assert!(reloaded.get().ipv6_enabled);
        assert_eq!(reloaded.get().direct_rules, vec!["example.cn".to_string()]);
    }
}
