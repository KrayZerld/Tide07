use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
#[cfg(desktop)]
use tauri::Manager;
use tauri::{AppHandle, Emitter, State};

use crate::domain::controller::{ControllerSnapshot, TideController};
use crate::domain::ipc::protocol::TunnelMode;
use crate::domain::portable::PortablePaths;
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
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<ControllerSnapshot> {
    let snap = state.controller.import_subscription(url).await?;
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
pub async fn get_proxy_groups(state: State<'_, AppState>) -> AppResult<Value> {
    state.controller.proxy_groups().await
}

#[tauri::command]
pub async fn select_proxy_node(
    group: String,
    proxy: String,
    state: State<'_, AppState>,
) -> AppResult<Value> {
    state.controller.select_proxy(group, proxy).await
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
    app: AppHandle,
    state: State<'_, AppState>,
) -> AppResult<()> {
    state.controller.start_delay_test(app, proxies, url).await
}

#[tauri::command]
pub fn cancel_delay_test(state: State<'_, AppState>) -> AppResult<()> {
    state.controller.cancel_delay_test();
    Ok(())
}
