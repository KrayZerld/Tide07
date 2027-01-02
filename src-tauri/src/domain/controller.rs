use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;

use crate::domain::geo_updater::{self, GeoTransaction, GeoUpdateResult};
use crate::domain::ipc::protocol::{
    ApplySource, ClientInfo, ConfigApplyParams, ConfigPatchParams, ConfigValidateParams,
    CoreInitParams, DelayRunParams, EngineStatus, HelloParams, LogWatchParams, ProfileRef,
    ProtocolRange, ProxySelectParams, TrafficWatchParams, TunnelMode, CONCORD_PROTOCOL_VERSION,
};
use crate::domain::portable::PortablePaths;
use crate::domain::profiles::{
    extract_host_from_url, new_profile_id, AutoRefreshConfig, AutoRefreshScope, ProfileRecord,
    ProfileStore, ProfileSummary, ProfilesIndex,
};
#[cfg(test)]
use crate::domain::ruleset::compose_pool_yaml;
use crate::domain::ruleset::{
    apply_single_profile_tuning, compose_pool_yaml_with_ruleset, load_effective_ruleset,
    parse_personal_rule_entry, sanitize_personal_rules_pair, sanitize_prefix, sync_builtin_ruleset,
    NetworkTuning, PersonalRuleAction, PoolSource, RulesetPreset, UNIFIED_AI_GROUP,
    UNIFIED_AUTO_GROUP, UNIFIED_PROXY_GROUP, UNIFIED_STEAM_GROUP,
};
use crate::domain::sidecar::ConcordSidecar;
use crate::domain::subscription::{
    fetch_subscription, sanitize_and_admit_clash_yaml, write_bytes_atomic,
};
use crate::domain::win_proxy::{
    apply_system_proxy_before_write, restore_system_proxy, silent_boot_guard,
    verify_loopback_port_owner, ProxyGuard, RestoreOutcome, SilentBootCheck,
};
use crate::shell::config::ConfigStore;
use crate::shell::error::{AppError, AppResult};

