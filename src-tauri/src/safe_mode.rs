use std::sync::atomic::{AtomicBool, Ordering};
use tauri::Emitter;
static SAFE: AtomicBool = AtomicBool::new(false);
pub fn active() -> bool {
    SAFE.load(Ordering::Acquire)
}

fn toggle_allowed(label: &str) -> bool {
    matches!(label, "notch" | "settings" | "living-menu")
}

#[tauri::command]
pub fn safe_mode(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    enabled: Option<bool>,
) -> Result<bool, String> {
    if let Some(value) = enabled {
        if !toggle_allowed(window.label()) {
            return Err("Quick Tools or Settings required".into());
        }
        SAFE.store(value, Ordering::Release);
        if value {crate::studio::clear_external(&app);}
        crate::conversion::publish_pending(&app);
        // Notify every renderer immediately, including the QR/settings view.
        let event_result = app.emit("privacy:changed", value);
        if value {
            // Revocation must run even if an event cannot be delivered.
            crate::guest_drop::stop(&app);
            crate::conversion::invalidate(&app, crate::features::notch::positioning::Shell::Bar);
            crate::conversion::invalidate(&app, crate::features::notch::positioning::Shell::Dock);
        }
        event_result.map_err(crate::shelf::error)?;
    }
    Ok(active())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_mode_only_trusted_controls_may_toggle() {
        assert!(toggle_allowed("living-menu"));
        assert!(!toggle_allowed("living-apps-0"));
        assert!(toggle_allowed("notch"));
        assert!(toggle_allowed("settings"));
        for label in ["dock", "start-drawer", "taskbar-island", "", "wallpaper"] {
            assert!(!toggle_allowed(label));
        }
    }
}
