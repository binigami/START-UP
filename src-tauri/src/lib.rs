mod clipboard;
mod guest_drop;
mod compression;
mod conversion;
mod converter;
mod downloads_tray;
mod features;
mod focus;
mod inline_calc;
mod link_cleaner;
mod media;
mod media_hud;
mod phone_bridge;
mod pin_overlay;
mod platform;
#[cfg(windows)]
mod living;
#[cfg(windows)]
pub use living::watchdog;
mod power_tools;
mod preferences;
mod safe_mode;
mod screen_tools;
mod settings;
mod shelf;
mod shells;
mod skins;
mod studio;
mod usage_receipt;
#[cfg(windows)]
pub use studio::WEBVIEW2_LOW_MEM_ARGS;
mod taskbar;
#[cfg(windows)]
mod tray;
mod wallpaper;
mod widgets;

use features::notch::controller;
use tauri::Manager;

fn start(app: &tauri::AppHandle) -> Result<(), String> {
    let path = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("app config directory: {e}"))?
        .join("settings.json");
    let recovering = path.with_file_name("taskbar_recovery.json").exists();
    taskbar::recover_from_unclean_exit(app);
    let loaded = settings::load(&path).map_err(|e| format!("load settings: {e}"))?;
    let mut saved = loaded.settings;
    if recovering { saved.living.replace = false; }
    app.manage(settings::Store {
        recovery: std::sync::Mutex::new(loaded.recovery),
        path,
        current: std::sync::Mutex::new(saved.clone()),
    });
    let config_dir = app.path().app_config_dir().map_err(shelf::error)?;
    let data_dir = app
        .path()
        .app_data_dir()
        .unwrap_or_else(|_| config_dir.clone());
    app.manage(skins::SkinStore::new(&data_dir));
    app.manage(shelf::Shelf::load(&config_dir));
    app.manage(guest_drop::Guest::default());
    app.manage(clipboard::Vault::default());
    app.manage(pin_overlay::Pins::default());
    app.manage(screen_tools::ScreenToolsManager::default());
    power_tools::start(app, &saved);
    app.manage(focus::FocusTimer::default());
    app.manage(phone_bridge::PhoneBridge::load(&config_dir));
    phone_bridge::configure(app, &saved);
    #[cfg(windows)]
    {
        app.manage(platform::windows::watchers::Watchers::default());
        platform::windows::watchers::configure(app, &saved);
    }
    app.manage(conversion::Runtime::default());
    app.manage(conversion::engines::EngineManager::default());
    app.manage(platform::power_tier::Meter::default());
    app.manage(studio::Studio::default());
    app.manage(wallpaper::WallpaperManager::default());
    app.manage(widgets::WidgetsManager::default());

    app.manage(media_hud::start(app, &saved));
    media::on_start(app, &saved, loaded.allow_cache_sweep);
    if saved.wallpaper_enabled {
        wallpaper::configure(app, &saved);
    }
    if saved.widgets_enabled {
        widgets::configure(app, &saved);
    }
    #[cfg(windows)]
    living::start(app);

    let desktop = shells::Desktop::start(app, &saved)?;
    app.manage(desktop);
    #[cfg(windows)]
    tray::install(app)?;
    if let Err(e) = app.state::<shells::Desktop>().prepare(app, &saved) {
        eprintln!("[notch] initial placement deferred until shell ready: {e}");
    }
    studio::watch_power(app);
    Ok(())
}

