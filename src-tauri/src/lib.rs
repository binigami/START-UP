mod features;
mod media;
mod platform;
mod preferences;
mod settings;
mod shells;
#[cfg(windows)]
mod tray;

use features::notch::controller;
use tauri::Manager;

fn start(app: &tauri::AppHandle) -> Result<(), String> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("app config directory: {e}"))?
        .join("settings.json");
    let saved = settings::load(&path).map_err(|e| format!("load settings: {e}"))?;
    app.manage(settings::Store {
        path,
        current: std::sync::Mutex::new(saved.clone()),
    });
    media::on_start(app, &saved);
    let desktop = shells::Desktop::start(app, &saved)?;
    app.manage(desktop);
    #[cfg(windows)]
    tray::install(app)?;
    app.state::<shells::Desktop>().refresh(app, &saved, None)
}

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            media::pick_live_video,
            media::clear_live_video,
            media::live_video_source,
            controller::shell_layout,
            controller::shell_ready,
            controller::shell_geometry,
            controller::shell_drag,
            controller::shell_action,
            preferences::settings_patch,
            preferences::settings_path,
            preferences::list_monitors,
            preferences::reset_bar_position,
            preferences::reset_dock_position,
            preferences::pulse_dock_preview,
            preferences::settings_get,
            preferences::settings_save,
            preferences::settings_reset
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
            if matches!(_event, tauri::RunEvent::Exit) {
                if let Some(monitor) = _app.try_state::<shells::Desktop>() {
                    monitor.stop();
                }
            }
        });
}
