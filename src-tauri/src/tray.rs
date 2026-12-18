//! Right-click menu for the Windows notification area; hiding never quits the app.
use crate::features::notch::controller::notch_window;
use crate::platform::windows::window::Monitor;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager,
};

pub fn install(app: &AppHandle) -> Result<(), String> {
    let item = |id: &'static str, title: &'static str| {
        MenuItem::with_id(app, id, title, true, None::<&str>)
            .map_err(|e| format!("create tray item '{title}': {e}"))
    };
    let show = item("notch-show", "Show Notch")?;
    let hide = item("notch-hide", "Hide Notch")?;
    let quit = item("notch-quit", "Quit")?;
    let menu = Menu::with_items(app, &[&show, &hide, &quit])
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
                "notch-show" => notch_window(app).and_then(|win| {
                    let monitor = app
                        .try_state::<Monitor>()
                        .ok_or("cursor monitor not installed")?;
                    win.show().map_err(|e| e.to_string())?;
                    monitor.visible(true);
                    Ok(())
                }),
                "notch-hide" => notch_window(app).and_then(|win| {
                    let monitor = app
                        .try_state::<Monitor>()
                        .ok_or("cursor monitor not installed")?;
                    win.hide().map_err(|e| e.to_string())?;
                    monitor.visible(false);
                    Ok(())
                }),
                "notch-quit" => {
                    if let Some(monitor) = app.try_state::<Monitor>() {
                        monitor.stop();
                    }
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
