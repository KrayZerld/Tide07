use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, WebviewWindowBuilder, WindowEvent};
use tracing::{error, warn};

use crate::commands::AppState;
use crate::domain::controller::{ControllerSnapshot, EngineRunState};
use crate::domain::ipc::protocol::TunnelMode;

use crate::shell::config::{sanitize_ui_scale, ConfigStore};
use crate::shell::taskbar_theme::{is_light_taskbar, watch_taskbar_theme};
use crate::shell::window_geometry::{
    capture_window_geometry, merge_window_geometry, restore_window_geometry, WindowGeometry,
};

pub use crate::shell::taskbar_theme::TaskbarThemeWatcher;

pub const MAIN_WINDOW_LABEL: &str = "main";
const MENU_STATUS_ID: &str = "tray_status_header";
const MENU_TOGGLE_PROXY_ID: &str = "tray_toggle_proxy";
const MENU_MODE_RULE_ID: &str = "tray_mode_rule";
const MENU_MODE_GLOBAL_ID: &str = "tray_mode_global";
const MENU_MODE_DIRECT_ID: &str = "tray_mode_direct";
const MENU_OPEN_ID: &str = "tray_open_main";
const MENU_QUIT_ID: &str = "tray_quit_app";
const FALLBACK_MIN_WIDTH: u32 = 320;
const FALLBACK_MIN_HEIGHT: u32 = 240;

pub struct TrayMenuState {
    tray_id: &'static str,
    status_item: MenuItem<tauri::Wry>,
    toggle_item: MenuItem<tauri::Wry>,
    mode_rule: CheckMenuItem<tauri::Wry>,
    mode_global: CheckMenuItem<tauri::Wry>,
    mode_direct: CheckMenuItem<tauri::Wry>,
}

fn sanitize_tray_label(raw: &str, max_chars: usize) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(max_chars)
        .collect();
    // Escape `&` so Windows native menu doesn't interpret it as an accelerator underline.
    cleaned.replace('&', "&&")
}

fn format_tray_presentation(snap: &ControllerSnapshot) -> (String, String, bool, String) {
    let mode_zh = match snap.mode {
        TunnelMode::Rule => "规则",
        TunnelMode::Global => "全局",
        TunnelMode::Direct => "直连",
    };
    let node_text = snap
        .active_node_label
        .as_deref()
        .map(|s| sanitize_tray_label(s, 28))
        .filter(|s| !s.is_empty());

    match snap.engine_state {
        EngineRunState::Running => {
            let status = match &node_text {
                Some(n) => format!("● 已连接 · {n}"),
                None => format!("● 已连接 · {mode_zh}模式"),
            };
            let tip = match &node_text {
                Some(n) => format!("Tide07 — 已连接 ({mode_zh} · {})", n.replace("&&", "&")),
                None => format!("Tide07 — 已连接 ({mode_zh})"),
            };
            (status, "断开代理".to_string(), true, tip)
        }
        EngineRunState::Starting => (
            "… 正在连接代理".to_string(),
            "正在连接…".to_string(),
            false,
            "Tide07 — 正在连接…".to_string(),
        ),
        EngineRunState::Stopping => (
            "… 正在断开代理".to_string(),
            "正在断开…".to_string(),
            false,
            "Tide07 — 正在断开…".to_string(),
        ),
        EngineRunState::Error => (
            "⚠ 连接异常".to_string(),
            "重新连接代理".to_string(),
            true,
            "Tide07 — 连接异常".to_string(),
        ),
        EngineRunState::Stopped => {
            if let Some(err) = snap
                .last_error
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let tip_err = sanitize_tray_label(err, 80).replace("&&", "&");
                (
                    "⚠ 待机 · 存在异常".to_string(),
                    "连接代理".to_string(),
                    true,
                    format!("Tide07 — 待机 ({tip_err})"),
                )
            } else {
                (
                    "○ 待机 · 未连接".to_string(),
                    "连接代理".to_string(),
                    true,
                    format!("Tide07 — 待机 ({mode_zh})"),
                )
            }
        }
    }
}

