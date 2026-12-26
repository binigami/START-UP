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
// Only call from a worker. Wry dispatches creation to the UI thread and waits
// for it, so the UI dispatcher must never acquire this lock or join the worker.
static WEBVIEW_CREATION: Mutex<()> = Mutex::new(());
static LAST_WEBVIEW_FAILURE: Mutex<Option<serde_json::Value>> = Mutex::new(None);

pub(crate) fn last_webview_failure() -> Option<serde_json::Value> {
    LAST_WEBVIEW_FAILURE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn create_serialized<T>(
    mut build: impl FnMut() -> Result<T, String>,
    mut failed: impl FnMut(u8, &str, bool),
) -> Result<T, String> {
    let _guard = WEBVIEW_CREATION.lock().unwrap_or_else(|e| e.into_inner());
    for attempt in 1..=2 {
        match build() {
            Ok(value) => return Ok(value),
            Err(error) => {
                let retry = attempt == 1 && error.to_ascii_lowercase().contains("0x8007139f");
                failed(attempt, &error, retry);
                if !retry {
                    return Err(error);
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
    }
    unreachable!()
}

type Builder<'a> = tauri::WebviewWindowBuilder<'a, tauri::Wry, AppHandle>;

pub(crate) fn build_window<'a>(
    app: &'a AppHandle,
    label: &str,
    page: &str,
    configure: impl Fn(Builder<'a>) -> Builder<'a>,
) -> Result<WebviewWindow, String> {
    create_serialized(
        || {
            let builder = configure(Builder::new(
                app,
                label,
                tauri::WebviewUrl::App(page.into()),
            ))
            .visible(false);
            // Like the configured notch, use the app's default user-data directory.
            #[cfg(windows)]
            let builder = builder
                .additional_browser_args(WEBVIEW2_LOW_MEM_ARGS)
                .incognito(false)
                .browser_extensions_enabled(false);
            builder
                .build()
                .map_err(|e| format!("Create WebView {label}: {e}"))
        },
        |attempt, error, retry| {
            #[cfg(windows)]
            let args = WEBVIEW2_LOW_MEM_ARGS;
            #[cfg(not(windows))]
            let args = "";
            // Export only our known labels and options. Raw OS errors stay local.
            let details = serde_json::json!({
                "label": label, "page": page, "attempt": attempt, "retry": retry,
                "additional_browser_args": args, "data_directory": "app default",
                "browser_extensions_enabled": false, "incognito": false, "visible": false,
                "invalid_state": error.to_ascii_lowercase().contains("0x8007139f")
            });
            eprintln!("[webview] {details} {error}");
            *LAST_WEBVIEW_FAILURE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(details);
        },
    )
}

fn open_or_focus(app: &AppHandle) -> Result<(), String> {
    let win = match app.get_webview_window("settings") {
        Some(w) => w,
        None => crate::studio::build_window(app, "settings", "settings.html", |builder| {
            builder
                .title("Notch Settings")
                .inner_size(960., 650.)
                .min_inner_size(300., 220.)
                .theme(Some(tauri::Theme::Dark))
                .background_color(tauri::window::Color(6, 7, 11, 255))
                .focusable(true)
                .center()
        })?,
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
    fn transient_webview_failure_retries_once() {
        let mut attempts = 0;
        let result = create_serialized(
            || {
                attempts += 1;
                if attempts == 1 {
                    Err("HRESULT(0x8007139F)".into())
                } else {
                    Ok(42)
                }
            },
            |attempt, _, retry| {
                assert_eq!(attempt, 1);
                assert!(retry);
            },
        );
        assert_eq!(result, Ok(42));
        assert_eq!(attempts, 2);
        for (message, expected) in [("0x8007139f", 2), ("duplicate label", 1)] {
            let mut calls = 0;
            let result: Result<(), String> = create_serialized(
                || {
                    calls += 1;
                    Err(message.into())
                },
                |_, _, _| {},
            );
            assert_eq!(result, Err(message.into()));
            assert_eq!(calls, expected);
        }
    }

    #[test]
    fn dynamic_webviews_do_not_build_concurrently() {
        use std::sync::{atomic::AtomicUsize, Barrier};
        let workers = Barrier::new(4);
        let active = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    workers.wait();
                    create_serialized(
                        || {
                            assert_eq!(active.fetch_add(1, Ordering::SeqCst), 0);
                            std::thread::sleep(std::time::Duration::from_millis(10));
                            active.fetch_sub(1, Ordering::SeqCst);
                            Ok(())
                        },
                        |_, _, _| {},
                    )
                    .unwrap();
                });
            }
        });
    }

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
