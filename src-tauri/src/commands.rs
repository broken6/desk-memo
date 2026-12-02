//! Tauri commands invoked from the web front-end.

use crate::models::AppData;
use crate::{storage, window_win32};
use tauri::{AppHandle, Manager, State};
use std::sync::Mutex;

pub struct AppState(pub Mutex<AppData>);

/// Read the entire document (tasks + history + settings).
#[tauri::command]
pub fn get_data(state: State<'_, AppState>) -> Result<AppData, String> {
    let data = state.0.lock().map_err(|e| e.to_string())?;
    Ok(data.clone())
}

/// Replace the whole document with the front-end's copy and persist it.
#[tauri::command]
pub fn save_data(data: AppData, state: State<'_, AppState>) -> Result<(), String> {
    let mut guard = state.0.lock().map_err(|e| e.to_string())?;
    *guard = data;
    storage::save(&guard)
}

/// Export a JSON or Markdown backup into the data directory.
#[tauri::command]
pub fn export_data(state: State<'_, AppState>, format: String) -> Result<String, String> {
    let data = state.0.lock().map_err(|e| e.to_string())?;
    let path = storage::export_backup(&data, &format)?;
    Ok(path.to_string_lossy().to_string())
}

/// Toggle between "pinned on top" and "embedded in desktop wallpaper".
#[tauri::command]
pub fn toggle_pin_mode(app: AppHandle) -> Result<bool, String> {
    let mut data = storage::load();
    let new_desktop = !data.settings.desktop_embedded;
    data.settings.desktop_embedded = new_desktop;
    storage::save(&data)?;
    if let Some(win) = app.get_webview_window("main") {
        if new_desktop {
            window_win32::embed_in_desktop(&win);
            window_win32::set_pinned(&win, false);
        } else {
            window_win32::detach_from_desktop(&win);
            window_win32::set_pinned(&win, true);
        }
    }
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut guard) = state.0.lock() {
            guard.settings.desktop_embedded = new_desktop;
        }
    }
    Ok(new_desktop)
}

/// Toggle the window lock and notify the front-end.
#[tauri::command]
pub fn toggle_lock_internal(app: AppHandle) -> Result<bool, String> {
    let mut data = storage::load();
    data.settings.locked = !data.settings.locked;
    let locked = data.settings.locked;
    storage::save(&data)?;
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut guard) = state.0.lock() {
            guard.settings.locked = locked;
        }
    }
    if let Some(win) = app.get_webview_window("main") {
        window_win32::set_locked(&win, locked);
    }
    Ok(locked)
}

/// Set the global shortcut registration state display string (no-op stub used by UI).
#[tauri::command]
pub fn get_shortcut_hint() -> String {
    "Ctrl + Shift + Space".to_string()
}

/// Enable or disable Windows startup launch at runtime.
#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let autolaunch = app.autolaunch();
    if enabled {
        autolaunch.enable().map_err(|e| e.to_string())?;
    } else {
        autolaunch.disable().map_err(|e| e.to_string())?;
    }
    let mut data = storage::load();
    data.settings.autostart = enabled;
    storage::save(&data)?;
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(mut guard) = state.0.lock() {
            guard.settings.autostart = enabled;
        }
    }
    Ok(())
}
