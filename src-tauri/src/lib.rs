mod commands;
mod models;
mod scheduler;
mod storage;
mod tray;
mod window_win32;

use commands::AppState;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};

/// Coalesces frequent window move/resize events into a single disk write.
/// The in-memory `AppState` is always updated immediately; only the disk write
/// is debounced. `pending` guards against spawning duplicate saver threads.
struct GeometrySaveState {
    last: Mutex<Instant>,
    pending: AtomicBool,
}

fn schedule_geometry_save<R: tauri::Runtime>(app: &tauri::AppHandle<R>, saver: Arc<GeometrySaveState>) {
    // Always remember that a write is due; debounce the actual disk I/O.
    saver.pending.store(true, Ordering::SeqCst);
    let now = Instant::now();
    let should_spawn = match saver.last.lock() {
        Ok(mut last) => {
            let due = now.duration_since(*last) >= Duration::from_millis(800);
            if due {
                *last = now;
            }
            due
        }
        Err(_) => false,
    };
    if !should_spawn {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(800)).await;
        if saver.pending.swap(false, Ordering::SeqCst) {
            let snapshot = match handle.try_state::<AppState>() {
                Some(s) => match s.0.lock() {
                    Ok(guard) => guard.clone(),
                    Err(_) => return,
                },
                None => return,
            };
            let _ = storage::save(&snapshot);
        }
    });
}

/// Persist window geometry into `AppState`, ignoring hidden/minimized junk values.
fn update_geometry<R: tauri::Runtime>(window: &tauri::WebviewWindow<R>, app: &tauri::AppHandle<R>, saver: Arc<GeometrySaveState>, position: bool) {
    let scale = window.scale_factor().unwrap_or(1.0);
    let visible_ok = window.is_visible().unwrap_or(false);
    let state = match app.try_state::<AppState>() {
        Some(s) => s,
        None => return,
    };
    {
        let mut guard = match state.0.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        if position && visible_ok {
            if let Ok(pos) = window.inner_position() {
                // Filter out the large negative coordinates Windows reports for minimized windows.
                if pos.x > -30000 && pos.y > -30000 {
                    guard.settings.window_x = Some((pos.x as f64 / scale).round() as i32);
                    guard.settings.window_y = Some((pos.y as f64 / scale).round() as i32);
                }
            }
        } else if !position {
            if let Ok(size) = window.inner_size() {
                if size.width > 0 && size.height > 0 {
                    guard.settings.window_width = (size.width as f64 / scale).round() as u32;
                    guard.settings.window_height = (size.height as f64 / scale).round() as u32;
                }
            }
        }
    }
    schedule_geometry_save(app, saver);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut data = storage::load();
    let archived =
        storage::archive_completed_before_today(&mut data, chrono::Utc::now().timestamp_millis());
    if archived > 0 {
        let _ = storage::save(&data);
    }
    let desktop_embedded = data.settings.desktop_embedded;
    let locked = data.settings.locked;
    let opacity = data.settings.opacity;
    let (win_x, win_y, win_w, win_h) = (
        data.settings.window_x,
        data.settings.window_y,
        data.settings.window_width,
        data.settings.window_height,
    );

    let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space);
    let geometry_saver = Arc::new(GeometrySaveState {
        last: Mutex::new(Instant::now() - Duration::from_secs(1)),
        pending: AtomicBool::new(false),
    });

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
                        // Read desktop-embedded state from AppState (single source of truth).
                        let was_embedded = match _app.try_state::<AppState>() {
                            Some(s) => match s.0.lock() {
                                Ok(g) => g.settings.desktop_embedded,
                                Err(_) => false,
                            },
                            None => false,
                        };
                        // When in desktop (bottom-of-Z) mode, detach + pin first so
                        // the window is visible and can take keyboard focus. Both
                        // operations preserve the original absolute screen position.
                        if was_embedded {
                            window_win32::detach_from_desktop(&win);
                            window_win32::set_pinned(&win, true);
                            if let Some(s) = _app.try_state::<AppState>() {
                                if let Ok(mut g) = s.0.lock() {
                                    g.settings.desktop_embedded = false;
                                    let _ = storage::save(&g);
                                }
                            }
                            let _ = win.emit(
                                "memo://pin-state-changed",
                                serde_json::json!({ "pinned": true }),
                            );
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
        .manage(AppState(std::sync::Mutex::new(data)))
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
                let _ = win.emit(
                    "memo://opacity-changed",
                    serde_json::json!({ "opacity": opacity }),
                );
            }
            tray::setup(app.handle())?;
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running desk-memo");
}
