use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;

use crate::domain::ipc::protocol::{
    ApplySource, ClientInfo, ConfigApplyParams, ConfigPatchParams, ConfigValidateParams,
    CoreInitParams, DelayRunParams, EngineStatus, HelloParams, PlatformInput, ProfileRef,
    ProtocolRange, ProxySelectParams, TrafficWatchParams, TunnelMode, CONCORD_PROTOCOL_VERSION,
};
use crate::domain::portable::PortablePaths;
use crate::domain::sidecar::ConcordSidecar;
use crate::domain::subscription::{
    candidate_path, fetch_subscription, last_known_good_path, sanitize_and_admit_clash_yaml,
    write_bytes_atomic,
};
use crate::domain::win_proxy::{
    apply_system_proxy, restore_system_proxy, verify_loopback_port_owner, RestoreOutcome,
};
use crate::shell::error::{AppError, AppResult};

const PORT_CANDIDATE_START: u16 = 7890;
const PORT_CANDIDATE_END: u16 = 7910;
const RPC_TIMEOUT: Duration = Duration::from_secs(8);
const ENGINE_READY_TIMEOUT: Duration = Duration::from_secs(5);
const STREAM_CTRL_TIMEOUT: Duration = Duration::from_secs(2);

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
    pub subscription_url: Option<String>,
    pub has_profile: bool,
    pub warning_count: usize,
    pub last_error: Option<String>,
}

struct InnerState {
    snapshot: ControllerSnapshot,
    active_cancel: Option<CancellationToken>,
    traffic_cancel: Option<CancellationToken>,
    delay_cancel: Option<CancellationToken>,
}

/// Host-side Intent Controller coordinating Concord Sidecar, transactional
/// profile switching, verified Mixed Port readiness, and WinINet proxy safety.
pub struct TideController {
    paths: Arc<PortablePaths>,
    expected_core_sha256: Option<String>,
    shutting_down: AtomicBool,
    state: Mutex<InnerState>,
    /// Serializes all Windows system proxy registry mutations (apply vs restore)
    /// so shutdown cleanup can never race with an in-flight connect commit.
    proxy_lock: Mutex<()>,
    sidecar: AsyncMutex<Option<ConcordSidecar>>,
    op_lock: AsyncMutex<()>,
}

