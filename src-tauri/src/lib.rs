pub mod commands;
pub mod domain;
pub mod shell;

use std::sync::Arc;
#[cfg(desktop)]
use std::sync::Mutex;

use tauri::Manager;
#[cfg(desktop)]
use tauri::{Emitter, RunEvent};
use tracing_subscriber::EnvFilter;

use crate::commands::AppState;
use crate::domain::controller::TideController;
use crate::domain::portable::PortablePaths;
use crate::domain::profiles::ProfileStore;
use crate::domain::single_instance::UserInstanceGuard;
use crate::shell::config::ConfigStore;
use crate::shell::file_log::{RotatingFileWriter, LOG_MAX_BYTES, LOG_MAX_FILES};
#[cfg(desktop)]
use crate::shell::tray::{
    ensure_main_window, main_window_min_size, persist_window_geometry, setup_tray, sync_tray_state,
    TaskbarThemeWatcher, TrayLifecycle, TraySpec, MAIN_WINDOW_LABEL,
};

#[cfg(desktop)]
const TRAY_SPEC: TraySpec = TraySpec {
    tray_id: "tide07-tray",
    tooltip: "Tide07 — 后台运行中",
    open_label: "打开主窗口",
    quit_label: "彻底退出",
    theme_thread_name: "tide07-tray-theme-watch",
};

const USER_INSTANCE_MUTEX_NAME: &str = "Tide07-SingleInstance-v1";

#[cfg(desktop)]
struct TrayWatcherState(Mutex<Option<TaskbarThemeWatcher>>);

