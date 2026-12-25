mod auth_file;
mod commands;
mod models;
mod process;
mod store;
mod tray;

use std::sync::Mutex;
use std::time::Duration;

use tauri::{Emitter, Manager};

use crate::auth_file::{default_config_dir, detect_default_settings};
use crate::commands::AppState;
use crate::process::detect_antigravity_processes;
use crate::store::ProfileStore;
use crate::tray::{build_tray, refresh_tray_menu};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config_dir = default_config_dir().expect("Failed to determine config directory");
    let default_settings = detect_default_settings();
    let store = ProfileStore::load_or_init(config_dir, default_settings)
        .expect("Failed to initialize profile store");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            store: Mutex::new(store),
        })
        .setup(|app| {
            let handle = app.handle().clone();
            let initial_snapshot = {
                let state = handle.state::<AppState>();
                let mut guard = state.store.lock().unwrap();
                let _ = guard.sync_active_from_live();
                guard.snapshot(detect_antigravity_processes())
            };

            if let Err(err) = build_tray(&handle, &initial_snapshot) {
                eprintln!("Tray icon setup skipped: {err}");
            }

            // Background watcher: polls every 2 seconds for manual logins in Antigravity
            // and process start/stop changes, automatically saving new auth files to the
            // currently active profile and keeping the UI + tray in sync.
            let watcher_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut last_live_sha = initial_snapshot.live_auth.sha256.clone();
                let mut last_live_exists = initial_snapshot.live_auth.exists;
                let mut last_process = initial_snapshot.process.clone();

                let mut ticker = tokio::time::interval(Duration::from_secs(2));
                loop {
                    ticker.tick().await;

                    let proc_now = detect_antigravity_processes();
                    let (maybe_snapshot, sync_message) = {
                        let state = watcher_handle.state::<AppState>();
                        let Ok(mut guard) = state.store.lock() else {
                            continue;
                        };

                        let sync = guard.sync_active_from_live().ok();
                        let sync_changed = sync.as_ref().map(|s| s.changed).unwrap_or(false);
                        let sync_msg = sync.and_then(|s| if s.changed { s.message } else { None });
                        let live_now = guard.inspect_live_auth();

                        let changed = sync_changed
                            || live_now.exists != last_live_exists
                            || live_now.sha256 != last_live_sha
                            || proc_now != last_process;

                        if changed {
                            last_live_exists = live_now.exists;
                            last_live_sha = live_now.sha256.clone();
                            last_process = proc_now.clone();
                            (Some(guard.snapshot(proc_now)), sync_msg)
                        } else {
                            (None, None)
                        }
                    };

                    if let Some(snapshot) = maybe_snapshot {
                        let _ = watcher_handle.emit("state-changed", &snapshot);
                        refresh_tray_menu(&watcher_handle, &snapshot);
                        if let Some(msg) = sync_message {
                            let _ = watcher_handle.emit("auto-sync-notice", msg);
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::sync_active_profile,
            commands::overwrite_active_profile_from_live,
            commands::create_profile,
            commands::update_profile,
            commands::import_auth_into_profile,
            commands::clear_profile_auth,
            commands::delete_profile,
            commands::switch_profile,
            commands::check_antigravity_processes,
            commands::stop_antigravity,
            commands::start_antigravity,
            commands::update_settings,
            commands::export_profile_auth,
            commands::export_backup,
            commands::import_backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Antigravity Switcher");
}
