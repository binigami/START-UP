//! Durable settings + targeted native updates. Renderer mutations have explicit caller checks.
use crate::{
    features::notch::positioning::Shell,
    settings::{Placement, Settings, Store},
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
        if next.start_with_windows != old.start_with_windows {
            #[cfg(windows)]
            crate::platform::windows::autostart::set_enabled(next.start_with_windows)?;
        }
        if next != *old {
            store
                .save(next.clone())
                .map_err(|e| format!("write settings: {e}"))?;
            *old = next.clone();
        }
        (next, previous)
    };
    #[cfg(windows)] crate::platform::windows::watchers::configure(app,&value);
    crate::media_hud::configure(app,&value);
    crate::focus::configure(app,&value);
    crate::phone_bridge::configure(app,&value);
    crate::wallpaper::configure(app, &value);
    crate::widgets::configure(app, &value);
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
    let mut snapshot = store
        .current
        .lock()
        .map_err(|_| "settings lock unavailable")?
        .clone();
    #[cfg(windows)]
    if snapshot.start_with_windows && !crate::platform::windows::autostart::is_enabled() {
        snapshot.start_with_windows = false;
    }
    Ok(snapshot)
}
#[tauri::command]
pub fn settings_recovery(
    window: WebviewWindow,
    store: tauri::State<'_, Store>,
) -> Result<Option<String>, String> {
    settings_only(&window)?;
    Ok(store
        .recovery
        .lock()
        .map_err(|_| "settings recovery lock unavailable")?
        .as_ref()
        .map(|r| r.notice()))
}
fn check_monitor(app: &AppHandle, id: &str) -> Result<(), String> {
    if id == "primary" || shells::monitors(app)?.iter().any(|m| m.id == id) {
        Ok(())
    } else {
        Err("Display is no longer available. Select an attached monitor or Primary.".into())
    }
}
// Native file pickers, not renderer snapshots, own executable and destination paths.
fn keep_native_selections(mut incoming: Settings, old: &Settings) -> Settings {
    incoming.engines_dir.clone_from(&old.engines_dir);
    incoming
        .compression_output_dir
        .clone_from(&old.compression_output_dir);
    incoming.live_video_path.clone_from(&old.live_video_path);
    incoming
        .live_video_cache_key
        .clone_from(&old.live_video_cache_key);
    incoming
        .wallpaper_custom_path
        .clone_from(&old.wallpaper_custom_path);
    incoming
        .conversion_ffmpeg_path
        .clone_from(&old.conversion_ffmpeg_path);
    incoming
        .conversion_soffice_path
        .clone_from(&old.conversion_soffice_path);
    incoming
        .conversion_output_dir
        .clone_from(&old.conversion_output_dir);
    incoming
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
        move |old| Ok(keep_native_selections(settings, old)),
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
    change(
        &app,
        |old| {
            Ok(Settings {
                engines_dir: old.engines_dir.clone(),
                conversion_ffmpeg_path: old.conversion_ffmpeg_path.clone(),
                conversion_soffice_path: old.conversion_soffice_path.clone(),
                ..Settings::default()
            })
        },
        None,
    )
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
    crate::studio::open(app)
}

#[cfg(test)]
mod conversion_save_tests {
    use super::*;

    #[test]
    fn full_settings_save_cannot_set_native_picker_fields() {
        let old = Settings {
            engines_dir: "/chosen/engines".into(),
            conversion_output_dir: "/chosen/output".into(),
            conversion_ffmpeg_path: "/chosen/ffmpeg".into(),
            conversion_soffice_path: "/chosen/soffice".into(),
            live_video_path: Some("/chosen/clip.webm".into()),
            live_video_cache_key: Some("clip-cached".into()),
            ..Default::default()
        };
        let incoming = Settings {
            conversion_save_duplicates: true,
            ..Default::default()
        };
        let result = keep_native_selections(incoming, &old);
        assert_eq!(
            result,
            Settings {
                conversion_save_duplicates: true,
                ..old
            }
        );
    }

    #[test]
    fn settings_save_after_wallpaper_pick_preserves_custom_path_on_mode_switch() {
        let after_pick = Settings {
            wallpaper_mode: "custom".into(),
            wallpaper_custom_path: Some(r"D:\Wallpapers\neon.mp4".into()),
            ..Default::default()
        };
        // Frontend saves mode switch back to "skin" with a stale/empty wallpaper_custom_path
        let incoming = Settings {
            wallpaper_mode: "skin".into(),
            wallpaper_custom_path: None,
            wallpaper_dim: 0.2,
            ..Default::default()
        };
        let result = keep_native_selections(incoming, &after_pick);
        assert_eq!(result.wallpaper_mode, "skin");
        assert!((result.wallpaper_dim - 0.2).abs() < 1e-6);
        assert_eq!(
            result.wallpaper_custom_path.as_deref(),
            Some(r"D:\Wallpapers\neon.mp4")
        );
    }
}
