//! Right-click menu for the Windows notification area; hiding never quits the app.
use crate::preferences::change;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle,
};

pub fn install(app: &AppHandle) -> Result<(), String> {
    let item = |id: &'static str, title: &'static str| {
        MenuItem::with_id(app, id, title, true, None::<&str>)
            .map_err(|e| format!("create tray item '{title}': {e}"))
    };
    let show = item("notch-show", "Show Notch / Island")?;
    let hide = item("notch-hide", "Hide Notch / Island")?;
    let dock_show = item("dock-show", "Show Floating Dock")?;
    let dock_hide = item("dock-hide", "Hide Floating Dock")?;
    let restore_tb = item("taskbar-restore-native", "Restore Native Taskbar")?;
    let settings = item("notch-settings", "Settings...")?;
    let quit = item("notch-quit", "Quit")?;
    let menu = Menu::with_items(
        app,
        &[&show, &hide, &dock_show, &dock_hide, &restore_tb, &settings, &quit],
    )
    .map_err(|e| format!("create tray menu: {e}"))?;
    // tauri-build embeds icons/icon.ico as the Windows application icon.
    let icon = app
        .default_window_icon()
        .ok_or_else(|| "missing application icon resource (src-tauri/icons/icon.ico)".to_owned())?;
    TrayIconBuilder::with_id("notch-tray")
        .tooltip("Start Up Notch")
        .icon(icon.clone())
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            let result = match event.id.as_ref() {
                "notch-settings" => crate::preferences::open(app),
                "notch-show" | "notch-hide" | "dock-show" | "dock-hide" => {
                    let id = event.id.as_ref().to_string();
                    change(
                        app,
                        move |s| {
                            let mut n = s.clone();
                            match id.as_str() {
                                "notch-show" => n.bar_enabled = true,
                                "notch-hide" => n.bar_enabled = false,
                                "dock-show" => n.dock_enabled = true,
                                _ => n.dock_enabled = false,
                            };
                            Ok(n)
                        },
                        None,
                    )
                    .map(|_| ())
                }
                "taskbar-restore-native" => crate::taskbar::restore_native_taskbar_action(app),
                "notch-quit" => {
                    crate::taskbar::begin_shutdown();
                    crate::taskbar::restore_native_taskbar_and_workarea_sync(app);
                    crate::taskbar::stop(app);
                    app.exit(0);
                    return;
                }
                _ => return,
            };
            if let Err(error) = result {
                eprintln!("[notch] tray action {} failed: {error}", event.id.as_ref());
            }
        })
        .build(app)
        .map_err(|e| format!("install tray icon: {e}"))?;
    // build() registers this icon with Tauri's app-wide resource table.
    Ok(())
}
