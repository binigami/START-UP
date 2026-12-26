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
fn watchers_changed(a: &Settings, b: &Settings) -> bool {
    a.clipboard_enabled != b.clipboard_enabled
        || a.phone_auto_clipboard != b.phone_auto_clipboard
        || a.phone_bridge_enabled != b.phone_bridge_enabled
        || a.phone_clipboard_hotkeys_enabled != b.phone_clipboard_hotkeys_enabled
        || a.pc_notifications_enabled != b.pc_notifications_enabled
        || a.screen_ocr_hotkey_enabled != b.screen_ocr_hotkey_enabled
        || a.screen_pin_hotkey_enabled != b.screen_pin_hotkey_enabled
        || a.screen_tools_hotkeys_enabled != b.screen_tools_hotkeys_enabled
        || a.shelf_enabled != b.shelf_enabled
        || a.shelf_watch_downloads != b.shelf_watch_downloads
        || a.shelf_downloads_path != b.shelf_downloads_path
}

fn media_changed(a: &Settings, b: &Settings) -> bool {
    a.media_enabled != b.media_enabled
        || a.media_show_album_art != b.media_show_album_art
        || a.media_excluded_apps != b.media_excluded_apps
        || a.media_auto_switch_session != b.media_auto_switch_session
        || a.media_smart_loop_fallback != b.media_smart_loop_fallback
        || a.media_hotkey_enabled != b.media_hotkey_enabled
        || a.media_hotkey != b.media_hotkey
        || a.media_output_switcher_enabled != b.media_output_switcher_enabled
        || a.media_switch_all_roles != b.media_switch_all_roles
        || a.media_volume_step != b.media_volume_step
        || a.media_key_fallback != b.media_key_fallback
}

fn focus_changed(a: &Settings, b: &Settings) -> bool {
    a.focus_enabled != b.focus_enabled
}

fn phone_changed(a: &Settings, b: &Settings) -> bool {
    a.phone_bridge_enabled != b.phone_bridge_enabled
        || a.phone_auto_clipboard != b.phone_auto_clipboard
        || a.phone_notifications_enabled != b.phone_notifications_enabled
        || a.phone_call_autopause != b.phone_call_autopause
        || a.phone_auto_open_links != b.phone_auto_open_links
        || a.phone_save_to_folder_enabled != b.phone_save_to_folder_enabled
        || a.phone_save_folder_path != b.phone_save_folder_path
}

fn wallpaper_changed(a: &Settings, b: &Settings) -> bool {
    a.wallpaper_enabled != b.wallpaper_enabled
        || a.wallpaper_mode != b.wallpaper_mode
        || a.wallpaper_fit != b.wallpaper_fit
        || (a.wallpaper_dim - b.wallpaper_dim).abs() > 1e-6
        || a.wallpaper_muted != b.wallpaper_muted
        || a.wallpaper_monitor != b.wallpaper_monitor
        || a.wallpaper_pause_fullscreen != b.wallpaper_pause_fullscreen
        || a.wallpaper_pause_maximized != b.wallpaper_pause_maximized
        || a.wallpaper_pause_battery != b.wallpaper_pause_battery
        || a.wallpaper_custom_path != b.wallpaper_custom_path
        || a.skin_slots.wallpaper != b.skin_slots.wallpaper
}

fn widgets_changed(a: &Settings, b: &Settings) -> bool {
    a.widgets_enabled != b.widgets_enabled
        || a.widgets_locked != b.widgets_locked
        || a.widgets_snap_grid != b.widgets_snap_grid
        || (a.widgets_opacity - b.widgets_opacity).abs() > 1e-6
        || a.widgets_monitor != b.widgets_monitor
        || a.widgets_items != b.widgets_items
        || a.scratchpad_text != b.scratchpad_text
        || a.pinned_snippets != b.pinned_snippets
        || a.reduce_motion_mode != b.reduce_motion_mode
        || a.skin_slots.widgets != b.skin_slots.widgets
}

