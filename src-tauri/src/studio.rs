//! A window, not a background service. Closing the Studio destroys its WebView
//! by default. Rust settings, native jobs, tray and shell windows outlive it.
use crate::{features::notch::positioning, platform::power_tier, settings::Store};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow, Window, WindowEvent};

#[derive(Default)]
struct Requests {
    opening: bool,
    again: bool,
    manual: bool,
    external: bool,
    route: Option<String>,
}
#[derive(Default)]
pub struct Studio {
    requests: Mutex<Requests>,
    shown: AtomicBool,
}
impl Requests {
    fn enqueue(&mut self, route: Option<&str>) -> bool {
        self.manual |= route.is_none();
        if let Some(r) = route {
            self.external = true;
            self.route = Some(r.to_owned());
        }
        if self.opening {
            self.again = true;
            false
        } else {
            self.opening = true;
            true
        }
    }
    fn next(&mut self) -> bool {
        if self.again {
            self.again = false;
            true
        } else {
            self.opening = false;
            false
        }
    }
}
pub fn clear_external(app: &AppHandle) {
    if let Some(st) = app.try_state::<Studio>() {
        let mut requests = st.requests.lock().unwrap_or_else(|e| e.into_inner());
        requests.route = None;
        requests.external = false;
    }
}
impl Requests {
    fn allow_focus(&mut self, safe: bool) -> bool {
        if safe {
            self.route = None;
        }
        let external = std::mem::take(&mut self.external);
        std::mem::take(&mut self.manual) || (external && !safe)
    }
}
#[test]
fn safe_focus_keeps_manual_requests() {
    let mut q = Requests::default();
    q.enqueue(Some("ffmpeg"));
    assert!(!q.allow_focus(true));
    assert!(q.route.is_none());
    q.enqueue(Some("soffice"));
    q.enqueue(None);
    assert!(q.allow_focus(true));
    assert!(q.route.is_none());
}
pub fn open(app: &AppHandle) -> Result<(), String> {
    request(app, None)
}
pub fn show_engines(app: &AppHandle, engine: &str) -> Result<(), String> {
    if !matches!(engine, "engines" | "ffmpeg" | "soffice") {
        return Err("Unknown engine.".into());
    }
    request(app, Some(engine))
}
fn request(app: &AppHandle, route: Option<&str>) -> Result<(), String> {
    let state = app.state::<Studio>();
    let should_start = state
        .requests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .enqueue(route);
    if !should_start {
        return Ok(());
    }
    let a = app.clone();
    // Win32 WebView creation is dispatched by Wry; never block the tray/UI
    // thread waiting for that same dispatcher.
    let thread = std::thread::Builder::new()
        .name("settings-open".into())
        .spawn(move || loop {
            if let Err(e) = open_or_focus(&a) {
                eprintln!("[studio] {e}");
            }
            if !a
                .state::<Studio>()
                .requests
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .next()
            {
                break;
            }
        });
    if let Err(e) = thread {
        state
            .requests
            .lock()
            .unwrap_or_else(|x| x.into_inner())
            .opening = false;
        return Err(format!("Cannot open Settings: {e}"));
    }
    Ok(())
}
fn open_or_focus(app: &AppHandle) -> Result<(), String> {
    let win = match app.get_webview_window("settings") {
        Some(w) => w,
        None => {
            #[allow(unused_mut)]
            let mut builder = tauri::WebviewWindowBuilder::new(
                app,
                "settings",
                tauri::WebviewUrl::App("settings.html".into()),
            )
            .title("Notch Settings")
            .inner_size(960., 650.)
            .min_inner_size(300., 220.)
            .theme(Some(tauri::Theme::Dark))
            .background_color(tauri::window::Color(6, 7, 11, 255))
            .focusable(true)
            .visible(false)
            .center();
            #[cfg(windows)]
            {
                builder = builder.additional_browser_args(WEBVIEW2_LOW_MEM_ARGS);
            }
            builder
                .build()
                .map_err(|e| format!("Create Settings: {e}"))?
        }
    };
    crate::preferences::on_main(app, move |app| {
        if !app
            .state::<Studio>()
            .requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .allow_focus(crate::safe_mode::active())
        {
            return Ok(());
        }
        win.unminimize().map_err(|e| e.to_string())?;
        positioning::clamp_studio(&win)?;
        resume_webview(&win);
        memory_target(&win, false);
        win.show()
            .and_then(|_| win.set_focus())
            .map_err(|e| e.to_string())?;
        visible(app, true);
        let route = app
            .state::<Studio>()
            .requests
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .route
            .clone();
        if let Some(route) = route {
            let _ = win.emit_to("settings", "studio:navigate", route);
        }
        Ok(())
    })
}
#[tauri::command]
pub fn studio_take_route(window: WebviewWindow, app: AppHandle) -> Result<Option<String>, String> {
    crate::preferences::settings_only(&window)?;
    if crate::safe_mode::active() {
        clear_external(&app);
        return Ok(None);
    }
    Ok(app
        .state::<Studio>()
        .requests
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .route
        .take())
}
/// Shared Chromium flags applied identically to `tauri.conf.json` and every dynamic
/// `WebviewWindowBuilder` so all windows share a single low-memory WebView2 environment.
#[cfg(windows)]
pub use crate::platform::windows::health::WEBVIEW2_LOW_MEM_ARGS;
#[cfg(all(test, not(windows)))]
pub const WEBVIEW2_LOW_MEM_ARGS: &str = "--disable-gpu-shader-disk-cache --js-flags=--max-old-space-size=64 --disable-features=SkiaGraphite,msWebOOUI,msPdfOOUI,Translate,OptimizationHints --disable-background-networking --process-per-site --renderer-process-limit=1 --num-raster-threads=1 --force-gpu-mem-available-mb=64";

