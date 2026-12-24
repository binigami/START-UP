//! Each live reference owns one bounded PNG until its native window is destroyed.
use base64::Engine as _;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, WebviewWindow};

const LABELS: [&str; 4] = [
    "pin-overlay-1",
    "pin-overlay-2",
    "pin-overlay-3",
    "pin-overlay-4",
];
struct Pin {
    png: Arc<[u8]>,
    opacity: u8,
}
#[derive(Default)]
pub struct Pins(Mutex<[Option<Pin>; 4]>);

pub fn opacity(value: i64) -> u8 {
    value.clamp(35, 100) as u8
}

impl Pins {
    fn reserve(&self, png: Arc<[u8]>, opacity: u8) -> Result<usize, String> {
        let mut slots = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let slot = slots
            .iter()
            .position(Option::is_none)
            .ok_or("Four pins open. Close a pin first.")?;
        slots[slot] = Some(Pin { png, opacity });
        Ok(slot)
    }
    fn release(&self, slot: usize) {
        self.0.lock().unwrap_or_else(|e| e.into_inner())[slot] = None;
    }
}

pub fn open(app: &AppHandle, png: Vec<u8>, rect: [i32; 4]) -> Result<(), String> {
    let pins = app.state::<Pins>();
    let slot = pins.reserve(png.into(), crate::shelf::config(app).screen_pin_opacity_pct)?;
    let builder = tauri::WebviewWindowBuilder::new(
        app,
        LABELS[slot],
        tauri::WebviewUrl::App("pin-overlay.html".into()),
    )
    .title("")
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .resizable(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .visible(false);
    #[cfg(windows)]
    let builder = builder.additional_browser_args(crate::studio::WEBVIEW2_LOW_MEM_ARGS);
    let win = builder.build().map_err(|e| {
        pins.release(slot);
        e.to_string()
    })?;
    let handle = app.clone();
    win.on_window_event(move |event| {
        if matches!(event, tauri::WindowEvent::Destroyed) {
            handle.state::<Pins>().release(slot);
        }
    });
    #[cfg(windows)]
    {
        use crate::platform::windows::{screen_tools, window};
        let result = window::configure_overlay_window(&win)
            .and_then(|_| screen_tools::position_pin(&win, rect));
        if result.is_err() {
            let _ = win.destroy();
        }
        result
    }
    #[cfg(not(windows))]
    win.show().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pin_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
) -> Result<serde_json::Value, String> {
    let slot = LABELS
        .iter()
        .position(|label| *label == window.label())
        .ok_or("Pin window required")?;
    let (png, opacity) = {
        let pins = app.state::<Pins>();
        let slots = pins.0.lock().unwrap_or_else(|e| e.into_inner());
        let pin = slots[slot].as_ref().ok_or("Pin closed")?;
        (pin.png.clone(), pin.opacity)
    };
    match action.as_str() {
        "load" => {
            return Ok(
                serde_json::json!({"png":base64::engine::general_purpose::STANDARD.encode(&png),"opacity":opacity}),
            )
        }
        "close" => window.destroy().map_err(|e| e.to_string())?,
        "drag" => window.start_dragging().map_err(|e| e.to_string())?,
        "copy" | "ocr" => tauri::async_runtime::spawn_blocking(move || {
            if action == "ocr" {
                crate::screen_tools::copy_ocr(&app, &png);
            } else {
                #[cfg(windows)]
                crate::platform::windows::transfer::copy_image_bytes(&png)?;
            }
            Ok::<_, String>(())
        })
        .await
        .map_err(|e| e.to_string())??,
        _ => return Err("Unknown pin action".into()),
    }
    Ok(serde_json::Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lifecycle_and_limit() {
        let pins = Pins::default();
        let png: Arc<[u8]> = vec![1, 2].into();
        let weak = Arc::downgrade(&png);
        pins.reserve(png, 100).unwrap();
        for _ in 1..4 {
            pins.reserve(vec![3].into(), 100).unwrap();
        }
        assert!(pins.reserve(vec![4].into(), 100).is_err());
        pins.release(0);
        assert!(weak.upgrade().is_none());
        assert_eq!(pins.reserve(vec![5].into(), 100).unwrap(), 0);
    }
    #[test]
    fn opacity_bounds() {
        assert_eq!([opacity(-1), opacity(50), opacity(101)], [35, 50, 100]);
    }
}
