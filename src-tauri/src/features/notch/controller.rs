//! The expand/collapse controller.
//!
//! Matches Demo/dalu.py: the OS window stays a fixed transparent canvas and
//! Win32 `SetWindowRgn` combines a flat top strip (preserving both concave ears)
//! with a rounded bottom rectangle (`RGN_OR`), so the ears and shadows are never
//! sliced on open or close while everything outside passes clicks straight through.

use tauri::{AppHandle, Manager, WebviewWindow};

use super::behavior::NotchBox;

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;

    const RGN_OR: i32 = 2;

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> *mut c_void;
        fn CreateRoundRectRgn(
            x1: i32,
            y1: i32,
            x2: i32,
            y2: i32,
            w: i32,
            h: i32,
        ) -> *mut c_void;
        fn CombineRgn(hrgn_dest: *mut c_void, hrgn_src1: *mut c_void, hrgn_src2: *mut c_void, mode: i32) -> i32;
        fn DeleteObject(ho: *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn SetWindowRgn(hwnd: *mut c_void, hrgn: *mut c_void, redraw: i32) -> i32;
    }

    #[link(name = "psapi")]
    extern "system" {
        fn EmptyWorkingSet(h_process: isize) -> i32;
    }

    /// Exact port of Demo/dalu.py `_set_window_region`:
    /// Combine a top strip (`0..top_h`) with a rounded rect (`0..bottom`) via `RGN_OR`
    /// so the concave top ears are never clipped off.
    pub unsafe fn set_notch_region(
        hwnd: *mut c_void,
        left: i32,
        right: i32,
        bottom: i32,
        top_h: i32,
        diameter: i32,
    ) {
        let d = diameter.max(4);
        let hrgn_top = CreateRectRgn(left, 0, right, top_h.clamp(1, bottom));
        let hrgn_round = CreateRoundRectRgn(left, 0, right, bottom, d, d);
        let hrgn_final = CreateRectRgn(0, 0, 0, 0);
        if hrgn_top.is_null() || hrgn_round.is_null() || hrgn_final.is_null() {
            if !hrgn_top.is_null() { DeleteObject(hrgn_top); }
            if !hrgn_round.is_null() { DeleteObject(hrgn_round); }
            if !hrgn_final.is_null() { DeleteObject(hrgn_final); }
            return;
        }
        CombineRgn(hrgn_final, hrgn_top, hrgn_round, RGN_OR);
        DeleteObject(hrgn_top);
        DeleteObject(hrgn_round);
        if SetWindowRgn(hwnd, hrgn_final, 1) == 0 {
            DeleteObject(hrgn_final);
        }
    }

    /// Ask Windows to reclaim cold working-set pages when collapsing to idle.
    pub unsafe fn trim_memory() {
        EmptyWorkingSet(-1isize);
    }
}

/// Apply the Win32 hit-test region for `state` (`"idle"` or `"expanded"`).
pub fn apply_region(win: &WebviewWindow, state: &str) {
    let Some(notch) = NotchBox::for_state(state) else {
        return;
    };
    #[cfg(windows)]
    {
        let Ok(hwnd) = win.hwnd() else {
            return;
        };
        let scale = win.scale_factor().unwrap_or(1.0);
        let (l, _t, r, b) = notch.region_rect();
        let left = (l * scale).floor() as i32;
        let right = (r * scale).ceil() as i32;
        let bottom = (b * scale).ceil() as i32;
        let top_h = (notch.e.max(18.0) * scale).round() as i32;
        let diameter = (notch.r * 2.0 * scale).round() as i32;
        unsafe {
            win32::set_notch_region(hwnd.0, left, right, bottom, top_h, diameter);
            if state != "expanded" {
                win32::trim_memory();
            }
        }
    }
}

/// Frontend IPC command called on hover expand/collapse.
#[tauri::command]
pub fn notch_state(app: AppHandle, state: String) {
    let Some(win) = app.get_webview_window("notch") else {
        return;
    };
    win.set_always_on_top(true).ok();
    apply_region(&win, &state);
}