impl TideController {
    pub fn new(paths: Arc<PortablePaths>, expected_core_sha256: Option<String>) -> Self {
        let has_profile = last_known_good_path(&paths.profiles_dir).is_file();
        Self {
            paths,
            expected_core_sha256,
            shutting_down: AtomicBool::new(false),
            state: Mutex::new(InnerState {
                snapshot: ControllerSnapshot {
                    sidecar_state: SidecarState::Down,
                    engine_state: EngineRunState::Stopped,
                    proxy_state: ProxyOwnershipState::Released,
                    session_epoch: 0,
                    config_revision: 0,
                    desired_running: false,
                    mode: TunnelMode::Rule,
                    mixed_port: None,
                    subscription_url: None,
                    has_profile,
                    warning_count: 0,
                    last_error: None,
                },
                active_cancel: None,
                traffic_cancel: None,
                delay_cancel: None,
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

    /// Imports and transactionally validates/applies a single Clash YAML
    /// subscription URL without blocking cancellation.
    pub async fn import_subscription(&self, url: String) -> AppResult<ControllerSnapshot> {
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

        // Step 1: Download outside `op_lock` so Disconnect/Exit can interrupt immediately.
        let raw_bytes = tokio::select! {
            biased;
            () = cancel.cancelled() => {
                return Err(AppError::Conflict("订阅导入已取消".to_string()));
            }
            res = fetch_subscription(&url, fallback_port) => res?,
        };

        let raw_text = String::from_utf8(raw_bytes).map_err(|_| {
            AppError::InvalidInput("订阅内容不是有效的 UTF-8 YAML 文本".to_string())
        })?;

        // Step 2: Host-side security admission check & normalization before touching Concord.
        let normalized_yaml = sanitize_and_admit_clash_yaml(&raw_text)?;

        let _guard = self.op_lock.lock().await;
        if self.is_shutting_down() || cancel.is_cancelled() {
            return Err(AppError::Conflict("订阅导入已取消".to_string()));
        }

        let was_running = self.snapshot().engine_state == EngineRunState::Running;
        let current_port = self.snapshot().mixed_port;
        let current_mode = self.snapshot().mode;

        let staging_file = candidate_path(&self.paths.staging_dir);
        write_bytes_atomic(&staging_file, normalized_yaml.as_bytes())?;

        // Step 3: Ensure Sidecar is healthy, validate, apply, re-patch & verify if running.
        self.ensure_sidecar_locked().await?;

        let tx_res = async {
            self.call_rpc::<_, Value>(
                "config.validate",
                &ConfigValidateParams {
                    profile: ProfileRef {
                        path: staging_file.to_string_lossy().into_owned(),
                    },
                },
            )
            .await?;

            let warnings = self
                .apply_whole_and_verify_no_fallback(&staging_file)
                .await?;

            if was_running {
                let port = current_port.ok_or_else(|| {
                    AppError::Internal("运行态缺少有效 Mixed Port，无法完成热切换".to_string())
                })?;
                self.reapply_controlled_patch_and_verify(port, current_mode)
                    .await?;
            }

            let good_file = last_known_good_path(&self.paths.profiles_dir);
            write_bytes_atomic(&good_file, normalized_yaml.as_bytes())?;
            Ok::<usize, AppError>(warnings)
        }
        .await;

        let _ = std::fs::remove_file(&staging_file);

        match tx_res {
            Ok(warnings) => {
                self.update_snapshot(|s| {
                    s.config_revision += 1;
                    s.subscription_url = Some(url);
                    s.has_profile = true;
                    s.warning_count = warnings;
                    s.last_error = None;
                });
                Ok(self.snapshot())
            }
            Err(apply_err) => {
                // Explicitly roll back to last_known_good.yaml (never rely on replay).
                let good_file = last_known_good_path(&self.paths.profiles_dir);
                let rollback_ok = if good_file.is_file() {
                    let rb = async {
                        self.apply_whole_and_verify_no_fallback(&good_file).await?;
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
                        %apply_err,
                        "rollback failed while running; releasing system proxy and terminating core"
                    );
                    self.release_proxy_locked_best_effort();
                    self.drop_sidecar_locked().await;
                    self.update_snapshot(|s| {
                        s.desired_running = false;
                        s.engine_state = EngineRunState::Error;
                        s.mixed_port = None;
                        s.last_error = Some(format!("配置切换失败且回滚失败: {apply_err}"));
                    });
                }
                Err(apply_err)
            }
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

        let good_file = last_known_good_path(&self.paths.profiles_dir);
        if !good_file.is_file() {
            return Err(AppError::InvalidInput(
                "尚未导入有效订阅，请先导入 Clash YAML 订阅链接".to_string(),
            ));
        }

        self.update_snapshot(|s| {
            s.desired_running = true;
            s.engine_state = EngineRunState::Starting;
            s.last_error = None;
        });

        let outcome = self.connect_inner(&good_file, &cancel).await;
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
        self.cancel_delay_test();
        self.cancel_in_flight();
        let _guard = self.op_lock.lock().await;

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
        self.update_snapshot(|s| s.mode = mode);
        Ok(self.snapshot())
    }

    /// Queries proxy groups from Concord.
    pub async fn proxy_groups(&self) -> AppResult<Value> {
        self.call_rpc("proxy.groups", &serde_json::json!({})).await
    }

    /// Selects a node in a proxy group.
    pub async fn select_proxy(&self, group: String, proxy: String) -> AppResult<Value> {
        self.ensure_not_shutting_down()?;
        let _guard = self.op_lock.lock().await;
        self.call_rpc("proxy.select", &ProxySelectParams { group, proxy })
            .await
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

    /// Runs a bounded concurrent latency test (`concurrency: 10`, `timeout: 5000ms`)
    /// and emits `tide://delay` events as results arrive.
    pub async fn start_delay_test(
        &self,
        app: tauri::AppHandle,
        proxies: Vec<String>,
        url: Option<String>,
    ) -> AppResult<()> {
        use tauri::Emitter as _;

        if proxies.is_empty() {
            return Ok(());
        }
        self.cancel_delay_test();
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
            guard.delay_cancel = Some(cancel.clone());
        }

        let mut sub = tokio::time::timeout(
            RPC_TIMEOUT,
            client.subscribe(
                "delay.run",
                &DelayRunParams {
                    proxies,
                    url: Some(
                        url.filter(|u| !u.trim().is_empty())
                            .unwrap_or_else(|| "https://www.gstatic.com/generate_204".to_string()),
                    ),
                    timeout: Some(5000),
                    concurrency: Some(10),
                    credit: Some(4),
                },
            ),
        )
        .await
        .map_err(|_| AppError::Internal("启动 delay.run 测速超时".to_string()))?
        .map_err(|err| AppError::Internal(format!("启动 delay.run 测速失败: {err}")))?;

        tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    () = cancel.cancelled() => {
                        let _ = tokio::time::timeout(STREAM_CTRL_TIMEOUT, sub.cancel()).await;
                        let _ = app.emit("tide://delay", serde_json::json!({ "type": "done" }));
                        break;
                    }
                    batch = sub.next_batch() => {
                        let Some(batch) = batch else {
                            let _ = app.emit("tide://delay", serde_json::json!({ "type": "done" }));
                            break;
                        };
                        let mut finished = false;
                        for item in batch.data {
                            if item.get("type").and_then(|v| v.as_str()) == Some("done") {
                                finished = true;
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
        });
        Ok(())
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
        good_file: &std::path::Path,
        cancel: &CancellationToken,
    ) -> AppResult<u16> {
        self.ensure_sidecar_locked().await?;
        if self.is_shutting_down() || cancel.is_cancelled() {
            return Err(AppError::Conflict("连接已取消".to_string()));
        }

        let replay_ok = match self
            .call_rpc::<_, Value>(
                "config.apply",
                &ConfigApplyParams {
                    source: ApplySource::Replay {
                        platform: PlatformInput::default(),
                    },
                },
            )
            .await
        {
            Ok(_) => !self.is_fell_back().await?,
            Err(_) => false,
        };

        if !replay_ok {
            self.apply_whole_and_verify_no_fallback(good_file).await?;
        }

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
                let session_id = uuid::Uuid::new_v4().to_string();
                let _proxy_guard = self.proxy_lock.lock().unwrap_or_else(|e| e.into_inner());
                // Re-check shutdown & cancel *inside* proxy_lock before touching registry.
                if self.is_shutting_down() || cancel.is_cancelled() {
                    return Err(AppError::Conflict("连接在提交代理前已取消".to_string()));
                }
                self.update_snapshot(|s| s.proxy_state = ProxyOwnershipState::Applying);
                apply_system_proxy(&self.paths.proxy_backup_file, port, &session_id)?;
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
        // Evict any dead/EOF sidecar before deciding whether to reuse.
        if self.is_sidecar_dead_locked().await {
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
        self.update_snapshot(|s| {
            s.sidecar_state = SidecarState::Down;
        });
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
    ) -> AppResult<usize> {
        self.call_rpc::<_, Value>(
            "config.apply",
            &ConfigApplyParams {
                source: ApplySource::Whole {
                    path: yaml_path.to_string_lossy().into_owned(),
                    selection: BTreeMap::new(),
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
        let controller = TideController::new(paths, None);

        controller.shutdown_cleanup_blocking();
        assert!(controller.connect().await.is_err());
        assert!(controller
            .import_subscription("https://example.com/sub.yaml".to_string())
            .await
            .is_err());
    }
}