/// Synchronizes dynamic tray menu labels, mode checkmarks, enabled state, and
/// tooltip on the main UI thread without holding any controller locks.
pub fn sync_tray_state(app: &AppHandle, snap: &ControllerSnapshot) {
    let app_for_main = app.clone();
    let snapshot = snap.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(menu) = app_for_main.try_state::<TrayMenuState>() else {
            return;
        };
        let (status_text, toggle_text, toggle_enabled, tooltip) =
            format_tray_presentation(&snapshot);
        let _ = menu.status_item.set_text(status_text);
        let _ = menu.toggle_item.set_text(toggle_text);
        let _ = menu.toggle_item.set_enabled(toggle_enabled);
        let _ = menu
            .mode_rule
            .set_checked(snapshot.mode == TunnelMode::Rule);
        let _ = menu
            .mode_global
            .set_checked(snapshot.mode == TunnelMode::Global);
        let _ = menu
            .mode_direct
            .set_checked(snapshot.mode == TunnelMode::Direct);
        if let Some(tray) = app_for_main.tray_by_id(menu.tray_id) {
            let _ = tray.set_tooltip(Some(tooltip));
        }
    });
}

const TRAY_ICON_DARK_BYTES: &[u8] = include_bytes!("../../icons/tray-dark.png");
const TRAY_ICON_LIGHT_BYTES: &[u8] = include_bytes!("../../icons/tray-light.png");

#[derive(Debug, Clone)]
pub struct TraySpec {
    pub tray_id: &'static str,
    pub tooltip: &'static str,
    pub open_label: &'static str,
    pub quit_label: &'static str,
    pub theme_thread_name: &'static str,
}

pub fn main_window_min_size(app: &AppHandle) -> (u32, u32) {
    app.config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_WINDOW_LABEL)
        .map(|w| {
            let min_w = w
                .min_width
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v.round() as u32)
                .unwrap_or(FALLBACK_MIN_WIDTH);
            let min_h = w
                .min_height
                .filter(|v| v.is_finite() && *v > 0.0)
                .map(|v| v.round() as u32)
                .unwrap_or(FALLBACK_MIN_HEIGHT);
            (min_w, min_h)
        })
        .unwrap_or((FALLBACK_MIN_WIDTH, FALLBACK_MIN_HEIGHT))
}

fn load_adaptive_tray_icon(is_light_taskbar: bool) -> Option<Image<'static>> {
    let bytes = if is_light_taskbar {
        TRAY_ICON_LIGHT_BYTES
    } else {
        TRAY_ICON_DARK_BYTES
    };
    Image::from_bytes(bytes).ok()
}

#[derive(Debug, Default)]
pub struct TrayLifecycle {
    geometry_writer: Mutex<Option<GeometryWriter>>,
    is_quitting: AtomicBool,
    suppress_next_exit: AtomicBool,
    last_visible_geometry: Mutex<Option<WindowGeometry>>,
}

#[derive(Debug)]
struct GeometryWriter {
    sender: std::sync::mpsc::Sender<WindowGeometry>,
    worker: std::thread::JoinHandle<()>,
    latest: Option<WindowGeometry>,
}

impl TrayLifecycle {
    pub fn start_writer(&self, store: Arc<ConfigStore>) -> std::io::Result<()> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("window-geometry".into())
            .spawn(move || {
                for geometry in receiver {
                    if let Err(err) = store.update(|cfg| cfg.window_geometry = Some(geometry)) {
                        warn!(%err, "failed to persist window geometry");
                    }
                }
            })?;
        *self
            .geometry_writer
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(GeometryWriter {
            sender,
            worker,
            latest: None,
        });
        Ok(())
    }

    fn enqueue_geometry(&self, store: &ConfigStore, captured: WindowGeometry) {
        let mut guard = self
            .geometry_writer
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(writer) = guard.as_mut() else { return };
        let previous = writer.latest.take().or_else(|| store.get().window_geometry);
        let geometry = merge_window_geometry(previous.as_ref(), captured);
        if writer.sender.send(geometry.clone()).is_err() {
            error!("window geometry worker stopped");
        }
        writer.latest = Some(geometry);
    }

    // A tray reopen can precede the disk write.
    fn latest_geometry(&self, store: &ConfigStore) -> Option<WindowGeometry> {
        self.geometry_writer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .and_then(|w| w.latest.clone())
            .or_else(|| store.get().window_geometry)
    }

    pub fn finish_writes(&self) {
        let writer = self
            .geometry_writer
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(writer) = writer {
            drop(writer.sender);
            if writer.worker.join().is_err() {
                error!("window geometry worker panicked");
            }
        }
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_quitting(&self) -> bool {
        self.is_quitting.load(Ordering::SeqCst)
    }

    pub fn mark_quitting(&self) {
        self.is_quitting.store(true, Ordering::SeqCst);
        self.suppress_next_exit.store(false, Ordering::SeqCst);
    }

    pub fn mark_headless_destroy(&self) {
        self.suppress_next_exit.store(true, Ordering::SeqCst);
    }

    pub fn clear_headless_destroy(&self) {
        self.suppress_next_exit.store(false, Ordering::SeqCst);
    }

    // A minimized window has no usable bounds. Keep both the restore rectangle
    // and the maximized flag from the last successful observation.
    fn observe_geometry(&self, captured: Option<WindowGeometry>) -> Option<WindowGeometry> {
        let mut last = self
            .last_visible_geometry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(geometry) = captured {
            *last = Some(merge_window_geometry(last.as_ref(), geometry));
        }
        last.clone()
    }

    fn clear_geometry(&self) {
        *self
            .last_visible_geometry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
    }

    /// Consumes a pending headless window destruction flag so only the immediate
    /// last-window-closed `ExitRequested` is suppressed, while OS/macOS `Cmd+Q`
    /// or Dock Quit requests still exit cleanly.
    pub fn should_prevent_exit(&self, code: Option<i32>) -> bool {
        if code.is_some() || self.is_quitting() {
            return false;
        }
        self.suppress_next_exit.swap(false, Ordering::SeqCst)
    }
}

