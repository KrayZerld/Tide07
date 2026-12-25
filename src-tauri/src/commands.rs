use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, Emitter, State};

use crate::domain::controller::{ControllerSnapshot, TideController};
use crate::domain::ipc::protocol::TunnelMode;
use crate::domain::portable::PortablePaths;
use crate::domain::profiles::AutoRefreshConfig;
use crate::shell::config::{sanitize_ui_scale, AppConfig, ConfigStore, ThemeMode};
use crate::shell::error::{AppError, AppResult};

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
pub fn get_runtime_summary(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<RuntimeSummary> {
    let pkg = app.package_info();
    Ok(RuntimeSummary {
        app_name: pkg.name.clone(),
        version: pkg.version.to_string(),
        config_path: state.config.path().to_string_lossy().to_string(),
        data_dir: state.paths.data_dir.to_string_lossy().to_string(),
        concord_home: state.paths.concord_home.to_string_lossy().to_string(),
        concord_bin_exists: state.paths.concord_bin.is_file(),
        mmdb_exists: state.paths.has_valid_mmdb(),
        geosite_exists: state.paths.has_valid_geosite(),
        platform: std::env::consts::OS.to_string(),
    })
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
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn refresh_subscription(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.refresh_subscription().await?;
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn refresh_profile(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.refresh_profile(id, false).await?;
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn switch_profile(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.switch_profile(id).await?;
    let _ = app.emit("tide://state", &snap);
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
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn delete_profile(
    id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.delete_profile(id).await?;
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_pool_mode(
    enabled: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.set_pool_mode(enabled).await?;
    let _ = app.emit("tide://state", &snap);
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
    let _ = app.emit("tide://state", &snap);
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
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn connect_proxy(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.connect().await?;
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn disconnect_proxy(
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.disconnect().await?;
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
}

#[tauri::command]
pub async fn set_proxy_mode(
    mode: TunnelMode,
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.set_mode(mode).await?;
    let _ = app.emit("tide://state", &snap);
    Ok(snap)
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
        let _ = app.emit("tide://state", &after);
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
    {
        let _ = app.emit("tide://state", &after);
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
pub async fn start_log_watch(app: AppHandle, state: State<'_, AppState>) -> AppResult<()> {
    state.controller.start_log_watch(app).await
}

#[tauri::command]
pub fn stop_log_watch(state: State<'_, AppState>) -> AppResult<()> {
    state.controller.stop_log_watch();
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
