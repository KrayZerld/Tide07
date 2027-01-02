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
    all_service_presets, check_app_update, exit_ip_response_failed, parse_exit_ip_json,
    probe_exit_ip, probe_service_connectivity, ProbeIdentity,
};
use tide07_core::error::{AppError, AppResult};
use tide07_core::geo_updater::{apply_pending_geo_update, get_geo_assets_status};
use tide07_core::ipc::protocol::{ProxySelectParams, TunnelMode};
use tide07_core::platform::{ActiveInterception, AppInfo};
use tide07_core::portable::AppPaths;
use tide07_core::profiles::{extract_host_from_url, new_profile_id, ProfileRecord, ProfileStore};
use tide07_core::ruleset::{
    apply_single_profile_tuning_for_platform, compose_pool_yaml_for_platform,
    load_effective_ruleset, sanitize_always_proxy_apps, sanitize_personal_rules_pair,
    sync_builtin_ruleset, NetworkTuning, PoolSource, RulesetPreset, TargetPlatform,
};
use tide07_core::settings::CoreSettingsStore;
use tide07_core::subscription::{fetch_subscription, sanitize_and_admit_clash_yaml};
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;

pub use crate::streams::CorePhase;
use crate::{
    bridge, call_rpc, probe_stats_json,
    streams::{self, engine},
};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Condvar, MutexGuard};
use tide07_core::geo_updater::{download_geo_assets, GeoTransaction, Reload};
use tide07_core::platform::SecretStore;

// Only admission and release hold this mutex. Downloads, JNI and RPC run outside it.
struct WriteGate {
    active: Option<CancellationToken>,
    writing: bool,
    stopping: bool,
    generation: u64,
}
static GATE: Mutex<WriteGate> = Mutex::new(WriteGate {
    active: None,
    writing: false,
    stopping: false,
    generation: 0,
});
static WRITE_DONE: Condvar = Condvar::new();

fn gate() -> MutexGuard<'static, WriteGate> {
    GATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_stopping(stopping: bool, generation: u64) {
    let mut state = gate();
    state.stopping = stopping;
    state.generation = generation;
    if stopping {
        if let Some(token) = state.active.clone() {
            drop(state);
            token.cancel();
        }
    }
}

pub(crate) enum Operation {
    Mutation,
    Writer,
}
impl Operation {
    fn begin(ticket: Option<u64>) -> AppResult<Self> {
        let mut state = gate();
        if ticket.is_some_and(|t| t != state.generation) || state.stopping {
            return Err(invalid("operation cancelled by stop"));
        }
        if state.active.is_some() {
            return Err(AppError::Conflict("core busy".into()));
        }
        state.active = Some(CancellationToken::new());
        Ok(Self::Mutation)
    }
    fn cancellation() -> CancellationToken {
        gate().active.clone().unwrap_or_default()
    }
    fn engine_write() -> AppResult<Self> {
        let mut state = gate();
        if state.stopping
            || state.writing
            || state
                .active
                .as_ref()
                .is_some_and(CancellationToken::is_cancelled)
        {
            return Err(AppError::Conflict(
                "engine busy or operation cancelled".into(),
            ));
        }
        state.writing = true;
        Ok(Self::Writer)
    }
    #[cfg(any(test, target_os = "android"))]
    pub fn stop_write() -> Self {
        let mut state = WRITE_DONE
            .wait_while(gate(), |s| s.writing)
            .unwrap_or_else(|e| e.into_inner());
        state.writing = true;
        Self::Writer
    }
    #[cfg(target_os = "android")]
    pub fn start() -> Result<(Self, Self), String> {
        Self::begin(None)
            .and_then(|op| Self::engine_write().map(|write| (op, write)))
            .map_err(|e| e.to_string())
    }
}
impl Drop for Operation {
    fn drop(&mut self) {
        let mut state = gate();
        match self {
            Self::Mutation => state.active = None,
            Self::Writer => {
                state.writing = false;
                WRITE_DONE.notify_one();
            }
        }
    }
}

pub(crate) fn snapshot() -> Value {
    match require_core() {
        Ok(core) => core.snapshot_json(),
        Err(_) => engine().snapshot(),
    }
}
fn invalid(msg: &str) -> AppError {
    AppError::InvalidInput(msg.into())
}
fn rpc(method: &str, params: Value) -> AppResult<Value> {
    call_rpc(method, params).map_err(AppError::Internal)
}

