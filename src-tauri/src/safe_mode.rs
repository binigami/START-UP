use std::sync::atomic::{AtomicBool, Ordering};
use tauri::Emitter;
static SAFE: AtomicBool = AtomicBool::new(false);
pub fn active() -> bool {
    SAFE.load(Ordering::Acquire)
}
#[tauri::command]
pub fn safe_mode(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    enabled: Option<bool>,
) -> Result<bool, String> {
    if let Some(value) = enabled {
        if !matches!(window.label(), "notch" | "settings") {
            return Err("Quick Tools required".into());
        }
        SAFE.store(value, Ordering::Release);
        app.emit("privacy:changed", value)
            .map_err(crate::shelf::error)?;
    }
    Ok(active())
}
#[test]
fn reversible() {
    let before = [true, false, true];
    for on in [true, false] {
        SAFE.store(on, Ordering::Release);
        assert_eq!(
            before.map(|v| v && !active()),
            if on { [false; 3] } else { before }
        );
    }
}
