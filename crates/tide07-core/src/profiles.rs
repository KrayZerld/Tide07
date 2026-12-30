use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::atomic_json::write_json_atomic;
use crate::error::{AppError, AppResult};

/// Parsed standard `subscription-userinfo` HTTP response header.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SubscriptionUserInfo {
    #[serde(default)]
    pub upload: u64,
    #[serde(default)]
    pub download: u64,
    #[serde(default)]
    pub total: u64,
    /// Unix timestamp in seconds (`None` or `0` means no expiration).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expire: Option<u64>,
}

/// Supported global silent-refresh intervals in hours (`0` disables auto-refresh).
pub const SUPPORTED_REFRESH_INTERVALS: [u32; 5] = [0, 6, 12, 24, 72];

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AutoRefreshScope {
    #[default]
    ActiveOnly,
    All,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AutoRefreshConfig {
    /// `0` = off; otherwise `6` | `12` | `24` | `72`.
    #[serde(default)]
    pub interval_hours: u32,
    #[serde(default)]
    pub scope: AutoRefreshScope,
}

impl Default for AutoRefreshConfig {
    fn default() -> Self {
        Self {
            interval_hours: 0,
            scope: AutoRefreshScope::ActiveOnly,
        }
    }
}

impl AutoRefreshConfig {
    pub fn sanitized(self) -> Self {
        let interval_hours = if SUPPORTED_REFRESH_INTERVALS.contains(&self.interval_hours) {
            self.interval_hours
        } else {
            0
        };
        Self {
            interval_hours,
            scope: self.scope,
        }
    }
}

fn default_true() -> bool {
    true
}

/// Full profile record persisted inside `<AppDir>/data/profiles.json`.
/// The `url` field is strictly private to the host and never sent to WebView.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRecord {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<u64>,
    #[serde(default)]
    pub warning_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_info: Option<SubscriptionUserInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_refresh_error: Option<String>,
    /// Whether this subscription participates in the global aggregated node pool
    /// when `pool_mode` is enabled (defaults to `true`).
    #[serde(default = "default_true")]
    pub enabled_in_pool: bool,
}

/// Redacted profile view safe to serialize across IPC to the frontend.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileSummary {
    pub id: String,
    pub name: String,
    pub host: Option<String>,
    pub has_url: bool,
    pub updated_at: Option<u64>,
    pub warning_count: usize,
    pub user_info: Option<SubscriptionUserInfo>,
    pub last_refresh_error: Option<String>,
    pub enabled_in_pool: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesIndex {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_id: Option<String>,
    /// Global switch: when `true` (default), all `enabled_in_pool` subscriptions
    /// are aggregated into Tide07's unified `PROXY` + `AUTO` node pool & offline rules.
    /// When `false`, Tide07 runs the single `active_id` subscription verbatim.
    #[serde(default = "default_true")]
    pub pool_mode: bool,
    /// Profile ID currently supplying base settings (`dns`/`sniffer`/`hosts`) in pool mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_base_profile_id: Option<String>,
    /// Persisted node selection per proxy group (`group_name -> selected_proxy`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub selections: BTreeMap<String, String>,
    /// User-starred proxy node names (persisted by normalized name, pinned at top in 02 PROXIES).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub favorite_nodes: Vec<String>,
    #[serde(default)]
    pub auto_refresh: AutoRefreshConfig,
    #[serde(default)]
    pub profiles: Vec<ProfileRecord>,
}

impl Default for ProfilesIndex {
    fn default() -> Self {
        Self {
            active_id: None,
            pool_mode: true,
            pool_base_profile_id: None,
            selections: BTreeMap::new(),
            favorite_nodes: Vec::new(),
            auto_refresh: AutoRefreshConfig::default(),
            profiles: Vec::new(),
        }
    }
}