pub fn persist_window_geometry(
    window: &WebviewWindow,
    config_store: &ConfigStore,
    lifecycle: &TrayLifecycle,
    min_width: u32,
    min_height: u32,
) {
    let captured = capture_window_geometry(window, min_width, min_height);
    if let Some(geom) = lifecycle.observe_geometry(captured) {
        lifecycle.enqueue_geometry(config_store, geom);
    }
}

pub fn attach_headless_close_handler(
    window: &WebviewWindow,
    lifecycle: Arc<TrayLifecycle>,
    config_store: Arc<ConfigStore>,
    min_width: u32,
    min_height: u32,
) {
    let win_clone = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            lifecycle.observe_geometry(capture_window_geometry(&win_clone, min_width, min_height));
        }
        WindowEvent::CloseRequested { api, .. } => {
            persist_window_geometry(&win_clone, &config_store, &lifecycle, min_width, min_height);
            if !lifecycle.is_quitting() {
                if let Some(state) = win_clone.app_handle().try_state::<AppState>() {
                    state.controller.stop_traffic_watch();
                    state.controller.stop_connection_watch();
                }
                if win_clone.app_handle().webview_windows().len() <= 1 {
                    lifecycle.mark_headless_destroy();
                }
                api.prevent_close();
                // Destroy the WebView2 instance so headless background RAM stays minimal.
                if let Err(err) = win_clone.destroy() {
                    lifecycle.clear_headless_destroy();
                    warn!(%err, "failed to destroy main window for headless tray mode");
                }
            }
        }
        _ => {}
    });
}

pub fn ensure_main_window(
    app: &AppHandle,
    lifecycle: Arc<TrayLifecycle>,
    config_store: Arc<ConfigStore>,
    webview2_data_dir: Option<PathBuf>,
) {
    if lifecycle.is_quitting() {
        return;
    }
    if let Some(existing) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return;
    }

    let Some(win_cfg) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_WINDOW_LABEL)
        .cloned()
    else {
        error!(
            label = MAIN_WINDOW_LABEL,
            "main window config missing from tauri.conf.json"
        );
        return;
    };

    lifecycle.clear_geometry();

    let (min_width, min_height) = main_window_min_size(app);
    let build_result = WebviewWindowBuilder::from_config(app, &win_cfg).and_then(|mut b| {
        if let Some(dir) = webview2_data_dir {
            b = b.data_directory(dir);
        }
        b.visible(false).build()
    });
    match build_result {
        Ok(window) => {
            lifecycle.clear_headless_destroy();
            if let Some(geom) = lifecycle.latest_geometry(&config_store) {
                restore_window_geometry(&window, &geom, min_width, min_height);
            }
            let zoom = sanitize_ui_scale(config_store.get().ui_scale);
            if (zoom - 1.0).abs() > f64::EPSILON {
                if let Err(err) = window.set_zoom(zoom) {
                    tracing::warn!(%err, zoom, "failed to restore UI scale");
                }
            }
            attach_headless_close_handler(&window, lifecycle, config_store, min_width, min_height);
            let _ = window.show();
            let _ = window.set_focus();
        }
        Err(err) => {
            error!(%err, "failed to rebuild main window");
        }
    }
}

