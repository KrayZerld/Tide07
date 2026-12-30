//! Android core coordinator backed by shared `tide07-core` domain modules.
//!
//! Exposes a single high-cohesion JSON command dispatcher (`dispatch_command`) so Kotlin
//! never needs dozens of fragmented JNI entry points while reusing 100% of Tide07's
//! subscription admission, pool composition, Android TUN ruleset compilation, Geo updates,
//! diagnostics, and `ConcordRpcClient` logic.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{json, Value};
use tide07_core::atomic_json::write_bytes_atomic;
use tide07_core::diagnostics::{
    all_service_presets, probe_exit_ip, probe_service_connectivity, ProbeIdentity,
};
use tide07_core::error::{AppError, AppResult};
use tide07_core::geo_updater::{apply_pending_geo_update, get_geo_assets_status};
use tide07_core::ipc::protocol::{ProxySelectParams, TunnelMode};
use tide07_core::platform::{ActiveInterception, AppInfo};
use tide07_core::portable::AppPaths;
use tide07_core::profiles::{extract_host_from_url, new_profile_id, ProfileRecord, ProfileStore};
use tide07_core::ruleset::{
    apply_single_profile_tuning_for_platform, compose_pool_yaml_for_platform,
    load_effective_ruleset, sanitize_personal_rules_pair, sync_builtin_ruleset, NetworkTuning,
    PoolSource, RulesetPreset, TargetPlatform,
};
use tide07_core::settings::CoreSettingsStore;
use tide07_core::subscription::{fetch_subscription, sanitize_and_admit_clash_yaml};
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;

use crate::{call_rpc, probe_stats_json};

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static CORE: OnceLock<Mutex<Option<Arc<AndroidTideCore>>>> = OnceLock::new();

fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("failed to build Tokio runtime for AndroidTideCore")
    })
}

fn core_slot() -> &'static Mutex<Option<Arc<AndroidTideCore>>> {
    CORE.get_or_init(|| Mutex::new(None))
}

fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub struct AndroidTideCore {
    pub app_info: AppInfo,
    pub paths: AppPaths,
    pub profiles: ProfileStore,
    pub settings: CoreSettingsStore,
    pub interception: Mutex<Option<ActiveInterception>>,
    pub sdk_int: i32,
}

