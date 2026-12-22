//! Start Up Notch — Rust + Tauri 2 backend

mod features;
pub mod commands;
pub mod core;

use core::paths::DataPaths;
use core::settings::init_settings;
use commands::settings::*;
use commands::system::*;
use commands::clipboard::*;
use commands::files::*;
use features::notch::{behavior, controller, positioning};
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            // Settings
            settings_get,
            settings_patch,
            settings_reset,
            settings_export,
            settings_import,
            settings_check_update,
            settings_apply_update,
            settings_open_data_folder,
            settings_open_log_folder,
            settings_restart_app,
            settings_autostart,
            settings_check_autostart,
            // Settings window
            settings_open,
            settings_close,
            // Shelf / Files
            shelf_list,
            shelf_open,
            shelf_remove,
            shelf_clear,
            // To-Do
            todo_list,
            todo_add,
            todo_toggle,
            todo_remove,
            // Clipboard history
            clip_list,
            clip_copy,
            clip_clear,
            // System controls (Control Center)
            sys_state,
            sys_volume_set,
            sys_mute_set,
            sys_brightness_set,
            sys_wifi_set,
            sys_bt_set,
            power_action,
            sys_capture,
            // Notch
            controller::notch_state,
        ])
        .setup(|app| {
            let paths = DataPaths::new(app.handle())?;
            init_settings(&paths)?;

            if let Some(win) = app.get_webview_window("notch") {
                win.set_always_on_top(true).ok();
                positioning::place_top_center(&win, behavior::CANVAS_W);
                controller::apply_region(&win, "idle");
            }

            // Record whatever the user copies anywhere on the system.
            start_clipboard_watch(app.handle().clone());

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run Start Up Notch");
}
