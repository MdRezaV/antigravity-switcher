use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;
use crate::models::{AppSnapshot, CloseBehavior, ReopenBehavior};
use crate::process::{close_antigravity, detect_antigravity_processes, launch_antigravity};

pub const TRAY_ID: &str = "main-tray";
const PROFILE_PREFIX: &str = "switch-profile:";
const ITEM_OPEN: &str = "tray-open";
const ITEM_LAUNCH: &str = "tray-launch";
const ITEM_SYNC: &str = "tray-sync";
const ITEM_QUIT: &str = "tray-quit";

pub fn build_tray(app: &AppHandle, snapshot: &AppSnapshot) -> tauri::Result<()> {
    let menu = create_menu(app, snapshot)?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("Antigravity Switcher")
        .on_menu_event(|app, event| {
            handle_tray_menu_event(app, event.id().as_ref());
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }

    builder.build(app)?;
    Ok(())
}

pub fn refresh_tray_menu(app: &AppHandle, snapshot: &AppSnapshot) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = create_menu(app, snapshot) {
            let _ = tray.set_menu(Some(menu));
        }
        let active_label = snapshot
            .active_profile_id
            .as_deref()
            .and_then(|id| snapshot.profiles.iter().find(|p| p.id == id))
            .map(|p| format!("Antigravity Switcher — {}", p.name))
            .unwrap_or_else(|| "Antigravity Switcher".to_string());
        let _ = tray.set_tooltip(Some(&active_label));
    }
}

fn create_menu(app: &AppHandle, snapshot: &AppSnapshot) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;

    let header_text = if snapshot.process.running {
        format!(
            "Antigravity: Running ({})",
            snapshot.process.total_count
        )
    } else {
        "Antigravity: Stopped".to_string()
    };
    let header = MenuItem::with_id(app, "tray-status", header_text, false, None::<&str>)?;
    menu.append(&header)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    if snapshot.profiles.is_empty() {
        let empty = MenuItem::with_id(app, "tray-empty", "No profiles yet", false, None::<&str>)?;
        menu.append(&empty)?;
    } else {
        for profile in &snapshot.profiles {
            let is_active = snapshot.active_profile_id.as_deref() == Some(profile.id.as_str());
            let marker = if is_active { "● " } else { "○ " };
            let suffix = if !profile.has_auth {
                " (empty)".to_string()
            } else if snapshot.settings.mask_emails {
                " (signed in)".to_string()
            } else if let Some(email) = &profile.email {
                format!(" — {email}")
            } else {
                " (signed in)".to_string()
            };
            let label = format!("{marker}{}{suffix}", profile.name);
            let item = MenuItem::with_id(
                app,
                format!("{PROFILE_PREFIX}{}", profile.id),
                label,
                true,
                None::<&str>,
            )?;
            menu.append(&item)?;
        }
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        ITEM_LAUNCH,
        "Launch Antigravity",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        ITEM_SYNC,
        "Sync Active Profile",
        true,
        None::<&str>,
    )?)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&MenuItem::with_id(
        app,
        ITEM_OPEN,
        "Open Antigravity Switcher",
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(app, ITEM_QUIT, "Quit", true, None::<&str>)?)?;

    Ok(menu)
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn handle_tray_menu_event(app: &AppHandle, id: &str) {
    match id {
        ITEM_OPEN => show_main_window(app),
        ITEM_QUIT => app.exit(0),
        ITEM_LAUNCH => {
            let cmd = app
                .state::<AppState>()
                .store
                .lock()
                .ok()
                .map(|s| s.data().settings.launch_command.clone())
                .unwrap_or_default();
            if !cmd.trim().is_empty() {
                let _ = launch_antigravity(&cmd);
            }
        }
        ITEM_SYNC => {
            let maybe_snapshot = {
                let state = app.state::<AppState>();
                let res = if let Ok(mut store) = state.store.lock() {
                    let _ = store.sync_active_from_live();
                    Some(store.snapshot(detect_antigravity_processes()))
                } else {
                    None
                };
                res
            };
            if let Some(snapshot) = maybe_snapshot {
                let _ = app.emit("state-changed", &snapshot);
                refresh_tray_menu(app, &snapshot);
            }
        }
        other if other.starts_with(PROFILE_PREFIX) => {
            let target_id = other[PROFILE_PREFIX.len()..].to_string();
            let app_handle = app.clone();
            tauri::async_runtime::spawn(async move {
                handle_tray_profile_switch(&app_handle, target_id).await;
            });
        }
        _ => {}
    }
}

async fn handle_tray_profile_switch(app: &AppHandle, target_id: String) {
    let (close_pref, reopen_pref, launch_cmd) = {
        let state = app.state::<AppState>();
        let Ok(store) = state.store.lock() else {
            return;
        };
        let s = &store.data().settings;
        (s.close_behavior, s.reopen_behavior, s.launch_command.clone())
    };

    let proc_status = detect_antigravity_processes();
    if proc_status.running && close_pref == CloseBehavior::Ask {
        show_main_window(app);
        let _ = app.emit("tray-switch-requested", target_id);
        return;
    }

    if proc_status.running {
        let force = close_pref == CloseBehavior::Force;
        let res = tokio::task::spawn_blocking(move || close_antigravity(force)).await;
        if !matches!(res, Ok(Ok(_))) {
            show_main_window(app);
            let _ = app.emit("tray-switch-requested", target_id);
            return;
        }
    }

    let switch_ok = {
        let state = app.state::<AppState>();
        let Ok(mut store) = state.store.lock() else {
            return;
        };
        store.switch_profile(&target_id).is_ok()
    };

    if switch_ok && reopen_pref == ReopenBehavior::Always && !launch_cmd.trim().is_empty() {
        let _ = launch_antigravity(&launch_cmd);
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    }

    let snapshot = {
        let state = app.state::<AppState>();
        let Ok(store) = state.store.lock() else {
            return;
        };
        store.snapshot(detect_antigravity_processes())
    };
    let _ = app.emit("state-changed", &snapshot);
    refresh_tray_menu(app, &snapshot);
}