fn profile_key(id: &str) -> String {
    format!("profile_url:{id}")
}
fn secure_url(store: &dyn SecretStore, record: &mut ProfileRecord, url: &str) -> AppResult<()> {
    let key = profile_key(&record.id);
    store.set_secret(&key, url)?;
    record.url = Some(key);
    Ok(())
}
fn get_url(store: Option<&dyn SecretStore>, rec: &ProfileRecord) -> AppResult<String> {
    let key = profile_key(&rec.id);
    if let Some(store) = store {
        if let Some(url) = store.get_secret(&key)? {
            return Ok(url);
        }
    }
    rec.url
        .clone()
        .filter(|u| u != &key)
        .ok_or_else(|| AppError::NotFound("subscription secret unavailable".into()))
}
pub(crate) fn validate(report: &Value) -> AppResult<()> {
    let Some(issues) = report.get("issues") else {
        return Ok(());
    };
    let issues = issues
        .as_array()
        .ok_or_else(|| invalid("config.validate malformed issues"))?;
    let count = issues
        .iter()
        .filter(|v| {
            v["severity"]
                .as_str()
                .is_some_and(|s| s.eq_ignore_ascii_case("error"))
        })
        .count();
    if count > 0 {
        return Err(invalid(&format!(
            "config.validate rejected candidate ({count} errors)"
        )));
    }
    Ok(())
}
fn transaction(
    candidate: &Path,
    active: &Path,
    mut invoke: impl FnMut(&str, Value) -> AppResult<Value>,
    selection: &BTreeMap<String, String>,
    mode: TunnelMode,
    old_mode: TunnelMode,
    mut fault: impl FnMut(&str),
) -> AppResult<Value> {
    let bytes = fs::read(candidate)?;
    let report = invoke("config.validate", json!({"profile":{"path":candidate}}))?;
    validate(&report)?;
    let mut apply = |path: &Path, mode: TunnelMode| -> AppResult<Value> {
        let res = invoke(
            "config.apply",
            json!({"source":{"whole":{"path":path,"selection":selection}}}),
        )?;
        invoke("config.patch", json!({"mixedPort":0,"mode":mode}))?;
        Ok(res)
    };
    let result = apply(candidate, mode).and_then(|v| {
        write_bytes_atomic(active, &bytes)?;
        Ok(v)
    });
    match result {
        Ok(v) => Ok(v),
        Err(err) => {
            if !active.is_file() || apply(active, old_mode).is_err() {
                fault("configuration rollback unavailable or failed");
                return Err(AppError::Internal(format!(
                    "{err}, rollback unavailable or failed"
                )));
            }
            Err(err)
        }
    }
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static CORE: OnceLock<Mutex<Option<Arc<AndroidTideCore>>>> = OnceLock::new();

pub(crate) fn runtime() -> &'static Runtime {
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

    pub sdk_int: i32,
    published: Mutex<Value>,
    volatile_urls: Mutex<BTreeMap<String, String>>,
}

impl AndroidTideCore {
    pub fn bootstrap(data_dir: PathBuf, sdk_int: i32) -> AppResult<Self> {
        let paths = AppPaths::from_data_dir(data_dir);
        paths.ensure_writable_dirs()?;
        crate::file_sink::init_file_log(&paths.log_file);
        tracing::info!(sdk_int, "AndroidTideCore bootstrapped");
        apply_pending_geo_update(&paths)?;
        paths.seed_geo_assets()?;
        sync_builtin_ruleset(&paths.concord_ruleset)?;

        let profiles = ProfileStore::load(
            paths.profiles_index_file.clone(),
            paths.profiles_dir.clone(),
        );
        let settings = CoreSettingsStore::load(paths.data_dir.join("core_settings.json"));

        let core = Self {
            app_info: AppInfo {
                name: "Tide07-Android".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
            },
            paths,
            profiles,
            settings,

            sdk_int,
            published: Mutex::new(Value::Null),
            volatile_urls: Mutex::default(),
        };
        core.publish();
        Ok(core)
    }