pub fn memory_target(_win: &WebviewWindow, _low: bool) {
    #[cfg(windows)]
    crate::platform::windows::health::memory_target(_win, _low);
}
pub fn suspend_webview(_win: &WebviewWindow) {
    #[cfg(windows)]
    crate::platform::windows::health::suspend_webview(_win);
}
pub fn resume_webview(_win: &WebviewWindow) {
    #[cfg(windows)]
    crate::platform::windows::health::resume_webview(_win);
}
pub fn watch_power(_app: &AppHandle) {
    #[cfg(windows)]
    if let Err(e) = crate::platform::windows::health::watch(_app) {
        eprintln!("[studio] power notifications unavailable: {e}");
    }
}
fn visible(app: &AppHandle, on: bool) -> bool {
    let Some(studio) = app.try_state::<Studio>() else {
        return false;
    };
    if studio.shown.swap(on, Ordering::AcqRel) == on {
        return false;
    }
    if !on {
        power_tier::release(app, "settings");
    }
    let _ = app.emit_to("settings", "studio:visibility", on);
    true
}
pub fn window_event(win: &Window, event: &WindowEvent) {
    if win.label() != "settings" {
        return;
    }
    let app = win.app_handle();
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            visible(app, false);
            let destroy = app
                .try_state::<Store>()
                .map(|s| {
                    s.current
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .destroy_settings_on_close
                })
                .unwrap_or(true);
            // Let the native close destroy the actual WebView. Keeping warm is
            // explicit; hide first, so a failed hide never eats the close event.
            if !destroy && win.hide().is_ok() {
                api.prevent_close();
                if let Some(w) = app.get_webview_window("settings") {
                    memory_target(&w, true);
                    suspend_webview(&w);
                }
            }
        }
        WindowEvent::Destroyed => {
            visible(app, false);
            power_tier::release(app, "settings");
        }
        WindowEvent::Resized(_) => {
            // WebView2 does not always forward document.visibilitychange for a
            // minimized native host. Update the renderer once per transition.
            if let (Ok(is_shown), Ok(min)) = (win.is_visible(), win.is_minimized()) {
                let active = is_shown && !min;
                if visible(app, active) {
                    if let Some(w) = app.get_webview_window("settings") {
                        memory_target(&w, !active)
                    }
                }
            }
        }
        WindowEvent::ScaleFactorChanged { .. } => {
            if let Some(w) = app.get_webview_window("settings") {
                let _ = positioning::clamp_studio(&w);
            }
        }
        _ => {}
    }
}
pub fn keep_alive(app: &AppHandle, code: Option<i32>) -> bool {
    // app.exit()/restart have an explicit code, including Quit from the tray.
    if code.is_some() {
        return false;
    }
    #[cfg(windows)]
    if app.tray_by_id("notch-tray").is_some() {
        return true;
    }
    app.get_webview_window("notch").is_some() || app.get_webview_window("dock").is_some()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalesce_opens_and_retain_cold_navigation() {
        let mut r = Requests::default();
        assert!(r.enqueue(None));
        assert!(!r.enqueue(Some("ffmpeg")));
        assert!(!r.enqueue(Some("soffice")));
        assert_eq!(r.route.take().as_deref(), Some("soffice"));
        assert!(r.next());
        assert!(!r.next());
        for _ in 0..10 {
            assert!(r.enqueue(None));
            assert!(!r.opening || !r.again);
            assert!(!r.next());
            assert!(r.route.is_none());
        }
    }
}
