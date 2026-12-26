mod commands;
mod models;
mod scheduler;
mod state;
mod storage;
mod tray;
mod window_win32;

use state::AppState;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};

#[derive(Default)]
struct Geometry {
    position: Option<(i32, i32)>,
    size: Option<(u32, u32)>,
    scheduled: bool,
}

// Coalesce move/resize events. Only geometry fields are applied to the latest
// document, under the same lock as other writes.
fn update_geometry<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>, app: &tauri::AppHandle<R>, saver: Arc<Mutex<Geometry>>, position: bool) {
    let scale = window.scale_factor().unwrap_or(1.0);
    {
        let Ok(mut pending) = saver.lock() else { return };
        if position && window.is_visible().unwrap_or(false) {
            let Ok(pos) = window.inner_position() else { return };
            if pos.x < -30000 || pos.y < -30000 { return; }
            pending.position = Some(((pos.x as f64 / scale).round() as i32, (pos.y as f64 / scale).round() as i32));
        } else if !position {
            let Ok(size) = window.inner_size() else { return };
            if size.width == 0 || size.height == 0 { return; }
            pending.size = Some(((size.width as f64 / scale).round() as u32, (size.height as f64 / scale).round() as u32));
        } else { return; }
        if pending.scheduled { return; }
        pending.scheduled = true;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(800)).await;
        let Ok(mut pending) = saver.lock() else { return };
        pending.scheduled = false;
        let Some(state) = handle.try_state::<AppState>() else { return };
        match state.update(|data| {
            if let Some((x, y)) = pending.position {
                data.settings.window_x = Some(x);
                data.settings.window_y = Some(y);
            }
            if let Some((width, height)) = pending.size {
                data.settings.window_width = width;
                data.settings.window_height = height;
            }
        }) {
            Ok(()) => { pending.position = None; pending.size = None; }
            Err(error) => eprintln!("Could not save window geometry: {error}"),
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let state = AppState::new(storage::load());
    if let Err(error) = state.update(|data| {
        storage::archive_completed_before_today(data, chrono::Utc::now().timestamp_millis())
    }) {
        eprintln!("Could not archive tasks at startup: {error}");
    }
    let data = state.snapshot().expect("initial application state").data;
    let desktop_embedded = data.settings.desktop_embedded;
    let locked = data.settings.locked;
    let (win_x, win_y, win_w, win_h) = (
        data.settings.window_x,
        data.settings.window_y,
        data.settings.window_width,
        data.settings.window_height,
    );

    let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);
    let geometry_saver = Arc::new(Mutex::new(Geometry::default()));

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
            .with_shortcuts([Shortcut::new(
                Some(Modifiers::CONTROL | Modifiers::SHIFT),
                Code::Space,
            )])
            .expect("failed to configure global shortcut")
            .with_handler(move |_app, sc, event| {
                if *sc == shortcut && event.state == ShortcutState::Pressed {
                    if let Some(win) = _app.get_webview_window("main") {
                                        if let Some(state) = _app.try_state::<AppState>() {
                            match state.update(|data| {
                                data.settings.desktop_embedded = false;
                            }) {
                                Ok(()) => {
                                    window_win32::detach_from_desktop(&win);
                                    window_win32::set_pinned(&win, true);
                                    let _ = win.emit("memo://data-changed", ());
                                }
                                Err(error) => eprintln!("Could not detach memo: {error}"),
                            }
                        }
                        window_win32::show_and_focus(&win);
                        let _ = win.emit("memo://focus-input", ());
                    }
                }
            })
            .build(),
        )
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(scheduler::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_data,
            commands::save_data,
            commands::export_data,
            commands::toggle_pin_mode,
            commands::toggle_lock_internal,
            commands::get_shortcut_hint,
            commands::set_autostart,
        ])
        .setup(move |app| {
            // Persist geometry on move/resize (debounced) so restarts restore the last layout.
            if let Some(win) = app.get_webview_window("main") {
                let saver = geometry_saver.clone();
                let handle = app.handle().clone();
                win.on_window_event(move |event| match event {
                    WindowEvent::Moved(_) => {
                        if let Some(w) = handle.get_webview_window("main") {
                            update_geometry(&w, &handle, saver.clone(), true);
                        }
                    }
                    WindowEvent::Resized(_) => {
                        if let Some(w) = handle.get_webview_window("main") {
                            update_geometry(&w, &handle, saver.clone(), false);
                        }
                    }
                    _ => {}
                });
                let _ = win.set_size(tauri::Size::Logical(tauri::LogicalSize {
                    width: win_w as f64,
                    height: win_h as f64,
                }));
                if let (Some(x), Some(y)) = (win_x, win_y) {
                    let _ = win.set_position(tauri::Position::Logical(tauri::LogicalPosition {
                        x: x as f64,
                        y: y as f64,
                    }));
                }
                // Do NOT enable the system Mica/Acrylic backdrop: it is drawn by
                // the DWM compositor and ignores the WebView's CSS background
                // alpha, which makes the opacity slider appear to do nothing.
                // The window is already `transparent: true`, so the front-end CSS
                // (rgba background + backdrop-filter) is the single source of
                // opacity and stays fully user-adjustable.
                window_win32::clear_blur(&win);
                if desktop_embedded {
                    window_win32::embed_in_desktop(&win);
                    window_win32::set_pinned(&win, false);
                } else {
                    window_win32::detach_from_desktop(&win);
                    window_win32::set_pinned(&win, true);
                }
                window_win32::set_locked(&win, locked);

            }
            tray::setup(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running desk-memo");
}
