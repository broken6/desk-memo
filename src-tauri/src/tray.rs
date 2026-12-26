//! System tray icon and menu events.

use crate::{commands, state::AppState, window_win32};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WebviewWindow,
};

const MAIN_LABEL: &str = "main";

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN_LABEL)
}

/// Build the tray icon. Call once during setup.
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "显示 / 隐藏", true, None::<&str>)?;
    let toggle_pin = MenuItem::with_id(app, "toggle_pin", "切换置顶 / 贴桌面", true, None::<&str>)?;
    let toggle_lock = MenuItem::with_id(app, "toggle_lock", "锁定窗口位置", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "打开设置", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show, &toggle_pin, &toggle_lock, &settings, &sep, &quit])?;

    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| tauri::Error::AssetNotFound("default icon".into()))?;

    TrayIconBuilder::with_id("desk-memo-tray")
        .icon(icon)
        .menu(&menu)
        .tooltip("Desk Memo")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(win) = main_window(app) {
                    if win.is_visible().unwrap_or(false) {
                        window_win32::hide(&win);
                    } else {
                        window_win32::show_and_focus(&win);
                    }
                }
            }
            "toggle_pin" | "toggle_lock" => {
                if let Some(state) = app.try_state::<AppState>() {
                    let result = if event.id.as_ref() == "toggle_pin" {
                        commands::toggle_pin_mode(app.clone(), state)
                    } else {
                        commands::toggle_lock_internal(app.clone(), state)
                    };
                    if let Err(error) = result {
                        eprintln!("Could not save window setting: {error}");
                        let _ = app.emit("memo://save-failed", error);
                    }
                }
            }
            "settings" => {
                if let Some(win) = main_window(app) {
                    window_win32::show_and_focus(&win);
                    let _ = win.emit("memo://open-settings", ());
                }
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(win) = tray.app_handle().get_webview_window(MAIN_LABEL) {
                    if win.is_visible().unwrap_or(false) {
                        window_win32::hide(&win);
                    } else {
                        window_win32::show_and_focus(&win);
                    }
                }
            }
        })
        .build(app)?;
    Ok(())
}