static DIAGNOSTIC_ERRORS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
fn record_error(code: &'static str) {
    let mut errors = DIAGNOSTIC_ERRORS.lock().unwrap_or_else(|e| e.into_inner());
    if errors.len() >= 16 {
        errors.remove(0);
    }
    errors.push(code);
}
#[tauri::command]
async fn export_diagnostics(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Settings required".into());
    }
    let choice = platform::power_tier::performance_tier(window, app.clone(), false).await?;
    let s = shelf::config(&app);
    #[cfg(windows)]
    let build = platform::windows::health::build_number();
    #[cfg(not(windows))]
    let build = None::<u32>;
    // Explicit allowlist. Never serialize a settings snapshot or a raw error message.
    let report = serde_json::json!({
        "version": env!("CARGO_PKG_VERSION"),
        "windows_build": build,
        "tier": serde_json::to_value(choice).map_err(shelf::error)?["tier"],
        "surfaces": {
            "bar": s.bar_enabled, "dock": s.dock_enabled, "widgets": s.widgets_enabled,
            "taskbar": s.living.enabled, "start": s.living.enabled && s.living.start,
            "wallpaper": s.wallpaper_enabled, "phone": s.phone_bridge_enabled,
            "shelf": s.shelf_enabled, "clipboard": s.clipboard_enabled, "media": s.media_enabled
        },
        "last_webview_failure": studio::last_webview_failure(),
        "recent_errors": DIAGNOSTIC_ERRORS.lock().map_err(shelf::error)?.clone()
    });
    let path = app
        .path()
        .download_dir()
        .map_err(shelf::error)?
        .join(format!(
            "StartUp-diagnostics-{}.json",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
        ));
    serde_json::to_writer_pretty(
        std::fs::File::create_new(path).map_err(shelf::error)?,
        &report,
    )
    .map_err(shelf::error)
}