    pub fn current_interception(&self) -> Option<ActiveInterception> {
        engine().interception.clone()
    }
    // Snapshot readers never see a candidate while validation or rollback is in progress.
    fn metadata(&self) -> Value {
        let idx = self.profiles.snapshot();
        let mut summaries = idx.summaries();
        {
            let memory = self.volatile_urls.lock().unwrap_or_else(|e| e.into_inner());
            for p in &mut summaries {
                p.has_url |= memory.contains_key(&p.id)
            }
        }
        json!({
            "appInfo":self.app_info,"sdkInt":self.sdk_int,"dataDir":self.paths.data_dir,
            "concordHome":self.paths.concord_home,"settings":self.settings.get(),
            "poolMode":idx.pool_mode,"activeProfileId":idx.active_id,
            "profiles":summaries,"geo":get_geo_assets_status(&self.paths)
        })
    }
    fn publish(&self) {
        let metadata = self.metadata();
        *self.published.lock().unwrap_or_else(|e| e.into_inner()) = metadata;
    }
    pub fn snapshot_json(&self) -> Value {
        let stats: Value = serde_json::from_str(&probe_stats_json()).unwrap_or_default();
        let state = engine();
        let mut value = self
            .published
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        value["stats"] = stats;
        value
            .as_object_mut()
            .unwrap()
            .extend(state.snapshot().as_object().unwrap().clone());
        value
    }
    fn apply(&self, old_mode: TunnelMode) -> AppResult<Value> {
        self.apply_with_geo_guard(old_mode, true)
    }
    fn apply_with_geo_guard(&self, old_mode: TunnelMode, check_geo: bool) -> AppResult<Value> {
        if check_geo {
            tide07_core::geo_updater::ensure_consistent(&self.paths)?;
        }
        let path = self.compile_candidate_yaml()?;
        engine().cancel_delay(None);
        engine().cancel_service(None);
        transaction(
            &path,
            &self.paths.active_effective_file,
            rpc,
            &self.profiles.snapshot().selections,
            self.settings.get().proxy_mode,
            old_mode,
            |msg| engine().fault(msg),
        )?;
        Ok(json!({"activeYamlPath":self.paths.active_effective_file}))
    }
    fn check_size(&self) -> AppResult<()> {
        if self.metadata().to_string().len() > 128 * 1024 {
            return Err(invalid("snapshot size limit exceeded"));
        }
        Ok(())
    }
    fn change(&self, update: impl FnOnce() -> AppResult<()>) -> AppResult<Value> {
        let idx = self.profiles.snapshot();
        let cfg = self.settings.get();
        let _write = Operation::engine_write()?;
        let live = engine().live();
        update()?;
        let result = self.check_size().and_then(|_| {
            if live {
                self.apply(cfg.proxy_mode)?;
            }
            Ok(())
        });
        if let Err(err) = result {
            let a = self.profiles.update(|i| *i = idx);
            let b = self.settings.update(|s| *s = cfg);
            if a.is_err() || b.is_err() {
                engine().fault("metadata rollback failed")
            }
            return Err(err);
        }
        self.changed()
    }
    fn changed(&self) -> AppResult<Value> {
        let metadata = self.metadata();
        {
            let mut state = engine();
            *self.published.lock().unwrap_or_else(|e| e.into_inner()) = metadata;
            state.changed();
        }
        Ok(self.snapshot_json())
    }
    pub fn compile_candidate_yaml(&self) -> AppResult<PathBuf> {
        let idx = self.profiles.snapshot();
        let cfg = self.settings.get();
        let tuning = NetworkTuning {
            ipv6_enabled: cfg.ipv6_enabled,
            direct_rules: cfg.direct_rules,
            proxy_rules: cfg.proxy_rules,
            always_proxy_apps: cfg.always_proxy_apps,
        };

        let yaml_text = if idx.pool_mode {
            let mut sources = Vec::new();
            for rec in idx.profiles.iter().filter(|p| p.enabled_in_pool) {
                let raw = fs::read_to_string(self.profiles.yaml_path(&rec.id)?)?;
                sources.push(PoolSource {
                    id: rec.id.clone(),
                    name: rec.name.clone(),
                    admitted_yaml: raw,
                });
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
            let profile_path = self.profiles.yaml_path(active_id)?;
            let raw = fs::read_to_string(&profile_path)?;
            apply_single_profile_tuning_for_platform(&raw, &tuning, TargetPlatform::AndroidTun)?
        };

        write_bytes_atomic(&self.paths.candidate_effective_file, yaml_text.as_bytes())?;
        Ok(self.paths.candidate_effective_file.clone())
    }

    fn migrate(&self, store: &dyn SecretStore) -> AppResult<()> {
        let mut idx = self.profiles.snapshot();
        let mut dirty = false;
        let memory = self
            .volatile_urls
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        for rec in &mut idx.profiles {
            if let Some(url) = rec
                .url
                .clone()
                .filter(|u| u != &profile_key(&rec.id))
                .or_else(|| memory.get(&rec.id).cloned())
            {
                secure_url(store, rec, &url)?;
                dirty = true;
            }
        }
        if dirty {
            let _write = Operation::engine_write()?;
            self.profiles.update(|i| *i = idx)?;
            self.volatile_urls
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clear();
            engine().changed()
        }
        Ok(())
    }
    fn record(&self, id: &str) -> AppResult<ProfileRecord> {
        self.profiles
            .snapshot()
            .find(id)
            .cloned()
            .ok_or_else(|| AppError::NotFound("subscription".into()))
    }
    fn import(
        &self,
        url: String,
        name: Option<String>,
        existing: Option<ProfileRecord>,
        store: Option<&dyn SecretStore>,
    ) -> AppResult<Value> {
        let cancel = Operation::cancellation();
        let fetched = runtime()
            .block_on(fetch_subscription(&url, None, Some(&cancel)))
            .map_err(|_| invalid("subscription fetch failed"))?;
        if cancel.is_cancelled() {
            return Err(invalid("subscription refresh cancelled"));
        }
        let raw = std::str::from_utf8(&fetched.bytes)
            .map_err(|_| invalid("invalid subscription UTF-8"))?;
        let yaml =
            sanitize_and_admit_clash_yaml(raw).map_err(|_| invalid("invalid subscription YAML"))?;
        let safe_name = sanitize_profile_name(name.as_deref(), &url)
            .or_else(|| sanitize_profile_name(fetched.suggested_name.as_deref(), &url))
            .unwrap_or_else(|| "Subscription".into());
        let mut rec = existing.clone().unwrap_or_else(|| ProfileRecord {
            id: new_profile_id(),
            name: safe_name,
            host: extract_host_from_url(&url),
            url: None,
            updated_at: None,
            warning_count: 0,
            user_info: None,
            last_refresh_error: None,
            enabled_in_pool: true,
        });
        rec.user_info = fetched.user_info;
        rec.updated_at = Some(unix_now_secs());
        rec.last_refresh_error = None;
        let id = rec.id.clone();
        let path = self.profiles.yaml_path(&id)?;
        let backup = if path.try_exists()? {
            Some(fs::read(&path)?)
        } else {
            None
        };
        if let Some(store) = store {
            secure_url(store, &mut rec, &url)?
        } else {
            rec.url = None;
            self.volatile_urls
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(id.clone(), url);
        }
        let result = self.change(|| {
            write_bytes_atomic(&path, yaml.as_bytes())?;
            self.profiles.update(|idx| {
                if let Some(old) = idx.profiles.iter_mut().find(|r| r.id == id) {
                    *old = rec
                } else {
                    idx.profiles.push(rec)
                }
                idx.active_id.get_or_insert(id.clone());
                idx.pool_base_profile_id.get_or_insert(id.clone());
            })?;
            Ok(())
        });
        if result.is_err() {
            if existing.is_none() {
                self.volatile_urls
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&id);
            }
            if let Some(old) = backup {
                if write_bytes_atomic(&path, &old).is_err() {
                    engine().fault("profile restore failed")
                }
            } else if path.exists() {
                fs::remove_file(path)?
            }
            if let Some(s) = store.filter(|_| existing.is_none()) {
                s.delete_secret(&profile_key(&id))?
            }
        }
        result
    }
    fn delete(&self, id: &str, store: Option<&dyn SecretStore>) -> AppResult<Value> {
        let rec = self.record(id)?;
        let path = self.profiles.yaml_path(id)?;
        let key = profile_key(id);
        let has_secret_ref = rec.url.as_ref() == Some(&key);
        let secret_store = if has_secret_ref {
            Some(store.ok_or_else(|| AppError::Conflict("secret store required".into()))?)
        } else {
            None
        };
        // Commit index and active config transaction BEFORE deleting secret/YAML so a failed
        // delete (e.g. removing the last active profile while running) never loses credentials.
        let result = self.change(|| {
            self.profiles.update(|idx| {
                idx.profiles.retain(|r| r.id != id);
                let first = idx.profiles.first().map(|r| r.id.clone());
                if idx.active_id.as_deref() == Some(id) {
                    idx.active_id = first.clone()
                }
                if idx.pool_base_profile_id.as_deref() == Some(id) {
                    idx.pool_base_profile_id = first
                }
            })?;
            Ok(())
        });
        if result.is_ok() {
            self.volatile_urls
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(id);
            if let Some(s) = secret_store {
                if let Err(err) = s.delete_secret(&key) {
                    bridge::error(&format!("secret cleanup deferred: {}", err.code()));
                }
            }
            if let Err(err) = fs::remove_file(path) {
                if err.kind() != std::io::ErrorKind::NotFound {
                    bridge::error(&format!("profile yaml cleanup deferred: {}", err.kind()));
                }
            }
        }
        result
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
        #[serde(rename = "appVersion")]
        app_version: Option<String>,
    },
    Snapshot,
    SetStopping {
        stopping: bool,
        generation: u64,
    },
    RefreshSubscription {
        ticket: Option<u64>,
        id: String,
    },
    DeleteSubscription {
        id: String,
    },
    SelectProfile {
        id: String,
    },
    SetPoolMode {
        enabled: bool,
    },
    SetProfilePoolEnabled {
        id: String,
        enabled: bool,
    },
    CompileAndApply,
    GetGeoStatus,
    CheckAndUpdateGeo {
        ticket: Option<u64>,
    },
    StartDelayTest {
        #[serde(rename = "issuedAtNanos")]
        issued_at_nanos: Option<u64>,
        #[serde(rename = "requestId")]
        request_id: Option<String>,
        group: Option<String>,
        url: Option<String>,
        #[serde(rename = "timeoutMs")]
        timeout_ms: Option<u64>,
    },
    GetDelayResults {
        #[serde(rename = "runId")]
        run_id: u64,
        offset: usize,
    },
    CancelDelayTest {
        #[serde(rename = "runId")]
        run_id: Option<u64>,
    },
    GetConnections {
        offset: Option<usize>,
        limit: Option<usize>,
        query: Option<String>,
    },
    GetLogs {
        limit: Option<usize>,
        after: Option<u64>,
    },
    CloseConnection {
        id: Value,
    },
    CloseAllConnections,
    NetworkUpdate {
        #[serde(rename = "dnsServers")]
        dns_servers: Vec<std::net::IpAddr>,
        #[serde(rename = "interfaceChanged")]
        interface_changed: bool,
    },
    ImportSubscription {
        ticket: Option<u64>,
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
    SetAlwaysProxyApps {
        packages: Vec<String>,
    },
    SetPerAppRouting {
        #[serde(rename = "bypassApps")]
        bypass_apps: Vec<String>,
        #[serde(rename = "alwaysProxyApps")]
        always_proxy_apps: Vec<String>,
    },
    GetServicePresets,
    ProbeExitIp,
    ProbeServices,
    RefreshGeoMetadata,
    StartServiceProbe {
        #[serde(rename = "issuedAtNanos")]
        issued_at_nanos: Option<u64>,
        #[serde(rename = "requestId")]
        request_id: Option<String>,
    },
    CancelServiceProbe {
        #[serde(rename = "runId")]
        run_id: Option<u64>,
    },
    GetProxyGroups,
    SelectProxyNode {
        group: String,
        node: String,
    },
    FlushLogs,
    SetStreamDemand {
        traffic: bool,
        connections: bool,
        seq: Option<u64>,
    },
    CheckAppUpdate,
}

fn require_core() -> AppResult<Arc<AndroidTideCore>> {
    core_slot()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .ok_or_else(|| AppError::Conflict("AndroidTideCore 尚未初始化，请先调用 bootstrap".into()))
}

pub fn dispatch_command(raw: &str) -> String {
    let result = dispatch_inner(raw).and_then(|data| {
        let out = json!({"ok":true,"data":data}).to_string();
        if out.len() > bridge::MAX_JSON {
            Err(invalid("response too large"))
        } else {
            Ok(out)
        }
    });
    result.unwrap_or_else(|err| {
        let msg: String = err.to_string().chars().take(1024).collect();
        // The caller owns conflict retries. Do not publish transient failures as global errors.
        if !matches!(err, AppError::Conflict(_)) {
            bridge::error(&msg);
        }
        json!({"ok":false,"code":err.code(),"error":msg}).to_string()
    })
}
fn dispatch_inner(raw: &str) -> AppResult<Value> {
    use AndroidCommand::*;
    if raw.len() > bridge::MAX_JSON {
        return Err(invalid("command too large"));
    }
    let cmd: AndroidCommand =
        serde_json::from_str(raw).map_err(|_| invalid("invalid command JSON or fields"))?;
    match cmd {
        Snapshot => return Ok(snapshot()),
        SetStopping {
            stopping,
            generation,
        } => {
            set_stopping(stopping, generation);
            return Ok(Value::Null);
        }
        GetConnections {
            offset,
            limit,
            query,
        } => {
            return Ok(engine().page(
                offset.unwrap_or(0),
                limit.unwrap_or(50),
                &query.unwrap_or_default(),
            ))
        }
        GetLogs { limit, after } => return Ok(engine().logs(limit.unwrap_or(100), after)),
        FlushLogs => {
            let _ = crate::file_sink::flush_file_log_timeout(Duration::from_secs(2));
            let core = require_core()?;
            let files = crate::file_sink::collect_log_files(&core.paths.log_file);
            return Ok(json!({ "files": files }));
        }
        SetStreamDemand {
            traffic,
            connections,
            seq,
        } => {
            streams::set_stream_demand(traffic, connections, seq);
            return Ok(json!({ "traffic": traffic, "connections": connections }));
        }
        CheckAppUpdate => {
            let core = require_core()?;
            let current_ver = core.app_info.version.clone();
            let info = runtime().block_on(async {
                tokio::time::timeout(
                    Duration::from_secs(12),
                    check_app_update(&current_ver, None),
                )
                .await
                .map_err(|_| AppError::Internal("检查更新超时".into()))?
            })?;
            return Ok(json!(info));
        }
        GetDelayResults { run_id, offset } => return engine().delay_page(run_id, offset),
        CancelDelayTest { run_id } => {
            return Ok(json!({"cancelled":engine().cancel_delay(run_id)}))
        }
        NetworkUpdate {
            dns_servers,
            interface_changed,
        } => {
            return rpc(
                "network.update",
                json!({"dnsServers":dns_servers,"interfaceChanged":interface_changed}),
            )
        }
        CloseConnection { id } => {
            let id = match id {
                Value::String(s) if !s.trim().is_empty() => s
                    .parse::<u64>()
                    .map(Value::from)
                    .unwrap_or(Value::String(s)),
                v if v.is_u64() => v,
                _ => return Err(invalid("invalid connection id")),
            };
            return rpc("connection.close", json!({"ids":[id]}));
        }
        CloseAllConnections => return rpc("connection.close", json!({"all":true})),
        GetProxyGroups => {
            let mut data = rpc("proxy.groups", json!({}))?;
            let name = primary_group(&data).ok();
            if let Some(obj) = data.as_object_mut() {
                obj.insert("primaryGroupName".into(), json!(name));
            }
            return Ok(data);
        }
        StartServiceProbe {
            request_id,
            issued_at_nanos,
        } => return service::start(request_id, issued_at_nanos),
        CancelServiceProbe { run_id } => {
            return Ok(json!({"cancelled":engine().cancel_service(run_id)}))
        }
        GetGeoStatus => return Ok(json!(get_geo_assets_status(&require_core()?.paths))),
        AndroidCommand::GetServicePresets => return Ok(json!(all_service_presets())),
        AndroidCommand::ProbeExitIp => {
            let core = require_core()?;
            let interception = core.current_interception();
            let route_generation = match interception {
                Some(ActiveInterception::AndroidTun { generation }) => generation,
                _ => 0,
            };
            if engine().live() {
                let proxy = resolve_probe_proxy()?;
                let identity = ProbeIdentity {
                    session_epoch: 1,
                    route_generation,
                    via_proxy: true,
                    run_id: unix_now_secs(),
                };
                // Separate requests keep plaintext out of any concurrent provider race.
                let probe = |urls: &[&str], plaintext: bool| {
                    let res = rpc(
                        "probe.outboundIp",
                        json!({
                            "proxy": proxy, "urls": urls, "timeout": 5000
                        }),
                    )?;
                    parse_concord_outbound_ip(&res, identity, plaintext)
                };
                let info = probe(&[
                    "https://api.ipapi.is/",
                    "https://ipwho.is/",
                    "https://api.ip.sb/geoip",
                    "https://ipinfo.io/json",
                ], false).or_else(|err| {
                    {
                        let state = engine();
                        if !state.live() || state.interception != interception {
                            return Err(err);
                        }
                    }
                    probe(&["http://ip-api.com/json/?fields=status,country,countryCode,city,isp,as,query,proxy,hosting"], true)
                })?;
                let via_tunnel = matches!(engine().phase, CorePhase::Running);
                return Ok(json!({ "viaTunnel": via_tunnel, "viaProxy": true, "info": info }));
            }
            let identity = ProbeIdentity {
                session_epoch: 1,
                route_generation,
                via_proxy: false,
                run_id: unix_now_secs(),
            };
            let info = runtime().block_on(async {
                tokio::time::timeout(Duration::from_secs(12), probe_exit_ip(None, identity))
                    .await
                    .map_err(|_| AppError::Internal("出口 IP 探测超时".into()))?
            })?;
            return Ok(json!({ "viaTunnel": false, "viaProxy": false, "info": info }));
        }
        AndroidCommand::ProbeServices => {
            let core = require_core()?;
            if engine().live() {
                let proxy = resolve_probe_proxy()?;
                let names = vec![
                    "google",
                    "github",
                    "youtube",
                    "chatgpt",
                    "claude",
                    "gemini",
                    "netflix",
                    "disney-plus",
                ];
                let res = rpc(
                    "probe.services",
                    json!({
                        "proxy": proxy,
                        "names": names,
                        "timeout": 5000
                    }),
                )?;
                let via_tunnel = matches!(engine().phase, CorePhase::Running);
                let items = parse_concord_services(&res, via_tunnel)?;
                return Ok(json!(items));
            }
            let ids = core.settings.get().service_check_ids;
            let interception = core.current_interception();
            let identity = ProbeIdentity {
                session_epoch: 1,
                route_generation: match interception {
                    Some(ActiveInterception::AndroidTun { generation }) => generation,
                    _ => 0,
                },
                via_proxy: false,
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
            return Ok(json!(results));
        }

        _ => {}
    }
    let ticket = match &cmd {
        ImportSubscription { ticket, .. }
        | RefreshSubscription { ticket, .. }
        | CheckAndUpdateGeo { ticket } => *ticket,
        _ => None,
    };
    let _op = Operation::begin(ticket)?;
    let store = bridge::store();
    if let Bootstrap {
        data_dir,
        sdk_int,
        app_version,
    } = cmd
    {
        if !Path::new(&data_dir).is_absolute() || sdk_int < 24 {
            return Err(invalid("invalid dataDir or sdkInt"));
        }
        if !matches!(
            engine().phase,
            CorePhase::Uninitialized | CorePhase::CoreReady
        ) {
            return Err(AppError::Conflict("stop engine before bootstrap".into()));
        }
        let mut core = AndroidTideCore::bootstrap(data_dir.into(), sdk_int)?;
        if let Some(v) = app_version {
            core.app_info.version = v
        }
        if let Some(s) = store.as_deref() {
            core.migrate(s)?
        }
        core.check_size()?;
        core.publish();
        let _write = Operation::engine_write()?;
        *core_slot().lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(core));
        engine().transition(CorePhase::CoreReady);
        return Ok(snapshot());
    }
    let core = require_core()?;
    if let Some(s) = store.as_deref() {
        core.migrate(s)?
    }
    let idx = &core.profiles;
    match cmd {
        ImportSubscription { url, name, .. } => core.import(url, name, None, store.as_deref()),
        RefreshSubscription { id, .. } => {
            let rec = core.record(&id)?;
            let url = if store.is_none() && rec.url.is_none() {
                core.volatile_urls
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(&id)
                    .cloned()
                    .ok_or_else(|| AppError::NotFound("subscription secret unavailable".into()))?
            } else {
                get_url(store.as_deref(), &rec)?
            };
            core.import(url, None, Some(rec), store.as_deref())
        }
        DeleteSubscription { id } => core.delete(&id, store.as_deref()),
        SelectProfile { id } => {
            core.record(&id)?;
            core.change(|| {
                idx.update(|i| {
                    i.active_id = Some(id.clone());
                    i.pool_base_profile_id = Some(id);
                })?;
                Ok(())
            })
        }
        SetPoolMode { enabled } => core.change(|| {
            idx.update(|i| i.pool_mode = enabled)?;
            Ok(())
        }),
        SetProfilePoolEnabled { id, enabled } => {
            core.record(&id)?;
            core.change(|| {
                idx.update(|i| {
                    for p in &mut i.profiles {
                        if p.id == id {
                            p.enabled_in_pool = enabled
                        }
                    }
                })?;
                Ok(())
            })
        }
        SetMode { mode } => core.change(|| {
            core.settings.update(|s| s.proxy_mode = mode)?;
            Ok(())
        }),
        SetIpv6 { enabled } => core.change(|| {
            core.settings.update(|s| s.ipv6_enabled = enabled)?;
            Ok(())
        }),
        SetPersonalRules {
            direct_rules,
            proxy_rules,
        } => {
            let (direct, proxy) = sanitize_personal_rules_pair(&direct_rules, &proxy_rules)?;
            core.change(|| {
                core.settings.update(|s| {
                    s.direct_rules = direct;
                    s.proxy_rules = proxy;
                })?;
                Ok(())
            })
        }
        SetAlwaysProxyApps { packages } => {
            let clean = sanitize_always_proxy_apps(&packages)?;
            core.change(|| {
                core.settings.update(|s| {
                    s.always_proxy_apps = clean;
                })?;
                Ok(())
            })
        }
        SetPerAppRouting {
            bypass_apps,
            always_proxy_apps,
        } => {
            let clean_bypass = sanitize_always_proxy_apps(&bypass_apps)?;
            let clean_always = sanitize_always_proxy_apps(&always_proxy_apps)?;
            if clean_bypass.iter().any(|p| clean_always.binary_search(p).is_ok()) {
                return Err(AppError::InvalidInput(
                    "同一应用不能同时出现在绕过代理和始终代理名单中".into(),
                ));
            }
            let always_changed = core.settings.get().always_proxy_apps != clean_always;
            if always_changed {
                core.change(|| {
                    core.settings.update(|s| {
                        s.bypass_apps = clean_bypass;
                        s.always_proxy_apps = clean_always;
                    })?;
                    Ok(())
                })
            } else {
                // Only TUN bypass list changed: persist atomically without triggering unnecessary Concord reload.
                let _write = Operation::engine_write()?;
                core.settings.update(|s| {
                    s.bypass_apps = clean_bypass;
                })?;
                core.changed()
            }
        }
        RefreshGeoMetadata => core.changed(),
        CompileActiveYaml => Ok(json!({"activeYamlPath":core.compile_candidate_yaml()?})),
        CompileAndApply => {
            let _write = Operation::engine_write()?;
            let result = core.apply(core.settings.get().proxy_mode)?;
            engine().changed();
            Ok(result)
        }
        SelectProxyNode { group, node } => {
            let _write = Operation::engine_write()?;
            let res = rpc(
                "proxy.select",
                json!(ProxySelectParams {
                    group: group.clone(),
                    proxy: node.clone()
                }),
            )?;
            engine().selection_changed(&group, &node);
            idx.update(|i| {
                i.selections.insert(group, node);
            })?;
            engine().changed();
            Ok(res)
        }
        StartDelayTest {
            issued_at_nanos,
            request_id,
            group,
            url,
            timeout_ms,
        } => streams::delay(request_id, issued_at_nanos, group, url, timeout_ms),
        CheckAndUpdateGeo { .. } => {
            let cancel = Operation::cancellation();
            let download = runtime()
                .block_on(cancel.run_until_cancelled(download_geo_assets(None)))
                .ok_or_else(|| invalid("Geo update cancelled"))??;
            let _write = Operation::engine_write()?;
            let mut tx = GeoTransaction::prepare(&core.paths, &download)?;
            let result = update_geo(&core, &mut tx, &download);
            core.changed()?;
            result?;
            Ok(json!(get_geo_assets_status(&core.paths)))
        }
        _ => Err(invalid("unsupported command")),
    }
}

fn resolve_probe_proxy() -> AppResult<String> {
    primary_group(&rpc("proxy.groups", json!({}))?)
}

#[path = "service.rs"]
mod service;

fn primary_group(groups_val: &Value) -> AppResult<String> {
    let groups = groups_val
        .get("groups")
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::Internal("proxy.groups 返回缺少 groups 字段".into()))?;
    let names: Vec<&str> = groups
        .iter()
        .filter_map(|g| g.get("name").and_then(Value::as_str))
        .filter(|n| {
            !n.is_empty() && !n.eq_ignore_ascii_case("DIRECT") && !n.eq_ignore_ascii_case("REJECT")
        })
        .collect();
    const PREFERRED: [&str; 4] = ["PROXY", "Proxy", "节点选择", "GLOBAL"];
    for preferred in PREFERRED {
        if let Some(found) = names.iter().find(|n| **n == preferred) {
            return Ok((*found).to_string());
        }
    }
    for preferred in PREFERRED {
        if let Some(found) = names.iter().find(|n| n.eq_ignore_ascii_case(preferred)) {
            return Ok((*found).to_string());
        }
    }
    names
        .first()
        .map(|s| (*s).to_string())
        .ok_or_else(|| AppError::Internal("当前没有可用于代理探测的策略组".into()))
}

