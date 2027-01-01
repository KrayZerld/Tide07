use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, Emitter, State};

use crate::domain::controller::{ControllerSnapshot, EngineRunState, TideController};
use crate::domain::diagnostics::{
    all_service_presets, check_app_update as fetch_app_update, normalize_allowed_release_url,
    probe_exit_ip, probe_service_connectivity, sanitize_service_ids, AppUpdateInfo, ExitIpReport,
    ProbeIdentity, ServiceConnectivityReport, ServicePresetMeta,
};
use crate::domain::geo_updater::{get_geo_assets_status, GeoAssetsStatus, GeoUpdateResult};
use crate::domain::ipc::protocol::TunnelMode;
use crate::domain::portable::PortablePaths;
use crate::domain::profiles::AutoRefreshConfig;
use crate::domain::ruleset::PersonalRuleAction;
use crate::shell::autostart::{
    get_autostart_status as read_autostart_status,
    set_autostart_enabled as write_autostart_enabled, AutostartStatus,
};
use crate::shell::config::{sanitize_ui_scale, AppConfig, ConfigStore, ThemeMode};
use crate::shell::error::{AppError, AppResult};
#[cfg(desktop)]
use crate::shell::tray::sync_tray_state;

pub(crate) fn emit_and_sync_state(app: &AppHandle, snap: &ControllerSnapshot) {
    #[cfg(desktop)]
    sync_tray_state(app, snap);
    let _ = app.emit("tide://state", snap);
}

