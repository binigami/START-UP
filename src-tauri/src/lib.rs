mod features;

use features::notch::{behavior, controller, positioning};
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![controller::notch_state])
        .setup(|app| {
            // Fixed transparent canvas pinned once at top-center; SetWindowRgn
            // clips click/hover to the idle pill without resizing the HWND.
            if let Some(win) = app.get_webview_window("notch") {
                win.set_always_on_top(true).ok();
                positioning::place_top_center(&win, behavior::CANVAS_W);
                controller::apply_region(&win, "idle");
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run Start Up Notch");
}
