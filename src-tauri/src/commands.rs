//! Tauri commands invoked from the web front-end.

use crate::models::AppData;
use crate::state::{AppState, SaveResult, Snapshot};
use crate::{storage, window_win32};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
pub fn get_data(state: State<'_, AppState>) -> Result<Snapshot, String> {
    state.snapshot()
}

#[tauri::command]
pub fn save_data(revision: u64, data: AppData, state: State<'_, AppState>) -> Result<SaveResult, String> {
    state.compare_and_save(revision, data)
}

#[tauri::command]
pub fn export_data(state: State<'_, AppState>, format: String) -> Result<String, String> {
    let path = storage::export_backup(&state.snapshot()?.data, &format)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn toggle_pin_mode(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let embedded = state.update(|data| {
        data.settings.desktop_embedded = !data.settings.desktop_embedded;
        data.settings.desktop_embedded
    })?;
    if let Some(win) = app.get_webview_window("main") {
        if embedded {
            window_win32::embed_in_desktop(&win);
        } else {
            window_win32::detach_from_desktop(&win);
        }
        window_win32::set_pinned(&win, !embedded);
    }
    let _ = app.emit("memo://data-changed", ());
    Ok(())
}

#[tauri::command]
pub fn toggle_lock_internal(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let locked = state.update(|data| {
        data.settings.locked = !data.settings.locked;
        data.settings.locked
    })?;
    if let Some(win) = app.get_webview_window("main") {
        window_win32::set_locked(&win, locked);
    }
    let _ = app.emit("memo://data-changed", ());
    Ok(())
}

#[tauri::command]
pub fn get_shortcut_hint() -> String {
    "Ctrl + Shift + Space".to_string()
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, state: State<'_, AppState>, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let autolaunch = app.autolaunch();
    let previous = autolaunch.is_enabled().map_err(|e| e.to_string())?;
    if enabled { autolaunch.enable() } else { autolaunch.disable() }.map_err(|e| e.to_string())?;
    if let Err(error) = state.update(|data| data.settings.autostart = enabled) {
        let rollback = if previous { autolaunch.enable() } else { autolaunch.disable() };
        return Err(match rollback {
            Ok(()) => error,
            Err(rollback_error) => format!("{error}; autostart rollback failed: {rollback_error}"),
        });
    }
    let _ = app.emit("memo://data-changed", ());
    Ok(())
}
