//! Top-center monitor positioning for the notch window.

use tauri::{LogicalPosition, WebviewWindow};

/// Place the window's top edge on the monitor's top edge, horizontally centered.
/// `win_w` is the current window width in logical (CSS) pixels.
pub fn place_top_center(win: &WebviewWindow, win_w: f64) {
    // `current_monitor()` -> Result<Option<Monitor>>; `.ok().flatten()` -> Option<Monitor>.
    let Some(monitor) = win.current_monitor().ok().flatten()
        .or_else(|| win.primary_monitor().ok().flatten())
    else {
        return;
    };

    let scale = monitor.scale_factor();
    let pos = monitor.position(); // &PhysicalPosition<i32>
    let size = monitor.size(); // &PhysicalSize<u32>

    let mon_x = pos.x as f64 / scale;
    let mon_y = pos.y as f64 / scale;
    let mon_w = size.width as f64 / scale;

    let x = mon_x + (mon_w - win_w) / 2.0;
    // Pass a logical position; Tauri converts to physical with the monitor scale factor.
    let _ = win.set_position(LogicalPosition::new(x, mon_y));
}