struct InstanceGuardState(#[allow(dead_code)] UserInstanceGuard);

static FILE_LOG: std::sync::OnceLock<RotatingFileWriter> = std::sync::OnceLock::new();

fn finish_file_log() {
    if let Some(writer) = FILE_LOG.get() {
        if let Err(err) = writer.shutdown() {
            eprintln!("failed to flush file log: {err}");
        }
    }
}

fn startup_failed(err: impl std::fmt::Display) -> ! {
    tracing::error!(%err, "应用启动失败");
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(
                owner: *mut std::ffi::c_void,
                text: *const u16,
                title: *const u16,
                flags: u32,
            ) -> i32;
        }
        let title: Vec<_> = "Tide07 启动失败\0".encode_utf16().collect();
        let message: Vec<_> = format!("{err}\0").encode_utf16().collect();
        // SAFETY: both UTF-16 buffers are NUL-terminated and live until the dialog closes.
        unsafe {
            MessageBoxW(std::ptr::null_mut(), message.as_ptr(), title.as_ptr(), 0x10);
        }
    }
    finish_file_log();
    std::process::exit(1)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let env_filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let file_writer = PortablePaths::resolve_from_exe().ok().and_then(|paths| {
        RotatingFileWriter::open(&paths.log_file, LOG_MAX_BYTES, LOG_MAX_FILES).ok()
    });
    if let Some(writer) = file_writer {
        let _ = FILE_LOG.set(writer.clone());
        let _ = tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .with_ansi(false)
            .with_writer(writer)
            .try_init();
    } else {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(env_filter)
            .try_init();
    }

    #[cfg(desktop)]
    let lifecycle = Arc::new(TrayLifecycle::new());
    #[cfg(desktop)]
    let lifecycle_for_run = lifecycle.clone();
    #[cfg(desktop)]
    let lifecycle_for_setup = lifecycle.clone();
    #[cfg(desktop)]
    let lifecycle_for_single_instance = lifecycle.clone();

    #[cfg(desktop)]
    let builder = tauri::Builder::default().plugin(tauri_plugin_single_instance::init(
        move |app, _args, _cwd| {
            let app_for_main = app.clone();
            let lifecycle = lifecycle_for_single_instance.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(state) = app_for_main.try_state::<AppState>() {
                    ensure_main_window(
                        &app_for_main,
                        lifecycle,
                        state.config.clone(),
                        Some(state.paths.webview2_dir.clone()),
                    );
                }
            });
        },
    ));

    #[cfg(not(desktop))]
    let builder = tauri::Builder::default();

    let app = builder
        .setup(move |app| {
            let instance_guard = UserInstanceGuard::acquire(USER_INSTANCE_MUTEX_NAME)
                .unwrap_or_else(|err| startup_failed(err));
            app.manage(InstanceGuardState(instance_guard));

            let paths = Arc::new(
                PortablePaths::resolve_from_exe().unwrap_or_else(|err| startup_failed(err)),
            );
            paths
                .ensure_writable_dirs()
                .unwrap_or_else(|err| startup_failed(err));
            let config = Arc::new(ConfigStore::load_from_dir(paths.data_dir.clone()));
            let profiles = Arc::new(ProfileStore::load(
                paths.profiles_index_file.clone(),
                paths.profiles_dir.clone(),
            ));
            let pinned_core_sha256 = option_env!("TIDE07_CONCORD_SHA256")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            let controller = TideController::new(
                paths.clone(),
                config.clone(),
                profiles,
                pinned_core_sha256,
            );
            controller.bind_state_events(app.handle().clone());
            let boot_recovery = controller.recover_stale_proxy_on_boot();
            if let Err(err) = crate::domain::geo_updater::apply_pending_geo_update(&paths) {
                if crate::domain::geo_updater::get_geo_assets_status(&paths).pending_restart {
                    startup_failed(format!("Geo 事务恢复失败，已保留清单与备份: {err}"));
                }
                tracing::warn!(%err, "discarded invalid Geo staging after restoring previous assets");
            }
            match paths.seed_geo_assets() {
                Ok(n) if n > 0 => {
                    tracing::info!(
                        count = n,
                        "seeded offline Geo assets from bin/ into concord-home/"
                    )
                }
                Ok(_) => {}
                Err(err) => tracing::warn!(%err, "failed to seed offline Geo assets"),
            }
            match crate::domain::ruleset::sync_builtin_ruleset(&paths.concord_ruleset) {
                Ok(true) => {
                    tracing::info!("synced embedded ruleset.yaml into concord-home/")
                }
                Ok(false) => {}
                Err(err) => tracing::warn!(%err, "failed to sync embedded ruleset.yaml"),
            }

            let initial_snap = controller.snapshot();
            let controller_for_boot = controller.clone();
            TideController::spawn_auto_refresh_loop(controller.clone(), app.handle().clone());

            app.manage(AppState {
                config: config.clone(),
                paths: paths.clone(),
                controller,
            });

            #[cfg(desktop)]
            {
                if let Err(err) = lifecycle_for_setup.start_writer(config.clone()) {
                    startup_failed(err);
                }

                let watcher = setup_tray(
                    app.handle(),
                    TRAY_SPEC.clone(),
                    lifecycle_for_setup.clone(),
                    config.clone(),
                    Some(paths.webview2_dir.clone()),
                )
                .unwrap_or_else(|err| {
                    lifecycle_for_setup.finish_writes();
                    startup_failed(err)
                });
                app.manage(TrayWatcherState(Mutex::new(Some(watcher))));
                sync_tray_state(app.handle(), &initial_snap);

                let silent_start = config.get().silent_start;
                if silent_start {
                    let app_handle = app.handle().clone();
                    tauri::async_runtime::spawn(async move {
                        if let Some(snap) = controller_for_boot
                            .maybe_auto_connect_on_silent_boot(boot_recovery)
                            .await
                        {
                            sync_tray_state(&app_handle, &snap);
                            let _ = app_handle.emit("tide://state", &snap);
                        }
                    });
                } else {
                    // `tauri.conf.json` sets `create: false` so the initial WebView2
                    // is created strictly with `<AppDir>/data/webview2` as data_directory.
                    ensure_main_window(
                        app.handle(),
                        lifecycle_for_setup.clone(),
                        config,
                        Some(paths.webview2_dir.clone()),
                    );
                }
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_config,
            commands::set_theme,
            commands::set_ui_scale,
            commands::get_runtime_summary,
            commands::get_controller_state,
            commands::import_subscription,
            commands::refresh_subscription,
            commands::refresh_profile,
            commands::switch_profile,
            commands::rename_profile,
            commands::delete_profile,
            commands::set_pool_mode,
            commands::set_profile_pool_enabled,
            commands::set_auto_refresh,
            commands::connect_proxy,
            commands::disconnect_proxy,
            commands::set_proxy_mode,
            commands::get_proxy_groups,
            commands::select_proxy_node,
            commands::start_traffic_watch,
            commands::stop_traffic_watch,
            commands::start_connection_watch,
            commands::stop_connection_watch,
            commands::close_connections,
            commands::toggle_favorite_node,
            commands::start_delay_test,
            commands::cancel_delay_test,
            commands::get_autostart_status,
            commands::set_autostart_enabled,
            commands::set_silent_start_enabled,
            commands::get_geo_status,
            commands::update_geo_assets,
            commands::probe_exit_ip_info,
            commands::probe_services_status,
            commands::get_service_presets,
            commands::set_service_check_ids,
            commands::set_ipv6_enabled,
            commands::set_personal_rules,
            commands::add_personal_rule,
            commands::check_app_update,
            commands::open_release_url,
        ])
        .build(tauri::generate_context!())
        .unwrap_or_else(|err| startup_failed(err));
    app.run(move |_app_handle, _event| {
        #[cfg(desktop)]
        match _event {
            #[cfg(target_os = "macos")]
            RunEvent::Reopen {
                has_visible_windows: false,
                ..
            } => {
                if let Some(state) = _app_handle.try_state::<AppState>() {
                    ensure_main_window(
                        _app_handle,
                        lifecycle_for_run.clone(),
                        state.config.clone(),
                        Some(state.paths.webview2_dir.clone()),
                    );
                }
            }
            RunEvent::ExitRequested { code, api, .. } => {
                if lifecycle_for_run.should_prevent_exit(code) {
                    api.prevent_exit();
                } else {
                    lifecycle_for_run.mark_quitting();
                    if let (Some(state), Some(win)) = (
                        _app_handle.try_state::<AppState>(),
                        _app_handle.get_webview_window(MAIN_WINDOW_LABEL),
                    ) {
                        let (min_width, min_height) = main_window_min_size(_app_handle);
                        persist_window_geometry(
                            &win,
                            &state.config,
                            &lifecycle_for_run,
                            min_width,
                            min_height,
                        );
                    }
                }
            }
            RunEvent::Exit => {
                if let Some(state) = _app_handle.try_state::<AppState>() {
                    state.controller.shutdown_cleanup_blocking();
                }
                lifecycle_for_run.finish_writes();
                if let Some(state) = _app_handle.try_state::<TrayWatcherState>() {
                    let watcher = state
                        .0
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .take();
                    if let Some(mut watcher) = watcher {
                        watcher.stop();
                    }
                }
                finish_file_log();
            }
            _ => {}
        }
    });
}