impl AndroidTideCore {
    pub fn bootstrap(data_dir: PathBuf, sdk_int: i32) -> AppResult<Self> {
        let paths = AppPaths::from_data_dir(data_dir);
        paths.ensure_writable_dirs()?;
        let _ = apply_pending_geo_update(&paths);
        let _ = paths.seed_geo_assets();
        let _ = sync_builtin_ruleset(&paths.concord_ruleset);

        let profiles = ProfileStore::load(
            paths.profiles_index_file.clone(),
            paths.profiles_dir.clone(),
        );
        let settings = CoreSettingsStore::load(paths.data_dir.join("core_settings.json"));

        Ok(Self {
            app_info: AppInfo {
                name: "Tide07-Android".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            paths,
            profiles,
            settings,
            interception: Mutex::new(None),
            sdk_int,
        })
    }

    pub fn set_interception(&self, next: Option<ActiveInterception>) {
        *self.interception.lock().unwrap_or_else(|e| e.into_inner()) = next;
    }

    pub fn current_interception(&self) -> Option<ActiveInterception> {
        self.interception
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn snapshot_json(&self) -> Value {
        let idx = self.profiles.snapshot();
        let cfg = self.settings.get();
        let geo = get_geo_assets_status(&self.paths);
        let interception = self.current_interception();
        let stats: Value = serde_json::from_str(&probe_stats_json()).unwrap_or(Value::Null);

        json!({
            "appInfo": self.app_info,
            "sdkInt": self.sdk_int,
            "dataDir": self.paths.data_dir,
            "concordHome": self.paths.concord_home,
            "activeInterception": interception,
            "settings": cfg,
            "poolMode": idx.pool_mode,
            "activeProfileId": idx.active_id,
            "profiles": idx.summaries(),
            "geo": geo,
            "stats": stats,
        })
    }

    /// Compiles the active configuration (pool or single profile) for `TargetPlatform::AndroidTun`
    /// and atomically writes it to `staging/active.yaml`.
    pub fn compile_active_yaml(&self) -> AppResult<PathBuf> {
        let idx = self.profiles.snapshot();
        let cfg = self.settings.get();
        let tuning = NetworkTuning {
            ipv6_enabled: cfg.ipv6_enabled,
            direct_rules: cfg.direct_rules,
            proxy_rules: cfg.proxy_rules,
        };

        let yaml_text = if idx.pool_mode {
            let mut sources = Vec::new();
            for rec in idx.profiles.iter().filter(|p| p.enabled_in_pool) {
                let profile_path = self.paths.profiles_dir.join(format!("{}.yaml", rec.id));
                if let Ok(raw) = fs::read_to_string(&profile_path) {
                    sources.push(PoolSource {
                        id: rec.id.clone(),
                        name: rec.name.clone(),
                        admitted_yaml: raw,
                    });
                }
            }
            if sources.is_empty() {
                return Err(AppError::InvalidInput(
                    "没有已启用的订阅，请先导入订阅".to_string(),
                ));
            }
            let effective = load_effective_ruleset(&self.paths.concord_ruleset);
            let composed = compose_pool_yaml_for_platform(
                &sources,
                idx.pool_base_profile_id.as_deref(),
                RulesetPreset::BuiltinV1,
                Some(&effective.rules),
                &tuning,
                TargetPlatform::AndroidTun,
            )?;
            composed.yaml
        } else {
            let active_id = idx
                .active_id
                .as_deref()
                .ok_or_else(|| AppError::InvalidInput("未选择当前订阅".to_string()))?;
            let profile_path = self.paths.profiles_dir.join(format!("{active_id}.yaml"));
            let raw = fs::read_to_string(&profile_path)?;
            apply_single_profile_tuning_for_platform(&raw, &tuning, TargetPlatform::AndroidTun)?
        };

        write_bytes_atomic(&self.paths.active_effective_file, yaml_text.as_bytes())?;
        Ok(self.paths.active_effective_file.clone())
    }

    pub async fn import_subscription(
        &self,
        url: String,
        name: Option<String>,
    ) -> AppResult<ProfileRecord> {
        let cancel = CancellationToken::new();
        let fetched = fetch_subscription(&url, None, Some(&cancel)).await?;
        let raw_yaml = std::str::from_utf8(&fetched.bytes)
            .map_err(|_| AppError::InvalidInput("订阅内容不是有效的 UTF-8 文本".to_string()))?;
        let admitted_yaml = sanitize_and_admit_clash_yaml(raw_yaml)?;
        let id = new_profile_id();
        let profile_path = self.paths.profiles_dir.join(format!("{id}.yaml"));
        write_bytes_atomic(&profile_path, admitted_yaml.as_bytes())?;

        let display_name = name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or(fetched.suggested_name)
            .unwrap_or_else(|| format!("Profile {}", &id[..id.len().min(6)]));

        let record = ProfileRecord {
            id: id.clone(),
            name: display_name,
            host: extract_host_from_url(&url),
            url: Some(url),
            updated_at: Some(unix_now_secs()),
            warning_count: 0,
            user_info: fetched.user_info,
            last_refresh_error: None,
            enabled_in_pool: true,
        };
        let record_clone = record.clone();
        self.profiles.update(|idx| {
            idx.profiles.push(record_clone);
            if idx.active_id.is_none() {
                idx.active_id = Some(id.clone());
            }
            if idx.pool_base_profile_id.is_none() {
                idx.pool_base_profile_id = Some(id.clone());
            }
        })?;
        let _ = self.compile_active_yaml();
        Ok(record)
    }
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
enum AndroidCommand {
    Bootstrap {
        #[serde(rename = "dataDir")]
        data_dir: String,
        #[serde(rename = "sdkInt")]
        sdk_int: i32,
    },
    Snapshot,
    ImportSubscription {
        url: String,
        name: Option<String>,
    },
    CompileActiveYaml,
    SetMode {
        mode: TunnelMode,
    },
    SetIpv6 {
        enabled: bool,
    },
    SetPersonalRules {
        #[serde(rename = "directRules")]
        direct_rules: Vec<String>,
        #[serde(rename = "proxyRules")]
        proxy_rules: Vec<String>,
    },
    GetServicePresets,
    ProbeExitIp,
    ProbeServices,
    GetProxyGroups,
    SelectProxyNode {
        group: String,
        node: String,
    },
}

fn require_core() -> AppResult<Arc<AndroidTideCore>> {
    core_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| AppError::Conflict("AndroidTideCore 尚未初始化，请先调用 bootstrap".into()))
}

pub fn dispatch_command(raw_json: &str) -> String {
    match dispatch_inner(raw_json) {
        Ok(data) => json!({ "ok": true, "data": data }).to_string(),
        Err(err) => {
            json!({ "ok": false, "code": err.code(), "error": err.to_string() }).to_string()
        }
    }
}

fn dispatch_inner(raw_json: &str) -> AppResult<Value> {
    let cmd: AndroidCommand = serde_json::from_str(raw_json)
        .map_err(|e| AppError::InvalidInput(format!("无效命令 JSON: {e}")))?;

    match cmd {
        AndroidCommand::Bootstrap { data_dir, sdk_int } => {
            let core = Arc::new(AndroidTideCore::bootstrap(
                PathBuf::from(data_dir),
                sdk_int,
            )?);
            let snap = core.snapshot_json();
            *core_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(core);
            Ok(snap)
        }
        AndroidCommand::Snapshot => Ok(require_core()?.snapshot_json()),
        AndroidCommand::ImportSubscription { url, name } => {
            let core = require_core()?;
            let _rec = runtime().block_on(core.import_subscription(url, name))?;
            Ok(core.snapshot_json())
        }
        AndroidCommand::CompileActiveYaml => {
            let core = require_core()?;
            let path = core.compile_active_yaml()?;
            Ok(json!({ "activeYamlPath": path }))
        }
        AndroidCommand::SetMode { mode } => {
            let core = require_core()?;
            core.settings.update(|s| s.proxy_mode = mode)?;
            let _ = call_rpc("config.patch", json!({ "mode": mode }));
            Ok(core.snapshot_json())
        }
        AndroidCommand::SetIpv6 { enabled } => {
            let core = require_core()?;
            core.settings.update(|s| s.ipv6_enabled = enabled)?;
            let _ = core.compile_active_yaml();
            Ok(core.snapshot_json())
        }
        AndroidCommand::SetPersonalRules {
            direct_rules,
            proxy_rules,
        } => {
            let core = require_core()?;
            let (direct, proxy) = sanitize_personal_rules_pair(&direct_rules, &proxy_rules)?;
            core.settings.update(|s| {
                s.direct_rules = direct;
                s.proxy_rules = proxy;
            })?;
            let _ = core.compile_active_yaml();
            Ok(core.snapshot_json())
        }
        AndroidCommand::GetServicePresets => Ok(json!(all_service_presets())),
        AndroidCommand::ProbeExitIp => {
            let core = require_core()?;
            let via_tunnel = core.current_interception().is_some();
            let identity = ProbeIdentity {
                session_epoch: 1,
                route_generation: match core.current_interception() {
                    Some(ActiveInterception::AndroidTun { generation }) => generation,
                    _ => 0,
                },
                via_proxy: via_tunnel,
                run_id: unix_now_secs(),
            };
            let info = runtime().block_on(async {
                tokio::time::timeout(Duration::from_secs(12), probe_exit_ip(None, identity))
                    .await
                    .map_err(|_| AppError::Internal("出口 IP 探测超时".into()))?
            })?;
            Ok(json!({ "viaTunnel": via_tunnel, "info": info }))
        }
        AndroidCommand::ProbeServices => {
            let core = require_core()?;
            let ids = core.settings.get().service_check_ids;
            let via_tunnel = core.current_interception().is_some();
            let identity = ProbeIdentity {
                session_epoch: 1,
                route_generation: match core.current_interception() {
                    Some(ActiveInterception::AndroidTun { generation }) => generation,
                    _ => 0,
                },
                via_proxy: via_tunnel,
                run_id: unix_now_secs(),
            };
            let results = runtime().block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(12),
                    probe_service_connectivity(None, identity, &ids),
                )
                .await
                .map_err(|_| AppError::Internal("服务连通性探测超时".into()))?
            })?;
            Ok(json!(results))
        }
        AndroidCommand::GetProxyGroups => {
            let res = call_rpc("proxy.groups", json!({})).map_err(AppError::Internal)?;
            Ok(res)
        }
        AndroidCommand::SelectProxyNode { group, node } => {
            let params = serde_json::to_value(ProxySelectParams {
                group: group.clone(),
                proxy: node.clone(),
            })?;
            let res = call_rpc("proxy.select", params).map_err(AppError::Internal)?;
            Ok(res)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bootstrap_and_dispatch_manage_settings_and_android_rules() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");

        let boot: Value = serde_json::from_str(&dispatch_command(
            &json!({
                "cmd": "bootstrap",
                "dataDir": data_dir.to_string_lossy(),
                "sdkInt": 35
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(boot["ok"], true);
        assert_eq!(boot["data"]["sdkInt"], 35);
        assert_eq!(boot["data"]["settings"]["proxyMode"], "rule");

        let mode_res: Value = serde_json::from_str(&dispatch_command(
            &json!({ "cmd": "setMode", "mode": "global" }).to_string(),
        ))
        .unwrap();
        assert_eq!(mode_res["ok"], true);
        assert_eq!(mode_res["data"]["settings"]["proxyMode"], "global");

        let rules_res: Value = serde_json::from_str(&dispatch_command(
            &json!({
                "cmd": "setPersonalRules",
                "directRules": ["example.cn"],
                "proxyRules": ["=api.openai.com"]
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(rules_res["ok"], true);
        assert_eq!(
            rules_res["data"]["settings"]["directRules"],
            json!(["example.cn"])
        );
        assert_eq!(
            rules_res["data"]["settings"]["proxyRules"],
            json!(["=api.openai.com"])
        );
    }
}