impl ProfilesIndex {
    pub fn summaries(&self) -> Vec<ProfileSummary> {
        self.profiles
            .iter()
            .map(|p| ProfileSummary {
                id: p.id.clone(),
                name: p.name.clone(),
                host: p.host.clone(),
                has_url: p.url.as_deref().is_some_and(|u| !u.trim().is_empty()),
                updated_at: p.updated_at,
                warning_count: p.warning_count,
                user_info: p.user_info.clone(),
                last_refresh_error: p.last_refresh_error.clone(),
                enabled_in_pool: p.enabled_in_pool,
                is_active: self.active_id.as_deref() == Some(p.id.as_str()),
            })
            .collect()
    }

    pub fn active_profile(&self) -> Option<&ProfileRecord> {
        let id = self.active_id.as_deref()?;
        self.profiles.iter().find(|p| p.id == id)
    }

    pub fn find(&self, id: &str) -> Option<&ProfileRecord> {
        self.profiles.iter().find(|p| p.id == id)
    }
}

pub fn extract_host_from_url(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url.trim()).ok()?;
    let host = parsed.host_str()?;
    match parsed.port() {
        Some(port) => Some(format!("{host}:{port}")),
        None => Some(host.to_string()),
    }
}

fn valid_profile_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub fn profile_yaml_path(profiles_dir: &Path, id: &str) -> AppResult<PathBuf> {
    if !valid_profile_id(id) {
        return Err(AppError::InvalidInput("订阅 ID 无效".into()));
    }
    Ok(profiles_dir.join(format!("{id}.yaml")))
}

pub fn new_profile_id() -> String {
    format!("p-{}", uuid::Uuid::new_v4().simple())
}

/// Thread-safe atomic JSON store for multi-subscription metadata (`data/profiles.json`).
pub struct ProfileStore {
    index_path: PathBuf,
    profiles_dir: PathBuf,
    state: RwLock<ProfilesIndex>,
    write_lock: Mutex<()>,
}

impl ProfileStore {
    /// Loads `data/profiles.json`. When absent, starts with a clean empty profile list
    /// without injecting any implicit default subscription.
    pub fn load(index_path: PathBuf, profiles_dir: PathBuf) -> Self {
        let (index, needs_save) = match fs::read_to_string(&index_path) {
            Ok(raw) => match serde_json::from_str::<ProfilesIndex>(&raw) {
                Ok(mut parsed) => {
                    let count = parsed.profiles.len();
                    parsed.profiles.retain(|p| valid_profile_id(&p.id));
                    if count != parsed.profiles.len() {
                        warn!("ignored invalid profile IDs in profiles.json");
                    }
                    parsed.active_id = parsed.active_id.filter(|id| valid_profile_id(id));
                    parsed.pool_base_profile_id = parsed
                        .pool_base_profile_id
                        .filter(|id| valid_profile_id(id));
                    parsed.auto_refresh = parsed.auto_refresh.sanitized();
                    (parsed, false)
                }
                Err(err) => {
                    warn!(%err, path = %index_path.display(), "corrupt profiles.json; backing up and resetting");
                    let _ = fs::copy(&index_path, index_path.with_extension("json.corrupt"));
                    (ProfilesIndex::default(), true)
                }
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                (ProfilesIndex::default(), false)
            }
            Err(err) => {
                warn!(%err, path = %index_path.display(), "failed to read profiles.json");
                (ProfilesIndex::default(), false)
            }
        };

        let store = Self {
            index_path,
            profiles_dir,
            state: RwLock::new(index),
            write_lock: Mutex::new(()),
        };
        if needs_save {
            if let Err(err) = store.save_current() {
                warn!(%err, "failed to persist reset profiles.json");
            }
        }
        store
    }