fn parse_concord_outbound_ip(
    res: &Value,
    identity: ProbeIdentity,
    plaintext: bool,
) -> AppResult<Value> {
    if let Some(err) = res.get("error").and_then(Value::as_str) {
        if !err.trim().is_empty() {
            return Err(AppError::Internal(format!("出口 IP 探测失败: {err}")));
        }
    }
    let body = res.get("body").and_then(Value::as_str).unwrap_or_default();
    let delay = res.get("delay").and_then(Value::as_i64).unwrap_or(0);
    let chains = res.get("chains").cloned().unwrap_or_else(|| json!([]));

    let parsed: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
    if exit_ip_response_failed(&parsed)
        || (plaintext && (parsed["status"] != "success" || !parsed["query"].is_string()))
    {
        return Err(invalid("出口 IP 查询源返回失败状态"));
    }
    if let Some(report) = parse_exit_ip_json(&parsed, identity) {
        let mut out = serde_json::to_value(&report)
            .map_err(|err| AppError::Internal(format!("序列化出口 IP 报告失败: {err}")))?;
        if let Some(obj) = out.as_object_mut() {
            obj.insert(
                "latencyMs".into(),
                json!(if delay >= 0 { Some(delay) } else { None }),
            );
            obj.insert("chains".into(), chains);
        }
        return Ok(out);
    }

    let candidate_ip = parsed
        .get("ip")
        .or_else(|| parsed.get("query"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| body.trim())
        .trim();
    let ip = candidate_ip
        .parse::<std::net::IpAddr>()
        .map(|addr| addr.to_string())
        .map_err(|_| AppError::Internal("出口 IP 响应不包含合法 IP 地址".into()))?;
    let country = parsed
        .get("country")
        .or_else(|| parsed.get("country_code"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let region = parsed
        .get("region")
        .or_else(|| parsed.get("regionName"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let city = parsed
        .get("city")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let org = parsed
        .get("org")
        .or_else(|| parsed.get("organization"))
        .or_else(|| parsed.get("isp"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    Ok(json!({
        "ip": ip,
        "country": country,
        "region": region,
        "city": city,
        "org": org,
        "ipType": "unknown",
        "purityLevel": "insufficient",
        "latencyMs": if delay >= 0 { Some(delay) } else { None },
        "chains": chains
    }))
}

fn concord_service_display_name(id: &str) -> &str {
    match id {
        "google" => "Google",
        "github" => "GitHub",
        "youtube" => "YouTube",
        "chatgpt" => "ChatGPT",
        "claude" => "Claude",
        "gemini" => "Gemini",
        "netflix" => "Netflix",
        "disney-plus" => "Disney+",
        other => other,
    }
}

fn parse_concord_services(res: &Value, via_tunnel: bool) -> AppResult<Vec<Value>> {
    let items = res
        .get("items")
        .and_then(Value::as_array)
        .ok_or_else(|| AppError::Internal("probe.services 返回缺少 items 数组".into()))?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let id = item.get("name").and_then(Value::as_str)?;
            let status = item
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("failed");
            let ok = matches!(status, "available" | "originals-only");
            let delay = item.get("delay").and_then(Value::as_i64);
            let region = item
                .get("region")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some(json!({
                "id": id,
                "name": concord_service_display_name(id),
                "ok": ok,
                "status": status,
                "region": region,
                "latencyMs": delay.filter(|&d| d >= 0),
                "viaTunnel": via_tunnel,
                "error": if ok { Value::Null } else { json!(status) }
            }))
        })
        .collect())
}

fn sanitize_profile_name(candidate: Option<&str>, source_url: &str) -> Option<String> {
    let clean: String = candidate?
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let url_trimmed = source_url.trim();
    if trimmed == url_trimmed
        || (!url_trimmed.is_empty() && trimmed.contains(url_trimmed))
        || lower.contains("://")
        || trimmed.contains('?')
        || ["token=", "key=", "secret=", "password=", "auth=", "bearer "]
            .iter()
            .any(|needle| lower.contains(needle))
    {
        return None;
    }
    // Reject names leaking query values (>= 6 chars) or long opaque path tokens (>= 12 chars)
    // from the source subscription URL (e.g. Content-Disposition filename echoing a path token).
    let no_frag = url_trimmed.split('#').next().unwrap_or(url_trimmed);
    let (before_query, query) = match no_frag.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (no_frag, None),
    };
    if let Some(q) = query {
        for pair in q.split('&') {
            if let Some((_, val)) = pair.split_once('=') {
                let v = val.trim();
                if v.len() >= 6 && lower.contains(&v.to_ascii_lowercase()) {
                    return None;
                }
            }
        }
    }
    if let Some((_, after_scheme)) = before_query.split_once("://") {
        if let Some((_, path_part)) = after_scheme.split_once('/') {
            for seg in path_part.split('/') {
                let s = seg.trim();
                if s.len() >= 12 && lower.contains(&s.to_ascii_lowercase()) {
                    return None;
                }
            }
        }
    }
    Some(trimmed.to_string())
}

fn update_geo(
    core: &Arc<AndroidTideCore>,
    tx: &mut GeoTransaction,
    download: &tide07_core::geo_updater::Download,
) -> AppResult<()> {
    let result = (|| -> AppResult<()> {
        if !tx.replace(&core.paths, download)? {
            return Ok(());
        }
        let live = engine().live();
        // confirm() restores the previous Geo files before requesting a rollback reload.
        // Run synchronous RPCs outside the async context used by confirm().
        runtime().block_on(tx.confirm(&core.paths, |kind| {
            let core = core.clone();
            async move {
                if !live {
                    return Ok(());
                }
                tokio::task::spawn_blocking(move || {
                    let mode = core.settings.get().proxy_mode;
                    if kind == Reload::Update {
                        core.apply_with_geo_guard(mode, false)?;
                    } else {
                        let params = json!({"source":{"whole":{
                            "path":core.paths.active_effective_file,
                            "selection":core.profiles.snapshot().selections
                        }}});
                        rpc("config.apply", params)?;
                        rpc("config.patch", json!({"mode":mode,"mixedPort":0}))?;
                    }
                    Ok(())
                })
                .await
                .map_err(|_| AppError::Internal("Geo reload panic".into()))?
            }
        }))
    })();
    if result.is_err() && get_geo_assets_status(&core.paths).pending_restart {
        engine().fault("Geo recovery required")
    }
    result
}
#[cfg(test)]
static TEST_ENGINE: Mutex<()> = Mutex::new(());
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_cancels_download_and_waits_for_commit() {
        let _test = TEST_ENGINE.lock().unwrap_or_else(|e| e.into_inner());
        let mutation = Operation::begin(None).unwrap();
        let token = Operation::cancellation();
        let write = Operation::engine_write().unwrap();
        dispatch_inner(r#"{"cmd":"setStopping","stopping":true,"generation":1}"#).unwrap();
        assert!(token.is_cancelled());
        let stop = std::thread::spawn(Operation::stop_write);
        drop(write);
        drop(stop.join().unwrap());
        assert!(Operation::engine_write().is_err());
        dispatch_inner(r#"{"cmd":"setStopping","stopping":false,"generation":1}"#).unwrap();
        assert!(Operation::engine_write().is_err());
        drop(mutation);
        assert!(Operation::begin(Some(0)).is_err());
        let _next = Operation::begin(Some(1)).unwrap();
        assert!(Operation::engine_write().is_ok());
    }

    #[test]
    fn outbound_fallback_rejects_failure_and_keeps_generic_fields() {
        let parse_with_transport = |body: Value, plaintext| {
            parse_concord_outbound_ip(
                &json!({"body":body.to_string()}),
                ProbeIdentity {
                    session_epoch: 1,
                    route_generation: 2,
                    run_id: 3,
                    via_proxy: true,
                },
                plaintext,
            )
        };
        let parse = |body| parse_with_transport(body, false);
        assert!(parse_with_transport(
            json!({"ip":"192.0.2.1","is_datacenter":false,"is_proxy":false}),
            true
        )
        .is_err());
        let http = parse_with_transport(
            json!({"status":"success","query":"192.0.2.2","hosting":false,"proxy":false}),
            true,
        )
        .unwrap();
        assert_eq!(http["purityLevel"], "insufficient");
        assert!(parse(json!({"status":"fail","query":"192.0.2.1"})).is_err());
        assert!(parse(json!({"success":false,"ip":"192.0.2.1"})).is_err());
        let info = parse(json!({"ip":"2001:0db8::1","org":"Example"})).unwrap();
        assert_eq!(info["ip"], "2001:db8::1");
        assert_eq!(info["org"], "Example");
        assert_eq!(info["purityLevel"], "insufficient");
    }

    #[test]
    fn bootstrap_and_dispatch_manage_settings_and_android_rules() {
        let _test = TEST_ENGINE.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");

        let boot: Value = serde_json::from_str(&dispatch_command(
            &json!({
                "cmd": "bootstrap",
                "dataDir": data_dir.to_string_lossy(),
                "sdkInt": 35,"appVersion":"3.1"
            })
            .to_string(),
        ))
        .unwrap();
        assert_eq!(boot["ok"], true, "{boot}");
        assert_eq!(boot["data"]["phase"], "CoreReady");
        assert_eq!(boot["data"]["appInfo"]["version"], "3.1");
        assert_eq!(boot["data"]["sdkInt"], 35);
        assert_eq!(boot["data"]["settings"]["proxyMode"], "rule");

        let home = Path::new(boot["data"]["concordHome"].as_str().unwrap());
        fs::write(home.join("Country.mmdb"), b"seed").unwrap();
        fs::write(home.join("GeoSite.dat"), b"seed").unwrap();
        let refreshed: Value =
            serde_json::from_str(&dispatch_command(r#"{"cmd":"refreshGeoMetadata"}"#)).unwrap();
        assert_eq!(refreshed["data"]["geo"]["mmdb"]["sizeBytes"], 4);
        assert_eq!(snapshot()["geo"]["geosite"]["exists"], true);
        assert_eq!(snapshot()["geo"]["ruleset"]["exists"], true);
        assert!(refreshed["data"]["revision"].as_u64() > boot["data"]["revision"].as_u64());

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

#[cfg(test)]
#[path = "contract_tests.rs"]
mod contract_tests;