fn taskbar_changed(a: &Settings, b: &Settings) -> bool {
    a.living != b.living || a.taskbar_enabled != b.taskbar_enabled
        || a.clipboard_enabled != b.clipboard_enabled
        || a.media_enabled != b.media_enabled
        || a.focus_enabled != b.focus_enabled
        || a.taskbar_integration != b.taskbar_integration
        || a.taskbar_mode != b.taskbar_mode
        || a.taskbar_slim_indicator_visible != b.taskbar_slim_indicator_visible
        || a.taskbar_notification_action != b.taskbar_notification_action
        || a.taskbar_auto_slim != b.taskbar_auto_slim
        || a.taskbar_reclaim_work_area != b.taskbar_reclaim_work_area
        || a.taskbar_icon_style != b.taskbar_icon_style
        || a.taskbar_shape != b.taskbar_shape
        || a.taskbar_hide_native != b.taskbar_hide_native
        || a.taskbar_wave_effect != b.taskbar_wave_effect
        || a.taskbar_show_media != b.taskbar_show_media
        || a.taskbar_style != b.taskbar_style
        || (a.taskbar_opacity - b.taskbar_opacity).abs() > 1e-6
        || a.taskbar_tint_hex != b.taskbar_tint_hex
        || a.taskbar_use_skin_tint != b.taskbar_use_skin_tint
        || a.taskbar_dynamic_maximized != b.taskbar_dynamic_maximized
        || a.taskbar_maximized_style != b.taskbar_maximized_style
        || a.start_drawer_enabled != b.start_drawer_enabled
        || a.start_menu_win_key != b.start_menu_win_key
        || a.start_menu_alt_space != b.start_menu_alt_space
        || a.start_drawer_pinned != b.start_drawer_pinned
        || a.reduce_motion_mode != b.reduce_motion_mode
        || a.performance_tier != b.performance_tier
        || a.skin_slots.taskbar != b.skin_slots.taskbar
}