    pub fn snapshot(&self) -> ProfilesIndex {
        self.state.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn yaml_path(&self, id: &str) -> AppResult<PathBuf> {
        profile_yaml_path(&self.profiles_dir, id)
    }

    pub fn update<F>(&self, mutate: F) -> AppResult<ProfilesIndex>
    where
        F: FnOnce(&mut ProfilesIndex),
    {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = self.snapshot();
        mutate(&mut next);
        if next.profiles.iter().any(|p| !valid_profile_id(&p.id))
            || next
                .active_id
                .iter()
                .chain(&next.pool_base_profile_id)
                .any(|id| !valid_profile_id(id))
        {
            return Err(AppError::InvalidInput("订阅 ID 无效".into()));
        }
        next.auto_refresh = next.auto_refresh.sanitized();
        write_json_atomic(&self.index_path, &next)?;
        *self.state.write().unwrap_or_else(|e| e.into_inner()) = next.clone();
        Ok(next)
    }

    fn save_current(&self) -> AppResult<()> {
        let _guard = self.write_lock.lock().unwrap_or_else(|e| e.into_inner());
        let snap = self.snapshot();
        write_json_atomic(&self.index_path, &snap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unsafe_ids_and_keeps_valid_profiles() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("profiles.json");
        for id in [
            "",
            "../escape",
            r"..\escape",
            "C:foo",
            "a.b",
            "中文",
            &"a".repeat(65),
        ] {
            assert!(profile_yaml_path(tmp.path(), id).is_err());
        }
        for id in [
            "p",
            "X_1-2",
            &"a".repeat(64),
            &uuid::Uuid::new_v4().to_string(),
        ] {
            assert_eq!(
                profile_yaml_path(tmp.path(), id).unwrap(),
                tmp.path().join(format!("{id}.yaml"))
            );
        }
        fs::write(&path, serde_json::json!({"activeId":"../bad","poolBaseProfileId":"..","profiles":[{"id":"../bad","name":"bad"},{"id":"p","name":"ok"}]}).to_string()).unwrap();
        let store = ProfileStore::load(path, tmp.path().into());
        let index = store.snapshot();
        assert_eq!(index.profiles.len(), 1);
        assert!(index.find("p").is_some());
        assert!(index.active_id.is_none() && index.pool_base_profile_id.is_none());
        assert!(store
            .update(|index| index.active_id = Some("../bad".into()))
            .is_err());
    }

    #[test]
    fn starts_empty_when_profiles_index_is_missing_and_persists_selections() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");
        let profiles_dir = data_dir.join("concord-home").join("profiles");
        fs::create_dir_all(&profiles_dir).unwrap();

        let index_path = data_dir.join("profiles.json");
        let store = ProfileStore::load(index_path.clone(), profiles_dir.clone());
        let snap = store.snapshot();
        assert!(snap.profiles.is_empty());
        assert!(snap.active_id.is_none());
        assert!(snap.pool_mode);

        store
            .update(|idx| {
                idx.selections
                    .insert("PROXY".to_string(), "[Alpha] HK-01".to_string());
            })
            .unwrap();

        let reloaded = ProfileStore::load(index_path, profiles_dir).snapshot();
        assert_eq!(
            reloaded.selections.get("PROXY").map(String::as_str),
            Some("[Alpha] HK-01")
        );
    }

    #[test]
    fn deserializes_legacy_profiles_json_with_pool_defaults_true() {
        let raw = r#"{
            "activeId": "p-1",
            "profiles": [
                { "id": "p-1", "name": "Old" }
            ]
        }"#;
        let parsed: ProfilesIndex = serde_json::from_str(raw).unwrap();
        assert!(parsed.pool_mode);
        assert!(parsed.profiles[0].enabled_in_pool);
    }

    #[test]
    fn sanitizes_auto_refresh_intervals() {
        assert_eq!(
            AutoRefreshConfig {
                interval_hours: 12,
                scope: AutoRefreshScope::All,
            }
            .sanitized()
            .interval_hours,
            12
        );
        assert_eq!(
            AutoRefreshConfig {
                interval_hours: 99,
                scope: AutoRefreshScope::All,
            }
            .sanitized()
            .interval_hours,
            0
        );
    }
}