pub struct AppState {
    pub config: Arc<ConfigStore>,
    pub paths: Arc<PortablePaths>,
    pub controller: Arc<TideController>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSummary {
    pub app_name: String,
    pub version: String,
    pub config_path: String,
    pub data_dir: String,
    pub log_file: String,
    pub concord_home: String,
    pub concord_bin_exists: bool,
    pub mmdb_exists: bool,
    pub geosite_exists: bool,
    pub platform: String,
}

#[tauri::command]
pub fn get_app_config(state: State<'_, AppState>) -> AppResult<AppConfig> {
    Ok(state.config.get())
}

#[tauri::command]
pub async fn set_theme(theme: String, state: State<'_, AppState>) -> AppResult<AppConfig> {
    let mode: ThemeMode = theme.parse()?;
    let config = state.config.clone();
    tauri::async_runtime::spawn_blocking(move || config.update(|cfg| cfg.theme = mode))
        .await
        .map_err(|err| AppError::Internal(format!("配置写入任务失败: {err}")))?
}

#[tauri::command]
pub async fn set_ui_scale(
    scale: f64,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<AppConfig> {
    let sanitized = sanitize_ui_scale(scale);
    let config = state.config.clone();
    let updated =
        tauri::async_runtime::spawn_blocking(move || config.update(|cfg| cfg.ui_scale = sanitized))
            .await
            .map_err(|err| AppError::Internal(format!("配置写入任务失败: {err}")))??;

    #[cfg(desktop)]
    {
        let app_for_main = app.clone();
        let config_for_main = state.config.clone();
        app.run_on_main_thread(move || {
            let latest = sanitize_ui_scale(config_for_main.get().ui_scale);
            if let Some(window) =
                app_for_main.get_webview_window(crate::shell::tray::MAIN_WINDOW_LABEL)
            {
                if let Err(err) = window.set_zoom(latest) {
                    tracing::warn!(%err, zoom = latest, "failed to apply UI scale");
                }
            }
        })
        .map_err(|err| AppError::Internal(format!("主线程应用界面缩放失败: {err}")))?;
    }

    #[cfg(not(desktop))]
    let _ = app;

    Ok(updated)
}

#[tauri::command]
pub async fn get_runtime_summary(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<RuntimeSummary> {
    let pkg = app.package_info().clone();
    let config = state.config.clone();
    let paths = state.paths.clone();
    tauri::async_runtime::spawn_blocking(move || RuntimeSummary {
        app_name: pkg.name.clone(),
        version: pkg.version.to_string(),
        config_path: config.path().to_string_lossy().to_string(),
        data_dir: paths.data_dir.to_string_lossy().to_string(),
        log_file: paths.log_file.to_string_lossy().to_string(),
        concord_home: paths.concord_home.to_string_lossy().to_string(),
        concord_bin_exists: paths.concord_bin.is_file(),
        mmdb_exists: paths.has_valid_mmdb(),
        geosite_exists: paths.has_valid_geosite(),
        platform: std::env::consts::OS.to_string(),
    })
    .await
    .map_err(|err| AppError::Internal(format!("读取运行环境失败: {err}")))
}

#[tauri::command]
pub fn get_controller_state(state: State<'_, AppState>) -> AppResult<ControllerSnapshot> {
    Ok(state.controller.snapshot())
}

#[tauri::command]
pub async fn import_subscription(
    url: String,
    name: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.add_subscription(url, name).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn refresh_subscription(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.refresh_subscription().await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn refresh_profile(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.refresh_profile(id, false).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn switch_profile(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.switch_profile(id).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn rename_profile(
    id: String,
    name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.rename_profile(id, name).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn delete_profile(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.delete_profile(id).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_pool_mode(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.set_pool_mode(enabled).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_profile_pool_enabled(
    id: String,
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state
        .controller
        .set_profile_pool_enabled(id, enabled)
        .await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_auto_refresh(
    config: AutoRefreshConfig,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let controller = state.controller.clone();
    let snap = tauri::async_runtime::spawn_blocking(move || controller.set_auto_refresh(config))
        .await
        .map_err(|err| AppError::Internal(format!("保存静默刷新设置任务失败: {err}")))??;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn connect_proxy(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.connect().await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn disconnect_proxy(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.disconnect().await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_proxy_mode(
    mode: TunnelMode,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let res = state.controller.set_mode(mode).await;
    emit_and_sync_state(&app, &state.controller.snapshot());
    res
}

#[tauri::command]
pub async fn get_proxy_groups(app: AppHandle, state: State<'_, AppState>) -> AppResult<Value> {
    let before = state.controller.snapshot();
    let res = state.controller.proxy_groups().await;
    let after = state.controller.snapshot();
    if after.engine_state != before.engine_state
        || after.proxy_state != before.proxy_state
        || after.session_epoch != before.session_epoch
    {
        emit_and_sync_state(&app, &after);
    }
    res
}

#[tauri::command]
pub async fn select_proxy_node(
    group: String,
    proxy: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<Value> {
    let before = state.controller.snapshot();
    let res = state.controller.select_proxy(group, proxy).await;
    let after = state.controller.snapshot();
    if after.engine_state != before.engine_state
        || after.proxy_state != before.proxy_state
        || after.pool_base_profile_id != before.pool_base_profile_id
        || after.session_epoch != before.session_epoch
        || after.route_generation != before.route_generation
        || after.active_node_label != before.active_node_label
    {
        emit_and_sync_state(&app, &after);
    }
    res
}

#[tauri::command]
pub async fn start_traffic_watch(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.controller.start_traffic_watch(app).await
}

#[tauri::command]
pub fn stop_traffic_watch(state: State<'_, AppState>) -> AppResult<()> {
    state.controller.stop_traffic_watch();
    Ok(())
}

#[tauri::command]
pub async fn start_delay_test(
    proxies: Vec<String>,
    url: Option<String>,
    run_id: Option<u64>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<u64> {
    let before = state.controller.snapshot();
    let res = state
        .controller
        .start_delay_test(app.clone(), proxies, url, run_id)
        .await;
    let after = state.controller.snapshot();
    if after.engine_state != before.engine_state
        || after.proxy_state != before.proxy_state
        || after.session_epoch != before.session_epoch
    {
        let _ = app.emit("tide://state", &after);
    }
    res
}

#[tauri::command]
pub fn cancel_delay_test(state: State<'_, AppState>) -> AppResult<()> {
    state.controller.cancel_delay_test();
    Ok(())
}

#[tauri::command]
pub async fn get_autostart_status() -> AppResult<AutostartStatus> {
    tauri::async_runtime::spawn_blocking(read_autostart_status)
        .await
        .map_err(|err| AppError::Internal(format!("读取开机启动状态失败: {err}")))?
}

#[tauri::command]
pub async fn set_autostart_enabled(enabled: bool) -> AppResult<AutostartStatus> {
    tauri::async_runtime::spawn_blocking(move || write_autostart_enabled(enabled))
        .await
        .map_err(|err| AppError::Internal(format!("更新开机启动设置失败: {err}")))?
}

#[tauri::command]
pub async fn get_geo_status(state: State<'_, AppState>) -> AppResult<GeoAssetsStatus> {
    let paths = state.paths.clone();
    tauri::async_runtime::spawn_blocking(move || get_geo_assets_status(&paths))
        .await
        .map_err(|err| AppError::Internal(format!("读取离线资源状态失败: {err}")))
}

#[tauri::command]
pub async fn update_geo_assets(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<GeoUpdateResult> {
    let snap = state.controller.snapshot();
    let active_port = if snap.engine_state == EngineRunState::Running {
        snap.mixed_port
    } else {
        None
    };
    let result = state.controller.update_geo_assets(active_port).await;
    emit_and_sync_state(&app, &state.controller.snapshot());
    result
}

#[tauri::command]
pub async fn probe_exit_ip_info(
    run_id: u64,
    state: State<'_, AppState>,
) -> AppResult<ExitIpReport> {
    let snap = state.controller.snapshot();
    if matches!(
        snap.engine_state,
        EngineRunState::Starting | EngineRunState::Stopping
    ) {
        return Err(AppError::Conflict("代理状态切换中，请稍候重试".to_string()));
    }
    let mixed_port = if snap.engine_state == EngineRunState::Running {
        snap.mixed_port
    } else {
        None
    };
    let identity = ProbeIdentity {
        session_epoch: snap.session_epoch,
        route_generation: snap.route_generation,
        run_id,
        via_proxy: mixed_port.is_some(),
    };
    probe_exit_ip(mixed_port, identity).await
}

#[tauri::command]
pub async fn probe_services_status(
    run_id: u64,
    state: State<'_, AppState>,
) -> AppResult<ServiceConnectivityReport> {
    let snap = state.controller.snapshot();
    if matches!(
        snap.engine_state,
        EngineRunState::Starting | EngineRunState::Stopping
    ) {
        return Err(AppError::Conflict("代理状态切换中，请稍候重试".to_string()));
    }
    let mixed_port = if snap.engine_state == EngineRunState::Running {
        snap.mixed_port
    } else {
        None
    };
    let identity = ProbeIdentity {
        session_epoch: snap.session_epoch,
        route_generation: snap.route_generation,
        run_id,
        via_proxy: mixed_port.is_some(),
    };
    let selected = sanitize_service_ids(state.config.get().service_check_ids.as_deref());
    probe_service_connectivity(mixed_port, identity, &selected).await
}

#[tauri::command]
pub async fn toggle_favorite_node(
    node_name: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.toggle_favorite_node(node_name).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn start_connection_watch(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.controller.start_connection_watch(app).await
}

#[tauri::command]
pub fn stop_connection_watch(state: State<'_, AppState>) {
    state.controller.stop_connection_watch();
}

#[tauri::command]
pub async fn close_connections(
    ids: Option<Vec<String>>,
    all: Option<bool>,
    state: State<'_, AppState>,
) -> AppResult<()> {
    state
        .controller
        .close_connections(ids, all.unwrap_or(false))
        .await
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServicePresetsResponse {
    pub presets: Vec<ServicePresetMeta>,
    pub selected_ids: Vec<String>,
}

#[tauri::command]
pub fn get_service_presets(state: State<'_, AppState>) -> ServicePresetsResponse {
    let selected_ids = sanitize_service_ids(state.config.get().service_check_ids.as_deref());
    ServicePresetsResponse {
        presets: all_service_presets(),
        selected_ids,
    }
}

#[tauri::command]
pub fn set_service_check_ids(
    ids: Vec<String>,
    state: State<'_, AppState>,
) -> AppResult<Vec<String>> {
    let sanitized = sanitize_service_ids(Some(&ids));
    state.config.update(|cfg| {
        cfg.service_check_ids = Some(sanitized.clone());
    })?;
    Ok(sanitized)
}

#[tauri::command]
pub async fn check_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<AppUpdateInfo> {
    let snap = state.controller.snapshot();
    let mixed_port = if snap.engine_state == EngineRunState::Running {
        snap.mixed_port
    } else {
        None
    };
    let current_ver = app.package_info().version.to_string();
    fetch_app_update(&current_ver, mixed_port).await
}

#[tauri::command]
pub async fn set_silent_start_enabled(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let controller = state.controller.clone();
    let snap =
        tauri::async_runtime::spawn_blocking(move || controller.set_silent_start_enabled(enabled))
            .await
            .map_err(|err| AppError::Internal(format!("保存静默启动设置任务失败: {err}")))??;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_ipv6_enabled(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.set_ipv6_enabled(enabled).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_personal_rules(
    direct_rules: Vec<String>,
    proxy_rules: Vec<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state
        .controller
        .set_personal_rules(direct_rules, proxy_rules)
        .await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn add_personal_rule(
    entry: String,
    action: PersonalRuleAction,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.add_personal_rule(entry, action).await?;
    emit_and_sync_state(&app, &snap);
    Ok(snap)
}

#[tauri::command]
pub fn open_release_url(url: String) -> AppResult<()> {
    let normalized = normalize_allowed_release_url(&url)
        .ok_or_else(|| AppError::InvalidInput("仅允许打开官方 GitHub Release 页面".to_string()))?;
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", &normalized])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|err| AppError::Internal(format!("无法打开浏览器: {err}")))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = normalized;
        Err(AppError::InvalidInput(
            "当前平台不支持直接打开链接".to_string(),
        ))
    }
}