pub fn setup_tray(
    app: &AppHandle,
    spec: TraySpec,
    lifecycle: Arc<TrayLifecycle>,
    config_store: Arc<ConfigStore>,
    webview2_data_dir: Option<PathBuf>,
) -> tauri::Result<TaskbarThemeWatcher> {
    let status_item =
        MenuItem::with_id(app, MENU_STATUS_ID, "○ 待机 · 未连接", false, None::<&str>)?;
    let sep_top = PredefinedMenuItem::separator(app)?;
    let toggle_item = MenuItem::with_id(app, MENU_TOGGLE_PROXY_ID, "连接代理", true, None::<&str>)?;
    let mode_rule =
        CheckMenuItem::with_id(app, MENU_MODE_RULE_ID, "规则模式", true, true, None::<&str>)?;
    let mode_global = CheckMenuItem::with_id(
        app,
        MENU_MODE_GLOBAL_ID,
        "全局模式",
        true,
        false,
        None::<&str>,
    )?;
    let mode_direct = CheckMenuItem::with_id(
        app,
        MENU_MODE_DIRECT_ID,
        "直连模式",
        true,
        false,
        None::<&str>,
    )?;
    let mode_submenu = Submenu::with_items(
        app,
        "代理模式",
        true,
        &[&mode_rule, &mode_global, &mode_direct],
    )?;
    let sep = PredefinedMenuItem::separator(app)?;
    let open_item = MenuItem::with_id(app, MENU_OPEN_ID, spec.open_label, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT_ID, spec.quit_label, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &status_item,
            &sep_top,
            &toggle_item,
            &mode_submenu,
            &sep,
            &open_item,
            &quit_item,
        ],
    )?;

    app.manage(TrayMenuState {
        tray_id: spec.tray_id,
        status_item,
        toggle_item,
        mode_rule,
        mode_global,
        mode_direct,
    });

    let mut tray_builder = TrayIconBuilder::with_id(spec.tray_id)
        .menu(&menu)
        .tooltip(spec.tooltip)
        .show_menu_on_left_click(false);

    let initial_light = is_light_taskbar();
    if let Some(icon) = load_adaptive_tray_icon(initial_light) {
        tray_builder = tray_builder.icon(icon);
        #[cfg(target_os = "macos")]
        {
            tray_builder = tray_builder.icon_as_template(true);
        }
    } else if let Some(icon) = app.default_window_icon() {
        tray_builder = tray_builder.icon(icon.clone());
    }

    let lifecycle_menu = lifecycle.clone();
    let cfg_menu = config_store.clone();
    let data_dir_menu = webview2_data_dir.clone();

    let lifecycle_click = lifecycle.clone();
    let cfg_click = config_store.clone();
    let data_dir_click = webview2_data_dir;

    tray_builder
        .on_menu_event(move |app, event| match event.id().as_ref() {
            MENU_TOGGLE_PROXY_ID => {
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let Some(state) = app_handle.try_state::<AppState>() else {
                        return;
                    };
                    let running =
                        state.controller.snapshot().engine_state == EngineRunState::Running;
                    let res = if running {
                        state.controller.disconnect().await
                    } else {
                        state.controller.connect().await
                    };
                    match res {
                        Ok(snap) => {
                            sync_tray_state(&app_handle, &snap);
                            let _ = app_handle.emit("tide://state", &snap);
                        }
                        Err(err) => {
                            warn!(%err, "tray proxy toggle failed");
                            let snap = state.controller.snapshot();
                            sync_tray_state(&app_handle, &snap);
                            let _ = app_handle.emit("tide://state", &snap);
                        }
                    }
                });
            }
            MENU_MODE_RULE_ID | MENU_MODE_GLOBAL_ID | MENU_MODE_DIRECT_ID => {
                let mode = match event.id().as_ref() {
                    MENU_MODE_GLOBAL_ID => TunnelMode::Global,
                    MENU_MODE_DIRECT_ID => TunnelMode::Direct,
                    _ => TunnelMode::Rule,
                };
                let app_handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    let Some(state) = app_handle.try_state::<AppState>() else {
                        return;
                    };
                    match state.controller.set_mode(mode).await {
                        Ok(snap) => {
                            sync_tray_state(&app_handle, &snap);
                            let _ = app_handle.emit("tide://state", &snap);
                        }
                        Err(err) => {
                            warn!(%err, "tray mode switch failed");
                            let snap = state.controller.snapshot();
                            sync_tray_state(&app_handle, &snap);
                            let _ = app_handle.emit("tide://state", &snap);
                        }
                    }
                });
            }
            MENU_OPEN_ID => {
                ensure_main_window(
                    app,
                    lifecycle_menu.clone(),
                    cfg_menu.clone(),
                    data_dir_menu.clone(),
                );
            }
            MENU_QUIT_ID => {
                lifecycle_menu.mark_quitting();
                // Window geometry persistence is handled uniformly by `RunEvent::ExitRequested`.
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(move |tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                ensure_main_window(
                    tray.app_handle(),
                    lifecycle_click.clone(),
                    cfg_click.clone(),
                    data_dir_click.clone(),
                );
            }
        })
        .build(app)?;

    let app_handle = app.clone();
    let tray_id = spec.tray_id;
    let lifecycle_watch = lifecycle;
    let watcher = watch_taskbar_theme(spec.theme_thread_name, initial_light, move |is_light| {
        if lifecycle_watch.is_quitting() {
            return;
        }
        let app_for_main = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let (Some(tray), Some(icon)) = (
                app_for_main.tray_by_id(tray_id),
                load_adaptive_tray_icon(is_light),
            ) {
                let _ = tray.set_icon(Some(icon));
            }
        });
    });

    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::{Arc, ConfigStore, TrayLifecycle, WindowGeometry};

    #[test]
    fn drains_geometry_in_order_and_restores_before_flush() {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(ConfigStore::load_from_dir(dir.path().into()));
        let lifecycle = TrayLifecycle::new();
        lifecycle.start_writer(store.clone()).unwrap();
        let bounds = NormalBounds {
            width: 1000,
            height: 800,
            x: 80,
            y: 50,
        };
        lifecycle.enqueue_geometry(&store, WindowGeometry::from_bounds(Some(bounds), false));
        lifecycle.enqueue_geometry(&store, WindowGeometry::from_bounds(None, true));
        let expected = Some(WindowGeometry::from_bounds(Some(bounds), true));
        assert_eq!(lifecycle.latest_geometry(&store), expected);
        lifecycle.finish_writes();
        assert_eq!(
            ConfigStore::load_from_dir(dir.path().into())
                .get()
                .window_geometry,
            expected
        );
    }
    use crate::shell::window_geometry::NormalBounds;

    #[test]
    fn tray_lifecycle_only_suppresses_exit_caused_by_headless_close() {
        let lifecycle = TrayLifecycle::new();

        // Direct Cmd+Q / OS quit without headless close is never suppressed.
        assert!(!lifecycle.should_prevent_exit(None));

        // Closing the last window to tray suppresses exactly one ExitRequested(None).
        lifecycle.mark_headless_destroy();
        assert!(lifecycle.should_prevent_exit(None));
        // Subsequent Dock Quit / OS shutdown while residing in tray exits cleanly.
        assert!(!lifecycle.should_prevent_exit(None));

        // Explicit exit code or quit menu always allows exit.
        lifecycle.mark_headless_destroy();
        assert!(!lifecycle.should_prevent_exit(Some(0)));
        lifecycle.mark_quitting();
        assert!(!lifecycle.should_prevent_exit(None));
    }

    #[test]
    fn minimized_exit_preserves_last_visible_state_until_window_rebuild() {
        let lifecycle = TrayLifecycle::new();
        assert!(lifecycle.observe_geometry(None).is_none());

        let bounds = NormalBounds {
            width: 1280,
            height: 800,
            x: 120,
            y: 90,
        };
        let normal = WindowGeometry::from_bounds(Some(bounds), false);
        lifecycle.observe_geometry(Some(normal.clone()));
        assert_eq!(lifecycle.observe_geometry(None), Some(normal.clone()));
        lifecycle.observe_geometry(Some(WindowGeometry::from_bounds(None, true)));
        assert_eq!(
            lifecycle.observe_geometry(None),
            Some(WindowGeometry::from_bounds(Some(bounds), true))
        );
        lifecycle.observe_geometry(Some(normal.clone()));
        assert_eq!(lifecycle.observe_geometry(None), Some(normal));
        lifecycle.clear_geometry();
        assert!(lifecycle.observe_geometry(None).is_none());
    }
}