pub fn change(
    app: &AppHandle,
    update: impl FnOnce(&Settings) -> Result<Settings, String> + Send + 'static,
    glide: Option<Shell>,
) -> Result<Settings, String> {
    on_main(app, move |a| change_on_main(a, update, glide, false))
}
pub(crate) fn change_on_main(
    app: &AppHandle,
    update: impl FnOnce(&Settings) -> Result<Settings, String>,
    glide: Option<Shell>,
    explicit_autostart: bool,
) -> Result<Settings, String> {
    let store = app.state::<Store>();
    let (before, value, previous) = {
        let mut old = store
            .current
            .lock()
            .map_err(|_| "settings lock unavailable")?;
        let before = old.clone();
        let next = update(&old)?.normalize();
        let previous = old.live_video_cache_key.clone();
        #[cfg(windows)]
        let prior = if explicit_autostart || next.start_with_windows != old.start_with_windows {
            let enabled = crate::platform::windows::autostart::is_enabled();
            if enabled != next.start_with_windows {
                crate::platform::windows::autostart::set_enabled(next.start_with_windows)?;
                Some(enabled)
            } else {
                None
            }
        } else {
            None
        };
        #[cfg(not(windows))]
        let _ = explicit_autostart;
        if next != *old {
            if let Err(e) = store.save(next.clone()) {
                #[cfg(windows)]
                if let Some(enabled) = prior {
                    crate::platform::windows::autostart::set_enabled(enabled).map_err(
                        |rollback| format!("write settings: {e}, autostart rollback: {rollback}"),
                    )?;
                }
                return Err(format!("write settings: {e}"));
            }
            *old = next.clone();
        }
        (before, next, previous)
    };
    #[cfg(windows)]
    if watchers_changed(&before, &value) {
        crate::platform::windows::watchers::configure(app, &value);
    }
    crate::power_tools::configure(app, &before, &value);
    if media_changed(&before, &value) {
        crate::media_hud::configure(app, &value);
    }
    if focus_changed(&before, &value) {
        crate::focus::configure(app, &value);
    }
    if phone_changed(&before, &value) {
        crate::phone_bridge::configure(app, &value);
    }
    if wallpaper_changed(&before, &value) {
        crate::wallpaper::configure(app, &value);
    }
    if widgets_changed(&before, &value) {
        crate::widgets::configure(app, &value);
    }
    if taskbar_changed(&before, &value) {
        crate::taskbar::configure(app, &value);
    }
    if before.live_video_path != value.live_video_path
        || before.live_video_cache_key != value.live_video_cache_key
        || before.glass_theme != value.glass_theme
    {
        crate::media::after_commit(app, previous.as_deref(), &value);
    }
    // Do not hold the JSON store lock across desktop/WebView calls.
    let result = app.state::<Desktop>().refresh(app, &value, glide);
    let mut public = value.clone();
    public.scratchpad_text.clear();
    public.pinned_snippets.clear();
    for label in app.webview_windows().keys() {
        let payload = if matches!(label.as_str(), "widgets" | "settings") {
            &value
        } else {
            &public
        };
        app.emit_to(label.as_str(), "settings:updated", payload)
            .map_err(|e| e.to_string())?;
    }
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
    if window.label() != "settings" {
        snapshot.scratchpad_text.clear();
        snapshot.pinned_snippets.clear();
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
    // The widget save command owns drafts and snippets, including during a full visual save.
    incoming.scratchpad_text.clone_from(&old.scratchpad_text);
    incoming.pinned_snippets.clone_from(&old.pinned_snippets);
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
        .phone_save_folder_path
        .clone_from(&old.phone_save_folder_path);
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
    if let Some(text) = patch.get("scratchpad_text").and_then(|v| v.as_str()) {
        crate::settings::widget_fields::validate_note(text)?;
    }
    if let Some(id) = patch.get("bar_monitor").and_then(|v| v.as_str()) {
        check_monitor(&app, id)?;
    }
    let explicit_autostart = patch.get("start_with_windows").is_some();
    on_main(&app, move |a| {
        change_on_main(a, |s| s.patch(patch), None, explicit_autostart)
    })
}
fn reset_visuals(old: &Settings) -> Settings {
    Settings {
        onboarding_dismissed: old.onboarding_dismissed,
        scratchpad_text: old.scratchpad_text.clone(),
        pinned_snippets: old.pinned_snippets.clone(),
        start_drawer_pinned: old.start_drawer_pinned.clone(),
        phone_save_folder_path: old.phone_save_folder_path.clone(),
        phone_save_to_folder_enabled: old.phone_save_to_folder_enabled,
        engines_dir: old.engines_dir.clone(),
        conversion_ffmpeg_path: old.conversion_ffmpeg_path.clone(),
        conversion_soffice_path: old.conversion_soffice_path.clone(),
        ..Settings::default()
    }
}
#[tauri::command]
pub fn settings_reset(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    change(&app, |old| Ok(reset_visuals(old)), None)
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
    #[test]
    fn reset_keeps_content() {
        let s = Settings {
            onboarding_dismissed: true,
            scratchpad_text: "memo".into(),
            phone_save_folder_path: "D:/beam".into(),
            phone_save_to_folder_enabled: true,
            pinned_snippets: vec![crate::settings::widget_fields::PinnedSnippet {
                id: "id".into(),
                label: "note".into(),
                value: "test".into(),
            }],
            start_drawer_pinned: vec![crate::settings::taskbar_fields::PinnedApp {
                name: "app".into(),
                target: "D:/app.exe".into(),
            }],
            ..Default::default()
        };
        let r = super::reset_visuals(&s);
        assert!(r.onboarding_dismissed);
        assert_eq!(r.scratchpad_text, s.scratchpad_text);
        assert_eq!(r.pinned_snippets, s.pinned_snippets);
        assert_eq!(r.start_drawer_pinned, s.start_drawer_pinned);
        assert_eq!(r.phone_save_folder_path, s.phone_save_folder_path);
        assert!(r.phone_save_to_folder_enabled);
        assert!(crate::settings::widget_fields::validate_note(&"é".repeat(8193)).is_err());
    }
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

    #[test]
    fn phone_save_folder_change_detection_and_native_preservation() {
        let base = Settings::default();
        assert!(!phone_changed(&base, &base));

        let toggled = Settings {
            phone_save_to_folder_enabled: true,
            ..base.clone()
        };
        assert!(phone_changed(&base, &toggled));

        let with_folder = Settings {
            phone_save_folder_path: r"D:\FromPhone".into(),
            ..base.clone()
        };
        assert!(phone_changed(&base, &with_folder));

        let incoming = Settings {
            phone_save_to_folder_enabled: true,
            phone_save_folder_path: String::new(),
            ..Default::default()
        };
        let merged = keep_native_selections(incoming, &with_folder);
        assert!(merged.phone_save_to_folder_enabled);
        assert_eq!(merged.phone_save_folder_path, r"D:\FromPhone");
    }
}
