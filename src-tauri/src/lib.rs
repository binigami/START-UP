mod features;
mod platform;
#[cfg(windows)]
mod tray;

use features::notch::{controller, positioning};
#[cfg(windows)]
use {platform::windows::window::Monitor, tauri::Manager};

fn start(app: &tauri::AppHandle) -> Result<(), String> {
    let win = controller::notch_window(app)?;
    positioning::place_top_center(&win)?;
    #[cfg(windows)]
    {
        tray::install(app)?;
        let monitor = Monitor::start(win.clone())?;
        if !app.manage(monitor) {
            return Err("a cursor monitor is already installed".into());
        }
        let monitor = app.state::<Monitor>();
        if let Err(e) = win.show() {
            monitor.stop();
            return Err(format!("show prepared notch: {e}"));
        }
        monitor.visible(true);
        Ok(())
    }
    #[cfg(not(windows))]
    win.show().map_err(|e| format!("show prepared notch: {e}"))
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            controller::notch_connect,
            controller::notch_shape
        ])
        .setup(|app| {
            start(app.handle()).map_err(|error| {
                eprintln!("[notch] startup failed: {error}");
                std::io::Error::other(error).into()
            })
        })
        .build(tauri::generate_context!())
        .expect("failed to build Start Up Notch")
        .run(|_app, _event| {
            #[cfg(windows)]
            if matches!(_event, tauri::RunEvent::Exit) {
                if let Some(monitor) = _app.try_state::<Monitor>() {
                    monitor.stop();
                }
            }
        });
}