const PORT_CANDIDATE_START: u16 = 7890;
const PORT_CANDIDATE_END: u16 = 7910;
const RPC_TIMEOUT: Duration = Duration::from_secs(8);
const ENGINE_READY_TIMEOUT: Duration = Duration::from_secs(5);
const STREAM_CTRL_TIMEOUT: Duration = Duration::from_secs(2);
const AUTO_REFRESH_POLL_INTERVAL: Duration = Duration::from_secs(300);
const AUTO_REFRESH_FAILURE_BACKOFF: Duration = Duration::from_secs(1800);

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SidecarState {
    Down,
    Booting,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootRecoveryStatus {
    Clean,
    Restored,
    UnsafeToAutoConnect,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EngineRunState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Error,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ProxyOwnershipState {
    Released,
    Applying,
    Owned,
    OwnershipLost,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerSnapshot {
    pub sidecar_state: SidecarState,
    pub engine_state: EngineRunState,
    pub proxy_state: ProxyOwnershipState,
    pub session_epoch: u64,
    pub route_generation: u64,
    pub config_revision: u64,
    pub desired_running: bool,
    pub mode: TunnelMode,
    pub mixed_port: Option<u16>,
    /// Current primary selected proxy node label (for Console & dynamic Tray).
    pub active_node_label: Option<String>,
    /// Active profile ID (used when `pool_mode == false`).
    pub active_profile_id: Option<String>,
    /// Global Aggregated Pool Mode switch (`true` = pool + unified rules; `false` = single active profile).
    pub pool_mode: bool,
    /// Profile ID currently providing `dns`/`sniffer`/`hosts` in pool mode.
    pub pool_base_profile_id: Option<String>,
    /// Redacted summaries of all saved profiles (raw URLs with tokens are never exposed).
    pub profiles: Vec<ProfileSummary>,
    /// User-starred proxy node names persisted across refreshes.
    pub favorite_nodes: Vec<String>,
    /// Global background silent-refresh configuration.
    pub auto_refresh: AutoRefreshConfig,
    /// Start headless in tray and auto-connect proxy on every launch.
    pub silent_start: bool,
    /// Global IPv6 switch for generated Concord configs (defaults to false).
    pub ipv6_enabled: bool,
    /// Personal always-DIRECT rules (`example.com`, `=exact.host`, or IP/CIDR).
    pub direct_rules: Vec<String>,
    /// Personal always-PROXY rules (`example.com`, `=exact.host`, or IP/CIDR).
    pub proxy_rules: Vec<String>,
    /// Sanitized host of the active profile (kept for concise Console display).
    pub subscription_host: Option<String>,
    pub has_subscription_url: bool,
    pub subscription_updated_at: Option<u64>,
    pub has_profile: bool,
    pub warning_count: usize,
    pub last_error: Option<String>,
}

struct InnerState {
    snapshot: ControllerSnapshot,
    node_owner_map: HashMap<String, String>,
    node_original_names: HashMap<String, String>,
    preview_loaded_revision: Option<u64>,
    active_cancel: Option<CancellationToken>,
    import_cancel: Option<CancellationToken>,
    refresh_cancels: HashMap<String, (u64, CancellationToken)>,
    traffic_cancel: Option<CancellationToken>,
    log_cancel: Option<CancellationToken>,
    connection_cancel: Option<CancellationToken>,
    connection_watch_gen: u64,
    delay_cancel: Option<CancellationToken>,
    delay_run_id: u64,
    refresh_backoff: HashMap<String, Instant>,
    refresh_generations: HashMap<String, u64>,
}

enum RefreshOutcome {
    Updated(Box<ControllerSnapshot>),
    Skipped,
}

struct RefreshCancelGuard<'a> {
    controller: &'a TideController,
    profile_id: String,
    gen: u64,
}

impl Drop for RefreshCancelGuard<'_> {
    fn drop(&mut self) {
        self.controller
            .clear_refresh_cancel(&self.profile_id, self.gen);
    }
}

struct EffectiveBuild {
    yaml: String,
    node_owner_map: HashMap<String, String>,
    node_original_names: HashMap<String, String>,
    effective_base_profile_id: Option<String>,
}

/// Host-side Intent Controller coordinating Concord Sidecar, multi-profile
/// transactional switching, background silent refresh, verified Mixed Port
/// readiness, and WinINet proxy safety.
pub struct TideController {
    weak: std::sync::Weak<Self>,
    events: std::sync::OnceLock<tauri::AppHandle>,
    paths: Arc<PortablePaths>,
    config: Arc<ConfigStore>,
    profiles: Arc<ProfileStore>,
    expected_core_sha256: Option<String>,
    shutting_down: AtomicBool,
    state: Mutex<InnerState>,
    /// Serializes all Windows system proxy registry mutations (apply vs restore)
    /// so shutdown cleanup can never race with an in-flight connect commit.
    proxy_lock: Mutex<()>,
    sidecar: AsyncMutex<Option<ConcordSidecar>>,
    silent_start_lock: Mutex<()>,
    op_lock: AsyncMutex<()>,
}

// Single-profile nodes keep their YAML names. Only remove names that no
// remaining subscription also supplies.
fn profile_nodes(path: &std::path::Path) -> Option<HashSet<String>> {
    let raw = std::fs::read_to_string(path).ok()?;
    let docs = yaml_rust2::YamlLoader::load_from_str(&raw).ok()?;
    Some(
        docs.first()?["proxies"]
            .as_vec()
            .into_iter()
            .flatten()
            .filter_map(|node| node["name"].as_str().map(|n| n.trim().to_string()))
            .collect(),
    )
}

fn update_favorites(
    index: &mut ProfilesIndex,
    id: &str,
    old: &str,
    new: Option<&str>,
    owners: &HashMap<String, String>,
) {
    let mut seen = HashSet::new();
    index.favorite_nodes.retain_mut(|name| {
        if let Some(rest) = name.strip_prefix(old) {
            if owners.get(name).is_none_or(|owner| owner == id) {
                let Some(prefix) = new else { return false };
                *name = format!("{prefix}{rest}");
            }
        }
        seen.insert(name.clone())
    });
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConnectionsSnapshotEvent {
    watch_gen: u64,
    truncated: bool,
    total_count: usize,
    disconnected: bool,
    baseline_reset: bool,
    connections: Vec<Value>,
}

fn proxy_unconfirmed(s: &ControllerSnapshot) -> bool {
    matches!(
        s.proxy_state,
        ProxyOwnershipState::Owned | ProxyOwnershipState::Applying
    )
}

fn clear_profile_error(s: &mut ControllerSnapshot) {
    if !matches!(
        s.engine_state,
        EngineRunState::Stopped | EngineRunState::Error
    ) || s.proxy_state == ProxyOwnershipState::Released
    {
        s.last_error = None;
    }
}

fn apply_proxy_restore(
    s: &mut ControllerSnapshot,
    result: &AppResult<RestoreOutcome>,
    cause: Option<String>,
) {
    let detail = match result {
        Ok(RestoreOutcome::Restored) => {
            s.proxy_state = ProxyOwnershipState::Released;
            cause.as_ref().map(|_| "已自动归还系统代理".to_owned())
        }
        Ok(RestoreOutcome::OwnershipLost) => {
            s.proxy_state = ProxyOwnershipState::OwnershipLost;
            Some("系统代理已由外部修改，未覆盖当前设置".to_owned())
        }
        Ok(RestoreOutcome::NoRecord | RestoreOutcome::ForeignRecordSkipped) => {
            if proxy_unconfirmed(s) {
                let reason = if matches!(result, Ok(RestoreOutcome::NoRecord)) {
                    "缺少本机恢复记录"
                } else {
                    "恢复记录属于其他用户或设备"
                };
                Some(format!("恢复系统代理失败，{reason}，请检查系统代理设置"))
            } else {
                None
            }
        }
        Err(err) => Some(format!("恢复系统代理失败: {err}")),
    };
    s.last_error = match (cause, detail) {
        (Some(cause), Some(detail)) => Some(format!("{cause}，{detail}")),
        (cause, detail) => cause.or(detail),
    };
}

fn apply_disconnect_restore(s: &mut ControllerSnapshot, outcome: RestoreOutcome) {
    s.engine_state = EngineRunState::Stopped;
    s.mixed_port = None;
    s.route_generation = s.route_generation.saturating_add(1);
    apply_proxy_restore(s, &Ok(outcome), None);
}

fn close_connection(map: &mut HashMap<String, Value>, total: &mut usize, key: &str) {
    if map.remove(key).is_some() || *total > map.len() {
        *total = total.saturating_sub(1).max(map.len());
    }
}

fn conn_id_key(val: Option<&Value>) -> Option<String> {
    match val? {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        _ => None,
    }
}

fn parse_tunnel_mode(raw: Option<&str>) -> TunnelMode {
    match raw {
        Some("global") => TunnelMode::Global,
        Some("direct") => TunnelMode::Direct,
        _ => TunnelMode::Rule,
    }
}

fn tunnel_mode_str(mode: TunnelMode) -> &'static str {
    match mode {
        TunnelMode::Rule => "rule",
        TunnelMode::Global => "global",
        TunnelMode::Direct => "direct",
    }
}

fn now_unix_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn sync_profiles_into_snapshot(
    snap: &mut ControllerSnapshot,
    index: &ProfilesIndex,
    store: &ProfileStore,
) {
    snap.active_profile_id = index.active_id.clone();
    snap.pool_mode = index.pool_mode;
    snap.pool_base_profile_id = index.pool_base_profile_id.clone();
    snap.profiles = index.summaries();
    snap.favorite_nodes = index.favorite_nodes.clone();
    snap.auto_refresh = index.auto_refresh;
    snap.active_node_label = if index.pool_mode {
        index
            .selections
            .get(UNIFIED_PROXY_GROUP)
            .cloned()
            .or_else(|| Some(UNIFIED_AUTO_GROUP.to_string()))
    } else {
        index.selections.values().next().cloned()
    };

    if index.pool_mode {
        let enabled_with_file: Vec<&ProfileRecord> = index
            .profiles
            .iter()
            .filter(|p| {
                p.enabled_in_pool && store.yaml_path(&p.id).is_ok_and(|path| path.is_file())
            })
            .collect();
        snap.has_profile = !enabled_with_file.is_empty();
        let base_rec = index
            .pool_base_profile_id
            .as_deref()
            .and_then(|pid| enabled_with_file.iter().copied().find(|p| p.id == pid))
            .or_else(|| enabled_with_file.first().copied())
            .or_else(|| index.active_profile());
        if let Some(rec) = base_rec {
            snap.subscription_host = rec.host.clone();
            snap.has_subscription_url = rec.url.as_deref().is_some_and(|u| !u.trim().is_empty());
            snap.subscription_updated_at = rec.updated_at;
            snap.warning_count = rec.warning_count;
        } else {
            snap.subscription_host = None;
            snap.has_subscription_url = false;
            snap.subscription_updated_at = None;
            snap.warning_count = 0;
        }
    } else if let Some(active) = index.active_profile() {
        snap.subscription_host = active.host.clone();
        snap.has_subscription_url = active.url.as_deref().is_some_and(|u| !u.trim().is_empty());
        snap.subscription_updated_at = active.updated_at;
        snap.warning_count = active.warning_count;
        snap.has_profile = store.yaml_path(&active.id).is_ok_and(|path| path.is_file());
    } else {
        snap.subscription_host = None;
        snap.has_subscription_url = false;
        snap.subscription_updated_at = None;
        snap.warning_count = 0;
        snap.has_profile = false;
    }
}

impl TideController {
    pub fn new(
        paths: Arc<PortablePaths>,
        config: Arc<ConfigStore>,
        profiles: Arc<ProfileStore>,
        expected_core_sha256: Option<String>,
    ) -> Arc<Self> {
        let persisted = config.get();
        let mode = parse_tunnel_mode(persisted.proxy_mode.as_deref());
        let index = profiles.snapshot();

        let mut snapshot = ControllerSnapshot {
            sidecar_state: SidecarState::Down,
            engine_state: EngineRunState::Stopped,
            proxy_state: ProxyOwnershipState::Released,
            session_epoch: 0,
            route_generation: 0,
            config_revision: 0,
            desired_running: false,
            mode,
            mixed_port: None,
            active_node_label: None,
            active_profile_id: None,
            pool_mode: true,
            pool_base_profile_id: None,
            profiles: Vec::new(),
            favorite_nodes: Vec::new(),
            auto_refresh: AutoRefreshConfig::default(),
            silent_start: persisted.silent_start,
            ipv6_enabled: persisted.ipv6_enabled,
            direct_rules: persisted.direct_rules.clone(),
            proxy_rules: persisted.proxy_rules.clone(),
            subscription_host: None,
            has_subscription_url: false,
            subscription_updated_at: None,
            has_profile: false,
            warning_count: 0,
            last_error: None,
        };
        sync_profiles_into_snapshot(&mut snapshot, &index, &profiles);

        Arc::new_cyclic(|weak| Self {
            weak: weak.clone(),
            events: Default::default(),
            paths,
            config,
            profiles,
            expected_core_sha256,
            shutting_down: AtomicBool::new(false),
            state: Mutex::new(InnerState {
                snapshot,
                node_owner_map: HashMap::new(),
                node_original_names: HashMap::new(),
                preview_loaded_revision: None,
                active_cancel: None,
                import_cancel: None,
                refresh_cancels: HashMap::new(),
                traffic_cancel: None,
                log_cancel: None,
                connection_cancel: None,
                connection_watch_gen: 0,
                delay_cancel: None,
                delay_run_id: 0,
                refresh_backoff: HashMap::new(),
                refresh_generations: HashMap::new(),
            }),
            proxy_lock: Mutex::new(()),
            sidecar: AsyncMutex::new(None),
            silent_start_lock: Mutex::new(()),
            op_lock: AsyncMutex::new(()),
        })
    }

    pub fn bind_state_events(&self, app: tauri::AppHandle) {
        let _ = self.events.set(app);
    }

    pub fn snapshot(&self) -> ControllerSnapshot {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .snapshot
            .clone()
    }

    /// Attempts to recover any stale system proxy left behind by a previous
    /// crash (strictly gated by `owner_sid` + `machine_id` + managed fields).
    pub fn recover_stale_proxy_on_boot(&self) -> BootRecoveryStatus {
        let _proxy_guard = self.proxy_lock.lock().unwrap_or_else(|e| e.into_inner());
        match restore_system_proxy(&self.paths.proxy_backup_file) {
            Ok(RestoreOutcome::NoRecord) => BootRecoveryStatus::Clean,
            Ok(RestoreOutcome::Restored) => {
                tracing::info!("recovered stale system proxy from previous session");
                BootRecoveryStatus::Restored
            }
            Ok(RestoreOutcome::OwnershipLost) => {
                self.update_snapshot(|s| {
                    s.proxy_state = ProxyOwnershipState::OwnershipLost;
                });
                BootRecoveryStatus::UnsafeToAutoConnect
            }
            Ok(RestoreOutcome::ForeignRecordSkipped) => BootRecoveryStatus::UnsafeToAutoConnect,
            Err(err) => {
                tracing::warn!(%err, "failed to recover stale system proxy on boot");
                self.update_snapshot(|s| {
                    s.last_error = Some(format!("启动时恢复残留系统代理失败: {err}"));
                });
                BootRecoveryStatus::UnsafeToAutoConnect
            }
        }
    }

    /// Updates the persisted silent-start preference (start headless in tray & auto-connect proxy).
    pub fn set_silent_start_enabled(&self, enabled: bool) -> AppResult<ControllerSnapshot> {
        let _write = self
            .silent_start_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.config.update(|cfg| {
            cfg.silent_start = enabled;
        })?;
        let mut guard = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.snapshot.silent_start = enabled;
        Ok(guard.snapshot.clone())
    }

    /// Evaluates silent-start safety gates and connects the proxy tunnel when
    /// `silent_start` is enabled, a valid profile exists, boot recovery succeeded
    /// cleanly, and no active external proxy/PAC is running.
    pub async fn maybe_auto_connect_on_silent_boot(
        &self,
        boot_status: BootRecoveryStatus,
    ) -> Option<ControllerSnapshot> {
        if !self.config.get().silent_start {
            return None;
        }
        if boot_status == BootRecoveryStatus::UnsafeToAutoConnect {
            tracing::warn!("skipping silent auto-connect: boot proxy recovery was unsafe");
            self.update_snapshot(|s| {
                if s.last_error.is_none() {
                    s.last_error = Some(
                        "静默启动未自动连接：上次系统代理恢复未确认，请检查系统代理后手动连接。"
                            .to_string(),
                    );
                }
            });
            return Some(self.snapshot());
        }
        if !self.snapshot().has_profile {
            return None;
        }
        let guard = match silent_boot_guard(
            &self.paths.proxy_backup_file,
            PORT_CANDIDATE_START..=PORT_CANDIDATE_END,
        ) {
            Ok(SilentBootCheck::Skip(reason)) => {
                tracing::warn!(%reason, "skipping silent auto-connect");
                self.update_snapshot(|s| {
                    s.last_error = Some(reason);
                });
                return Some(self.snapshot());
            }
            Err(err) => {
                tracing::warn!(%err, "skipping silent auto-connect: failed to inspect system proxy");
                self.update_snapshot(|s| {
                    s.last_error = Some(format!("静默启动检查系统代理失败: {err}"));
                });
                return Some(self.snapshot());
            }
            Ok(SilentBootCheck::Allow(guard)) => guard,
        };

        match self.connect_with_guard(guard).await {
            Ok(snap) => Some(snap),
            Err(err) => {
                tracing::warn!(%err, "silent boot auto-connect failed; staying in standby");
                self.update_snapshot(|s| {
                    if s.last_error.is_none() {
                        s.last_error = Some(format!("静默启动自动连接失败: {err}"));
                    }
                });
                Some(self.snapshot())
            }
        }
    }

    /// Legacy wrapper forwarding to `add_subscription(url, None)`.
    pub async fn import_subscription(&self, url: String) -> AppResult<ControllerSnapshot> {
        self.add_subscription(url, None).await
    }

    /// Downloads, validates, and adds a new Clash YAML subscription profile.
    ///
    /// If no profile is currently active, the newly added profile becomes active;
    /// otherwise it is appended to the list without interrupting the active session.
    pub async fn add_subscription(
        &self,
        url: String,
        custom_name: Option<String>,
    ) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let cancel = self.replace_import_cancel();
        let fallback_port = {
            let snap = self.snapshot();
            if snap.engine_state == EngineRunState::Running {
                snap.mixed_port
            } else {
                None
            }
        };

        let fetched = fetch_subscription(&url, fallback_port, Some(&cancel)).await?;

        let raw_text = String::from_utf8(fetched.bytes).map_err(|_| {
            AppError::InvalidInput("订阅内容不是有效的 UTF-8 YAML 文本".to_string())
        })?;
        let normalized_yaml = sanitize_and_admit_clash_yaml(&raw_text)?;

        let _guard = self.op_lock.lock().await;
        if self.is_shutting_down() || cancel.is_cancelled() {
            return Err(AppError::Conflict("订阅导入已取消".to_string()));
        }

        let current_index = self.profiles.snapshot();
        let id = new_profile_id();
        let host = extract_host_from_url(&url);
        let name = custom_name
            .map(|n| n.trim().chars().take(48).collect::<String>())
            .filter(|n| !n.is_empty())
            .or(fetched.suggested_name)
            .or_else(|| host.clone())
            .unwrap_or_else(|| "未命名订阅".to_string());
        let updated_at = now_unix_millis();

        let new_record = ProfileRecord {
            id: id.clone(),
            name,
            url: Some(url),
            host,
            updated_at: Some(updated_at),
            warning_count: 0,
            user_info: fetched.user_info,
            last_refresh_error: None,
            enabled_in_pool: true,
        };

        let target_yaml = self.profiles.yaml_path(&id)?;
        write_bytes_atomic(&target_yaml, normalized_yaml.as_bytes())?;

        // Build prospective index to validate the added subscription (either inside pool or standalone).
        let mut prospective = current_index.clone();
        if current_index.pool_mode || current_index.active_id.is_none() {
            self.cancel_delay_test();
        }
        prospective.profiles.push(new_record.clone());
        if prospective.active_id.is_none() {
            prospective.active_id = Some(id.clone());
        }
        if prospective.pool_base_profile_id.is_none() {
            prospective.pool_base_profile_id = Some(id.clone());
        }

        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;
        let current_selections = current_index.selections.clone();

        let mut warnings = 0usize;
        let mut new_owner_map: Option<HashMap<String, String>> = None;
        let mut new_orig_names: Option<HashMap<String, String>> = None;
        let mut applied_effective_yaml: Option<String> = None;

        if prospective.pool_mode {
            let composed = match self.build_effective_from_index(&prospective, None, None) {
                Ok(c) => c,
                Err(err) => {
                    let _ = std::fs::remove_file(&target_yaml);
                    return Err(err);
                }
            };
            if let Err(err) = self.ensure_geo_assets_for_mode(true) {
                let _ = std::fs::remove_file(&target_yaml);
                return Err(err);
            }
            if was_running {
                match self
                    .apply_candidate_tx_locked(
                        &composed.yaml,
                        true,
                        true,
                        current_port,
                        current_mode,
                        &current_selections,
                        &current_selections,
                    )
                    .await
                {
                    Ok(w) => {
                        warnings = w;
                        new_owner_map = Some(composed.node_owner_map);
                        new_orig_names = Some(composed.node_original_names);
                        applied_effective_yaml = Some(composed.yaml);
                    }
                    Err(err) => {
                        let _ = std::fs::remove_file(&target_yaml);
                        return Err(err);
                    }
                }
            } else {
                let staging_file = self.paths.candidate_effective_file.clone();
                write_bytes_atomic(&staging_file, composed.yaml.as_bytes())?;
                self.ensure_sidecar_locked().await?;
                let val = self.validate_candidate_locked(&staging_file).await;
                let _ = std::fs::remove_file(&staging_file);
                if let Err(err) = val {
                    let _ = std::fs::remove_file(&target_yaml);
                    return Err(err);
                }
            }
        } else {
            // Single-profile original mode: validate the new subscription standalone.
            let staging_file = self.paths.candidate_effective_file.clone();
            write_bytes_atomic(&staging_file, normalized_yaml.as_bytes())?;
            self.ensure_sidecar_locked().await?;
            let val = self.validate_candidate_locked(&staging_file).await;
            let _ = std::fs::remove_file(&staging_file);
            if let Err(err) = val {
                let _ = std::fs::remove_file(&target_yaml);
                return Err(err);
            }
        }

        let mut final_record = new_record;
        final_record.warning_count = warnings;

        let next_index = match self
            .commit_profiles_and_active_yaml(
                applied_effective_yaml.as_deref(),
                was_running,
                current_port,
                current_mode,
                &current_selections,
                |idx| {
                    idx.profiles.push(final_record);
                    if idx.active_id.is_none() {
                        idx.active_id = Some(id.clone());
                    }
                    if idx.pool_base_profile_id.is_none() {
                        idx.pool_base_profile_id = Some(id.clone());
                    }
                },
            )
            .await
        {
            Ok(idx) => idx,
            Err(persist_err) => {
                let _ = std::fs::remove_file(&target_yaml);
                return Err(persist_err);
            }
        };

        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(map) = new_owner_map {
                guard.node_owner_map = map;
            }
            if let Some(orig) = new_orig_names {
                guard.node_original_names = orig;
            }
            guard.snapshot.config_revision += 1;
            if applied_effective_yaml.is_some() {
                guard.snapshot.route_generation = guard.snapshot.route_generation.saturating_add(1);
            }
            clear_profile_error(&mut guard.snapshot);
            sync_profiles_into_snapshot(&mut guard.snapshot, &next_index, &self.profiles);
        }
        Ok(self.snapshot())
    }

    /// Refreshes the currently active subscription profile.
    pub async fn refresh_subscription(&self) -> AppResult<ControllerSnapshot> {
        let active_id = self
            .profiles
            .snapshot()
            .active_id
            .ok_or_else(|| AppError::InvalidInput("尚未导入任何订阅".to_string()))?;
        self.refresh_profile(active_id, false).await
    }

    /// Refreshes a specific subscription profile by ID.
    ///
    /// - Active profile: validates, transactionally hot-applies (if running),
    ///   and rolls back to the previous `<id>.yaml` on failure.
    /// - Inactive profile: updates `<id>.yaml` and metadata without interrupting
    ///   the active connection (and in `silent` mode avoids booting Sidecar if down).
    pub async fn refresh_profile(&self, id: String, silent: bool) -> AppResult<ControllerSnapshot> {
        match self.refresh_profile_inner(id, silent).await? {
            RefreshOutcome::Updated(snap) => Ok(*snap),
            RefreshOutcome::Skipped => Ok(self.snapshot()),
        }
    }

    async fn refresh_profile_inner(&self, id: String, silent: bool) -> AppResult<RefreshOutcome> {
        self.ensure_not_shutting_down()?;
        let record = self
            .profiles
            .snapshot()
            .find(&id)
            .cloned()
            .ok_or_else(|| AppError::InvalidInput("目标订阅不存在".to_string()))?;
        let url = record
            .url
            .filter(|u| !u.trim().is_empty())
            .ok_or_else(|| AppError::InvalidInput("该订阅未保存拉取地址".to_string()))?;

        // Atomically assign per-profile refresh generation and register cancellation token.
        // Manual refreshes supersede existing tasks; silent refreshes skip if a refresh is already in flight.
        // RAII guard keeps the token registered across download, YAML validation, op_lock, and commit.
        let Some((my_gen, refresh_cancel)) = self.begin_refresh_attempt(&id, silent) else {
            return Ok(RefreshOutcome::Skipped);
        };
        let _refresh_guard = RefreshCancelGuard {
            controller: self,
            profile_id: id.clone(),
            gen: my_gen,
        };

        let fallback_port = {
            let snap = self.snapshot();
            if snap.engine_state == EngineRunState::Running {
                snap.mixed_port
            } else {
                None
            }
        };

        let fetched = fetch_subscription(&url, fallback_port, Some(&refresh_cancel)).await;

        let fetched = match fetched {
            Ok(f) => f,
            Err(err) => {
                let _guard = self.op_lock.lock().await;
                self.record_profile_refresh_error(&id, my_gen, &err.to_string(), silent);
                return Err(err);
            }
        };

        let raw_text = match String::from_utf8(fetched.bytes) {
            Ok(t) => t,
            Err(_) => {
                let err = AppError::InvalidInput("订阅内容不是有效的 UTF-8 YAML 文本".to_string());
                let _guard = self.op_lock.lock().await;
                self.record_profile_refresh_error(&id, my_gen, &err.to_string(), silent);
                return Err(err);
            }
        };

        let normalized_yaml = match sanitize_and_admit_clash_yaml(&raw_text) {
            Ok(y) => y,
            Err(err) => {
                let _guard = self.op_lock.lock().await;
                self.record_profile_refresh_error(&id, my_gen, &err.to_string(), silent);
                return Err(err);
            }
        };

        let _guard = self.op_lock.lock().await;
        if self.is_shutting_down() {
            return Err(AppError::Conflict(
                "应用正在退出，订阅刷新已取消".to_string(),
            ));
        }

        // Check refresh generation before mutating disk/kernel to prevent stale overwrites.
        {
            let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.refresh_generations.get(&id).copied() != Some(my_gen) {
                return Err(AppError::Conflict(
                    "已有更新的订阅刷新任务，已跳过旧结果".to_string(),
                ));
            }
        }

        // P1-3: Re-read profile inside `op_lock` so deleted profiles never write orphan files.
        let latest_index = self.profiles.snapshot();
        let Some(latest_record) = latest_index.find(&id).cloned() else {
            return Err(AppError::Conflict("订阅在刷新期间已被删除".to_string()));
        };
        let target_yaml = self.profiles.yaml_path(&id)?;
        let prev_yaml_bytes = std::fs::read(&target_yaml).ok();
        let current_selections = latest_index.selections.clone();

        let is_live_participant = if latest_index.pool_mode {
            latest_record.enabled_in_pool
        } else {
            latest_index.active_id.as_deref() == Some(id.as_str())
        };
        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;

        let mut warnings = 0usize;
        let mut new_owner_map: Option<HashMap<String, String>> = None;
        let mut new_orig_names: Option<HashMap<String, String>> = None;
        let mut applied_effective_yaml: Option<String> = None;

        if is_live_participant {
            self.cancel_delay_test();
        }
        // P1-R05: Validate and apply using in-memory override without touching `<id>.yaml`
        // until Concord has accepted the candidate.
        let apply_step: AppResult<()> = async {
            if is_live_participant && was_running {
                self.ensure_geo_assets_for_mode(latest_index.pool_mode)?;
                let built = self.build_effective_from_index(
                    &latest_index,
                    None,
                    Some((id.as_str(), normalized_yaml.as_str())),
                )?;
                let w = self
                    .apply_candidate_tx_locked(
                        &built.yaml,
                        latest_index.pool_mode,
                        true,
                        current_port,
                        current_mode,
                        &current_selections,
                        &current_selections,
                    )
                    .await?;
                warnings = w;
                new_owner_map = Some(built.node_owner_map);
                new_orig_names = Some(built.node_original_names);
                applied_effective_yaml = Some(built.yaml);
            } else {
                // Always validate with Concord before overwriting `<id>.yaml` (even in silent mode)
                // so a schema-invalid subscription can never corrupt a working local cache.
                let staging_file = self.paths.candidate_effective_file.clone();
                write_bytes_atomic(&staging_file, normalized_yaml.as_bytes())?;
                self.ensure_sidecar_locked().await?;
                let val = self.validate_candidate_locked(&staging_file).await;
                let _ = std::fs::remove_file(&staging_file);
                val?;
            }
            Ok(())
        }
        .await;

        if let Err(err) = apply_step {
            self.record_profile_refresh_error(&id, my_gen, &err.to_string(), silent);
            return Err(err);
        }

        // Write `<id>.yaml` only after Concord validated/applied it cleanly.
        if let Err(io_err) = write_bytes_atomic(&target_yaml, normalized_yaml.as_bytes()) {
            if is_live_participant && was_running {
                self.rollback_to_active_snapshot_locked(
                    true,
                    current_port,
                    current_mode,
                    &current_selections,
                    &io_err,
                )
                .await;
            }
            self.record_profile_refresh_error(&id, my_gen, &io_err.to_string(), silent);
            return Err(io_err);
        }

        let updated_at = now_unix_millis();
        let next_index = match self
            .commit_profiles_and_active_yaml(
                applied_effective_yaml.as_deref(),
                was_running,
                current_port,
                current_mode,
                &current_selections,
                |idx| {
                    if let Some(p) = idx.profiles.iter_mut().find(|p| p.id == id) {
                        p.updated_at = Some(updated_at);
                        p.warning_count = warnings;
                        if fetched.user_info.is_some() {
                            p.user_info = fetched.user_info;
                        }
                        p.last_refresh_error = None;
                    }
                },
            )
            .await
        {
            Ok(idx) => idx,
            Err(persist_err) => {
                if let Some(prev) = prev_yaml_bytes {
                    if let Err(restore_err) = write_bytes_atomic(&target_yaml, &prev) {
                        tracing::error!(
                            %restore_err,
                            path = %target_yaml.display(),
                            "failed to restore previous profile YAML after index persist failure"
                        );
                    }
                }
                self.record_profile_refresh_error(&id, my_gen, &persist_err.to_string(), silent);
                return Err(persist_err);
            }
        };

        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(map) = new_owner_map {
                guard.node_owner_map = map;
            }
            if let Some(orig) = new_orig_names {
                guard.node_original_names = orig;
            }
            guard.refresh_backoff.remove(&id);
            guard.snapshot.config_revision += 1;
            if is_live_participant {
                if was_running {
                    guard.snapshot.route_generation =
                        guard.snapshot.route_generation.saturating_add(1);
                }
                clear_profile_error(&mut guard.snapshot);
            }
            sync_profiles_into_snapshot(&mut guard.snapshot, &next_index, &self.profiles);
        }
        Ok(RefreshOutcome::Updated(Box::new(self.snapshot())))
    }

    /// Switches the active profile (used when `pool_mode == false`).
    pub async fn switch_profile(&self, id: String) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;

        let current_index = self.profiles.snapshot();
        if current_index.active_id.as_deref() == Some(id.as_str()) {
            return Ok(self.snapshot());
        }
        if current_index.find(&id).is_none() {
            return Err(AppError::InvalidInput("目标订阅不存在".to_string()));
        }
        let target_yaml = self.profiles.yaml_path(&id)?;
        if !target_yaml.is_file() {
            return Err(AppError::InvalidInput(
                "目标订阅配置文件缺失，请先刷新该订阅".to_string(),
            ));
        }

        self.cancel_delay_test();
        let raw_yaml = std::fs::read_to_string(&target_yaml).map_err(AppError::Io)?;
        let tuned_yaml = apply_single_profile_tuning(&raw_yaml, &self.current_network_tuning())?;
        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;
        let current_selections = current_index.selections.clone();

        let mut warnings = 0usize;
        let mut applied_yaml: Option<&str> = None;
        if was_running && !current_index.pool_mode {
            warnings = self
                .apply_candidate_tx_locked(
                    &tuned_yaml,
                    false,
                    true,
                    current_port,
                    current_mode,
                    &current_selections,
                    &current_selections,
                )
                .await?;
            applied_yaml = Some(&tuned_yaml);
        }

        let next_index = self
            .commit_profiles_and_active_yaml(
                applied_yaml,
                was_running,
                current_port,
                current_mode,
                &current_selections,
                |idx| {
                    idx.active_id = Some(id.clone());
                    if was_running && !idx.pool_mode {
                        if let Some(p) = idx.profiles.iter_mut().find(|p| p.id == id) {
                            p.warning_count = warnings;
                        }
                    }
                },
            )
            .await?;

        self.update_snapshot(|s| {
            s.config_revision += 1;
            if was_running && !current_index.pool_mode {
                s.route_generation = s.route_generation.saturating_add(1);
            }
            clear_profile_error(s);
            sync_profiles_into_snapshot(s, &next_index, &self.profiles);
        });
        Ok(self.snapshot())
    }

    /// Global switch between Aggregated Pool Mode (`pool_mode == true`) and
    /// Single-Subscription Original Mode (`pool_mode == false`).
    pub async fn set_pool_mode(&self, enabled: bool) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;

        let current_index = self.profiles.snapshot();
        if current_index.pool_mode == enabled {
            return Ok(self.snapshot());
        }

        let mut prospective = current_index.clone();
        self.cancel_delay_test();
        prospective.pool_mode = enabled;
        if !enabled && prospective.active_id.is_none() {
            prospective.active_id = prospective.profiles.first().map(|p| p.id.clone());
        }

        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;
        let current_selections = current_index.selections.clone();

        let mut new_owner_map = HashMap::new();
        let mut new_orig_names = HashMap::new();
        let mut new_base_id = prospective.pool_base_profile_id.clone();
        let mut applied_yaml: Option<String> = None;

        if was_running {
            self.ensure_geo_assets_for_mode(enabled)?;
            let built = self.build_effective_from_index(&prospective, None, None)?;
            self.apply_candidate_tx_locked(
                &built.yaml,
                enabled,
                true,
                current_port,
                current_mode,
                &current_selections,
                &current_selections,
            )
            .await?;
            new_owner_map = built.node_owner_map;
            new_orig_names = built.node_original_names;
            new_base_id = built.effective_base_profile_id;
            applied_yaml = Some(built.yaml);
        } else if enabled && !prospective.profiles.is_empty() {
            self.ensure_geo_assets_for_mode(true)?;
        }

        let next_index = self
            .commit_profiles_and_active_yaml(
                applied_yaml.as_deref(),
                was_running,
                current_port,
                current_mode,
                &current_selections,
                |idx| {
                    idx.pool_mode = enabled;
                    idx.pool_base_profile_id = new_base_id;
                    if !enabled && idx.active_id.is_none() {
                        idx.active_id = idx.profiles.first().map(|p| p.id.clone());
                    }
                },
            )
            .await?;

        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.node_owner_map = new_owner_map;
            guard.node_original_names = new_orig_names;
            guard.snapshot.config_revision += 1;
            if was_running {
                guard.snapshot.route_generation = guard.snapshot.route_generation.saturating_add(1);
            }
            clear_profile_error(&mut guard.snapshot);
            sync_profiles_into_snapshot(&mut guard.snapshot, &next_index, &self.profiles);
        }
        Ok(self.snapshot())
    }

    /// Enables or disables a specific subscription's participation in Aggregated Pool Mode.
    pub async fn set_profile_pool_enabled(
        &self,
        id: String,
        enabled: bool,
    ) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;

        let current_index = self.profiles.snapshot();
        let Some(rec) = current_index.find(&id) else {
            return Err(AppError::InvalidInput("目标订阅不存在".to_string()));
        };
        if rec.enabled_in_pool == enabled {
            return Ok(self.snapshot());
        }

        let mut prospective = current_index.clone();
        if let Some(p) = prospective.profiles.iter_mut().find(|p| p.id == id) {
            if current_index.pool_mode {
                self.cancel_delay_test();
            }
            p.enabled_in_pool = enabled;
        }

        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;
        let current_selections = current_index.selections.clone();

        let mut new_owner_map: Option<HashMap<String, String>> = None;
        let mut new_orig_names: Option<HashMap<String, String>> = None;
        let mut new_base_id = prospective.pool_base_profile_id.clone();
        let mut applied_yaml: Option<String> = None;

        if prospective.pool_mode && was_running {
            let has_any_enabled = prospective.profiles.iter().any(|p| {
                p.enabled_in_pool
                    && self
                        .profiles
                        .yaml_path(&p.id)
                        .is_ok_and(|path| path.is_file())
            });
            if !has_any_enabled {
                self.disconnect_locked().await?;
                new_owner_map = Some(HashMap::new());
                new_orig_names = Some(HashMap::new());
            } else {
                self.ensure_geo_assets_for_mode(true)?;
                let built = self.build_effective_from_index(&prospective, None, None)?;
                self.apply_candidate_tx_locked(
                    &built.yaml,
                    true,
                    true,
                    current_port,
                    current_mode,
                    &current_selections,
                    &current_selections,
                )
                .await?;
                new_owner_map = Some(built.node_owner_map);
                new_orig_names = Some(built.node_original_names);
                new_base_id = built.effective_base_profile_id;
                applied_yaml = Some(built.yaml);
            }
        }

        let next_index = self
            .commit_profiles_and_active_yaml(
                applied_yaml.as_deref(),
                was_running,
                current_port,
                current_mode,
                &current_selections,
                |idx| {
                    if let Some(p) = idx.profiles.iter_mut().find(|p| p.id == id) {
                        p.enabled_in_pool = enabled;
                    }
                    idx.pool_base_profile_id = new_base_id;
                },
            )
            .await?;

        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(map) = new_owner_map {
                guard.node_owner_map = map;
            }
            if let Some(orig) = new_orig_names {
                guard.node_original_names = orig;
            }
            guard.snapshot.config_revision += 1;
            if applied_yaml.is_some() {
                guard.snapshot.route_generation = guard.snapshot.route_generation.saturating_add(1);
            }
            clear_profile_error(&mut guard.snapshot);
            sync_profiles_into_snapshot(&mut guard.snapshot, &next_index, &self.profiles);
        }
        Ok(self.snapshot())
    }

    /// Renames a saved subscription profile (hot-reloads prefixes if running in Pool Mode).
    pub async fn rename_profile(&self, id: String, name: String) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let trimmed: String = name.trim().chars().take(48).collect();
        if trimmed.is_empty() {
            return Err(AppError::InvalidInput("订阅名称不能为空".to_string()));
        }
        let _guard = self.op_lock.lock().await;

        let current_index = self.profiles.snapshot();
        let Some(rec) = current_index.find(&id) else {
            return Err(AppError::InvalidInput("目标订阅不存在".to_string()));
        };
        if current_index.pool_mode && rec.enabled_in_pool {
            self.cancel_delay_test();
        }
        let old_prefix = format!("[{}] ", sanitize_prefix(&rec.name));
        let new_prefix = format!("[{}] ", sanitize_prefix(&trimmed));
        let current_owner_map = {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .node_owner_map
                .clone()
        };
        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;
        let prev_selections = current_index.selections.clone();

        let mut prospective = current_index.clone();
        if let Some(p) = prospective.profiles.iter_mut().find(|p| p.id == id) {
            p.name = trimmed.clone();
        }
        if old_prefix != new_prefix {
            for val in prospective.selections.values_mut() {
                let belongs_to_id = if current_owner_map.is_empty() {
                    val.starts_with(&old_prefix)
                } else {
                    current_owner_map.get(val).map(String::as_str) == Some(id.as_str())
                };
                if belongs_to_id {
                    if let Some(rest) = val.strip_prefix(&old_prefix) {
                        *val = format!("{new_prefix}{rest}");
                    }
                }
            }
        }
        let next_selections = prospective.selections.clone();

        let mut new_owner_map: Option<HashMap<String, String>> = None;
        let mut new_orig_names: Option<HashMap<String, String>> = None;
        let mut applied_yaml: Option<String> = None;
        if prospective.pool_mode && rec.enabled_in_pool && was_running {
            let built = self.build_effective_from_index(&prospective, None, None)?;
            self.apply_candidate_tx_locked(
                &built.yaml,
                true,
                true,
                current_port,
                current_mode,
                &next_selections,
                &prev_selections,
            )
            .await?;
            new_owner_map = Some(built.node_owner_map);
            new_orig_names = Some(built.node_original_names);
            applied_yaml = Some(built.yaml);
        }

        let next_index = self
            .commit_profiles_and_active_yaml(
                applied_yaml.as_deref(),
                was_running,
                current_port,
                current_mode,
                &prev_selections,
                |idx| {
                    if let Some(p) = idx.profiles.iter_mut().find(|p| p.id == id) {
                        p.name = trimmed;
                    }
                    update_favorites(idx, &id, &old_prefix, Some(&new_prefix), &current_owner_map);
                    if old_prefix != new_prefix {
                        for val in idx.selections.values_mut() {
                            let belongs_to_id = if current_owner_map.is_empty() {
                                val.starts_with(&old_prefix)
                            } else {
                                current_owner_map.get(val).map(String::as_str) == Some(id.as_str())
                            };
                            if belongs_to_id {
                                if let Some(rest) = val.strip_prefix(&old_prefix) {
                                    *val = format!("{new_prefix}{rest}");
                                }
                            }
                        }
                    }
                },
            )
            .await?;

        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(map) = new_owner_map {
                guard.node_owner_map = map;
            }
            if let Some(orig) = new_orig_names {
                guard.node_original_names = orig;
            }
            guard.snapshot.config_revision += 1;
            sync_profiles_into_snapshot(&mut guard.snapshot, &next_index, &self.profiles);
        }
        Ok(self.snapshot())
    }

    /// Deletes a subscription profile. In Pool Mode, hot-reloads remaining enabled
    /// subscriptions (or disconnects if none remain); in Single Mode, disconnects if active.
    pub async fn delete_profile(&self, id: String) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;

        let snap_index = self.profiles.snapshot();
        let Some(target) = snap_index.find(&id).cloned() else {
            return Err(AppError::InvalidInput("目标订阅不存在".to_string()));
        };
        let affects_active = if snap_index.pool_mode {
            target.enabled_in_pool
        } else {
            snap_index.active_id.as_deref() == Some(id.as_str())
        };
        if affects_active {
            self.cancel_delay_test();
        }
        let mut exclusive = HashSet::new();
        if !snap_index.favorite_nodes.is_empty() {
            exclusive = profile_nodes(&self.profiles.yaml_path(&id)?).unwrap_or_default();
            exclusive.retain(|name| snap_index.favorite_nodes.contains(name));
            for other in snap_index.profiles.iter().filter(|p| p.id != id) {
                if exclusive.is_empty() {
                    break;
                }
                let Some(shared) = profile_nodes(&self.profiles.yaml_path(&other.id)?) else {
                    exclusive.clear();
                    break;
                };
                exclusive.retain(|name| !shared.contains(name));
            }
        }
        let deleted_prefix = format!("[{}] ", sanitize_prefix(&target.name));
        let current_owner_map = {
            self.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .node_owner_map
                .clone()
        };
        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;
        let prev_selections = snap_index.selections.clone();

        let mut prospective = snap_index.clone();
        prospective.profiles.retain(|p| p.id != id);
        if prospective.active_id.as_deref() == Some(id.as_str()) {
            prospective.active_id = prospective.profiles.first().map(|p| p.id.clone());
        }
        if prospective.pool_base_profile_id.as_deref() == Some(id.as_str()) {
            prospective.pool_base_profile_id = prospective
                .profiles
                .iter()
                .find(|p| p.enabled_in_pool)
                .map(|p| p.id.clone());
        }
        prospective.selections.retain(|_, v| {
            if current_owner_map.is_empty() {
                !v.starts_with(&deleted_prefix)
            } else {
                current_owner_map.get(v).map(String::as_str) != Some(id.as_str())
            }
        });
        let next_selections = prospective.selections.clone();

        let mut new_owner_map: Option<HashMap<String, String>> = None;
        let mut new_orig_names: Option<HashMap<String, String>> = None;
        let mut applied_yaml: Option<String> = None;

        if was_running {
            if snap_index.pool_mode {
                if target.enabled_in_pool {
                    let has_remaining = prospective.profiles.iter().any(|p| {
                        p.enabled_in_pool
                            && self
                                .profiles
                                .yaml_path(&p.id)
                                .is_ok_and(|path| path.is_file())
                    });
                    if !has_remaining {
                        self.disconnect_locked().await?;
                        new_owner_map = Some(HashMap::new());
                        new_orig_names = Some(HashMap::new());
                    } else {
                        let built = self.build_effective_from_index(&prospective, None, None)?;
                        self.apply_candidate_tx_locked(
                            &built.yaml,
                            true,
                            true,
                            current_port,
                            current_mode,
                            &next_selections,
                            &prev_selections,
                        )
                        .await?;
                        prospective.pool_base_profile_id = built.effective_base_profile_id;
                        new_owner_map = Some(built.node_owner_map);
                        new_orig_names = Some(built.node_original_names);
                        applied_yaml = Some(built.yaml);
                    }
                }
            } else if snap_index.active_id.as_deref() == Some(id.as_str()) {
                self.disconnect_locked().await?;
            }
        }

        let new_base_id = prospective.pool_base_profile_id.clone();
        let next_index = self
            .commit_profiles_and_active_yaml(
                applied_yaml.as_deref(),
                was_running,
                current_port,
                current_mode,
                &prev_selections,
                |idx| {
                    idx.favorite_nodes.retain(|name| !exclusive.contains(name));
                    update_favorites(idx, &id, &deleted_prefix, None, &current_owner_map);
                    idx.profiles.retain(|p| p.id != id);
                    if idx.active_id.as_deref() == Some(id.as_str()) {
                        idx.active_id = idx.profiles.first().map(|p| p.id.clone());
                    }
                    idx.pool_base_profile_id = new_base_id;
                    idx.selections.retain(|_, v| {
                        if current_owner_map.is_empty() {
                            !v.starts_with(&deleted_prefix)
                        } else {
                            current_owner_map.get(v).map(String::as_str) != Some(id.as_str())
                        }
                    });
                },
            )
            .await?;

        let yaml_path = self.profiles.yaml_path(&id)?;
        let _ = std::fs::remove_file(yaml_path);
        if applied_yaml.is_none() && self.snapshot().engine_state != EngineRunState::Running {
            let _ = std::fs::remove_file(&self.paths.active_effective_file);
        }

        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(map) = new_owner_map {
                guard.node_owner_map = map;
            }
            if let Some(orig) = new_orig_names {
                guard.node_original_names = orig;
            }
            guard.refresh_backoff.remove(&id);
            guard.refresh_generations.remove(&id);
            guard.snapshot.config_revision += 1;
            if applied_yaml.is_some() {
                guard.snapshot.route_generation = guard.snapshot.route_generation.saturating_add(1);
            }
            sync_profiles_into_snapshot(&mut guard.snapshot, &next_index, &self.profiles);
        }
        Ok(self.snapshot())
    }

    /// Updates global silent auto-refresh settings (`interval_hours` + `scope`).
    pub fn set_auto_refresh(&self, cfg: AutoRefreshConfig) -> AppResult<ControllerSnapshot> {
        let sanitized = cfg.sanitized();
        let next_index = self.profiles.update(|idx| {
            idx.auto_refresh = sanitized;
        })?;
        self.update_snapshot(|s| {
            sync_profiles_into_snapshot(s, &next_index, &self.profiles);
        });
        Ok(self.snapshot())
    }

    /// Spawns the lightweight background silent-refresh scheduler inside the Rust host
    /// so scheduled updates continue working even in headless tray mode.
    pub fn spawn_auto_refresh_loop(controller: Arc<Self>, app: tauri::AppHandle) {
        tauri::async_runtime::spawn(async move {
            let mut ticker = tokio::time::interval(AUTO_REFRESH_POLL_INTERVAL);
            // Skip immediate tick on launch; wait one interval before first background check.
            ticker.tick().await;
            loop {
                ticker.tick().await;
                if controller.is_shutting_down() {
                    break;
                }
                controller.run_due_auto_refreshes(&app).await;
            }
        });
    }

    async fn run_due_auto_refreshes(&self, app: &tauri::AppHandle) {
        use tauri::Emitter as _;

        let idx = self.profiles.snapshot();
        let hours = idx.auto_refresh.interval_hours;
        if hours == 0 {
            return;
        }
        let interval_ms = u64::from(hours) * 3_600_000;
        let now_ms = now_unix_millis();
        let now_inst = Instant::now();

        let candidates: Vec<(String, String)> = {
            let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            idx.profiles
                .iter()
                .filter(|p| {
                    if p.url.as_deref().is_none_or(|u| u.trim().is_empty()) {
                        return false;
                    }
                    if idx.auto_refresh.scope == AutoRefreshScope::ActiveOnly
                        && idx.active_id.as_deref() != Some(p.id.as_str())
                    {
                        return false;
                    }
                    if let Some(until) = guard.refresh_backoff.get(&p.id) {
                        if now_inst < *until {
                            return false;
                        }
                    }
                    match p.updated_at {
                        None => true,
                        Some(ts) => now_ms.saturating_sub(ts) >= interval_ms,
                    }
                })
                .map(|p| (p.id.clone(), p.name.clone()))
                .collect()
        };

        for (id, name) in candidates {
            if self.is_shutting_down() {
                break;
            }
            match self.refresh_profile_inner(id, true).await {
                Ok(RefreshOutcome::Updated(snap)) => {
                    let _ = app.emit("tide://state", snap.as_ref());
                    crate::shell::tray::sync_tray_state(app, &snap);
                    tracing::info!(profile = %name, "background silent subscription refresh succeeded");
                }
                Ok(RefreshOutcome::Skipped) => {
                    tracing::debug!(
                        profile = %name,
                        "skipped background silent refresh because another refresh is already in flight"
                    );
                }
                Err(err) => {
                    let snap = self.snapshot();
                    let _ = app.emit("tide://state", &snap);
                    crate::shell::tray::sync_tray_state(app, &snap);
                    tracing::warn!(
                        profile = %name,
                        %err,
                        "background silent subscription refresh failed (retry in 30m)"
                    );
                }
            }
        }
    }

    fn record_profile_refresh_error(
        &self,
        id: &str,
        my_gen: u64,
        message: &str,
        apply_backoff: bool,
    ) {
        // P1-R05: Ignore errors from stale refresh attempts that have been superseded
        // by a newer manual/background refresh.
        {
            let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if guard.refresh_generations.get(id).copied() != Some(my_gen) {
                return;
            }
        }
        let msg = message.to_string();
        if let Ok(next_index) = self.profiles.update(|idx| {
            if let Some(p) = idx.profiles.iter_mut().find(|p| p.id == id) {
                p.last_refresh_error = Some(msg);
            }
        }) {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if apply_backoff {
                guard.refresh_backoff.insert(
                    id.to_string(),
                    Instant::now() + AUTO_REFRESH_FAILURE_BACKOFF,
                );
            }
            sync_profiles_into_snapshot(&mut guard.snapshot, &next_index, &self.profiles);
        }
    }

    /// Starts Concord, verifies Mixed Port ownership via `engine.state` +
    /// `GetExtendedTcpTable`, and then takes over Windows system proxy.
    pub async fn connect(&self) -> AppResult<ControllerSnapshot> {
        self.connect_with_guard(ProxyGuard::Manual).await
    }

    async fn connect_with_guard(&self, proxy_guard: ProxyGuard) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let cancel = self.replace_active_cancel();
        let _guard = self.op_lock.lock().await;

        // Idempotent guard: never re-apply system proxy over an already-owned session.
        let snap = self.snapshot();
        if snap.engine_state == EngineRunState::Running
            && snap.proxy_state == ProxyOwnershipState::Owned
            && !self.is_sidecar_dead_locked().await
        {
            return Ok(snap);
        }

        if snap.sidecar_state == SidecarState::Ready && self.is_sidecar_dead_locked().await {
            self.handle_exit_locked(snap.session_epoch).await;
        }
        let snap = self.snapshot();
        if matches!(
            snap.engine_state,
            EngineRunState::Stopped | EngineRunState::Error
        ) && proxy_unconfirmed(&snap)
        {
            return Err(AppError::Conflict(format!(
                "上次系统代理恢复未确认，已阻止重连以保护原代理设置。请检查系统代理并重试断开。{}",
                snap.last_error.as_deref().unwrap_or_default()
            )));
        }
        let current_index = self.profiles.snapshot();
        if current_index.profiles.is_empty() {
            return Err(AppError::InvalidInput(
                "尚未导入有效订阅，请先导入 Clash YAML 订阅链接".to_string(),
            ));
        }

        self.update_snapshot(|s| {
            s.desired_running = true;
            s.engine_state = EngineRunState::Starting;
            s.last_error = None;
        });

        let outcome = self
            .connect_inner(&current_index, &cancel, &proxy_guard)
            .await;
        match outcome {
            Ok(port) => {
                self.update_snapshot(|s| {
                    s.engine_state = EngineRunState::Running;
                    s.proxy_state = ProxyOwnershipState::Owned;
                    s.mixed_port = Some(port);
                    s.route_generation = s.route_generation.saturating_add(1);
                    s.last_error = None;
                });
                // Reserve the token under op_lock so a delayed task cannot replace a newer session.
                let cancel = CancellationToken::new();
                let snap = {
                    let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    if !self.is_shutting_down() {
                        if let Some(prev) = state.log_cancel.replace(cancel.clone()) {
                            prev.cancel();
                        }
                    } else {
                        cancel.cancel();
                    }
                    state.snapshot.clone()
                };
                let epoch = snap.session_epoch;
                let weak = self.weak.clone();
                drop(_guard);
                tokio::spawn(async move {
                    let client = {
                        let Some(controller) = weak.upgrade() else {
                            return;
                        };
                        let sidecar = controller.sidecar.lock().await;
                        if cancel.is_cancelled() || controller.snapshot().session_epoch != epoch {
                            return;
                        }
                        let Some(sidecar) = sidecar.as_ref() else {
                            return;
                        };
                        sidecar.client.clone()
                    };
                    Self::run_file_log_watch(client, cancel, epoch).await;
                });
                Ok(snap)
            }
            Err(err) => {
                let _ = self
                    .call_rpc::<_, Value>("engine.stop", &serde_json::json!({}))
                    .await;
                let restore = self.release_proxy_locked_best_effort();
                self.update_snapshot(|s| {
                    s.desired_running = false;
                    s.engine_state = EngineRunState::Error;
                    s.mixed_port = None;
                    apply_proxy_restore(s, &restore, Some(err.to_string()));
                });
                Err(err)
            }
        }
    }

    /// Idempotently releases Windows system proxy and stops Concord engine.
    pub async fn disconnect(&self) -> AppResult<ControllerSnapshot> {
        self.stop_traffic_watch();
        self.stop_log_watch();
        self.stop_connection_watch();
        self.cancel_delay_test();
        self.cancel_in_flight();
        let _guard = self.op_lock.lock().await;
        self.disconnect_locked().await
    }

    async fn disconnect_locked(&self) -> AppResult<ControllerSnapshot> {
        self.stop_traffic_watch();
        self.stop_log_watch();
        self.stop_connection_watch();
        self.cancel_delay_test();

        self.update_snapshot(|s| {
            s.desired_running = false;
            s.engine_state = EngineRunState::Stopping;
        });

        let restore_res = {
            let _proxy_guard = self.proxy_lock.lock().unwrap_or_else(|e| e.into_inner());
            restore_system_proxy(&self.paths.proxy_backup_file)
        };

        if self.sidecar.lock().await.is_some() {
            let stop_res = self
                .call_rpc::<_, Value>("engine.stop", &serde_json::json!({}))
                .await;
            if stop_res.is_err() {
                tracing::warn!("engine.stop failed during disconnect; terminating sidecar");
                self.drop_sidecar_locked().await;
            } else {
                // Force standby DNS/hosts engine restart on next preview/delay-test call.
                let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.preview_loaded_revision = None;
            }
        }

        self.update_snapshot(|s| match &restore_res {
            Ok(outcome) => apply_disconnect_restore(s, *outcome),
            Err(_) => {
                s.engine_state = EngineRunState::Error;
                s.mixed_port = None;
                apply_proxy_restore(s, &restore_res, None);
            }
        });
        restore_res.map(|_| self.snapshot())
    }

    pub async fn update_geo_assets(&self, active_port: Option<u16>) -> AppResult<GeoUpdateResult> {
        let download = geo_updater::download_geo_assets(active_port).await?;
        let _guard = self.op_lock.lock().await;
        self.ensure_not_shutting_down()?;
        let paths = &self.paths;
        let mut tx = GeoTransaction::prepare(paths, &download)?;
        let applied = match tx.replace(paths, &download) {
            Ok(applied) => applied,
            Err(err) => {
                if geo_updater::get_geo_assets_status(paths).pending_restart {
                    self.fail_session_locked(&err.to_string()).await;
                }
                return Err(err);
            }
        };
        if applied {
            self.cancel_delay_test();
            if let Err(err) = tx
                .confirm(paths, |phase| self.reload_geo_locked(phase))
                .await
            {
                if geo_updater::get_geo_assets_status(paths).pending_restart {
                    self.fail_session_locked(&err.to_string()).await;
                }
                return Err(err);
            }
        }
        Ok(GeoUpdateResult {
            applied_immediately: applied,
            pending_restart: !applied,
            used_proxy: active_port.is_some(),
            message: if applied {
                "Country.mmdb、GeoSite.dat 与 ruleset.yaml 已更新"
            } else {
                "资源已校验，文件被占用，将在重启后生效"
            }
            .into(),
            status: geo_updater::get_geo_assets_status(paths),
        })
    }

    async fn reload_geo_locked(&self, phase: geo_updater::Reload) -> AppResult<()> {
        let snap = self.snapshot();
        let running = snap.engine_state == EngineRunState::Running;
        let active = &self.paths.active_effective_file;
        if !running
            && (snap.sidecar_state == SidecarState::Down || !snap.has_profile || !active.is_file())
        {
            return Ok(());
        }
        if self.is_sidecar_dead_locked().await || !active.is_file() {
            return Err(AppError::Internal(
                "Concord 不可用或活动配置快照缺失".into(),
            ));
        }
        let idx = self.profiles.snapshot();
        let candidate = &self.paths.candidate_effective_file;
        // Rollback must not depend on the current contents of subscriptions.
        let built = if idx.pool_mode && phase == geo_updater::Reload::Update {
            let built = self.build_effective_from_index(&idx, None, None)?;
            write_bytes_atomic(candidate, built.yaml.as_bytes())?;
            Some(built)
        } else {
            None
        };
        let path = if built.is_some() { candidate } else { active };
        let verified = async {
            self.validate_candidate_locked(path).await?;
            self.apply_whole_and_verify_no_fallback(path, &idx.selections, idx.pool_mode)
                .await?;
            if idx.pool_mode {
                self.verify_unified_groups_non_empty_locked().await?;
            }
            if running {
                let port = snap
                    .mixed_port
                    .ok_or_else(|| AppError::Internal("运行中的内核缺少代理端口".into()))?;
                self.reapply_controlled_patch_and_verify(port, snap.mode)
                    .await?;
            }
            Ok(())
        }
        .await;
        self.finish_geo_reload(built, running, phase, verified)
    }

    fn finish_geo_reload(
        &self,
        built: Option<EffectiveBuild>,
        running: bool,
        phase: geo_updater::Reload,
        verified: AppResult<()>,
    ) -> AppResult<()> {
        if built.is_some() {
            let _ = std::fs::remove_file(&self.paths.candidate_effective_file);
        }
        verified?;
        if phase == geo_updater::Reload::Rollback {
            return Ok(());
        }
        if let Some(build) = &built {
            write_bytes_atomic(&self.paths.active_effective_file, build.yaml.as_bytes())?;
        }
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(build) = built {
            guard.node_owner_map = build.node_owner_map;
            guard.node_original_names = build.node_original_names;
            guard.snapshot.config_revision = guard.snapshot.config_revision.saturating_add(1);
        }
        if running {
            guard.snapshot.route_generation = guard.snapshot.route_generation.saturating_add(1);
        }
        Ok(())
    }

    /// Hot-switches tunnel mode (`rule` / `global` / `direct`).
    pub async fn set_mode(&self, mode: TunnelMode) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;
        let snap = self.snapshot();
        let prev_mode = snap.mode;
        let was_running = snap.engine_state == EngineRunState::Running;
        let pool_mode = self.profiles.snapshot().pool_mode;
        let sidecar_alive = !self.is_sidecar_dead_locked().await;

        if sidecar_alive {
            if pool_mode && mode == TunnelMode::Global {
                self.ensure_global_points_to_proxy_locked().await?;
            }
            self.call_rpc::<_, Value>(
                "config.patch",
                &ConfigPatchParams {
                    mode: Some(mode),
                    ..Default::default()
                },
            )
            .await?;
        }

        if let Err(err) = self
            .config
            .update(|cfg| cfg.proxy_mode = Some(tunnel_mode_str(mode).to_string()))
        {
            if sidecar_alive && prev_mode != mode {
                let rollback_res = self
                    .call_rpc::<_, Value>(
                        "config.patch",
                        &ConfigPatchParams {
                            mode: Some(prev_mode),
                            ..Default::default()
                        },
                    )
                    .await;
                if let Err(rb_err) = rollback_res {
                    tracing::error!(%rb_err, "failed to roll back Concord mode after config persist error");
                    if was_running {
                        self.fail_session_locked(&format!(
                            "模式配置写入失败且内核回滚异常: {rb_err}"
                        ))
                        .await;
                    } else {
                        self.state
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .preview_loaded_revision = None;
                        self.drop_sidecar_locked().await;
                    }
                }
            }
            return Err(err);
        }

        self.update_snapshot(|s| {
            s.mode = mode;
            if prev_mode != mode {
                s.route_generation = s.route_generation.saturating_add(1);
            }
        });
        Ok(self.snapshot())
    }

    /// Queries proxy groups from Concord, preloading the current profile
    /// configuration in standby mode (without starting ports or touching system proxy)
    /// whenever a profile exists so `02 PROXIES` is always interactive.
    pub async fn proxy_groups(&self) -> AppResult<Value> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;
        if !self.snapshot().has_profile {
            return Ok(serde_json::json!({
                "order": [],
                "groups": [],
                "nodes": [],
                "nodeOriginalNames": {}
            }));
        }
        self.ensure_preview_loaded_locked().await?;
        let mut res: Value = self
            .call_rpc("proxy.groups", &serde_json::json!({}))
            .await?;
        let orig_map = self
            .state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .node_original_names
            .clone();
        if let Some(obj) = res.as_object_mut() {
            obj.insert(
                "nodeOriginalNames".to_string(),
                serde_json::to_value(orig_map).unwrap_or(Value::Null),
            );
        }
        Ok(res)
    }

    /// Selects a node in a proxy group and persists the selection to `profiles.json`
    /// so it survives proxy disconnect and app restart.
    ///
    /// In Aggregated Pool Mode, if the selected node in `PROXY` belongs to a
    /// different source subscription than the current `pool_base_profile_id`,
    /// automatically reloads Concord with that subscription's `dns`/`sniffer`/`hosts`
    /// (hot-reloading if running, or standby-reloading if stopped) before selecting.
    pub async fn select_proxy(&self, group: String, proxy: String) -> AppResult<Value> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;
        self.ensure_preview_loaded_locked().await?;

        let idx = self.profiles.snapshot();
        if idx.pool_mode && group == "GLOBAL" {
            return Err(AppError::InvalidInput(
                "聚合模式下 GLOBAL 组由 PROXY 组自动同步，无需手动修改".to_string(),
            ));
        }
        let prev_selections = idx.selections.clone();
        let mut next_selections = prev_selections.clone();
        next_selections.insert(group.clone(), proxy.clone());

        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;

        let mut reloaded_yaml: Option<String> = None;
        let mut new_owner_map: Option<HashMap<String, String>> = None;
        let mut new_orig_names: Option<HashMap<String, String>> = None;
        let mut new_base_id = idx.pool_base_profile_id.clone();

        if idx.pool_mode && group == UNIFIED_PROXY_GROUP {
            let target_pid = {
                let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                guard.node_owner_map.get(&proxy).cloned()
            };
            if let Some(pid) = target_pid {
                if idx.pool_base_profile_id.as_deref() != Some(pid.as_str()) {
                    let built = self.build_effective_from_index(&idx, Some(&pid), None)?;
                    self.apply_candidate_tx_locked(
                        &built.yaml,
                        true,
                        was_running,
                        current_port,
                        current_mode,
                        &next_selections,
                        &prev_selections,
                    )
                    .await?;
                    reloaded_yaml = Some(built.yaml);
                    new_owner_map = Some(built.node_owner_map);
                    new_orig_names = Some(built.node_original_names);
                    new_base_id = built.effective_base_profile_id;
                }
            }
        }

        let select_res = self
            .call_rpc(
                "proxy.select",
                &ProxySelectParams {
                    group: group.clone(),
                    proxy: proxy.clone(),
                },
            )
            .await;

        let rpc_val = match select_res {
            Ok(v) => v,
            Err(err) => {
                if reloaded_yaml.is_some() {
                    self.rollback_to_active_snapshot_locked(
                        was_running,
                        current_port,
                        current_mode,
                        &prev_selections,
                        &err,
                    )
                    .await;
                }
                return Err(err);
            }
        };

        // Commit selection (and pool_base_profile_id + active.yaml if reloaded) only after
        // Concord has accepted both config reload and proxy.select.
        let next_index = self
            .commit_profiles_and_active_yaml(
                reloaded_yaml.as_deref(),
                was_running,
                current_port,
                current_mode,
                &prev_selections,
                |store_idx| {
                    store_idx.selections.insert(group.clone(), proxy.clone());
                    if reloaded_yaml.is_some() {
                        store_idx.pool_base_profile_id = new_base_id;
                    }
                },
            )
            .await;

        match next_index {
            Ok(committed) => {
                let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(owner_map) = new_owner_map {
                    guard.node_owner_map = owner_map;
                    if let Some(orig) = new_orig_names {
                        guard.node_original_names = orig;
                    }
                    guard.preview_loaded_revision = Some(guard.snapshot.config_revision);
                }
                guard.snapshot.route_generation = guard.snapshot.route_generation.saturating_add(1);
                sync_profiles_into_snapshot(&mut guard.snapshot, &committed, &self.profiles);
                if !committed.pool_mode {
                    guard.snapshot.active_node_label = Some(proxy.clone());
                }
            }
            Err(err) => {
                // P1-R01: On non-reload selection persistence failure, revert Concord's
                // in-memory selection to avoid kernel/disk divergence and return the error.
                if reloaded_yaml.is_none() {
                    if let Some(prev_proxy) = prev_selections.get(&group) {
                        let _ = self
                            .call_rpc::<_, Value>(
                                "proxy.select",
                                &ProxySelectParams {
                                    group: group.clone(),
                                    proxy: prev_proxy.clone(),
                                },
                            )
                            .await;
                    } else if self.paths.active_effective_file.is_file() {
                        self.rollback_to_active_snapshot_locked(
                            was_running,
                            current_port,
                            current_mode,
                            &prev_selections,
                            &err,
                        )
                        .await;
                    }
                }
                return Err(err);
            }
        }

        Ok(rpc_val)
    }

    /// Starts streaming `traffic.watch` samples (`tide://traffic`) to the
    /// frontend while the main window is visible.
    pub async fn start_traffic_watch(&self, app: tauri::AppHandle) -> AppResult<()> {
        use tauri::Emitter as _;

        let cancel = CancellationToken::new();
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            self.ensure_not_shutting_down()?;
            if let Some(prev) = guard.traffic_cancel.replace(cancel.clone()) {
                prev.cancel();
            }
        }
        let client = self
            .sidecar
            .lock()
            .await
            .as_ref()
            .filter(|s| !s.client.is_closed())
            .map(|s| s.client.clone())
            .ok_or_else(|| AppError::Conflict("Concord 内核未运行".to_string()))?;

        if cancel.is_cancelled() {
            return Ok(());
        }

        let mut sub = tokio::time::timeout(
            RPC_TIMEOUT,
            client.subscribe(
                "traffic.watch",
                &TrafficWatchParams {
                    interval_ms: Some(1000),
                    only_proxy: false,
                    changes_only: true,
                    credit: Some(4),
                },
            ),
        )
        .await
        .map_err(|_| AppError::Internal("订阅 traffic.watch 超时".to_string()))?
        .map_err(|err| AppError::Internal(format!("订阅 traffic.watch 失败: {err}")))?;

        if cancel.is_cancelled() {
            let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;
            return Ok(());
        }
        if let Some(snap) = sub.snapshot.clone() {
            let _ = app.emit("tide://traffic", snap);
        }

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => {
                        let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;
                        break;
                    }
                    batch = sub.next_batch() => {
                        let Some(batch) = batch else { break; };
                        if let Some(last) = batch.data.last() {
                            let _ = app.emit("tide://traffic", last);
                        }
                        if batch.resync {
                            break;
                        }
                        let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.grant_credit(1)).await;
                    }
                }
            }
        });
        Ok(())
    }

    /// Stops any active `traffic.watch` stream (called on window hide/destroy or disconnect).
    pub fn stop_traffic_watch(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.traffic_cancel.take() {
            prev.cancel();
        }
    }

    /// Toggles a proxy node name in the persisted `favorite_nodes` list (max 200).
    /// Serialized under `op_lock` so concurrent config transaction rollbacks cannot
    /// clobber newly saved favorites.
    pub async fn toggle_favorite_node(&self, node_name: String) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let trimmed = node_name.trim().to_string();
        if trimmed.is_empty() {
            return Err(AppError::InvalidInput("节点名称不能为空".to_string()));
        }
        let _guard = self.op_lock.lock().await;
        let next_index = self.profiles.update(|idx| {
            if let Some(pos) = idx.favorite_nodes.iter().position(|n| n == &trimmed) {
                idx.favorite_nodes.remove(pos);
            } else {
                if idx.favorite_nodes.len() >= 200 {
                    idx.favorite_nodes.remove(0);
                }
                idx.favorite_nodes.push(trimmed.clone());
            }
        })?;
        self.update_snapshot(|s| {
            sync_profiles_into_snapshot(s, &next_index, &self.profiles);
        });
        Ok(self.snapshot())
    }

    /// Starts streaming Concord `connection.watch` snapshots (`tide://connections`)
    /// while the user is viewing `04 CONNECTIONS`.
    pub async fn start_connection_watch(&self, app: tauri::AppHandle) -> AppResult<()> {
        use tauri::Emitter as _;

        const MAX_TRACKED_CONNECTIONS: usize = 2000;
        const MAX_RESYNC_RETRIES: u32 = 3;

        // Atomically replace & cancel any previous watcher BEFORE the first `.await`
        // so rapid tab switches can never leave an orphan stream running.
        let cancel = CancellationToken::new();
        let watch_gen = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            self.ensure_not_shutting_down()?;
            if let Some(prev) = guard.connection_cancel.replace(cancel.clone()) {
                prev.cancel();
            }
            guard.connection_watch_gen = guard.connection_watch_gen.saturating_add(1);
            guard.connection_watch_gen
        };

        let client = self
            .sidecar
            .lock()
            .await
            .as_ref()
            .filter(|s| !s.client.is_closed())
            .map(|s| s.client.clone())
            .ok_or_else(|| AppError::Conflict("Concord 内核未运行".to_string()))?;

        if cancel.is_cancelled() {
            return Ok(());
        }

        let initial_sub = tokio::time::timeout(
            RPC_TIMEOUT,
            client.subscribe(
                "connection.watch",
                &serde_json::json!({
                    "intervalMs": 1000,
                    "credit": 4
                }),
            ),
        )
        .await
        .map_err(|_| AppError::Internal("订阅 connection.watch 超时".to_string()))?
        .map_err(|err| AppError::Internal(format!("订阅 connection.watch 失败: {err}")))?;

        if cancel.is_cancelled() {
            let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, initial_sub.cancel()).await;
            return Ok(());
        }

        let insert_conn_list =
            |map: &mut HashMap<String, Value>, list: &[Value]| -> (bool, usize) {
                map.clear();
                let total = list.len();
                let truncated = total > MAX_TRACKED_CONNECTIONS;
                for item in list.iter().take(MAX_TRACKED_CONNECTIONS) {
                    if let Some(key) = conn_id_key(item.get("id")) {
                        map.insert(key, item.clone());
                    }
                }
                (truncated, total)
            };

        let emit_snapshot = move |active: &HashMap<String, Value>,
                                  truncated,
                                  total: usize,
                                  disconnected,
                                  baseline_reset| {
            let _ = app.emit(
                "tide://connections",
                ConnectionsSnapshotEvent {
                    watch_gen,
                    truncated,
                    total_count: total.max(active.len()),
                    disconnected,
                    baseline_reset,
                    connections: active.values().cloned().collect(),
                },
            );
        };
        let mut baseline_pending = initial_sub.snapshot.is_none();
        let mut active_conns: HashMap<String, Value> = HashMap::new();
        let mut truncated = false;
        let mut total_count = 0usize;
        if let Some(snap) = initial_sub.snapshot.as_ref() {
            if let Some(list) = snap.get("connections").and_then(|v| v.as_array()) {
                let (tr, tot) = insert_conn_list(&mut active_conns, list);
                truncated = tr;
                total_count = tot;
            }
            if !cancel.is_cancelled() {
                emit_snapshot(&active_conns, truncated, total_count, false, true);
            }
        }

        tokio::spawn(async move {
            let mut sub = initial_sub;
            loop {
                loop {
                    tokio::select! {
                        biased;
                        () = cancel.cancelled() => {
                            let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;
                            return;
                        }
                        batch = sub.next_batch() => {
                            let Some(batch) = batch else {
                                if !cancel.is_cancelled() {
                                    emit_snapshot(&active_conns, truncated, total_count, true, false);
                                }
                                return;
                            };
                            let mut reset = baseline_pending || batch.resync;
                            baseline_pending = false;
                            for item in &batch.data {
                                if let Some(full) = item.get("connections").and_then(|v| v.as_array()) {
                                    reset = true;
                                    let (_, tot) = insert_conn_list(&mut active_conns, full);
                                    total_count = tot;
                                    continue;
                                }
                                if let Some(opened) = item.get("opened").and_then(|v| v.as_array()) {
                                    for conn in opened {
                                        if let Some(key) = conn_id_key(conn.get("id")) {
                                            if active_conns.len() < MAX_TRACKED_CONNECTIONS
                                                || active_conns.contains_key(&key)
                                            {
                                                if active_conns.insert(key, conn.clone()).is_none(){
                                                    total_count=total_count.saturating_add(1);
                                                }
                                            } else {
                                                total_count = total_count.saturating_add(1);
                                            }
                                        }
                                    }
                                }
                                if let Some(counters) = item.get("counters").and_then(|v| v.as_array()) {
                                    for ctr in counters {
                                        if let Some(key) = conn_id_key(ctr.get("id")) {
                                            if let Some(existing) = active_conns.get_mut(&key) {
                                                if let Some(obj) = existing.as_object_mut() {
                                                    if let Some(up) = ctr.get("upload") {
                                                        obj.insert("upload".to_string(), up.clone());
                                                    }
                                                    if let Some(down) = ctr.get("download") {
                                                        obj.insert("download".to_string(), down.clone());
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                if let Some(closed) = item.get("closed").and_then(|v| v.as_array()) {
                                    for cid in closed {
                                        if let Some(key) = conn_id_key(Some(cid)) {
                                            close_connection(&mut active_conns,&mut total_count,&key);
                                        }
                                    }
                                }
                            }
                            truncated=total_count>active_conns.len();
                            if !cancel.is_cancelled() {
                                emit_snapshot(&active_conns, truncated, total_count, false, reset);
                            }
                            if batch.resync {
                                let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;
                                break;
                            }
                            let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.grant_credit(1)).await;
                        }
                    }
                }

                if cancel.is_cancelled() || client.is_closed() {
                    break;
                }

                // Bounded exponential backoff retries on resync.
                let mut reconnected: Option<crate::domain::ipc::client::StreamSubscription> = None;
                for attempt in 0..MAX_RESYNC_RETRIES {
                    let delay_ms = 600u64 << attempt;
                    tokio::select! {
                        biased;
                        () = cancel.cancelled() => return,
                        () = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                    }
                    if cancel.is_cancelled() || client.is_closed() {
                        return;
                    }
                    if let Ok(Ok(next_sub)) = tokio::time::timeout(
                        RPC_TIMEOUT,
                        client.subscribe(
                            "connection.watch",
                            &serde_json::json!({
                                "intervalMs": 1000,
                                "credit": 4
                            }),
                        ),
                    )
                    .await
                    {
                        if cancel.is_cancelled() {
                            let _ =
                                tokio::time::timeout(STREAM_CTRL_TIMEOUT, next_sub.cancel()).await;
                            return;
                        }
                        reconnected = Some(next_sub);
                        break;
                    }
                }

                let Some(next_sub) = reconnected else {
                    if !cancel.is_cancelled() {
                        emit_snapshot(&active_conns, truncated, total_count, true, false);
                    }
                    break;
                };

                baseline_pending = next_sub.snapshot.is_none();
                if let Some(snap) = next_sub.snapshot.as_ref() {
                    if let Some(list) = snap.get("connections").and_then(|v| v.as_array()) {
                        let (tr, tot) = insert_conn_list(&mut active_conns, list);
                        truncated = tr;
                        total_count = tot;
                    }
                    if !cancel.is_cancelled() {
                        emit_snapshot(&active_conns, truncated, total_count, false, true);
                    }
                }
                sub = next_sub;
            }
        });
        Ok(())
    }

    /// Stops any active `connection.watch` stream.
    pub fn stop_connection_watch(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.connection_cancel.take() {
            prev.cancel();
        }
    }

    /// Closes specific active connections by ID or all active connections (`all = true`).
    pub async fn close_connections(&self, ids: Option<Vec<String>>, all: bool) -> AppResult<()> {
        self.ensure_not_shutting_down()?;
        let params = if all {
            serde_json::json!({ "all": true })
        } else {
            let list: Vec<Value> = ids
                .unwrap_or_default()
                .into_iter()
                .filter_map(|raw| {
                    let trimmed = raw.trim();
                    if trimmed.is_empty() {
                        return None;
                    }
                    if let Ok(n) = trimmed.parse::<u64>() {
                        Some(Value::Number(n.into()))
                    } else {
                        Some(Value::String(trimmed.to_string()))
                    }
                })
                .collect();
            if list.is_empty() {
                return Err(AppError::InvalidInput("请指定要关闭的连接 ID".to_string()));
            }
            serde_json::json!({ "ids": list })
        };
        let _: Value = self.call_rpc("connection.close", &params).await?;
        Ok(())
    }

    fn trace_log_entries(entries: &[Value]) {
        for entry in entries {
            let level = entry
                .get("level")
                .and_then(|v| v.as_str())
                .unwrap_or("info")
                .trim()
                .to_ascii_lowercase();
            let text = entry
                .get("text")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if text.is_empty() {
                continue;
            }
            match level.as_str() {
                "error" | "err" => tracing::error!(target: "concord", "{text}"),
                "warning" | "warn" => tracing::warn!(target: "concord", "{text}"),
                "debug" | "trace" => tracing::debug!(target: "concord", "{text}"),
                _ => tracing::info!(target: "concord", "{text}"),
            }
        }
    }

    /// Bound to the engine session, independent of WebView visibility.
    async fn run_file_log_watch(
        client: crate::domain::ipc::client::ConcordRpcClient,
        cancel: CancellationToken,
        epoch: u64,
    ) {
        const RETRIES: u32 = 3;
        let params = LogWatchParams {
            level: Some("info".into()),
            ignore_log_level: true,
            credit: Some(4),
        };
        let mut retries = 0;
        loop {
            if cancel.is_cancelled() || client.is_closed() {
                return;
            }
            let opened = tokio::select! {
                biased;
                () = cancel.cancelled() => return,
                result = tokio::time::timeout(RPC_TIMEOUT, client.subscribe("log.watch", &params)) => result,
            };
            let reason = match opened {
                Ok(Ok(mut sub)) => {
                    let reason = loop {
                        tokio::select! {
                            biased;
                            () = cancel.cancelled() => break "cancelled",
                            batch = sub.next_batch() => {
                                let Some(batch) = batch else { break "stream ended"; };
                                Self::trace_log_entries(&batch.data);
                                if batch.resync { break "resync"; }
                                match tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.grant_credit(1)).await {
                                    Ok(Ok(())) => retries = 0,
                                    Ok(Err(_)) => break "credit failed",
                                    Err(_) => break "credit timeout",
                                }
                            }
                        }
                    };
                    let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;
                    reason
                }
                Ok(Err(_)) => "subscribe failed",
                Err(_) => "subscribe timeout",
            };
            if cancel.is_cancelled() || client.is_closed() {
                return;
            }
            if retries == RETRIES {
                tracing::warn!(epoch, reason, "Concord log.watch retries exhausted");
                return;
            }
            let delay = Duration::from_millis(600 << retries);
            retries += 1;
            tokio::select! {
                biased;
                () = cancel.cancelled() => return,
                () = tokio::time::sleep(delay) => {}
            }
        }
    }

    /// Only disconnect, session failure and application shutdown stop the file sink.
    fn stop_log_watch(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.log_cancel.take() {
            prev.cancel();
        }
    }

    /// Runs a lightweight low-concurrency latency test (`concurrency: 3`,
    /// `timeout: 2500ms`) over a single native Concord `delay.run` stream,
    /// working even when Windows system proxy is OFF via standby preload.
    pub async fn start_delay_test(
        &self,
        app: tauri::AppHandle,
        proxies: Vec<String>,
        url: Option<String>,
        client_run_id: Option<u64>,
    ) -> AppResult<u64> {
        use tauri::Emitter as _;

        if proxies.is_empty() {
            return Ok(client_run_id.unwrap_or(0));
        }
        let (run_id, cancel) = self.begin_delay_test(client_run_id);
        let cancelled = || {
            let _ = app.emit(
                "tide://delay",
                serde_json::json!({"type":"done","runId":run_id}),
            );
            Ok(run_id)
        };

        let client = {
            let _guard = self.op_lock.lock().await;
            if cancel.is_cancelled() {
                return cancelled();
            }
            self.ensure_preview_loaded_locked().await?;
            if cancel.is_cancelled() {
                return cancelled();
            }
            self.sidecar
                .lock()
                .await
                .as_ref()
                .filter(|s| !s.client.is_closed())
                .map(|s| s.client.clone())
                .ok_or_else(|| AppError::Conflict("Concord 内核未就绪".to_string()))?
        };

        let test_url = url
            .filter(|u| !u.trim().is_empty())
            .unwrap_or_else(|| "http://www.gstatic.com/generate_204".to_string());

        let params = DelayRunParams {
            proxies,
            url: Some(test_url),
            timeout: Some(2500),
            concurrency: Some(3),
            credit: Some(4),
        };
        let mut sub = tokio::time::timeout(RPC_TIMEOUT, client.subscribe("delay.run", &params))
            .await
            .map_err(|_| AppError::Internal("启动 delay.run 测速超时".to_string()))?
            .map_err(|err| AppError::Internal(format!("启动 delay.run 测速失败: {err}")))?;

        if cancel.is_cancelled() {
            let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;
            return cancelled();
        }
        tokio::spawn(async move {
            let mut sent_done = false;
            loop {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => {
                        let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;
                        break;
                    }
                    batch = sub.next_batch() => {
                        let Some(batch) = batch else {
                            break;
                        };
                        let mut finished = false;
                        for mut item in batch.data {
                            if cancel.is_cancelled() { break; }
                            if let Some(obj) = item.as_object_mut() {
                                obj.insert("runId".to_string(), serde_json::json!(run_id));
                                if obj.get("type").and_then(|v| v.as_str()) == Some("done") {
                                    finished = true;
                                    sent_done = true;
                                }
                            }
                            let _ = app.emit("tide://delay", item);
                        }
                        if cancel.is_cancelled() { continue; }
                        if finished || batch.resync {
                            break;
                        }
                        let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.grant_credit(1)).await;
                    }
                }
            }
            if !sent_done {
                let _ = app.emit(
                    "tide://delay",
                    serde_json::json!({ "type": "done", "runId": run_id }),
                );
            }
        });
        Ok(run_id)
    }

    fn begin_delay_test(&self, client_run_id: Option<u64>) -> (u64, CancellationToken) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let cancel = CancellationToken::new();
        if let Some(prev) = guard.delay_cancel.replace(cancel.clone()) {
            prev.cancel();
        }
        let id = client_run_id.unwrap_or_else(|| {
            guard.delay_run_id += 1;
            guard.delay_run_id
        });
        (id, cancel)
    }

    /// Cancels an active latency test via `$/cancel`.
    pub fn cancel_delay_test(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.delay_cancel.take() {
            prev.cancel();
        }
    }

    /// Bounded, idempotent shutdown cleanup shared by tray quit and `RunEvent::Exit`.
    pub fn shutdown_cleanup_blocking(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        self.stop_traffic_watch();
        self.stop_log_watch();
        self.stop_connection_watch();
        self.cancel_delay_test();
        self.cancel_in_flight();

        let restore = self.release_proxy_locked_best_effort();

        if let Ok(mut guard) = self.sidecar.try_lock() {
            if let Some(sidecar) = guard.take() {
                sidecar.terminate();
            }
        }

        self.update_snapshot(|s| {
            s.desired_running = false;
            s.sidecar_state = SidecarState::Down;
            s.engine_state = EngineRunState::Stopped;
            apply_proxy_restore(s, &restore, None);
            s.mixed_port = None;
        });
    }

    async fn connect_inner(
        &self,
        index: &ProfilesIndex,
        cancel: &CancellationToken,
        proxy_guard: &ProxyGuard,
    ) -> AppResult<u16> {
        let is_pool = index.pool_mode;
        self.ensure_geo_assets_for_mode(is_pool)?;

        let built = self.build_effective_from_index(index, None, None)?;

        self.ensure_sidecar_locked().await?;
        if self.is_shutting_down() || cancel.is_cancelled() {
            return Err(AppError::Conflict("连接已取消".to_string()));
        }

        // Stop any standby zero-port engine started for preview/delay testing before re-applying.
        let _ = self
            .call_rpc::<_, Value>("engine.stop", &serde_json::json!({}))
            .await;

        // P0-1: Always apply the freshly synthesized candidate configuration directly
        // instead of replaying Concord's previous session state.
        let staging_file = self.paths.candidate_effective_file.clone();
        write_bytes_atomic(&staging_file, built.yaml.as_bytes())?;
        let apply_res = async {
            self.validate_candidate_locked(&staging_file).await?;
            self.apply_whole_and_verify_no_fallback(&staging_file, &index.selections, is_pool)
                .await?;
            if is_pool {
                self.verify_unified_groups_non_empty_locked().await?;
            }
            Ok::<(), AppError>(())
        }
        .await;
        let _ = std::fs::remove_file(&staging_file);
        apply_res?;

        let sidecar_pid = self
            .sidecar
            .lock()
            .await
            .as_ref()
            .map(|s| s.pid)
            .ok_or_else(|| AppError::Internal("Concord Sidecar 未运行".to_string()))?;
        let mode = self.snapshot().mode;

        let ports = match proxy_guard {
            ProxyGuard::Resume(_, port) => *port..=*port,
            _ => PORT_CANDIDATE_START..=PORT_CANDIDATE_END,
        };
        for port in ports {
            if self.is_shutting_down() || cancel.is_cancelled() {
                return Err(AppError::Conflict("连接已取消".to_string()));
            }
            self.call_rpc::<_, Value>(
                "config.patch",
                &ConfigPatchParams {
                    mixed_port: Some(port),
                    allow_lan: Some(false),
                    mode: Some(mode),
                    log_level: Some("warning".to_string()),
                },
            )
            .await?;

            self.call_rpc::<_, Value>("engine.start", &serde_json::json!({}))
                .await?;

            if self.verify_mixed_port_ready(port, sidecar_pid).await? {
                // Persist active.yaml snapshot before taking over WinINet so rollback always
                // has a verified baseline on disk (P1-R02).
                write_bytes_atomic(&self.paths.active_effective_file, built.yaml.as_bytes())?;

                let session_id = uuid::Uuid::new_v4().to_string();
                let _proxy_guard = self.proxy_lock.lock().unwrap_or_else(|e| e.into_inner());
                // Re-check shutdown & cancel *inside* proxy_lock before touching registry.
                if self.is_shutting_down() || cancel.is_cancelled() {
                    return Err(AppError::Conflict("连接在提交代理前已取消".to_string()));
                }
                apply_system_proxy_before_write(
                    &self.paths.proxy_backup_file,
                    port,
                    &session_id,
                    proxy_guard,
                    || self.update_snapshot(|s| s.proxy_state = ProxyOwnershipState::Applying),
                )?;
                {
                    let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.node_owner_map = built.node_owner_map;
                    guard.node_original_names = built.node_original_names;
                    guard.preview_loaded_revision = Some(guard.snapshot.config_revision);
                    if built.effective_base_profile_id.is_some() {
                        guard.snapshot.pool_base_profile_id = built.effective_base_profile_id;
                    }
                }
                return Ok(port);
            }

            let _ = self
                .call_rpc::<_, Value>("engine.stop", &serde_json::json!({}))
                .await;
        }

        Err(AppError::Conflict(format!(
            "端口 {PORT_CANDIDATE_START}..={PORT_CANDIDATE_END} 均无法绑定或归属校验未通过，未接管系统代理"
        )))
    }

    /// Ensures Concord Sidecar is booted and has the latest effective configuration
    /// loaded in standby mode (without calling `engine.start` or touching WinINet),
    /// enabling `02 PROXIES` browsing, node selection, and serial delay testing
    /// even while system proxy is OFF.
    async fn ensure_preview_loaded_locked(&self) -> AppResult<()> {
        let (current_rev, loaded_rev, is_running) = {
            let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            (
                guard.snapshot.config_revision,
                guard.preview_loaded_revision,
                guard.snapshot.engine_state == EngineRunState::Running,
            )
        };
        let sidecar_dead = self.is_sidecar_dead_locked().await;
        if !sidecar_dead && (is_running || loaded_rev == Some(current_rev)) {
            return Ok(());
        }

        let index = self.profiles.snapshot();
        self.ensure_geo_assets_for_mode(index.pool_mode)?;
        let built = self.build_effective_from_index(&index, None, None)?;

        // `ensure_sidecar_locked` centralizes dead-sidecar Running/WinINet cleanup (P1-R03).
        self.ensure_sidecar_locked().await?;
        let staging_file = self.paths.candidate_effective_file.clone();
        write_bytes_atomic(&staging_file, built.yaml.as_bytes())?;
        let mode = self.snapshot().mode;
        let res = async {
            self.validate_candidate_locked(&staging_file).await?;
            self.apply_whole_and_verify_no_fallback(
                &staging_file,
                &index.selections,
                index.pool_mode,
            )
            .await?;
            if index.pool_mode {
                self.verify_unified_groups_non_empty_locked().await?;
            }
            // Start Concord's internal DNS/hosts resolver with mixedPort=0 (no local listener,
            // no WinINet changes) so providers using custom DoH/hosts can be delay-tested offline.
            self.call_rpc::<_, Value>(
                "config.patch",
                &ConfigPatchParams {
                    mixed_port: Some(0),
                    allow_lan: Some(false),
                    mode: Some(mode),
                    log_level: Some("warning".to_string()),
                },
            )
            .await?;
            self.call_rpc::<_, Value>("engine.start", &serde_json::json!({}))
                .await?;
            Ok::<(), AppError>(())
        }
        .await;
        let _ = std::fs::remove_file(&staging_file);
        res?;

        if let Err(err) =
            write_bytes_atomic(&self.paths.active_effective_file, built.yaml.as_bytes())
        {
            tracing::warn!(%err, "failed to persist standby active.yaml snapshot");
        }
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.node_owner_map = built.node_owner_map;
            guard.node_original_names = built.node_original_names;
            guard.preview_loaded_revision = Some(guard.snapshot.config_revision);
            if built.effective_base_profile_id.is_some() {
                guard.snapshot.pool_base_profile_id = built.effective_base_profile_id;
            }
        }
        Ok(())
    }

    fn current_network_tuning(&self) -> NetworkTuning {
        let cfg = self.config.get();
        NetworkTuning {
            ipv6_enabled: cfg.ipv6_enabled,
            direct_rules: cfg.direct_rules,
            proxy_rules: cfg.proxy_rules,
            always_proxy_apps: Vec::new(),
        }
    }

    /// Updates global IPv6 preference and hot-reloads Concord transactionally if running.
    pub async fn set_ipv6_enabled(&self, enabled: bool) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;
        let mut next = self.current_network_tuning();
        if next.ipv6_enabled == enabled {
            return Ok(self.snapshot());
        }
        next.ipv6_enabled = enabled;
        self.apply_network_tuning_locked(next).await
    }

    /// Validates, persists, and transactionally hot-reloads personal DIRECT/PROXY routing rules.
    pub async fn set_personal_rules(
        &self,
        raw_direct: Vec<String>,
        raw_proxy: Vec<String>,
    ) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let (direct_rules, proxy_rules) = sanitize_personal_rules_pair(&raw_direct, &raw_proxy)?;
        let _guard = self.op_lock.lock().await;
        let mut next = self.current_network_tuning();
        if next.direct_rules == direct_rules && next.proxy_rules == proxy_rules {
            return Ok(self.snapshot());
        }
        next.direct_rules = direct_rules;
        next.proxy_rules = proxy_rules;
        self.apply_network_tuning_locked(next).await
    }

    /// Quick-adds a single entry (e.g. from 04 CONNECTIONS) to personal DIRECT or PROXY rules,
    /// removing it from the opposite list if present, and hot-reloads without closing live flows.
    pub async fn add_personal_rule(
        &self,
        raw_entry: String,
        action: PersonalRuleAction,
    ) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let Some(norm) = parse_personal_rule_entry(&raw_entry)? else {
            return Err(AppError::InvalidInput("规则内容不能为空".to_string()));
        };
        let _guard = self.op_lock.lock().await;
        let current = self.current_network_tuning();
        let mut direct_rules = current.direct_rules.clone();
        let mut proxy_rules = current.proxy_rules.clone();

        match action {
            PersonalRuleAction::Direct => {
                proxy_rules.retain(|x| x != &norm);
                if !direct_rules.iter().any(|x| x == &norm) {
                    direct_rules.push(norm);
                }
            }
            PersonalRuleAction::Proxy => {
                direct_rules.retain(|x| x != &norm);
                if !proxy_rules.iter().any(|x| x == &norm) {
                    proxy_rules.push(norm);
                }
            }
        }

        let (direct_rules, proxy_rules) =
            sanitize_personal_rules_pair(&direct_rules, &proxy_rules)?;
        if current.direct_rules == direct_rules && current.proxy_rules == proxy_rules {
            return Ok(self.snapshot());
        }
        let next = NetworkTuning {
            ipv6_enabled: current.ipv6_enabled,
            direct_rules,
            proxy_rules,
            always_proxy_apps: Vec::new(),
        };
        self.apply_network_tuning_locked(next).await
    }

    async fn apply_network_tuning_locked(
        &self,
        next_tuning: NetworkTuning,
    ) -> AppResult<ControllerSnapshot> {
        let current_index = self.profiles.snapshot();
        let snap = self.snapshot();
        let was_running = snap.engine_state == EngineRunState::Running;
        let current_port = snap.mixed_port;
        let current_mode = snap.mode;
        let current_selections = current_index.selections.clone();

        let mut applied_yaml: Option<String> = None;
        if was_running && snap.has_profile {
            self.cancel_delay_test();
            self.ensure_geo_assets_for_mode(current_index.pool_mode)?;
            let built = self.build_effective_from_index_with_tuning(
                &current_index,
                None,
                None,
                &next_tuning,
            )?;
            self.apply_candidate_tx_locked(
                &built.yaml,
                current_index.pool_mode,
                true,
                current_port,
                current_mode,
                &current_selections,
                &current_selections,
            )
            .await?;
            applied_yaml = Some(built.yaml);
        }

        let prev_tuning = self.current_network_tuning();
        let tuning_for_save = next_tuning.clone();
        if let Err(err) = self.config.update(|cfg| {
            cfg.ipv6_enabled = tuning_for_save.ipv6_enabled;
            cfg.direct_rules = tuning_for_save.direct_rules;
            cfg.proxy_rules = tuning_for_save.proxy_rules;
        }) {
            if applied_yaml.is_some() {
                self.rollback_to_active_snapshot_locked(
                    true,
                    current_port,
                    current_mode,
                    &current_selections,
                    &err,
                )
                .await;
            }
            return Err(err);
        }

        if let Some(yaml) = applied_yaml.as_deref() {
            if let Err(err) = write_bytes_atomic(&self.paths.active_effective_file, yaml.as_bytes())
            {
                let _ = self.config.update(|cfg| {
                    cfg.ipv6_enabled = prev_tuning.ipv6_enabled;
                    cfg.direct_rules = prev_tuning.direct_rules;
                    cfg.proxy_rules = prev_tuning.proxy_rules;
                });
                self.rollback_to_active_snapshot_locked(
                    true,
                    current_port,
                    current_mode,
                    &current_selections,
                    &err,
                )
                .await;
                return Err(err);
            }
        }

        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.snapshot.ipv6_enabled = next_tuning.ipv6_enabled;
            guard.snapshot.direct_rules = next_tuning.direct_rules;
            guard.snapshot.proxy_rules = next_tuning.proxy_rules;
            guard.snapshot.config_revision += 1;
            guard.preview_loaded_revision = None;
            if applied_yaml.is_some() {
                guard.snapshot.route_generation = guard.snapshot.route_generation.saturating_add(1);
            }
            clear_profile_error(&mut guard.snapshot);
        }
        Ok(self.snapshot())
    }

    fn build_effective_from_index(
        &self,
        index: &ProfilesIndex,
        preferred_base_id: Option<&str>,
        override_yaml: Option<(&str, &str)>,
    ) -> AppResult<EffectiveBuild> {
        let tuning = self.current_network_tuning();
        self.build_effective_from_index_with_tuning(
            index,
            preferred_base_id,
            override_yaml,
            &tuning,
        )
    }

    fn build_effective_from_index_with_tuning(
        &self,
        index: &ProfilesIndex,
        preferred_base_id: Option<&str>,
        override_yaml: Option<(&str, &str)>,
        tuning: &NetworkTuning,
    ) -> AppResult<EffectiveBuild> {
        if index.pool_mode {
            let mut sources = Vec::new();
            for rec in &index.profiles {
                if !rec.enabled_in_pool {
                    continue;
                }
                let raw = if let Some((ov_id, ov_yaml)) = override_yaml {
                    if rec.id == ov_id {
                        ov_yaml.to_string()
                    } else {
                        let yaml_path = self.profiles.yaml_path(&rec.id)?;
                        if !yaml_path.is_file() {
                            continue;
                        }
                        std::fs::read_to_string(&yaml_path).map_err(AppError::Io)?
                    }
                } else {
                    let yaml_path = self.profiles.yaml_path(&rec.id)?;
                    if !yaml_path.is_file() {
                        continue;
                    }
                    std::fs::read_to_string(&yaml_path).map_err(AppError::Io)?
                };
                sources.push(PoolSource {
                    id: rec.id.clone(),
                    name: rec.name.clone(),
                    admitted_yaml: raw,
                });
            }
            let base_id = preferred_base_id.or(index.pool_base_profile_id.as_deref());
            let effective_ruleset = load_effective_ruleset(&self.paths.concord_ruleset);
            let composed = compose_pool_yaml_with_ruleset(
                &sources,
                base_id,
                RulesetPreset::BuiltinV1,
                Some(&effective_ruleset.rules),
                tuning,
            )?;
            Ok(EffectiveBuild {
                yaml: composed.yaml,
                node_owner_map: composed.node_owner_map,
                node_original_names: composed.node_original_names,
                effective_base_profile_id: composed.effective_base_profile_id,
            })
        } else {
            let active = index
                .active_profile()
                .ok_or_else(|| AppError::InvalidInput("请先选择一条要启用的订阅".to_string()))?;
            let raw = if let Some((ov_id, ov_yaml)) = override_yaml {
                if active.id == ov_id {
                    ov_yaml.to_string()
                } else {
                    let yaml_path = self.profiles.yaml_path(&active.id)?;
                    if !yaml_path.is_file() {
                        return Err(AppError::InvalidInput(
                            "当前启用订阅的配置文件缺失，请先刷新订阅".to_string(),
                        ));
                    }
                    std::fs::read_to_string(&yaml_path).map_err(AppError::Io)?
                }
            } else {
                let yaml_path = self.profiles.yaml_path(&active.id)?;
                if !yaml_path.is_file() {
                    return Err(AppError::InvalidInput(
                        "当前启用订阅的配置文件缺失，请先刷新订阅".to_string(),
                    ));
                }
                std::fs::read_to_string(&yaml_path).map_err(AppError::Io)?
            };
            let tuned = apply_single_profile_tuning(&raw, tuning)?;
            Ok(EffectiveBuild {
                yaml: tuned,
                node_owner_map: HashMap::new(),
                node_original_names: HashMap::new(),
                effective_base_profile_id: None,
            })
        }
    }

    fn ensure_geo_assets_for_mode(&self, use_unified_rules: bool) -> AppResult<()> {
        geo_updater::ensure_consistent(&self.paths)?;
        let _ = self.paths.seed_geo_assets();
        let _ = sync_builtin_ruleset(&self.paths.concord_ruleset);
        if !use_unified_rules {
            return Ok(());
        }
        let mut missing = Vec::new();
        if !self.paths.has_valid_mmdb() {
            missing.push("Country.mmdb");
        }
        if !self.paths.has_valid_geosite() {
            missing.push("GeoSite.dat");
        }
        if !missing.is_empty() {
            return Err(AppError::Portable(format!(
                "缺少离线规则数据库（{}），无法启用统一规则。请将其放入 bin/ 目录或将订阅切为「原规则」模式。",
                missing.join("、")
            )));
        }
        Ok(())
    }

    async fn validate_candidate_locked(&self, candidate_file: &std::path::Path) -> AppResult<()> {
        let resp = self
            .call_rpc::<_, Value>(
                "config.validate",
                &ConfigValidateParams {
                    profile: ProfileRef {
                        path: candidate_file.to_string_lossy().into_owned(),
                    },
                },
            )
            .await?;

        if let Some(issues) = resp.get("issues").and_then(|v| v.as_array()) {
            let errors: Vec<String> = issues
                .iter()
                .filter(|item| {
                    item.get("severity")
                        .and_then(|s| s.as_str())
                        .is_some_and(|s| s.eq_ignore_ascii_case("error"))
                })
                .filter_map(|item| {
                    item.get("message")
                        .and_then(|m| m.as_str())
                        .map(str::to_string)
                })
                .collect();
            if !errors.is_empty() {
                return Err(AppError::InvalidInput(format!(
                    "Concord 配置校验未通过: {}",
                    errors.join("; ")
                )));
            }
        }
        Ok(())
    }

    async fn verify_unified_groups_non_empty_locked(&self) -> AppResult<()> {
        let groups_val = self
            .call_rpc::<_, Value>("proxy.groups", &serde_json::json!({}))
            .await?;
        let Some(groups) = groups_val.get("groups").and_then(|v| v.as_array()) else {
            return Err(AppError::InvalidInput(
                "内核未返回有效策略组，统一规则校验失败".to_string(),
            ));
        };
        let required_groups = [
            UNIFIED_PROXY_GROUP,
            UNIFIED_AI_GROUP,
            UNIFIED_STEAM_GROUP,
            UNIFIED_AUTO_GROUP,
        ];
        let all_non_empty = required_groups.iter().all(|req| {
            groups
                .iter()
                .find(|g| g.get("name").and_then(|n| n.as_str()) == Some(*req))
                .and_then(|g| g.get("all"))
                .and_then(|a| a.as_array())
                .is_some_and(|a| !a.is_empty())
        });
        if !all_non_empty {
            return Err(AppError::InvalidInput(
                "内核未接纳任何可用代理节点（节点可能均不受支持），已拒绝应用统一规则".to_string(),
            ));
        }

        // Verify Concord's built-in GLOBAL group points to PROXY so Global mode
        // strictly follows the user's PROXY selection (including AUTO).
        let global_now = groups
            .iter()
            .find(|g| g.get("name").and_then(|n| n.as_str()) == Some("GLOBAL"))
            .and_then(|g| g.get("now"))
            .and_then(|n| n.as_str());
        if global_now != Some(UNIFIED_PROXY_GROUP) {
            self.ensure_global_points_to_proxy_locked().await?;
        }
        Ok(())
    }

    async fn ensure_global_points_to_proxy_locked(&self) -> AppResult<()> {
        self.call_rpc::<_, Value>(
            "proxy.select",
            &ProxySelectParams {
                group: "GLOBAL".to_string(),
                proxy: UNIFIED_PROXY_GROUP.to_string(),
            },
        )
        .await?;
        let groups_val = self
            .call_rpc::<_, Value>("proxy.groups", &serde_json::json!({}))
            .await?;
        let global_now = groups_val
            .get("groups")
            .and_then(|v| v.as_array())
            .and_then(|arr| {
                arr.iter()
                    .find(|g| g.get("name").and_then(|n| n.as_str()) == Some("GLOBAL"))
            })
            .and_then(|g| g.get("now"))
            .and_then(|n| n.as_str());
        if global_now != Some(UNIFIED_PROXY_GROUP) {
            return Err(AppError::Internal(format!(
                "同步 GLOBAL 组指向 PROXY 失败（当前为 {}）",
                global_now.unwrap_or("未知")
            )));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn apply_candidate_tx_locked(
        &self,
        candidate_yaml: &str,
        use_unified_rules: bool,
        was_running: bool,
        current_port: Option<u16>,
        current_mode: TunnelMode,
        candidate_selection: &BTreeMap<String, String>,
        rollback_selection: &BTreeMap<String, String>,
    ) -> AppResult<usize> {
        let staging_file = self.paths.candidate_effective_file.clone();
        write_bytes_atomic(&staging_file, candidate_yaml.as_bytes())?;
        self.ensure_sidecar_locked().await?;

        // Pure pre-validation: if this fails, the running config is untouched.
        if let Err(err) = self.validate_candidate_locked(&staging_file).await {
            let _ = std::fs::remove_file(&staging_file);
            return Err(err);
        }

        let apply_res = async {
            let w = self
                .apply_whole_and_verify_no_fallback(
                    &staging_file,
                    candidate_selection,
                    use_unified_rules,
                )
                .await?;
            if use_unified_rules {
                self.verify_unified_groups_non_empty_locked().await?;
            }
            if was_running {
                let port = current_port.ok_or_else(|| {
                    AppError::Internal("运行态缺少有效 Mixed Port，无法完成热切换".to_string())
                })?;
                self.reapply_controlled_patch_and_verify(port, current_mode)
                    .await?;
            }
            Ok::<usize, AppError>(w)
        }
        .await;

        let _ = std::fs::remove_file(&staging_file);

        match apply_res {
            Ok(w) => Ok(w),
            Err(err) => {
                self.rollback_to_active_snapshot_locked(
                    was_running,
                    current_port,
                    current_mode,
                    rollback_selection,
                    &err,
                )
                .await;
                Err(err)
            }
        }
    }

    async fn commit_profiles_and_active_yaml<F>(
        &self,
        applied_yaml: Option<&str>,
        was_running: bool,
        current_port: Option<u16>,
        current_mode: TunnelMode,
        rollback_selection: &BTreeMap<String, String>,
        mutate: F,
    ) -> AppResult<ProfilesIndex>
    where
        F: FnOnce(&mut ProfilesIndex),
    {
        // P1-R02: Commit `profiles.json` BEFORE overwriting `staging/active.yaml` so
        // `active.yaml` on disk remains the untouched, trusted rollback snapshot if
        // `profiles.json` fails to persist (or if atomic write of `active.yaml` fails).
        let prev_index = self.profiles.snapshot();
        let committed_index = match self.profiles.update(mutate) {
            Ok(idx) => idx,
            Err(persist_err) => {
                if applied_yaml.is_some() {
                    self.rollback_to_active_snapshot_locked(
                        was_running,
                        current_port,
                        current_mode,
                        rollback_selection,
                        &persist_err,
                    )
                    .await;
                }
                return Err(persist_err);
            }
        };

        if let Some(yaml) = applied_yaml {
            if let Err(io_err) =
                write_bytes_atomic(&self.paths.active_effective_file, yaml.as_bytes())
            {
                // Atomic write failed before rename, so `active.yaml` is still untouched.
                let _ = self.profiles.update(|idx| *idx = prev_index);
                self.rollback_to_active_snapshot_locked(
                    was_running,
                    current_port,
                    current_mode,
                    rollback_selection,
                    &io_err,
                )
                .await;
                return Err(io_err);
            }
        }

        Ok(committed_index)
    }

    async fn rollback_to_active_snapshot_locked(
        &self,
        was_running: bool,
        current_port: Option<u16>,
        current_mode: TunnelMode,
        rollback_selection: &BTreeMap<String, String>,
        cause: &AppError,
    ) {
        let active_snap = &self.paths.active_effective_file;
        let rollback_pool_mode = self.profiles.snapshot().pool_mode;
        let rollback_ok = if active_snap.is_file() {
            let rb = async {
                self.apply_whole_and_verify_no_fallback(
                    active_snap,
                    rollback_selection,
                    rollback_pool_mode,
                )
                .await?;
                if was_running {
                    if let Some(port) = current_port {
                        self.reapply_controlled_patch_and_verify(port, current_mode)
                            .await?;
                    }
                }
                Ok::<(), AppError>(())
            }
            .await;
            rb.is_ok()
        } else {
            false
        };

        if !rollback_ok {
            if was_running {
                tracing::error!(
                    %cause,
                    "rollback to staging/active.yaml failed while running; releasing proxy"
                );
                self.fail_session_locked(&format!("配置切换失败且回滚失败: {cause}"))
                    .await;
            } else {
                tracing::warn!(
                    %cause,
                    "rollback to staging/active.yaml failed in standby; dropping sidecar"
                );
                {
                    let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.preview_loaded_revision = None;
                    guard.snapshot.route_generation =
                        guard.snapshot.route_generation.saturating_add(1);
                }
                self.drop_sidecar_locked().await;
            }
        }
    }

    async fn reapply_controlled_patch_and_verify(
        &self,
        port: u16,
        mode: TunnelMode,
    ) -> AppResult<()> {
        let sidecar_pid = self
            .sidecar
            .lock()
            .await
            .as_ref()
            .map(|s| s.pid)
            .ok_or_else(|| AppError::Internal("Concord Sidecar 未运行".to_string()))?;

        self.call_rpc::<_, Value>(
            "config.patch",
            &ConfigPatchParams {
                mixed_port: Some(port),
                allow_lan: Some(false),
                mode: Some(mode),
                log_level: Some("warning".to_string()),
            },
        )
        .await?;

        if !self.verify_mixed_port_ready(port, sidecar_pid).await? {
            return Err(AppError::Conflict(format!(
                "切换配置后 Mixed Port {port} 监听归属校验失败"
            )));
        }
        Ok(())
    }

    async fn verify_mixed_port_ready(&self, port: u16, sidecar_pid: u32) -> AppResult<bool> {
        let client = self
            .sidecar
            .lock()
            .await
            .as_ref()
            .map(|s| s.client.clone())
            .ok_or_else(|| AppError::Internal("Concord Sidecar 未运行".to_string()))?;

        let mut sub = tokio::time::timeout(
            RPC_TIMEOUT,
            client.subscribe("engine.state", &serde_json::json!({})),
        )
        .await
        .map_err(|_| AppError::Internal("订阅 engine.state 超时".to_string()))?
        .map_err(|err| AppError::Internal(format!("订阅 engine.state 失败: {err}")))?;

        let mut status: Option<EngineStatus> = sub
            .snapshot
            .as_ref()
            .and_then(|v| serde_json::from_value(v.clone()).ok());

        if status.as_ref().is_none_or(|s| s.state != "running") {
            let deadline = tokio::time::Instant::now() + ENGINE_READY_TIMEOUT;
            while tokio::time::Instant::now() < deadline {
                let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(remaining, sub.next_batch()).await {
                    Ok(Some(batch)) => {
                        let _ =
                            tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.grant_credit(1)).await;
                        for item in batch.data {
                            if let Ok(parsed) = serde_json::from_value::<EngineStatus>(item) {
                                status = Some(parsed);
                            }
                        }
                        if status.as_ref().is_some_and(|s| s.state == "running") {
                            break;
                        }
                    }
                    _ => break,
                }
            }
        }
        let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;

        let Some(status) = status else {
            return Ok(false);
        };
        if status.state != "running" {
            return Ok(false);
        }
        let has_mixed_fault = status.faults.iter().any(|f| f.service == "mixed");
        if has_mixed_fault {
            return Ok(false);
        }

        verify_loopback_port_owner(port, sidecar_pid)
    }

    async fn ensure_sidecar_locked(&self) -> AppResult<()> {
        if self.is_sidecar_dead_locked().await
            && self.snapshot().sidecar_state == SidecarState::Ready
        {
            let epoch = self.snapshot().session_epoch;
            self.handle_exit_locked(epoch).await;
            return Err(AppError::Conflict(
                self.snapshot().last_error.unwrap_or_default(),
            ));
        }
        if self.sidecar.lock().await.is_some() {
            return Ok(());
        }

        self.ensure_not_shutting_down()?;
        geo_updater::ensure_consistent(&self.paths)?;
        self.update_snapshot(|s| {
            s.sidecar_state = SidecarState::Booting;
        });

        let spawned = ConcordSidecar::spawn(
            &self.paths.concord_bin,
            self.expected_core_sha256.as_deref(),
        )
        .await;

        let sidecar = match spawned {
            Ok(s) => s,
            Err(err) => {
                self.update_snapshot(|s| {
                    s.sidecar_state = SidecarState::Down;
                    s.last_error = Some(err.to_string());
                });
                return Err(err);
            }
        };

        if self.is_shutting_down() {
            sidecar.terminate();
            self.update_snapshot(|s| s.sidecar_state = SidecarState::Down);
            return Err(AppError::Conflict(
                "应用正在退出，已终止新建内核".to_string(),
            ));
        }

        let hello_res = tokio::time::timeout(
            RPC_TIMEOUT,
            sidecar.client.call::<_, Value>(
                "core.hello",
                &HelloParams {
                    protocol: ProtocolRange {
                        min: CONCORD_PROTOCOL_VERSION,
                        max: CONCORD_PROTOCOL_VERSION,
                    },
                    client: ClientInfo {
                        name: "Tide07".to_string(),
                        version: env!("CARGO_PKG_VERSION").to_string(),
                    },
                    capabilities: vec![],
                },
            ),
        )
        .await;
        if hello_res.is_err() || hello_res.unwrap().is_err() {
            sidecar.terminate();
            self.update_snapshot(|s| s.sidecar_state = SidecarState::Down);
            return Err(AppError::Internal(
                "Concord core.hello 初始化失败".to_string(),
            ));
        }

        let init_res = tokio::time::timeout(
            RPC_TIMEOUT,
            sidecar.client.call::<_, Value>(
                "core.init",
                &CoreInitParams {
                    home: self.paths.concord_home.to_string_lossy().into_owned(),
                    sdk_int: None,
                },
            ),
        )
        .await;
        if init_res.is_err() || init_res.unwrap().is_err() {
            sidecar.terminate();
            self.update_snapshot(|s| s.sidecar_state = SidecarState::Down);
            return Err(AppError::Internal(
                "Concord core.init 初始化失败".to_string(),
            ));
        }

        if self.is_shutting_down() {
            sidecar.terminate();
            self.update_snapshot(|s| s.sidecar_state = SidecarState::Down);
            return Err(AppError::Conflict(
                "应用正在退出，已放弃发布内核".to_string(),
            ));
        }

        let closed = sidecar.client.close_signal();
        *self.sidecar.lock().await = Some(sidecar);
        self.update_snapshot(|s| {
            s.sidecar_state = SidecarState::Ready;
            s.session_epoch += 1;
        });
        self.watch_exit(self.snapshot().session_epoch, closed);
        Ok(())
    }

    fn watch_exit(&self, epoch: u64, closed: CancellationToken) {
        let controller = self.weak.clone();
        tokio::spawn(async move {
            closed.cancelled().await;
            if let Some(controller) = controller.upgrade() {
                let _guard = controller.op_lock.lock().await;
                controller.handle_exit_locked(epoch).await;
            }
        });
    }

    async fn handle_exit_locked(&self, epoch: u64) {
        let snap = self.snapshot();
        if self.is_shutting_down()
            || snap.session_epoch != epoch
            || snap.sidecar_state != SidecarState::Ready
        {
            return;
        }
        self.fail_session_locked("Concord 内核异常退出").await;
    }

    async fn fail_session_locked(&self, cause: &str) {
        self.stop_traffic_watch();
        self.stop_log_watch();
        self.stop_connection_watch();
        self.cancel_delay_test();
        let restore =
            proxy_unconfirmed(&self.snapshot()).then(|| self.release_proxy_locked_best_effort());
        self.drop_sidecar_locked().await;
        self.update_snapshot(|s| {
            s.desired_running = false;
            s.engine_state = EngineRunState::Error;
            s.mixed_port = None;
            s.route_generation = s.route_generation.saturating_add(1);
            if let Some(result) = restore {
                apply_proxy_restore(s, &result, Some(cause.to_owned()));
            } else {
                s.last_error = Some(cause.to_owned());
            }
        });
        if let Some(app) = self.events.get() {
            crate::commands::emit_and_sync_state(app, &self.snapshot());
        }
    }

    async fn is_sidecar_dead_locked(&self) -> bool {
        let guard = self.sidecar.lock().await;
        match guard.as_ref() {
            None => true,
            Some(s) => s.client.is_closed(),
        }
    }

    async fn drop_sidecar_locked(&self) {
        if let Some(sidecar) = self.sidecar.lock().await.take() {
            sidecar.terminate();
        }
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.preview_loaded_revision = None;
        guard.snapshot.sidecar_state = SidecarState::Down;
    }

    fn release_proxy_locked_best_effort(&self) -> AppResult<RestoreOutcome> {
        let _proxy_guard = self.proxy_lock.lock().unwrap_or_else(|e| e.into_inner());
        let result = restore_system_proxy(&self.paths.proxy_backup_file);
        if let Err(err) = &result {
            tracing::error!(%err, "best-effort system proxy restore failed");
        }
        result
    }

    async fn apply_whole_and_verify_no_fallback(
        &self,
        yaml_path: &std::path::Path,
        selection: &BTreeMap<String, String>,
        pool_mode: bool,
    ) -> AppResult<usize> {
        let mut effective_selection = selection.clone();
        if pool_mode {
            // Derived binding only: never persisted to `profiles.json`.
            effective_selection.insert("GLOBAL".to_string(), UNIFIED_PROXY_GROUP.to_string());
        }
        self.call_rpc::<_, Value>(
            "config.apply",
            &ConfigApplyParams {
                source: ApplySource::Whole {
                    path: yaml_path.to_string_lossy().into_owned(),
                    selection: effective_selection,
                },
            },
        )
        .await?;

        if self.is_fell_back().await? {
            return Err(AppError::InvalidInput(
                "Concord 拒绝了该订阅配置并退回空配置，已拦截".to_string(),
            ));
        }

        let warnings = self
            .call_rpc::<_, Value>("core.lastWarnings", &serde_json::json!({}))
            .await
            .ok()
            .and_then(|v| v.as_array().map(|a| a.len()))
            .unwrap_or(0);
        Ok(warnings)
    }

    async fn is_fell_back(&self) -> AppResult<bool> {
        let general = self
            .call_rpc::<_, Value>("config.general", &serde_json::json!({}))
            .await?;
        match general.get("fellBack") {
            Some(Value::Bool(b)) => Ok(*b),
            None => Ok(false),
            Some(other) => Err(AppError::Internal(format!(
                "config.general 返回了异常类型的 fellBack 字段: {other}"
            ))),
        }
    }

    async fn call_rpc<P: Serialize, R: serde::de::DeserializeOwned>(
        &self,
        method: &str,
        params: &P,
    ) -> AppResult<R> {
        let client = self
            .sidecar
            .lock()
            .await
            .as_ref()
            .map(|s| s.client.clone())
            .ok_or_else(|| AppError::Internal("Concord Sidecar 尚未启动".to_string()))?;

        let result = tokio::time::timeout(RPC_TIMEOUT, client.call(method, params))
            .await
            .map_err(|_| AppError::Internal(format!("Concord RPC `{method}` 调用超时")))?;

        match result {
            Ok(val) => Ok(val),
            Err(err) => Err(AppError::Internal(format!(
                "Concord RPC `{method}` 失败: {err}"
            ))),
        }
    }

    fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    fn ensure_not_shutting_down(&self) -> AppResult<()> {
        if self.is_shutting_down() {
            return Err(AppError::Conflict("应用正在退出，拒绝新操作".to_string()));
        }
        Ok(())
    }

    fn replace_active_cancel(&self) -> CancellationToken {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.active_cancel.take() {
            prev.cancel();
        }
        let next = CancellationToken::new();
        guard.active_cancel = Some(next.clone());
        next
    }

    fn replace_import_cancel(&self) -> CancellationToken {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.import_cancel.take() {
            prev.cancel();
        }
        let next = CancellationToken::new();
        guard.import_cancel = Some(next.clone());
        next
    }

    fn begin_refresh_attempt(
        &self,
        profile_id: &str,
        silent: bool,
    ) -> Option<(u64, CancellationToken)> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if silent {
            if let Some((_, existing)) = guard.refresh_cancels.get(profile_id) {
                if !existing.is_cancelled() {
                    return None;
                }
            }
        } else if let Some((_, prev)) = guard.refresh_cancels.remove(profile_id) {
            prev.cancel();
        }
        let gen_entry = guard
            .refresh_generations
            .entry(profile_id.to_string())
            .or_insert(0);
        *gen_entry = gen_entry.saturating_add(1);
        let gen = *gen_entry;
        let next = CancellationToken::new();
        guard
            .refresh_cancels
            .insert(profile_id.to_string(), (gen, next.clone()));
        Some((gen, next))
    }

    fn clear_refresh_cancel(&self, profile_id: &str, gen: u64) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let matches = guard
            .refresh_cancels
            .get(profile_id)
            .is_some_and(|(stored_gen, _)| *stored_gen == gen);
        if matches {
            guard.refresh_cancels.remove(profile_id);
        }
    }

    fn cancel_in_flight(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.active_cancel.take() {
            prev.cancel();
        }
        if let Some(prev) = guard.import_cancel.take() {
            prev.cancel();
        }
        for (_, (_, tok)) in guard.refresh_cancels.drain() {
            tok.cancel();
        }
    }

    fn update_snapshot(&self, f: impl FnOnce(&mut ControllerSnapshot)) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut guard.snapshot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geo_patch_failure_and_rollback_preserve_active_snapshot() {
        use geo_updater::Reload;
        let (_tmp, c) = fixture();
        let active = &c.paths.active_effective_file;
        let candidate = &c.paths.candidate_effective_file;
        write_bytes_atomic(active, b"baseline").unwrap();
        write_bytes_atomic(candidate, b"new").unwrap();
        let before = c.snapshot();
        let build = || EffectiveBuild {
            yaml: "new".into(),
            node_owner_map: HashMap::from([("node".into(), "owner".into())]),
            node_original_names: HashMap::from([("node".into(), "original".into())]),
            effective_base_profile_id: None,
        };
        assert!(c
            .finish_geo_reload(
                Some(build()),
                true,
                Reload::Update,
                Err(AppError::Conflict("patch failed".into()))
            )
            .is_err());
        c.finish_geo_reload(None, true, Reload::Rollback, Ok(()))
            .unwrap();
        assert_eq!(std::fs::read(active).unwrap(), b"baseline");
        assert!(!candidate.exists());
        {
            let state = c.state.lock().unwrap();
            assert!(state.node_owner_map.is_empty());
            assert!(state.node_original_names.is_empty());
            assert_eq!(state.snapshot.config_revision, before.config_revision);
            assert_eq!(state.snapshot.route_generation, before.route_generation);
        }
        c.finish_geo_reload(Some(build()), true, Reload::Update, Ok(()))
            .unwrap();
        assert_eq!(std::fs::read(active).unwrap(), b"new");
        let state = c.state.lock().unwrap();
        assert_eq!(state.node_owner_map["node"], "owner");
        assert_eq!(state.node_original_names["node"], "original");
        assert_eq!(state.snapshot.config_revision, before.config_revision + 1);
        assert_eq!(state.snapshot.route_generation, before.route_generation + 1);
    }

    #[test]
    fn concurrent_silent_start_writes_match_disk() {
        let (_tmp, c) = fixture();
        let barrier = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for i in 0..8 {
                let enabled = i % 2 == 0;
                let c = &c;
                let barrier = &barrier;
                scope.spawn(move || {
                    barrier.wait();
                    assert_eq!(
                        c.set_silent_start_enabled(enabled).unwrap().silent_start,
                        enabled
                    );
                });
            }
        });
        let disk = ConfigStore::load_from_dir(c.paths.data_dir.clone()).get();
        assert_eq!(disk.silent_start, c.snapshot().silent_start);
        assert_eq!(disk.silent_start, c.config.get().silent_start);
    }

    fn fixture() -> (tempfile::TempDir, Arc<TideController>) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Arc::new(PortablePaths::from_root(tmp.path()));
        paths.ensure_writable_dirs().unwrap();
        let config = Arc::new(ConfigStore::load_from_dir(paths.data_dir.clone()));
        let profiles = Arc::new(ProfileStore::load(
            paths.profiles_index_file.clone(),
            paths.profiles_dir.clone(),
        ));
        (tmp, TideController::new(paths, config, profiles, None))
    }

    #[tokio::test]
    async fn disabling_last_pool_profile_preserves_missing_backup_and_blocks_reconnect() {
        let (_tmp, c) = fixture();
        let id = "p-1".to_owned();
        std::fs::write(c.profiles.yaml_path(&id).unwrap(), "proxies: []\n").unwrap();
        c.profiles
            .update(|idx| {
                idx.pool_mode = true;
                idx.active_id = Some(id.clone());
                idx.profiles.push(ProfileRecord {
                    id: id.clone(),
                    name: "Alpha".into(),
                    url: None,
                    host: None,
                    updated_at: None,
                    warning_count: 0,
                    user_info: None,
                    last_refresh_error: None,
                    enabled_in_pool: true,
                });
            })
            .unwrap();
        c.update_snapshot(|s| {
            s.engine_state = EngineRunState::Running;
            s.proxy_state = ProxyOwnershipState::Owned;
        });
        let snap = c.set_profile_pool_enabled(id.clone(), false).await.unwrap();
        assert_eq!(snap.engine_state, EngineRunState::Stopped);
        assert_eq!(snap.proxy_state, ProxyOwnershipState::Owned);
        assert!(snap.last_error.as_deref().unwrap().contains("缺少本机"));
        assert!(!c.profiles.snapshot().find(&id).unwrap().enabled_in_pool);
        c.set_profile_pool_enabled(id, true).await.unwrap();
        assert!(
            matches!(c.connect().await, Err(AppError::Conflict(msg)) if msg.contains("阻止重连"))
        );
        assert_eq!(c.snapshot().last_error, snap.last_error);
        assert!(!c.paths.proxy_backup_file.exists());
        c.shutdown_cleanup_blocking();
        assert_eq!(c.snapshot().proxy_state, ProxyOwnershipState::Owned);
        assert_eq!(c.snapshot().last_error, snap.last_error);
    }

    #[tokio::test]
    async fn rollback_preserves_applying_and_both_errors() {
        let (_tmp, c) = fixture();
        let restore = c.release_proxy_locked_best_effort();
        c.update_snapshot(|s| {
            s.engine_state = EngineRunState::Error;
            s.proxy_state = ProxyOwnershipState::Applying;
            apply_proxy_restore(s, &restore, Some("连接失败".into()));
        });
        let error = c.snapshot().last_error.unwrap();
        assert!(error.contains("连接失败") && error.contains("缺少本机"));
        assert!(
            matches!(c.connect().await, Err(AppError::Conflict(msg)) if msg.contains("阻止重连"))
        );
    }

    #[tokio::test]
    async fn disconnect_preserves_unconfirmed_ownership() {
        let (_tmp, c) = fixture();
        assert_eq!(
            c.disconnect().await.unwrap().proxy_state,
            ProxyOwnershipState::Released
        );
        c.update_snapshot(|s| s.proxy_state = ProxyOwnershipState::Owned);
        let mut snap = c.disconnect().await.unwrap();
        assert_eq!(snap.engine_state, EngineRunState::Stopped);
        assert_eq!(snap.proxy_state, ProxyOwnershipState::Owned);
        assert!(snap.last_error.as_deref().unwrap().contains("缺少本机"));
        apply_disconnect_restore(&mut snap, RestoreOutcome::ForeignRecordSkipped);
        assert_eq!(snap.proxy_state, ProxyOwnershipState::Owned);
        assert!(snap
            .last_error
            .as_deref()
            .unwrap()
            .contains("其他用户或设备"));
        apply_disconnect_restore(&mut snap, RestoreOutcome::OwnershipLost);
        assert_eq!(snap.proxy_state, ProxyOwnershipState::OwnershipLost);
        apply_disconnect_restore(&mut snap, RestoreOutcome::Restored);
        assert_eq!(snap.proxy_state, ProxyOwnershipState::Released);
        assert!(snap.last_error.is_none());
    }

    #[test]
    fn connections_payload_includes_baseline_flag() {
        for reset in [true, false] {
            let event = ConnectionsSnapshotEvent {
                watch_gen: 7,
                total_count: 0,
                truncated: false,
                disconnected: false,
                baseline_reset: reset,
                connections: vec![],
            };
            assert_eq!(
                serde_json::to_value(event).unwrap(),
                serde_json::json!({
                    "watchGen":7,"totalCount":0,"truncated":false,"disconnected":false,
                    "baselineReset":reset,"connections":[]
                })
            );
        }
    }

    #[test]
    fn shutdown_cancels_all_streams() {
        let (_tmp, c) = fixture();
        let tokens = [
            CancellationToken::new(),
            CancellationToken::new(),
            CancellationToken::new(),
        ];
        {
            let mut state = c.state.lock().unwrap();
            state.connection_cancel = Some(tokens[0].clone());
            state.traffic_cancel = Some(tokens[1].clone());
            state.log_cancel = Some(tokens[2].clone());
        }
        c.shutdown_cleanup_blocking();
        assert!(tokens.iter().all(CancellationToken::is_cancelled));
    }

    #[tokio::test]
    async fn stopping_log_watch_cancels_pending_open_without_waiting_for_rpc_timeout() {
        use crate::domain::ipc::frame::read_frame;
        let (host, mut peer) = tokio::io::duplex(4096);
        let client = crate::domain::ipc::client::ConcordRpcClient::spawn(host);
        let cancel = CancellationToken::new();
        let task = tokio::spawn(TideController::run_file_log_watch(
            client,
            cancel.clone(),
            1,
        ));
        tokio::time::timeout(Duration::from_secs(2), async {
            let request: Value =
                serde_json::from_slice(&read_frame(&mut peer, 4096).await.unwrap().unwrap())
                    .unwrap();
            cancel.cancel();
            task.await.unwrap();
            let notification: Value =
                serde_json::from_slice(&read_frame(&mut peer, 4096).await.unwrap().unwrap())
                    .unwrap();
            assert_eq!(notification["method"], "$/cancel");
            assert_eq!(notification["params"]["id"], request["id"]);
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn log_resync_reopens_stream_and_cancellation_stops_it() {
        use crate::domain::ipc::frame::{read_frame, write_frame};
        let (host, mut peer) = tokio::io::duplex(4096);
        let client = crate::domain::ipc::client::ConcordRpcClient::spawn(host);
        let cancel = CancellationToken::new();
        let task = tokio::spawn(TideController::run_file_log_watch(
            client,
            cancel.clone(),
            1,
        ));
        tokio::time::timeout(Duration::from_secs(4), async {
            for id in 1..=2 {
                let frame = read_frame(&mut peer, 4096).await.unwrap().unwrap();
                let request: Value = serde_json::from_slice(&frame).unwrap();
                assert_eq!(request["method"], "log.watch");
                let reply = serde_json::json!({"id":request["id"],"result":{"sub":id}});
                write_frame(&mut peer, reply.to_string().as_bytes(), 4096)
                    .await
                    .unwrap();
                if id == 1 {
                    write_frame(
                        &mut peer,
                        br#"{"method":"$/event","params":{"sub":1,"seq":1,"resync":true}}"#,
                        4096,
                    )
                    .await
                    .unwrap();
                } else {
                    cancel.cancel();
                }
                let frame = read_frame(&mut peer, 4096).await.unwrap().unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&frame).unwrap()["method"],
                    "$/cancel"
                );
            }
            task.await.unwrap();
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    async fn exit_obeys_epoch_and_lock_and_preserves_failed_recovery() {
        let (_tmp, c) = fixture();
        std::fs::write(&c.paths.proxy_backup_file, b"invalid").unwrap();
        c.update_snapshot(|s| {
            s.session_epoch = 2;
            s.sidecar_state = SidecarState::Ready;
            s.engine_state = EngineRunState::Running;
            s.mixed_port = Some(7890);
            s.proxy_state = ProxyOwnershipState::Owned;
        });
        let lock = c.op_lock.lock().await;
        c.handle_exit_locked(1).await;
        assert_eq!(c.snapshot().engine_state, EngineRunState::Running);
        let closed = CancellationToken::new();
        c.watch_exit(2, closed.clone());
        closed.cancel();
        tokio::task::yield_now().await;
        assert_eq!(c.snapshot().engine_state, EngineRunState::Running);
        drop(lock);
        tokio::time::timeout(Duration::from_secs(2), async {
            while c.snapshot().engine_state != EngineRunState::Error {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let snap = c.snapshot();
        assert_eq!(snap.sidecar_state, SidecarState::Down);
        assert_eq!(snap.proxy_state, ProxyOwnershipState::Owned);
        assert_eq!(snap.mixed_port, None);
        assert!(snap.last_error.unwrap().contains("恢复系统代理失败"));
        assert!(c.paths.proxy_backup_file.exists());
    }

    #[tokio::test]
    async fn replacing_delay_run_and_changing_configuration_cancel_old_tokens() {
        let (_tmp, c) = fixture();
        let (_, first) = c.begin_delay_test(Some(9));
        let (id, second) = c.begin_delay_test(Some(10));
        assert!(first.is_cancelled());
        assert_eq!(id, 10);
        assert!(!second.is_cancelled());
        c.set_pool_mode(false).await.unwrap();
        assert!(second.is_cancelled());
        c.profiles
            .update(|idx| {
                idx.profiles.push(
                    serde_json::from_value(serde_json::json!({"id":"p","name":"Alpha"})).unwrap(),
                );
                idx.favorite_nodes = vec![
                    "[Alpha] JP 01".into(),
                    "[Other] US 01".into(),
                    "Tokyo".into(),
                ];
            })
            .unwrap();
        std::fs::write(
            c.profiles.yaml_path("p").unwrap(),
            "proxies: [{name: Tokyo}]",
        )
        .unwrap();
        let (_, third) = c.begin_delay_test(None);
        c.switch_profile("p".into()).await.unwrap();
        assert!(third.is_cancelled());
        let renamed = c.rename_profile("p".into(), "Beta".into()).await.unwrap();
        assert_eq!(
            renamed.favorite_nodes,
            ["[Beta] JP 01", "[Other] US 01", "Tokyo"]
        );
        c.delete_profile("p".into()).await.unwrap();
        assert_eq!(c.profiles.snapshot().favorite_nodes, ["[Other] US 01"]);
    }

    #[test]
    fn truncated_connection_totals_include_visible_and_hidden_closes() {
        let mut map = HashMap::from([("1".into(), Value::Null), ("2".into(), Value::Null)]);
        let mut total = 3;
        close_connection(&mut map, &mut total, "1");
        assert_eq!(total, 2);
        close_connection(&mut map, &mut total, "3");
        assert_eq!(total, 1);
        close_connection(&mut map, &mut total, "3");
        assert_eq!(total, map.len());
    }

    #[tokio::test]
    async fn shutdown_blocks_subsequent_connect_and_import() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Arc::new(PortablePaths::from_root(tmp.path()));
        paths.ensure_writable_dirs().unwrap();
        let config = Arc::new(ConfigStore::load_from_dir(paths.data_dir.clone()));
        let profiles = Arc::new(ProfileStore::load(
            paths.profiles_index_file.clone(),
            paths.profiles_dir.clone(),
        ));
        let controller = TideController::new(paths, config, profiles, None);

        controller.shutdown_cleanup_blocking();
        assert!(controller.connect().await.is_err());
        assert!(controller
            .import_subscription("https://example.com/sub.yaml".to_string())
            .await
            .is_err());
    }

    #[test]
    fn restores_persisted_profile_and_mode_without_exposing_token() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = Arc::new(PortablePaths::from_root(tmp.path()));
        paths.ensure_writable_dirs().unwrap();
        let config = Arc::new(ConfigStore::load_from_dir(paths.data_dir.clone()));
        config
            .update(|cfg| {
                cfg.proxy_mode = Some("global".to_string());
            })
            .unwrap();
        let profiles = Arc::new(ProfileStore::load(
            paths.profiles_index_file.clone(),
            paths.profiles_dir.clone(),
        ));
        let yaml_path = profiles.yaml_path("p-1").unwrap();
        std::fs::write(&yaml_path, "proxies: []\n").unwrap();
        profiles
            .update(|idx| {
                idx.active_id = Some("p-1".to_string());
                idx.pool_base_profile_id = Some("p-1".to_string());
                idx.profiles.push(ProfileRecord {
                    id: "p-1".to_string(),
                    name: "Alpha".to_string(),
                    url: Some("https://api.example.com:8443/sub?token=super-secret".to_string()),
                    host: Some("api.example.com:8443".to_string()),
                    updated_at: Some(1_760_000_000_000),
                    warning_count: 0,
                    user_info: None,
                    last_refresh_error: None,
                    enabled_in_pool: true,
                });
            })
            .unwrap();

        let controller = TideController::new(paths, config, profiles, None);
        let snap = controller.snapshot();
        assert_eq!(
            snap.subscription_host.as_deref(),
            Some("api.example.com:8443")
        );
        assert!(snap.has_subscription_url);
        assert_eq!(snap.subscription_updated_at, Some(1_760_000_000_000));
        assert_eq!(snap.mode, TunnelMode::Global);
        assert_eq!(snap.profiles.len(), 1);
    }

    #[tokio::test]
    #[ignore = "requires local target/debug/bin/concord.exe"]
    async fn probe_concord_global_group_contract() {
        let manifest_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let debug_dir = manifest_dir
            .parent()
            .map(|root| root.join("target").join("debug"))
            .filter(|dir| dir.join("bin").join("concord.exe").is_file())
            .unwrap_or_else(|| manifest_dir.join("target").join("debug"));
        let bin_src = debug_dir.join("bin").join("concord.exe");
        assert!(bin_src.is_file(), "missing {}", bin_src.display());

        let tmp = tempfile::tempdir().unwrap();
        let bin_dir = tmp.path().join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        std::fs::copy(&bin_src, bin_dir.join("concord.exe")).unwrap();
        let mmdb_src = debug_dir
            .join("data")
            .join("concord-home")
            .join("Country.mmdb");
        if mmdb_src.is_file() {
            let _ = std::fs::copy(&mmdb_src, bin_dir.join("Country.mmdb"));
        }
        let geosite_src = debug_dir.join("bin").join("GeoSite.dat");
        if geosite_src.is_file() {
            let _ = std::fs::copy(&geosite_src, bin_dir.join("GeoSite.dat"));
        }

        let paths = Arc::new(PortablePaths::from_root(tmp.path()));
        paths.ensure_writable_dirs().unwrap();
        let _ = paths.seed_geo_assets();
        let config = Arc::new(ConfigStore::load_from_dir(paths.data_dir.clone()));
        let profiles = Arc::new(ProfileStore::load(
            paths.profiles_index_file.clone(),
            paths.profiles_dir.clone(),
        ));
        let controller = TideController::new(paths.clone(), config, profiles, None);

        let sample_sub = r#"
dns:
  enable: true
  enhanced-mode: fake-ip
  fake-ip-range: 198.18.0.1/16
  nameserver:
    - 223.5.5.5
proxies:
  - name: "🇭🇰 HK 01"
    type: ss
    server: 127.0.0.1
    port: 10001
    cipher: aes-128-gcm
    password: pass
  - name: "🇯🇵 JP 01"
    type: ss
    server: 127.0.0.1
    port: 10002
    cipher: aes-128-gcm
    password: pass
"#;
        let composed = compose_pool_yaml(
            &[PoolSource {
                id: "p-probe".to_string(),
                name: "Probe".to_string(),
                admitted_yaml: sample_sub.to_string(),
            }],
            Some("p-probe"),
            RulesetPreset::BuiltinV1,
        )
        .unwrap();
        let yaml_path = paths.staging_dir.join("probe.yaml");
        std::fs::write(&yaml_path, &composed.yaml).unwrap();

        // Copy real GeoSite.dat / Country.mmdb if present so Concord validates all GEOSITE/GEOIP rules.
        let debug_bin = debug_dir.join("bin");
        let debug_home = debug_dir.join("data/concord-home");
        for (file, dst) in [
            ("GeoSite.dat", &paths.concord_geosite),
            ("Country.mmdb", &paths.concord_mmdb),
        ] {
            let src = if debug_bin.join(file).is_file() {
                debug_bin.join(file)
            } else {
                debug_home.join(file)
            };
            if src.is_file() {
                let _ = std::fs::copy(&src, dst);
            }
        }

        controller.ensure_sidecar_locked().await.unwrap();
        controller
            .validate_candidate_locked(&yaml_path)
            .await
            .unwrap();
        let mut sel = BTreeMap::new();
        sel.insert("PROXY".to_string(), "[Probe] HK 01".to_string());
        sel.insert("AI".to_string(), "[Probe] JP 01".to_string());
        sel.insert("GLOBAL".to_string(), "PROXY".to_string());
        controller
            .apply_whole_and_verify_no_fallback(&yaml_path, &sel, true)
            .await
            .unwrap();
        controller
            .verify_unified_groups_non_empty_locked()
            .await
            .unwrap();

        let groups_before: Value = controller
            .call_rpc("proxy.groups", &serde_json::json!({}))
            .await
            .unwrap();
        eprintln!(
            "=== GROUPS AFTER APPLY (with GLOBAL->PROXY) ===\n{}",
            groups_before
        );

        let patch_res: Value = controller
            .call_rpc(
                "config.patch",
                &ConfigPatchParams {
                    mode: Some(TunnelMode::Global),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        eprintln!("=== PATCH GLOBAL ===\n{}", patch_res);

        let select_global = controller
            .call_rpc::<_, Value>(
                "proxy.select",
                &ProxySelectParams {
                    group: "GLOBAL".to_string(),
                    proxy: "PROXY".to_string(),
                },
            )
            .await;
        eprintln!("=== SELECT GLOBAL -> PROXY ===\n{:?}", select_global);

        let groups_after: Value = controller
            .call_rpc("proxy.groups", &serde_json::json!({}))
            .await
            .unwrap();
        eprintln!("=== GROUPS AFTER GLOBAL SELECT ===\n{}", groups_after);

        // No subscription files exist in this fixture. A rollback must still
        // load the last active pool directly, without rebuilding its sources.
        write_bytes_atomic(&paths.active_effective_file, composed.yaml.as_bytes()).unwrap();
        controller
            .profiles
            .update(|idx| {
                idx.pool_mode = true;
                idx.selections = sel;
            })
            .unwrap();
        controller.update_snapshot(|s| s.has_profile = true);
        let before = controller.snapshot();
        controller
            .reload_geo_locked(geo_updater::Reload::Rollback)
            .await
            .unwrap();
        assert_eq!(
            controller.snapshot().config_revision,
            before.config_revision
        );
        assert_eq!(
            controller.snapshot().route_generation,
            before.route_generation
        );
        assert_eq!(
            std::fs::read_to_string(&paths.active_effective_file).unwrap(),
            composed.yaml
        );

        // Terminate only this test's own child, without touching WinINet.
        controller
            .sidecar
            .lock()
            .await
            .as_ref()
            .unwrap()
            .terminate();
        tokio::time::timeout(Duration::from_secs(5), async {
            while controller.snapshot().engine_state != EngineRunState::Error {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(controller.snapshot().sidecar_state, SidecarState::Down);
        controller.shutdown_cleanup_blocking();
    }
}