pub fn run() {
    #[cfg(windows)]
    let route = match platform::deep_link::EngineRoute::from_args(std::env::args_os().skip(1)) {
        Ok(route) => route,
        Err(()) => return, // Reject the entire external launch, not just an invalid argument.
    };
    #[cfg(windows)]
    if !platform::windows::health::first_instance() {
        if let Some(route) = route {
            platform::windows::deep_link::forward(route);
        }
        return;
    }
    #[cfg(windows)]
    let mailbox = match platform::windows::deep_link::Mailbox::new() {
        Ok(mailbox) => Some(mailbox),
        Err(e) => {
            eprintln!("[engines] Single-instance navigation unavailable: {e}");
            None
        }
    };
    tauri::Builder::default()
        .on_window_event(|win, event| {
            studio::window_event(win, event);
            if let tauri::WindowEvent::DragDrop(evt) = event {
                if let Ok(k) = features::notch::positioning::Shell::from_label(win.label()) {
                    conversion::native_event(win, k, evt);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            platform::power_tier::performance_snapshot,
            platform::power_tier::performance_pause,
            platform::power_tier::performance_tier,
            studio::studio_take_route,
            conversion::engines::engine_status,
            conversion::engines::engine_action,
            conversion::engines::engine_pick_directory,
            conversion::conversion_pending,
            conversion::conversion_pending_action,
            conversion::sample::conversion_sample,
            controller::wheel_prepare,
            controller::wheel_launch,
            controller::wheel_pick_custom,
            conversion::conversion_engines,
            conversion::conversion_preview,
            conversion::conversion_drop,
            conversion::conversion_cancel,
            conversion::compression_bridge::compression_start,
            conversion::history::conversion_history,
            conversion::history::conversion_history_action,
            conversion::history::conversion_open_result,
            conversion::pickers::conversion_pick,
            conversion::pickers::conversion_open_folder,
            shelf::shelf_action,
            guest_drop::guest_drop,
            clipboard::clipboard_action,
            clipboard::clipboard_start_drag,
            focus::focus_action,
            phone_bridge::phone_bridge_state,
            phone_bridge::taskbar_phone_count,
            phone_bridge::phone_bridge_action,
            phone_bridge::phone_bridge_qr_svg,
            phone_bridge::phone_pick_save_folder,
            phone_bridge::phone_open_save_folder,
            skins::skins_list,
            skins::skins_import_pick,
            skins::skins_export_pack,
            skins::skins_export_mix,
            skins::skins_delete,
            skins::skins_apply_slot,
            skins::skins_apply_pack,
            skins::skins_resolved_surface,
            wallpaper::wallpaper_state,
            wallpaper::wallpaper_pick_media,
            wallpaper::wallpaper_clear_media,
            wallpaper::wallpaper_set_paused,
            wallpaper::wallpaper_report_error,
            widgets::widgets_state,
            widgets::widgets_update_layout,
            widgets::widgets_scratchpad_save,
            widgets::widgets_copy_snippet,
            widgets::widgets_system_glance,
            widgets::widgets_set_edit_mode,
            export_diagnostics,
            taskbar::taskbar_island_ready,
            living::living_action,
            taskbar::taskbar_state,
            taskbar::taskbar_reset,
            taskbar::taskbar_set_alignment,
            taskbar::taskbar_set_native,
            taskbar::taskbar_revert_now,
            taskbar::taskbar_tray_action,
            taskbar::taskbar_set_slim,
            taskbar::taskbar_running_apps,
            taskbar::taskbar_system_status,
            taskbar::taskbar_focus_window,
            taskbar::taskbar_close_window,
            taskbar::taskbar_open_explorer,
            taskbar::taskbar_open_notifications,
            taskbar::start_drawer_toggle,
            taskbar::start_drawer_apps,
            inline_calc::inline_calc,
            power_tools::power_action,
            usage_receipt::activity_receipt,
            safe_mode::safe_mode,
            media_hud::resume_unplug,
            taskbar::start_drawer_launch,
            taskbar::start_drawer_power,
            taskbar::start_drawer_open_settings,
            taskbar::start_drawer_pin_toggle,
            media_hud::media_finish,
            media_hud::media_action,
            media_hud::audio_mixer_list,
            media_hud::audio_mixer_set_volume,
            media_hud::audio_mixer_set_mute,
            pin_overlay::pin_action,
            downloads_tray::downloads_action,
            screen_tools::screen_tools_crop,
            screen_tools::screen_hotkeys,
            screen_tools::screen_tools_open,
            screen_tools::screen_tools_session,
            screen_tools::screen_tools_close,
            screen_tools::screen_tools_commit_color,
            screen_tools::screen_tools_commit_ruler,
            screen_tools::screen_tools_copy_snip,
            screen_tools::screen_tools_save_snip,
            media::pick_live_video,
            media::clear_live_video,
            media::live_video_source,
            media::live_video_available,
            preferences::settings_recovery,
            controller::shell_layout,
            controller::shell_ready,
            controller::shell_geometry,
            controller::shell_menu_state,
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
        .setup(move |app| {
            start(app.handle()).map_err(|error| {
                eprintln!("[notch] startup failed: {error}");
                std::io::Error::other(error)
            })?;
            #[cfg(windows)]
            {
                if let Err(e) = platform::windows::deep_link::register() {
                    eprintln!("[engines] URL protocol registration unavailable: {e}");
                }
                // Apply the cold-start link first, then the pending warm-start
                // signals from launches that arrived while Tauri was starting.
                if let Some(route) = route {
                    platform::windows::deep_link::navigate(app.handle(), route);
                }
                if let Some(mailbox) = mailbox {
                    if let Err(e) = mailbox.start(app.handle()) {
                        eprintln!("[engines] Cannot start URL navigation receiver: {e}");
                    }
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build Start Up Notch")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, code, .. } = &event {
                if studio::keep_alive(app, *code) {
                    api.prevent_exit();
                } else {
                    // Synchronous failsafe BEFORE Tauri begins tearing down windows.
                    taskbar::begin_shutdown();
                    taskbar::restore_native_taskbar_and_workarea_sync(app);
                }
            }
            if matches!(event, tauri::RunEvent::Exit) {
                taskbar::stop(app);
                app.state::<conversion::engines::EngineManager>().shutdown();
                #[cfg(windows)]
                if let Some(receiver) = app.try_state::<platform::windows::deep_link::Listener>() {
                    receiver.stop();
                }
                power_tools::stop(app);
                #[cfg(windows)]
                platform::windows::watchers::stop(app);
                clipboard::clear_session(app);
                focus::stop(app);
                guest_drop::stop(app);
                phone_bridge::stop(app);
                wallpaper::stop(app);
                widgets::stop(app);
                screen_tools::stop(app);
                media_hud::stop(app);
                if let Some(monitor) = app.try_state::<shells::Desktop>() {
                    monitor.stop();
                }
            }
        });
}
