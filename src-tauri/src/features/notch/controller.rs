//! Typed UI-to-native boundary; no polling through IPC.
use super::behavior::NotchBox;
use tauri::{ipc::Channel, AppHandle, Manager, WebviewWindow};

pub fn notch_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    app.get_webview_window("notch")
        .ok_or_else(|| "no webview window with label 'notch'".to_owned())
}

#[tauri::command]
pub fn notch_connect(app: AppHandle, edges: Channel<&'static str>) -> Result<Option<u32>, String> {
    #[cfg(windows)]
    {
        use crate::platform::windows::window::Monitor;
        let monitor = app
            .try_state::<Monitor>()
            .ok_or("cursor monitor not installed")?;
        monitor.connect(edges).map(Some)
    }
    #[cfg(not(windows))]
    {
        let _ = (app, edges);
        Ok(None) // Use ordinary WebView/DOM hover.
    }
}

#[tauri::command]
pub fn notch_shape(app: AppHandle, session: u32, seq: u64, shape: NotchBox) -> Result<(), String> {
    if !shape.valid() {
        return Err("invalid notch shape bounds".into());
    }
    #[cfg(windows)]
    {
        use crate::platform::windows::window::Monitor;
        let monitor = app
            .try_state::<Monitor>()
            .ok_or("cursor monitor not installed")?;
        monitor.shape(session, seq, shape);
    }
    #[cfg(not(windows))]
    let _ = (app, session, seq);
    Ok(())
}
