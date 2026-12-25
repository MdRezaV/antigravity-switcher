use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, State};

use crate::auth_file::expand_tilde;
use crate::models::{
    AppSnapshot, CreateProfileMode, ProcessStatus, Profile, Settings, SwitchResult, SyncOutcome,
};
use crate::process::{close_antigravity, detect_antigravity_processes, launch_antigravity};
use crate::store::ProfileStore;
use crate::tray::refresh_tray_menu;

pub struct AppState {
    pub store: Mutex<ProfileStore>,
}

fn lock_store<'a>(state: &'a State<'a, AppState>) -> Result<std::sync::MutexGuard<'a, ProfileStore>, String> {
    state
        .store
        .lock()
        .map_err(|_| "Internal state lock poisoned".to_string())
}

fn emit_and_refresh_tray(app: &AppHandle, snapshot: &AppSnapshot) {
    let _ = app.emit("state-changed", snapshot);
    refresh_tray_menu(app, snapshot);
}

#[tauri::command]
pub fn get_state(state: State<AppState>) -> Result<AppSnapshot, String> {
    let mut store = lock_store(&state)?;
    let _ = store.sync_active_from_live();
    let process = detect_antigravity_processes();
    Ok(store.snapshot(process))
}

#[tauri::command]
pub fn sync_active_profile(
    app: AppHandle,
    state: State<AppState>,
) -> Result<(SyncOutcome, AppSnapshot), String> {
    let (outcome, snapshot) = {
        let mut store = lock_store(&state)?;
        let outcome = store.sync_active_from_live().map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        let snapshot = store.snapshot(process);
        (outcome, snapshot)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok((outcome, snapshot))
}

#[tauri::command]
pub fn overwrite_active_profile_from_live(
    app: AppHandle,
    state: State<AppState>,
) -> Result<(SyncOutcome, AppSnapshot), String> {
    let (outcome, snapshot) = {
        let mut store = lock_store(&state)?;
        let outcome = store
            .overwrite_active_from_live()
            .map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        let snapshot = store.snapshot(process);
        (outcome, snapshot)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok((outcome, snapshot))
}

#[tauri::command]
pub fn create_profile(
    app: AppHandle,
    state: State<AppState>,
    name: String,
    note: String,
    mode: CreateProfileMode,
) -> Result<(Profile, AppSnapshot), String> {
    let (profile, snapshot) = {
        let mut store = lock_store(&state)?;
        let profile = store
            .create_profile(name, note, mode)
            .map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        let snapshot = store.snapshot(process);
        (profile, snapshot)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok((profile, snapshot))
}

#[tauri::command]
pub fn update_profile(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    name: String,
    note: String,
) -> Result<(Profile, AppSnapshot), String> {
    let (profile, snapshot) = {
        let mut store = lock_store(&state)?;
        let profile = store
            .update_profile(&id, name, note)
            .map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        let snapshot = store.snapshot(process);
        (profile, snapshot)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok((profile, snapshot))
}

#[tauri::command]
pub fn import_auth_into_profile(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    path: String,
) -> Result<(Profile, AppSnapshot), String> {
    let (profile, snapshot) = {
        let mut store = lock_store(&state)?;
        let profile = store
            .import_auth_into_profile(&id, &path)
            .map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        let snapshot = store.snapshot(process);
        (profile, snapshot)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok((profile, snapshot))
}

#[tauri::command]
pub fn clear_profile_auth(
    app: AppHandle,
    state: State<AppState>,
    id: String,
    clear_live_if_active: bool,
) -> Result<(Profile, AppSnapshot), String> {
    let (profile, snapshot) = {
        let mut store = lock_store(&state)?;
        let profile = store
            .clear_profile_auth(&id, clear_live_if_active)
            .map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        let snapshot = store.snapshot(process);
        (profile, snapshot)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok((profile, snapshot))
}

#[tauri::command]
pub fn delete_profile(
    app: AppHandle,
    state: State<AppState>,
    id: String,
) -> Result<AppSnapshot, String> {
    let snapshot = {
        let mut store = lock_store(&state)?;
        store.delete_profile(&id).map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        store.snapshot(process)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn switch_profile(
    app: AppHandle,
    state: State<'_, AppState>,
    target_id: String,
    close_running: bool,
    force_close: bool,
    reopen: bool,
) -> Result<SwitchResult, String> {
    // 1. Check / close Antigravity off the store lock so we don't block other reads.
    let mut proc_status = detect_antigravity_processes();
    if proc_status.running {
        if !close_running {
            return Err(format!(
                "ANTIGRAVITY_RUNNING:Antigravity is currently running ({} process(es)). Close it before switching profiles.",
                proc_status.total_count
            ));
        }
        proc_status = tokio::task::spawn_blocking(move || close_antigravity(force_close))
            .await
            .map_err(|e| format!("Failed waiting for Antigravity close task: {e}"))?
            .map_err(|e| format!("{e:#}"))?;
    }

    // 2. Perform atomic auth swap.
    let (outcome, launch_cmd) = {
        let mut store = lock_store(&state)?;
        let outcome = store
            .switch_profile(&target_id)
            .map_err(|e| format!("{e:#}"))?;
        let cmd = store.data().settings.launch_command.clone();
        (outcome, cmd)
    };

    // 3. Optionally relaunch Antigravity.
    let mut reopened = false;
    if reopen && !launch_cmd.trim().is_empty() {
        launch_antigravity(&launch_cmd).map_err(|e| format!("{e:#}"))?;
        reopened = true;
        // Brief pause so process status reflects the newly launched app cleanly.
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        proc_status = detect_antigravity_processes();
    }

    let snapshot = {
        let store = lock_store(&state)?;
        store.snapshot(proc_status)
    };
    emit_and_refresh_tray(&app, &snapshot);

    Ok(SwitchResult {
        snapshot,
        switched_to_empty: outcome.switched_to_empty,
        reopened,
        backup_created: outcome.backup_created,
    })
}

#[tauri::command]
pub fn check_antigravity_processes() -> ProcessStatus {
    detect_antigravity_processes()
}

#[tauri::command]
pub async fn stop_antigravity(
    app: AppHandle,
    state: State<'_, AppState>,
    force: bool,
) -> Result<AppSnapshot, String> {
    let proc_status = tokio::task::spawn_blocking(move || close_antigravity(force))
        .await
        .map_err(|e| format!("Close task failed: {e}"))?
        .map_err(|e| format!("{e:#}"))?;
    let snapshot = {
        let store = lock_store(&state)?;
        store.snapshot(proc_status)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn start_antigravity(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSnapshot, String> {
    let launch_cmd = {
        let store = lock_store(&state)?;
        store.data().settings.launch_command.clone()
    };
    launch_antigravity(&launch_cmd).map_err(|e| format!("{e:#}"))?;
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    let proc_status = detect_antigravity_processes();
    let snapshot = {
        let store = lock_store(&state)?;
        store.snapshot(proc_status)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn update_settings(
    app: AppHandle,
    state: State<AppState>,
    settings: Settings,
) -> Result<AppSnapshot, String> {
    let snapshot = {
        let mut store = lock_store(&state)?;
        store
            .update_settings(settings)
            .map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        store.snapshot(process)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub fn export_profile_auth(
    state: State<AppState>,
    id: String,
    destination: String,
) -> Result<(), String> {
    let store = lock_store(&state)?;
    let dest = PathBuf::from(expand_tilde(&destination));
    store
        .export_profile_auth(&id, &dest)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn export_backup(state: State<AppState>, destination: String) -> Result<usize, String> {
    let store = lock_store(&state)?;
    let dest = PathBuf::from(expand_tilde(&destination));
    store
        .export_backup_bundle(&dest)
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
pub fn import_backup(
    app: AppHandle,
    state: State<AppState>,
    source: String,
) -> Result<(usize, AppSnapshot), String> {
    let (count, snapshot) = {
        let mut store = lock_store(&state)?;
        let src = PathBuf::from(expand_tilde(&source));
        let count = store
            .import_backup_bundle(&src)
            .map_err(|e| format!("{e:#}"))?;
        let process = detect_antigravity_processes();
        let snapshot = store.snapshot(process);
        (count, snapshot)
    };
    emit_and_refresh_tray(&app, &snapshot);
    Ok((count, snapshot))
}
