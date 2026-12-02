//! Win32 low-level window control: desktop embedding, pinned mode, always-on-bottom
//! fallback and acrylic/Mica blur. Every operation is best-effort and degrades safely
//! so the widget never becomes invisible or crashes on exotic desktop environments.
//!
//! Design note (multi-monitor + Windows 11 fix):
//! We never call `SetParent` and never set `GWLP_HWNDPARENT` to a desktop host.
//! On multi-monitor setups the desktop `WorkerW` spans the whole virtual screen
//! (negative coordinates when a secondary monitor sits left of the primary), and
//! on Windows 11 owning/reparenting a window into that layer makes it get hidden
//! behind the wallpaper (the "switch to desktop -> window disappears" bug).
//! Instead the window is ALWAYS a plain top-level window and we only:
//!   * keep `WS_EX_TOOLWINDOW` so no taskbar label appears,
//!   * preserve its absolute screen position via `GetWindowRect`,
//!   * place it at `HWND_BOTTOM` / `HWND_TOPMOST` with the original `(x, y)`,
//!   * refresh the frame with `SWP_FRAMECHANGED` so the taskbar label is removed.

use tauri::{Emitter, WebviewWindow};
use window_vibrancy::{clear_acrylic, clear_mica};

#[cfg(windows)]
mod win {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrA, GetWindowRect, SetWindowLongPtrA, SetWindowPos, ShowWindow,
        GWL_EXSTYLE, HWND_BOTTOM, HWND_TOPMOST, SW_SHOW, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WS_EX_TOOLWINDOW,
    };

    pub type RawHwnd = *mut std::ffi::c_void;

    pub fn hwnd_from_raw(raw: RawHwnd) -> HWND {
        HWND(raw)
    }

    /// Absolute screen rect of the window. Returns `None` when it cannot be read.
    pub fn window_rect(hwnd: HWND) -> Option<RECT> {
        unsafe {
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_ok() {
                Some(rect)
            } else {
                None
            }
        }
    }

    pub fn set_style_flags(hwnd: HWND, add: i32, remove: i32) {
        unsafe {
            let cur = GetWindowLongPtrA(hwnd, GWL_EXSTYLE);
            let new = (cur & !(remove as isize)) | (add as isize);
            let _ = SetWindowLongPtrA(hwnd, GWL_EXSTYLE, new);
        }
    }

    /// Place the window at the bottom of the Z order, explicitly restoring the
    /// absolute screen position `(x, y)` so toggling modes never jumps monitors.
    /// `SWP_FRAMECHANGED` refreshes the non-client frame (removes the taskbar
    /// label after an extended-style change). No parent/owner is touched.
    pub fn place_bottom(hwnd: HWND, x: i32, y: i32, frame_changed: bool) {
        unsafe {
            let mut flags = SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            if frame_changed {
                flags |= SWP_FRAMECHANGED;
            }
            let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), x, y, 0, 0, flags);
        }
    }

    pub fn place_topmost(hwnd: HWND, x: i32, y: i32, frame_changed: bool) {
        unsafe {
            let mut flags = SWP_NOSIZE | SWP_SHOWWINDOW;
            if frame_changed {
                flags |= SWP_FRAMECHANGED;
            }
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, 0, 0, flags);
        }
    }

    /// Keep the current position/size but change Z order only (used by set_pinned).
    pub fn reorder(hwnd: HWND, topmost: bool) {
        unsafe {
            let insert_after = if topmost { HWND_TOPMOST } else { HWND_BOTTOM };
            let _ = SetWindowPos(
                hwnd,
                Some(insert_after),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn show_no_activate(hwnd: HWND) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }

    pub fn show(hwnd: HWND) {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }

    pub const EX_TOOLWINDOW: i32 = WS_EX_TOOLWINDOW.0 as i32;
}

#[cfg(windows)]
fn raw_hwnd(win: &WebviewWindow) -> Option<win::RawHwnd> {
    win.hwnd().ok().map(|h| h.0 as win::RawHwnd)
}

/// Disable the system Mica/Acrylic backdrop (DWMWA_SYSTEMBACKDROP_TYPE).
///
/// A system backdrop is painted by the DWM compositor with its own tint and
/// ignores the WebView's CSS background alpha, so leaving it on makes the
/// opacity slider look broken. We keep the window `transparent: true` and let
/// the front-end CSS (rgba background + backdrop-filter) own all transparency.
pub fn clear_blur(win: &WebviewWindow) {
    let _ = clear_mica(win);
    let _ = clear_acrylic(win);
}

/// Enter "desktop" mode: keep the window a plain top-level tool window (no owner,
/// no reparenting, no taskbar label) and place it at the bottom of the Z order
/// at its ORIGINAL absolute screen position. This avoids the Windows 11 wallpaper
/// layer hiding the window.
#[cfg(windows)]
pub fn embed_in_desktop(win: &WebviewWindow) -> bool {
    use win::*;
    let raw = match raw_hwnd(win) {
        Some(h) => h,
        None => return false,
    };
    let hwnd = hwnd_from_raw(raw);
    // Preserve absolute screen position; fall back to (0, 0) if it cannot be read
    // so the window is still shown instead of silently disappearing.
    let (x, y) = match window_rect(hwnd) {
        Some(r) => (r.left, r.top),
        None => (0, 0),
    };

    // Tool window (no taskbar label). Do NOT add WS_EX_NOACTIVATE so the user can
    // still click checkboxes on the desktop widget. No owner/parent is set.
    set_style_flags(hwnd, EX_TOOLWINDOW, 0);
    // Bottom of Z order, explicitly locked to the original screen coordinates.
    place_bottom(hwnd, x, y, true);
    show_no_activate(hwnd);
    true
}

#[cfg(not(windows))]
pub fn embed_in_desktop(_win: &WebviewWindow) -> bool {
    false
}

/// Leave "desktop" mode: keep the tool-window style and pin the window on top
/// at its ORIGINAL absolute screen position. No owner is set or cleared.
#[cfg(windows)]
pub fn detach_from_desktop(win: &WebviewWindow) {
    use win::*;
    if let Some(raw) = raw_hwnd(win) {
        let hwnd = hwnd_from_raw(raw);
        let (x, y) = match window_rect(hwnd) {
            Some(r) => (r.left, r.top),
            None => (0, 0),
        };
        set_style_flags(hwnd, EX_TOOLWINDOW, 0);
        place_topmost(hwnd, x, y, true);
        show(hwnd);
    }
}

#[cfg(not(windows))]
pub fn detach_from_desktop(_win: &WebviewWindow) {}

/// Pin the window on top (true) or send it to the bottom of the Z order (false),
/// preserving its current position and size (no coordinate changes -> no jumps).
pub fn set_pinned(win: &WebviewWindow, pinned: bool) {
    #[cfg(windows)]
    {
        use win::*;
        if let Some(raw) = raw_hwnd(win) {
            reorder(hwnd_from_raw(raw), pinned);
        }
    }
    #[cfg(not(windows))]
    let _ = (win, pinned);
}

/// Hide the window while keeping the process alive in the tray.
pub fn hide(win: &WebviewWindow) {
    let _ = win.hide();
}

/// Show and focus the window (used by the global shortcut and tray).
#[cfg(windows)]
pub fn show_and_focus(win: &WebviewWindow) {
    use win::*;
    if let Some(raw) = raw_hwnd(win) {
        // Ensure the window is visible and can take keyboard input.
        show(hwnd_from_raw(raw));
    }
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
}

#[cfg(not(windows))]
pub fn show_and_focus(win: &WebviewWindow) {
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
}

/// Notify the front-end that lock state changed so it can toggle CSS drag regions.
pub fn set_locked(win: &WebviewWindow, locked: bool) {
    let _ = win.emit("memo://lock-changed", serde_json::json!({ "locked": locked }));
}
