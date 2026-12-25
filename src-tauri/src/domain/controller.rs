use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;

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
use crate::domain::ruleset::{
    compose_pool_yaml, sanitize_prefix, PoolSource, RulesetPreset, UNIFIED_AUTO_GROUP,
    UNIFIED_PROXY_GROUP,
};
use crate::domain::sidecar::ConcordSidecar;
use crate::domain::subscription::{
    fetch_subscription, sanitize_and_admit_clash_yaml, write_bytes_atomic,
};
use crate::domain::win_proxy::{
    apply_system_proxy, restore_system_proxy, verify_loopback_port_owner, RestoreOutcome,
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
    pub config_revision: u64,
    pub desired_running: bool,
    pub mode: TunnelMode,
    pub mixed_port: Option<u16>,
    /// Active profile ID (used when `pool_mode == false`).
    pub active_profile_id: Option<String>,
    /// Global Aggregated Pool Mode switch (`true` = pool + unified rules; `false` = single active profile).
    pub pool_mode: bool,
    /// Profile ID currently providing `dns`/`sniffer`/`hosts` in pool mode.
    pub pool_base_profile_id: Option<String>,
    /// Redacted summaries of all saved profiles (raw URLs with tokens are never exposed).
    pub profiles: Vec<ProfileSummary>,
    /// Global background silent-refresh configuration.
    pub auto_refresh: AutoRefreshConfig,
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
    traffic_cancel: Option<CancellationToken>,
    log_cancel: Option<CancellationToken>,
    delay_cancel: Option<CancellationToken>,
    delay_run_id: u64,
    refresh_backoff: HashMap<String, Instant>,
    refresh_generations: HashMap<String, u64>,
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
    op_lock: AsyncMutex<()>,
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
    snap.auto_refresh = index.auto_refresh;

    if index.pool_mode {
        let enabled_with_file: Vec<&ProfileRecord> = index
            .profiles
            .iter()
            .filter(|p| p.enabled_in_pool && store.yaml_path(&p.id).is_file())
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
        snap.has_profile = store.yaml_path(&active.id).is_file();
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
    ) -> Self {
        let persisted = config.get();
        let mode = parse_tunnel_mode(persisted.proxy_mode.as_deref());
        let index = profiles.snapshot();

        let mut snapshot = ControllerSnapshot {
            sidecar_state: SidecarState::Down,
            engine_state: EngineRunState::Stopped,
            proxy_state: ProxyOwnershipState::Released,
            session_epoch: 0,
            config_revision: 0,
            desired_running: false,
            mode,
            mixed_port: None,
            active_profile_id: None,
            pool_mode: true,
            pool_base_profile_id: None,
            profiles: Vec::new(),
            auto_refresh: AutoRefreshConfig::default(),
            subscription_host: None,
            has_subscription_url: false,
            subscription_updated_at: None,
            has_profile: false,
            warning_count: 0,
            last_error: None,
        };
        sync_profiles_into_snapshot(&mut snapshot, &index, &profiles);

        Self {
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
                traffic_cancel: None,
                log_cancel: None,
                delay_cancel: None,
                delay_run_id: 0,
                refresh_backoff: HashMap::new(),
                refresh_generations: HashMap::new(),
            }),
            proxy_lock: Mutex::new(()),
            sidecar: AsyncMutex::new(None),
            op_lock: AsyncMutex::new(()),
        }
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
    pub fn recover_stale_proxy_on_boot(&self) {
        let _proxy_guard = self.proxy_lock.lock().unwrap_or_else(|e| e.into_inner());
        match restore_system_proxy(&self.paths.proxy_backup_file) {
            Ok(RestoreOutcome::Restored) => {
                tracing::info!("recovered stale system proxy from previous session");
            }
            Ok(RestoreOutcome::OwnershipLost) => {
                self.update_snapshot(|s| {
                    s.proxy_state = ProxyOwnershipState::OwnershipLost;
                });
            }
            Ok(RestoreOutcome::NoRecord | RestoreOutcome::ForeignRecordSkipped) => {}
            Err(err) => {
                tracing::warn!(%err, "failed to recover stale system proxy on boot");
                self.update_snapshot(|s| {
                    s.last_error = Some(format!("启动时恢复残留系统代理失败: {err}"));
                });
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
        let cancel = self.replace_active_cancel();
        let fallback_port = {
            let snap = self.snapshot();
            if snap.engine_state == EngineRunState::Running {
                snap.mixed_port
            } else {
                None
            }
        };

        let fetched = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Err(AppError::Conflict("订阅导入已取消".to_string()));
            }
            res = fetch_subscription(&url, fallback_port) => res?,
        };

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

        let target_yaml = self.profiles.yaml_path(&id);
        write_bytes_atomic(&target_yaml, normalized_yaml.as_bytes())?;

        // Build prospective index to validate the added subscription (either inside pool or standalone).
        let mut prospective = current_index.clone();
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
            guard.snapshot.last_error = None;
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

        // Track per-profile refresh generation so a slower/stale background refresh
        // can never overwrite a newer manual refresh that completed first.
        let my_gen = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let entry = guard.refresh_generations.entry(id.clone()).or_insert(0);
            *entry += 1;
            *entry
        };

        let fallback_port = {
            let snap = self.snapshot();
            if snap.engine_state == EngineRunState::Running {
                snap.mixed_port
            } else {
                None
            }
        };

        let fetched = if silent {
            fetch_subscription(&url, fallback_port).await
        } else {
            let cancel = self.replace_active_cancel();
            tokio::select! {
                biased;
                () = cancel.cancelled() => Err(AppError::Conflict("订阅刷新已取消".to_string())),
                res = fetch_subscription(&url, fallback_port) => res,
            }
        };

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
        let target_yaml = self.profiles.yaml_path(&id);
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
                guard.snapshot.last_error = None;
            }
            sync_profiles_into_snapshot(&mut guard.snapshot, &next_index, &self.profiles);
        }
        Ok(self.snapshot())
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
        let target_yaml = self.profiles.yaml_path(&id);
        if !target_yaml.is_file() {
            return Err(AppError::InvalidInput(
                "目标订阅配置文件缺失，请先刷新该订阅".to_string(),
            ));
        }

        let raw_yaml = std::fs::read_to_string(&target_yaml).map_err(AppError::Io)?;
        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;
        let current_selections = current_index.selections.clone();

        let mut warnings = 0usize;
        let mut applied_yaml: Option<&str> = None;
        if was_running && !current_index.pool_mode {
            warnings = self
                .apply_candidate_tx_locked(
                    &raw_yaml,
                    false,
                    true,
                    current_port,
                    current_mode,
                    &current_selections,
                    &current_selections,
                )
                .await?;
            applied_yaml = Some(&raw_yaml);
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
            s.last_error = None;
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
            guard.snapshot.last_error = None;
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
            let has_any_enabled = prospective
                .profiles
                .iter()
                .any(|p| p.enabled_in_pool && self.profiles.yaml_path(&p.id).is_file());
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
            guard.snapshot.last_error = None;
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
                    let has_remaining = prospective
                        .profiles
                        .iter()
                        .any(|p| p.enabled_in_pool && self.profiles.yaml_path(&p.id).is_file());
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

        let yaml_path = self.profiles.yaml_path(&id);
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
            match self.refresh_profile(id, true).await {
                Ok(snap) => {
                    let _ = app.emit("tide://state", &snap);
                    let _ = app.emit(
                        "tide://logs",
                        serde_json::json!([{
                            "level": "info",
                            "time": now_unix_millis(),
                            "text": format!("[静默刷新] 订阅「{name}」已自动更新"),
                        }]),
                    );
                }
                Err(err) => {
                    let _ = app.emit("tide://state", self.snapshot());
                    let _ = app.emit(
                        "tide://logs",
                        serde_json::json!([{
                            "level": "warning",
                            "time": now_unix_millis(),
                            "text": format!("[静默刷新] 订阅「{name}」更新失败（30 分钟后重试）: {err}"),
                        }]),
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

        let outcome = self.connect_inner(&current_index, &cancel).await;
        match outcome {
            Ok(port) => {
                self.update_snapshot(|s| {
                    s.engine_state = EngineRunState::Running;
                    s.proxy_state = ProxyOwnershipState::Owned;
                    s.mixed_port = Some(port);
                    s.last_error = None;
                });
                Ok(self.snapshot())
            }
            Err(err) => {
                let _ = self
                    .call_rpc::<_, Value>("engine.stop", &serde_json::json!({}))
                    .await;
                self.release_proxy_locked_best_effort();
                self.update_snapshot(|s| {
                    s.desired_running = false;
                    s.engine_state = EngineRunState::Error;
                    s.mixed_port = None;
                    s.last_error = Some(err.to_string());
                });
                Err(err)
            }
        }
    }

    /// Idempotently releases Windows system proxy and stops Concord engine.
    pub async fn disconnect(&self) -> AppResult<ControllerSnapshot> {
        self.stop_traffic_watch();
        self.stop_log_watch();
        self.cancel_delay_test();
        self.cancel_in_flight();
        let _guard = self.op_lock.lock().await;
        self.disconnect_locked().await
    }

    async fn disconnect_locked(&self) -> AppResult<ControllerSnapshot> {
        self.stop_traffic_watch();
        self.stop_log_watch();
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

        match restore_res {
            Ok(RestoreOutcome::OwnershipLost) => {
                self.update_snapshot(|s| {
                    s.engine_state = EngineRunState::Stopped;
                    s.proxy_state = ProxyOwnershipState::OwnershipLost;
                    s.mixed_port = None;
                });
                Ok(self.snapshot())
            }
            Ok(_) => {
                self.update_snapshot(|s| {
                    s.engine_state = EngineRunState::Stopped;
                    s.proxy_state = ProxyOwnershipState::Released;
                    s.mixed_port = None;
                });
                Ok(self.snapshot())
            }
            Err(err) => {
                // Keep Error state and do NOT claim Released when restore failed.
                self.update_snapshot(|s| {
                    s.engine_state = EngineRunState::Error;
                    s.mixed_port = None;
                    s.last_error = Some(format!("恢复系统代理失败: {err}"));
                });
                Err(err)
            }
        }
    }

    /// Hot-switches tunnel mode (`rule` / `global` / `direct`).
    pub async fn set_mode(&self, mode: TunnelMode) -> AppResult<ControllerSnapshot> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;
        if !self.is_sidecar_dead_locked().await {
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
            tracing::warn!(%err, "failed to persist proxy mode to config.json");
        }
        self.update_snapshot(|s| s.mode = mode);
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
                if let Some(owner_map) = new_owner_map {
                    let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
                    guard.node_owner_map = owner_map;
                    if let Some(orig) = new_orig_names {
                        guard.node_original_names = orig;
                    }
                    guard.preview_loaded_revision = Some(guard.snapshot.config_revision);
                    sync_profiles_into_snapshot(&mut guard.snapshot, &committed, &self.profiles);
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

        self.stop_traffic_watch();
        let client = self
            .sidecar
            .lock()
            .await
            .as_ref()
            .filter(|s| !s.client.is_closed())
            .map(|s| s.client.clone())
            .ok_or_else(|| AppError::Conflict("Concord 内核未运行".to_string()))?;

        let cancel = CancellationToken::new();
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.traffic_cancel = Some(cancel.clone());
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

    /// Starts streaming Concord `log.watch` entries (`tide://logs`) to the
    /// frontend while the main window is visible.
    pub async fn start_log_watch(&self, app: tauri::AppHandle) -> AppResult<()> {
        use tauri::Emitter as _;

        self.stop_log_watch();
        let client = self
            .sidecar
            .lock()
            .await
            .as_ref()
            .filter(|s| !s.client.is_closed())
            .map(|s| s.client.clone())
            .ok_or_else(|| AppError::Conflict("Concord 内核未运行".to_string()))?;

        let cancel = CancellationToken::new();
        {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            guard.log_cancel = Some(cancel.clone());
        }

        let mut sub = tokio::time::timeout(
            RPC_TIMEOUT,
            client.subscribe(
                "log.watch",
                &LogWatchParams {
                    level: Some("info".to_string()),
                    ignore_log_level: true,
                    credit: Some(4),
                },
            ),
        )
        .await
        .map_err(|_| AppError::Internal("订阅 log.watch 超时".to_string()))?
        .map_err(|err| AppError::Internal(format!("订阅 log.watch 失败: {err}")))?;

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
                        if !batch.data.is_empty() {
                            let _ = app.emit("tide://logs", &batch.data);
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

    /// Stops any active `log.watch` stream (called on window hide/destroy or disconnect).
    pub fn stop_log_watch(&self) {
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
        self.cancel_delay_test();

        let client = {
            let _guard = self.op_lock.lock().await;
            self.ensure_preview_loaded_locked().await?;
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

        let cancel = CancellationToken::new();
        // P0-R01: Keep client event correlation ID verbatim (separated from internal
        // cancellation token lifecycle) so frontend events never drift out of sync.
        let run_id = {
            let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let event_id = match client_run_id {
                Some(id) => id,
                None => {
                    guard.delay_run_id += 1;
                    guard.delay_run_id
                }
            };
            guard.delay_cancel = Some(cancel.clone());
            event_id
        };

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
                            if let Some(obj) = item.as_object_mut() {
                                obj.insert("runId".to_string(), serde_json::json!(run_id));
                                if obj.get("type").and_then(|v| v.as_str()) == Some("done") {
                                    finished = true;
                                    sent_done = true;
                                }
                            }
                            let _ = app.emit("tide://delay", item);
                        }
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
        self.cancel_delay_test();
        self.cancel_in_flight();

        {
            let _proxy_guard = self.proxy_lock.lock().unwrap_or_else(|e| e.into_inner());
            if let Err(err) = restore_system_proxy(&self.paths.proxy_backup_file) {
                tracing::error!(%err, "failed to restore system proxy during shutdown");
            }
        }

        if let Ok(mut guard) = self.sidecar.try_lock() {
            if let Some(sidecar) = guard.take() {
                sidecar.terminate();
            }
        }

        self.update_snapshot(|s| {
            s.desired_running = false;
            s.sidecar_state = SidecarState::Down;
            s.engine_state = EngineRunState::Stopped;
            s.proxy_state = ProxyOwnershipState::Released;
            s.mixed_port = None;
        });
    }

    async fn connect_inner(
        &self,
        index: &ProfilesIndex,
        cancel: &CancellationToken,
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
            self.apply_whole_and_verify_no_fallback(&staging_file, &index.selections)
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

        for port in PORT_CANDIDATE_START..=PORT_CANDIDATE_END {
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
                self.update_snapshot(|s| s.proxy_state = ProxyOwnershipState::Applying);
                apply_system_proxy(&self.paths.proxy_backup_file, port, &session_id)?;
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
            self.apply_whole_and_verify_no_fallback(&staging_file, &index.selections)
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

    fn build_effective_from_index(
        &self,
        index: &ProfilesIndex,
        preferred_base_id: Option<&str>,
        override_yaml: Option<(&str, &str)>,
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
                        let yaml_path = self.profiles.yaml_path(&rec.id);
                        if !yaml_path.is_file() {
                            continue;
                        }
                        std::fs::read_to_string(&yaml_path).map_err(AppError::Io)?
                    }
                } else {
                    let yaml_path = self.profiles.yaml_path(&rec.id);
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
            let composed = compose_pool_yaml(&sources, base_id, RulesetPreset::BuiltinV1)?;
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
                    let yaml_path = self.profiles.yaml_path(&active.id);
                    if !yaml_path.is_file() {
                        return Err(AppError::InvalidInput(
                            "当前启用订阅的配置文件缺失，请先刷新订阅".to_string(),
                        ));
                    }
                    std::fs::read_to_string(&yaml_path).map_err(AppError::Io)?
                }
            } else {
                let yaml_path = self.profiles.yaml_path(&active.id);
                if !yaml_path.is_file() {
                    return Err(AppError::InvalidInput(
                        "当前启用订阅的配置文件缺失，请先刷新订阅".to_string(),
                    ));
                }
                std::fs::read_to_string(&yaml_path).map_err(AppError::Io)?
            };
            Ok(EffectiveBuild {
                yaml: raw,
                node_owner_map: HashMap::new(),
                node_original_names: HashMap::new(),
                effective_base_profile_id: None,
            })
        }
    }

    fn ensure_geo_assets_for_mode(&self, use_unified_rules: bool) -> AppResult<()> {
        let _ = self.paths.seed_geo_assets();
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
        let has_proxy = groups
            .iter()
            .any(|g| g.get("name").and_then(|n| n.as_str()) == Some(UNIFIED_PROXY_GROUP));
        let auto_members = groups
            .iter()
            .find(|g| g.get("name").and_then(|n| n.as_str()) == Some(UNIFIED_AUTO_GROUP))
            .and_then(|g| g.get("all"))
            .and_then(|a| a.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        if !has_proxy || auto_members == 0 {
            return Err(AppError::InvalidInput(
                "内核未接纳任何可用代理节点（节点可能均不受支持），已拒绝应用统一规则".to_string(),
            ));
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
                .apply_whole_and_verify_no_fallback(&staging_file, candidate_selection)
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
        let rollback_ok = if active_snap.is_file() {
            let rb = async {
                self.apply_whole_and_verify_no_fallback(active_snap, rollback_selection)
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

        if !rollback_ok && was_running {
            tracing::error!(
                %cause,
                "rollback to staging/active.yaml failed while running; releasing proxy"
            );
            self.release_proxy_locked_best_effort();
            self.drop_sidecar_locked().await;
            self.update_snapshot(|s| {
                s.desired_running = false;
                s.engine_state = EngineRunState::Error;
                s.mixed_port = None;
                s.last_error = Some(format!("配置切换失败且回滚失败: {cause}"));
            });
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
        // P1-R03: Centralize dead-sidecar detection & Running/WinINet cleanup across
        // ALL Sidecar entrypoints (preview, silent refresh, switch, connect, etc.) so
        // a crashed kernel can never be silently replaced while leaving Running/Owned intact.
        if self.is_sidecar_dead_locked().await {
            let was_running = self.snapshot().engine_state == EngineRunState::Running;
            if was_running {
                tracing::error!(
                    "Concord Sidecar exited unexpectedly while Running; releasing system proxy"
                );
                self.stop_traffic_watch();
                self.stop_log_watch();
                self.release_proxy_locked_best_effort();
                self.update_snapshot(|s| {
                    s.desired_running = false;
                    s.engine_state = EngineRunState::Error;
                    s.mixed_port = None;
                    s.last_error = Some("Concord 内核异常退出，已自动归还系统代理".to_string());
                });
            }
            self.drop_sidecar_locked().await;
        }
        if self.sidecar.lock().await.is_some() {
            return Ok(());
        }

        self.ensure_not_shutting_down()?;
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

        *self.sidecar.lock().await = Some(sidecar);
        self.update_snapshot(|s| {
            s.sidecar_state = SidecarState::Ready;
            s.session_epoch += 1;
        });
        Ok(())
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

    fn release_proxy_locked_best_effort(&self) {
        let _proxy_guard = self.proxy_lock.lock().unwrap_or_else(|e| e.into_inner());
        match restore_system_proxy(&self.paths.proxy_backup_file) {
            Ok(RestoreOutcome::OwnershipLost) => {
                self.update_snapshot(|s| s.proxy_state = ProxyOwnershipState::OwnershipLost);
            }
            Ok(_) => {
                self.update_snapshot(|s| s.proxy_state = ProxyOwnershipState::Released);
            }
            Err(err) => {
                tracing::error!(%err, "best-effort system proxy restore failed");
            }
        }
    }

    async fn apply_whole_and_verify_no_fallback(
        &self,
        yaml_path: &std::path::Path,
        selection: &BTreeMap<String, String>,
    ) -> AppResult<usize> {
        self.call_rpc::<_, Value>(
            "config.apply",
            &ConfigApplyParams {
                source: ApplySource::Whole {
                    path: yaml_path.to_string_lossy().into_owned(),
                    selection: selection.clone(),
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
            Err(err) => {
                if client.is_closed() {
                    self.drop_sidecar_locked().await;
                }
                Err(AppError::Internal(format!(
                    "Concord RPC `{method}` 失败: {err}"
                )))
            }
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

    fn cancel_in_flight(&self) {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = guard.active_cancel.take() {
            prev.cancel();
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
        let yaml_path = profiles.yaml_path("p-1");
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
}
