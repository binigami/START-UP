//! Durable settings + targeted native updates. Renderer mutations have explicit caller checks.
use crate::{
    features::notch::positioning::Shell,
    settings::{self, Placement, Settings, Store},
    shells::{self, Desktop, MonitorInfo},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
pub(crate) fn settings_only(win: &WebviewWindow) -> Result<(), String> {
    if win.label() == "settings" {
        Ok(())
    } else {
        Err("settings window required".into())
    }
}
// Serialize native lifecycle transitions on the Tauri UI dispatcher, not a mutex
// held around WebView evaluation. Concurrent tray/menu/Settings/drag commits can
// never publish an older snapshot after a newer commit. Wry dispatches inline
// when already on the UI thread; this mirrors Tauri's own blocking dispatcher.
pub fn on_main<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&AppHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let a = app.clone();
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let _ = tx.send(f(&a));
    })
    .map_err(|e| e.to_string())?;
    rx.recv()
        .map_err(|_| "desktop dispatcher stopped".to_string())?
}
pub fn change(
    app: &AppHandle,
    update: impl FnOnce(&Settings) -> Result<Settings, String> + Send + 'static,
    glide: Option<Shell>,
) -> Result<Settings, String> {
    on_main(app, move |a| change_on_main(a, update, glide))
}
pub(crate) fn change_on_main(
    app: &AppHandle,
    update: impl FnOnce(&Settings) -> Result<Settings, String>,
    glide: Option<Shell>,
) -> Result<Settings, String> {
    let store = app.state::<Store>();
    let (value, previous) = {
        let mut old = store
            .current
            .lock()
            .map_err(|_| "settings lock unavailable")?;
        let next = update(&old)?.normalize();
        let previous = old.live_video_cache_key.clone();
        if next != *old {
            settings::persist(&store.path, next.clone())
                .map_err(|e| format!("write settings: {e}"))?;
            *old = next.clone();
        }
        (next, previous)
    };
    crate::media::after_commit(app, previous.as_deref(), &value);
    // Do not hold the JSON store lock across desktop/WebView calls.
    let result = app.state::<Desktop>().refresh(app, &value, glide);
    app.emit("settings:updated", &value)
        .map_err(|e| e.to_string())?;
    result.map_err(|e| format!("saved settings, desktop update failed: {e}"))?;
    Ok(value)
}
#[tauri::command]
pub fn settings_get(
    window: WebviewWindow,
    store: tauri::State<'_, Store>,
) -> Result<Settings, String> {
    if !matches!(window.label(), "notch" | "dock" | "settings") {
        return Err("local shell or settings window required".into());
    }
    Ok(store
        .current
        .lock()
        .map_err(|_| "settings lock unavailable")?
        .clone())
}
fn check_monitor(app: &AppHandle, id: &str) -> Result<(), String> {
    if id == "primary" || shells::monitors(app)?.iter().any(|m| m.id == id) {
        Ok(())
    } else {
        Err("Display is no longer available. Select an attached monitor or Primary.".into())
    }
}
#[tauri::command]
pub fn settings_save(
    app: AppHandle,
    window: WebviewWindow,
    settings: Settings,
) -> Result<Settings, String> {
    settings_only(&window)?;
    check_monitor(&app, &settings.bar_monitor)?;
    change(
        &app,
        move |old| {
            let mut s = settings;
            s.live_video_path = old.live_video_path.clone();
            s.live_video_cache_key = old.live_video_cache_key.clone();
            Ok(s)
        },
        None,
    )
}
#[tauri::command]
pub fn settings_patch(
    app: AppHandle,
    window: WebviewWindow,
    patch: serde_json::Value,
) -> Result<Settings, String> {
    settings_only(&window)?;
    if let Some(id) = patch.get("bar_monitor").and_then(|v| v.as_str()) {
        check_monitor(&app, id)?;
    }
    change(&app, |s| s.patch(patch), None)
}
#[tauri::command]
pub fn settings_reset(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    change(&app, |_| Ok(Settings::default()), None)
}
#[tauri::command]
pub fn settings_path(
    window: WebviewWindow,
    store: tauri::State<'_, Store>,
) -> Result<String, String> {
    settings_only(&window)?;
    Ok(store.path.display().to_string())
}
#[tauri::command]
pub fn list_monitors(app: AppHandle, window: WebviewWindow) -> Result<Vec<MonitorInfo>, String> {
    settings_only(&window)?;
    shells::monitors(&app)
}
#[tauri::command]
pub fn reset_bar_position(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    change(
        &app,
        |s| {
            let mut n = s.clone();
            let d = Settings::default();
            n.bar_monitor = d.bar_monitor;
            n.bar_position = Placement::Center;
            n.bar_edge_margin_px = d.bar_edge_margin_px;
            n.island_top_offset_px = d.island_top_offset_px;
            n.island_custom_x = None;
            n.island_custom_y = None;
            Ok(n)
        },
        None,
    )
}
#[tauri::command]
pub fn reset_dock_position(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    change(
        &app,
        |s| {
            let mut n = s.clone();
            n.dock_x = None;
            n.dock_y = None;
            Ok(n)
        },
        Some(Shell::Dock),
    )
}
#[tauri::command]
pub fn pulse_dock_preview(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    settings_only(&window)?;
    let s = app.state::<Store>();
    if !s
        .current
        .lock()
        .map_err(|_| "settings lock unavailable")?
        .dock_enabled
    {
        return Err("Enable the Floating Dock before locating it.".into());
    }
    app.get_webview_window("dock")
        .ok_or("dock window unavailable")?
        .emit_to("dock", "dock:pulse", ())
        .map_err(|e| e.to_string())
}
pub fn open(app: &AppHandle) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static OPENING: AtomicBool = AtomicBool::new(false);
    if OPENING.swap(true, Ordering::AcqRel) {
        return Ok(());
    }
    // WebView2 creation must not block a synchronous Windows tray/event handler.
    let app = app.clone();
    let run = std::thread::Builder::new()
        .name("notch-settings-open".into())
        .spawn(move || {
            struct Clear;
            impl Drop for Clear {
                fn drop(&mut self) {
                    OPENING.store(false, Ordering::Release);
                }
            }
            let _clear = Clear;
            if let Err(e) = open_or_focus(&app) {
                eprintln!("[notch] {e}");
            }
        });
    if let Err(e) = run {
        OPENING.store(false, Ordering::Release);
        return Err(format!("start settings window: {e}"));
    }
    Ok(())
}
fn open_or_focus(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("settings") {
        win.unminimize()
            .and_then(|_| win.show())
            .and_then(|_| win.set_focus())
            .map_err(|e| format!("focus settings: {e}"))?;
        return Ok(());
    }
    tauri::WebviewWindowBuilder::new(
        app,
        "settings",
        tauri::WebviewUrl::App("settings.html".into()),
    )
    .title("Notch Settings")
    .inner_size(960., 650.)
    .min_inner_size(820., 540.)
    .theme(Some(tauri::Theme::Dark))
    .background_color(tauri::window::Color(6, 7, 11, 255))
    .focusable(true)
    .center()
    .focused(true)
    .build()
    .map(|_| ())
    .map_err(|e| format!("open settings: {e}"))
}
