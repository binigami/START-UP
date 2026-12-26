use crate::{
    platform::windows::{living_host as host, transfer, window},
    settings::taskbar_fields::{Layout, PinnedApp},
    skins::SkinStore,
    taskbar::TaskbarRecoveryMarker,
};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::Child,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
fn err(e: impl ToString) -> String {
    e.to_string()
}

pub fn watchdog() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--taskbar-watchdog") {
        return false;
    }
    let Some(pid) = args.next().and_then(|v| v.parse().ok()) else {
        return true;
    };
    let Some(state) = args.next().and_then(|v| v.parse().ok()) else {
        return true;
    };
    let m = TaskbarRecoveryMarker {
        native_taskbar_hidden: true,
        saved_appbar_state: Some(state),
        display: None,
        saved_work_area: None,
    };
    if let Err(e) = host::watch(pid, m) {
        eprintln!("[taskbar] Watchdog failed to arm: {e}");
    }
    true
}
struct Guard {
    child: Child,
    path: PathBuf,
    marker: TaskbarRecoveryMarker,
}
impl Guard {
    fn arm(app: &AppHandle) -> Result<Self, String> {
        let dir = app.path().app_config_dir().map_err(err)?;
        fs::create_dir_all(&dir).map_err(err)?;
        let path = dir.join("taskbar_recovery.json");
        let marker = host::snapshot()?;
        let bytes = serde_json::to_vec(&marker).map_err(err)?;
        if path.try_exists().map_err(err)? {
            return Err("Pending recovery. Use Restore Native Windows Taskbar Now.".into());
        }
        let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(err)?;
        file.write_all(&bytes)
            .and_then(|_| file.as_file().sync_all())
            .map_err(err)?;
        let mut child = host::spawn_watchdog(|command| {
            command.args([
                "--taskbar-watchdog",
                &std::process::id().to_string(),
                &marker.saved_appbar_state.unwrap().to_string(),
            ]);
        })
        .map_err(err)?;
        let mut pipe = child.stdout.take().ok_or("Watchdog pipe unavailable")?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0];
            let _ = tx.send(pipe.read_exact(&mut b).is_ok() && b == *b"R");
        });
        if rx.recv_timeout(Duration::from_secs(4)) != Ok(true) {
            return Err("Watchdog unavailable".into());
        }
        file.persist_noclobber(&path).map_err(err)?;
        Ok(Guard {
            child,
            path,
            marker,
        })
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        host::cancel_tray_overflow();
        let restored = host::restore(&self.marker);
        if finish_journal(&self.path, restored).is_ok() {
            if let Some(mut pipe) = self.child.stdin.take() {
                let _ = pipe.write_all(b"V");
            }
        } else {
            drop(self.child.stdin.take());
        }
        // Explorer may be restarting. Never wait indefinitely for the rescue process.
        for _ in 0..15 {
            if self.child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}
fn finish_journal(path: &std::path::Path, verified: bool) -> Result<(), String> {
    if !verified {
        return Err("Recovery pending".into());
    }
    fs::remove_file(path).map_err(err)
}
#[test]
fn marker_retained_until_verified() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("taskbar_recovery.json");
    fs::write(&path, b"armed").unwrap();
    assert!(finish_journal(&path, false).is_err() && path.exists());
    finish_journal(&path, true).unwrap();
    assert!(!path.exists());
}
type Watcher = (std::thread::JoinHandle<()>, std::sync::mpsc::Sender<()>);
#[derive(Default)]
struct Runtime {
    reconcile: std::sync::OnceLock<std::thread::Thread>,
    open: Mutex<()>,
    switch_active: AtomicBool,
    guard: Mutex<Option<Guard>>,
    beats: Mutex<HashMap<String, Instant>>,
    target: Mutex<Option<(window::FocusTarget, usize)>>,
    catalog: Mutex<Vec<Value>>,
    stop: AtomicBool,
    allowed: AtomicBool,
    watcher: Mutex<Option<Watcher>>,
    error: Mutex<String>,
    creation_failed: AtomicBool,
    maximized: AtomicBool,
}
fn release(app: &AppHandle) {
    host::cancel_tray_overflow();
    if let Some(r) = app.try_state::<Runtime>() {
        let mut watcher = r.watcher.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((worker, tx)) = watcher.take() {
            drop(tx);
            let _ = worker.join();
        }
        r.guard.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}
pub fn disable(app: &AppHandle) {
    if let Some(r) = app.try_state::<Runtime>() {
        r.allowed.store(false, Ordering::Release);
        release(app);
    }
}
pub fn configure(app: &AppHandle, s: &crate::settings::Settings) {
    if let Some(r) = app.try_state::<Runtime>() {
        if crate::taskbar::replace_native(&s.living) && !crate::taskbar::exiting() {
            r.allowed.store(true, Ordering::Release);
        } else {
            disable(app)
        }
        let _ = app.emit("living:options", ());
        if let Some(thread) = r.reconcile.get() {
            thread.unpark()
        }
    }
}
pub fn verify_restore(app: &AppHandle) -> Result<(), String> {
    let r = app.state::<Runtime>();
    let _lock = r.guard.lock().unwrap_or_else(|e| e.into_inner());
    let path = app
        .path()
        .app_config_dir()
        .map_err(err)?
        .join("taskbar_recovery.json");
    let pending = path.try_exists().map_err(err)?;
    let fallback = TaskbarRecoveryMarker {
        native_taskbar_hidden: true,
        saved_appbar_state: None,
        display: None,
        saved_work_area: None,
    };
    let marker = if pending {
        crate::taskbar::read_recovery_marker(&path).inspect_err(|_| {
            host::restore(&fallback);
        })?
    } else {
        fallback
    };
    if !host::restore(&marker) {
        return Err("Explorer recovery could not be verified".into());
    }
    if pending {
        finish_journal(&path, true)?
    }
    Ok(())
}
fn permitted(allowed: bool, stopped: bool, exiting: bool) -> bool {
    allowed && !stopped && !exiting
}
impl Runtime {
    fn permitted(&self) -> bool {
        permitted(
            self.allowed.load(Ordering::Acquire),
            self.stop.load(Ordering::Acquire),
            crate::taskbar::exiting(),
        )
    }
}
#[test]
fn late_tick_cannot_hide_after_shutdown() {
    assert!(permitted(true, false, false));
    assert!(!permitted(true, false, true));
    assert!(!permitted(false, false, false));
    assert!(!permitted(true, true, false));
}
fn eligible(replace: bool, ready: &[bool]) -> bool {
    replace && !ready.is_empty() && ready.iter().all(|b| *b)
}
#[test]
fn recovery_gate() {
    assert!(!eligible(false, &[true]));
    assert!(!eligible(true, &[]));
    assert!(!eligible(true, &[true, false]));
    assert!(eligible(true, &[true, true]));
}
fn bars(cfg: &crate::settings::taskbar_fields::Living, width: f64) -> Vec<(&'static str, f64)> {
    let w = (width - 16.).clamp(260., 1190.);
    match cfg.layout {
        Layout::Docked => vec![("docked", width)],
        Layout::Island => vec![("island", w)],
        Layout::SplitWidgets => {
            let mut rows = vec![];
            if cfg.telemetry && (cfg.cpu || cfg.ram) && w >= 760. {
                rows.push(("metrics", w * 0.19))
            }
            if cfg.media && w >= 620. {
                rows.push(("music", w * 0.19))
            }
            let status = (w * 0.24).clamp(152., 285.);
            rows.push((
                "apps",
                w - status - rows.iter().map(|r| r.1).sum::<f64>() - 10. * (rows.len() + 1) as f64,
            ));
            rows.push(("status", status));
            rows
        }
    }
}
#[test]
fn layouts_fit() {
    for width in [360., 640., 960., 1920.] {
        for mode in [Layout::Island, Layout::Docked, Layout::SplitWidgets] {
            let b = bars(
                &crate::settings::taskbar_fields::Living {
                    layout: mode,
                    ..Default::default()
                },
                width,
            );
            assert!(b.iter().all(|r| r.1 > 0.));
            assert!(
                b.iter().map(|r| r.1).sum::<f64>() + 10. * (b.len() - 1) as f64 <= width + 0.01
            );
        }
    }
}
fn create(app: &AppHandle, label: &str, menu: bool) -> Result<WebviewWindow, String> {
    if let Some(w) = app.get_webview_window(label) {
        return Ok(w);
    }
    let w = crate::studio::build_window(app, label, "living.html", |builder| {
        builder
            .title("Living Glass")
            .focused(false)
            .focusable(menu)
            .transparent(true)
            .decorations(false)
            .shadow(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .resizable(false)
    })
    .inspect_err(|_| {
        app.state::<Runtime>()
            .creation_failed
            .store(true, Ordering::Release);
    })?;
    host::style(&w, menu);
    if menu {
        let other = w.clone();
        w.on_window_event(move |e| {
            if matches!(e, tauri::WindowEvent::Destroyed) {
                host::clear_thumbs();
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                host::clear_thumbs();
                let _ = other.hide();
            }
            if matches!(e, tauri::WindowEvent::Focused(false)) {
                other
                    .state::<Runtime>()
                    .switch_active
                    .store(false, Ordering::Release);
                other
                    .state::<Runtime>()
                    .target
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take();
                host::clear_thumbs();
                let _ = other.hide();
            }
        });
    }
    Ok(w)
}
fn layout(app: &AppHandle) -> Result<(), String> {
    let r = app.state::<Runtime>();
    let s = crate::shelf::config(app);
    let cfg = &s.living;
    let mut keep = vec![];
    let mut ready = vec![];
    if cfg.enabled {
        let maximized =
            s.taskbar_dynamic_maximized && host::maximized(r.maximized.load(Ordering::Acquire));
        if r.maximized.swap(maximized, Ordering::AcqRel) != maximized {
            let _ = app.emit("living:options", ());
        }
        let auto = maximized && s.taskbar_maximized_style == "auto_hide";
        create(app, "living-menu", true)?;
        keep.push("living-menu".to_string());
        ready.push(r.beats.lock().unwrap().contains_key("living-menu"));
        for (i, monitor) in app.available_monitors().map_err(err)?.iter().enumerate() {
            let scale = monitor.scale_factor();
            let width = monitor.size().width as f64 / scale;
            let parts = bars(cfg, width);
            let mut x =
                (width - parts.iter().map(|p| p.1).sum::<f64>() - 10. * (parts.len() - 1) as f64)
                    / 2.;
            let base = monitor.position().y + monitor.size().height as i32;
            let edge = if r.guard.lock().unwrap().is_some() {
                base
            } else {
                (monitor.work_area().position.y + monitor.work_area().size.height as i32)
                    .min(base - (46. * scale) as i32)
            };
            for (part, size) in parts {
                let label = format!("living-{part}-{i}");
                let w = create(app, &label, false)?;
                let y = edge - (scale * (cfg.height() + cfg.lift())).round() as i32;
                window::place_atomic(
                    &w,
                    monitor.position().x + (x * scale).round() as i32,
                    y,
                    (size * scale).round() as u32,
                    (cfg.height() * scale).round() as u32,
                )?;
                let alive = r
                    .beats
                    .lock()
                    .unwrap()
                    .get(&label)
                    .is_some_and(|t| t.elapsed() < Duration::from_secs(6));
                if auto && !host::reveal(edge, y) {
                    if w.is_visible().unwrap_or(false) {
                        w.hide().map_err(err)?;
                    }
                } else if alive && !w.is_visible().unwrap_or(false) {
                    w.show().map_err(err)?;
                }
                ready.push(alive);
                keep.push(label);
                x += size + 10.;
            }
        }
    }
    for (label, w) in app.webview_windows() {
        if label.starts_with("living-") && !keep.contains(&label) {
            r.beats.lock().unwrap().remove(&label);
            let _ = w.destroy();
        }
    }
    if ready.len() == 1 {
        return Err("Waiting for a display".into());
    }
    if !eligible(crate::taskbar::replace_native(cfg), &ready) {
        release(app);
        return Ok(());
    }
    if crate::shelf::config(app).living != *cfg {
        return Ok(());
    }
    let mut watcher = r.watcher.lock().unwrap();
    if !r.permitted() {
        return Ok(());
    }
    let mut guard = r.guard.lock().unwrap();
    if watcher.as_ref().is_some_and(|w| w.0.is_finished()) {
        return Err("Waiting for Explorer to restart".into());
    }
    if guard.is_none() {
        *guard = Some(Guard::arm(app).inspect_err(|_| r.allowed.store(false, Ordering::Release))?);
    }
    if guard
        .as_mut()
        .unwrap()
        .child
        .try_wait()
        .map_err(err)?
        .is_some()
    {
        r.allowed.store(false, Ordering::Release);
        return Err("Watchdog exited".into());
    }
    if watcher.is_none() && r.permitted() {
        let a = app.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        *watcher = Some((
            std::thread::spawn(move || {
                let runtime = a.state::<Runtime>();
                loop {
                    {
                        let mut guard = runtime.guard.lock().unwrap_or_else(|e| e.into_inner());
                        if !runtime.permitted() {
                            break;
                        }
                        let Some(active) = guard.as_mut() else { break };
                        if !matches!(active.child.try_wait(), Ok(None)) {
                            runtime.allowed.store(false, Ordering::Release);
                            *runtime.error.lock().unwrap_or_else(|e| e.into_inner()) =
                                "Watchdog exited. Native taskbar restored or recovery pending."
                                    .into();
                            guard.take();
                            break;
                        }
                        if host::hide().is_err() {
                            break;
                        }
                    }
                    if !matches!(
                        rx.recv_timeout(Duration::from_millis(800)),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            }),
            tx,
        ));
    }
    Ok(())
}
pub fn start(app: &AppHandle) {
    app.manage(Runtime::default());
    configure(app, &crate::shelf::config(app));
    let previous = std::panic::take_hook();
    let rescue = app.clone();
    std::panic::set_hook(Box::new(move |info| {
        crate::taskbar::begin_shutdown();
        let r = rescue.state::<Runtime>();
        r.stop.store(true, Ordering::Release);
        if let Ok(mut guard) = r.guard.try_lock() {
            guard.take();
        } else {
            let a = rescue.clone();
            let _ = std::thread::Builder::new().spawn(move || release(&a));
        }
        previous(info)
    }));
    host::shortcuts(app.clone());
    let app = app.clone();
    std::thread::spawn(move || {
        let r = app.state::<Runtime>();
        let _ = r.reconcile.set(std::thread::current());
        let mut active = false;
        loop {
            if r.stop.load(Ordering::Acquire) {
                break;
            }
            let cfg = crate::shelf::config(&app).living;
            let enabled = cfg.enabled;
            // An exhausted creation retry must not become an 800 ms retry loop.
            if !enabled {
                r.creation_failed.store(false, Ordering::Release);
            }
            if (enabled || active) && !r.creation_failed.load(Ordering::Acquire) {
                let error = layout(&app).err().unwrap_or_default();
                if !error.is_empty() {
                    release(&app);
                    if r.creation_failed.load(Ordering::Acquire) {
                        for (label, window) in app.webview_windows() {
                            if label.starts_with("living-") {
                                let _ = window.destroy();
                            }
                        }
                        r.beats.lock().unwrap().clear();
                    }
                }
                if !error.is_empty() || !cfg.replace || r.permitted() {
                    *r.error.lock().unwrap() = error;
                }
            }
            active = enabled;
            std::thread::park_timeout(Duration::from_millis(800));
        }
    });
}
pub fn failure(app: &AppHandle) -> Option<String> {
    let value = app.state::<Runtime>().error.lock().ok()?.clone();
    (!value.is_empty()).then_some(value)
}
pub fn stop(app: &AppHandle) {
    if let Some(r) = app.try_state::<Runtime>() {
        r.stop.store(true, Ordering::Release);
        // The layout thread may be blocked on a WebView creation dispatched
        // to this UI thread. It never hides Explorer. Join the mutation worker
        // below and let the gated layout thread finish without a UI deadlock.
        if let Some(thread) = r.reconcile.get() {
            thread.unpark()
        }
    }
    disable(app);
    host::clear_thumbs();
}
pub fn shortcut(app: &AppHandle, key: &str) {
    let _ = open(app, key, None);
}
fn open(app: &AppHandle, key: &str, from: Option<&WebviewWindow>) -> Result<(), String> {
    let cfg = crate::shelf::config(app).living;
    if !cfg.enabled || crate::taskbar::exiting() {
        return Err("Adaptive taskbar is off".into());
    }
    let r = app.state::<Runtime>();
    let _open = r.open.lock().map_err(|_| "Menu unavailable")?;
    if from.is_some_and(|w| w.label() == "settings") {
        for _ in 0..100 {
            if r.beats.lock().unwrap().contains_key("living-menu") {
                break;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
    if !r.beats.lock().unwrap().contains_key("living-menu") {
        return Err("Menu is still loading".into());
    }
    let menu = app
        .get_webview_window("living-menu")
        .ok_or("Menu unavailable")?;
    if key == "commit"
        || matches!(key, "next" | "previous")
            && r.switch_active.load(Ordering::Acquire)
            && menu.is_visible().unwrap_or(false)
    {
        return menu.emit("living:open", key).map_err(err);
    }
    r.switch_active.store(
        matches!(key, "next" | "previous" | "switch"),
        Ordering::Release,
    );
    let m = from
        .and_then(|w| w.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .ok_or("Display unavailable")?;
    let d = m.scale_factor();
    let size = m.size();
    let base = m.position().y + size.height as i32;
    let edge = if app.state::<Runtime>().guard.lock().unwrap().is_some() {
        base
    } else {
        (m.work_area().position.y + m.work_area().size.height as i32).min(base - (46. * d) as i32)
    };
    host::clear_thumbs();
    let (width, height, right) = match key {
        "quick" => (390., 518., true),
        "date" | "hub" => (438., 710., true),
        "tray-menu" => (236., 156., true),
        "clipboard" => (806., 514., false),
        "next" | "previous" | "switch" => (840., 206., false),
        "start" => (594., 596., false),
        _ => return Err("Unknown menu".into()),
    };
    let w = (width * d).min(size.width as f64 - 16.) as u32;
    let gap = (cfg.height() + cfg.lift() + 8.) * d;
    let h = (height * d).min((edge - m.position().y) as f64 - gap - 8.) as u32;
    let x = m.position().x
        + if right {
            (size.width - w) as i32 - (9. * d) as i32
        } else {
            ((size.width - w) / 2) as i32
        };
    window::place_atomic(&menu, x, edge - h as i32 - gap as i32, w, h)?;
    if !menu.is_visible().unwrap_or(false) {
        *app.state::<Runtime>().target.lock().unwrap() =
            window::capture_focus(&menu)?.map(|t| (t, transfer::foreground_id()));
    }
    menu.show().map_err(err)?;
    if let Err(e) = menu.set_focus().and_then(|_| menu.emit("living:open", key)) {
        let _ = menu.hide();
        return Err(err(e));
    }
    Ok(())
}

#[tauri::command]
pub async fn living_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    value: Value,
) -> Result<Value, String> {
    if window.label() == "settings" {
        match (action.as_str(), value.as_str()) {
            ("open", Some("start" | "quick" | "hub" | "clipboard" | "switch")) => {}
            ("palette", _) => {
                return tauri::async_runtime::spawn_blocking(move || {
                    let color = host::palette(value == true);
                    if value == true {
                        let _ = app.emit("living:options", ());
                    }
                    Ok(json!(color))
                })
                .await
                .map_err(err)?
            }
            ("system", Some("taskbar" | "personalization-start")) => {
                host::launch(&format!("ms-settings:{}", value.as_str().unwrap()))?;
                return Ok(Value::Null);
            }
            _ => return Err("Unsupported test action".into()),
        }
    } else if !window.label().starts_with("living-") {
        return Err("Living Glass required".into());
    }
    tauri::async_runtime::spawn_blocking(move || dispatch(app, window, action, value))
        .await
        .map_err(err)?
}

fn dispatch(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    value: Value,
) -> Result<Value, String> {
    let _apartment = host::apartment();
    let r = app.state::<Runtime>();
    let key = value.as_str().unwrap_or_default();
    let s = crate::shelf::config(&app);
    if !s.living.enabled {
        return Err("Adaptive taskbar is off".into());
    }
    let private = crate::safe_mode::active();
    match action.as_str() {
        "beat" => {
            r.beats
                .lock()
                .unwrap()
                .insert(window.label().into(), Instant::now());
            return Ok(json!(private));
        }
        "quiet" if window.label() == "living-menu" => {
            let next = crate::preferences::change(
                &app,
                |s| {
                    let mut next = s.clone();
                    next.living.quiet = !s.living.quiet;
                    Ok(next)
                },
                None,
            )?;
            app.emit("living:quiet", next.living.quiet).map_err(err)?;
            return Ok(json!(next.living.quiet));
        }
        "options" => {
            let skin = app
                .state::<SkinStore>()
                .resolve_surface("taskbar", &s.skin_slots);
            let color = if s.living.manual {
                if s.taskbar_use_skin_tint {
                    skin.tokens.accent
                } else {
                    s.taskbar_tint_hex
                }
            } else {
                host::palette(false).unwrap_or(skin.tokens.accent)
            };
            let finish = if r.maximized.load(Ordering::Acquire)
                && s.taskbar_dynamic_maximized
                && s.taskbar_maximized_style != "auto_hide"
            {
                &s.taskbar_maximized_style
            } else {
                &s.taskbar_style
            };
            host::finish(&window, finish, &color, s.taskbar_opacity);
            let pins = host::enrich_pins(&s.start_drawer_pinned);
            return Ok(
                json!({"vault":s.clipboard_enabled,"focus":s.focus_enabled,"mediaEnabled":s.media_enabled,"finish":finish,"opacity":s.taskbar_opacity,"icons":s.taskbar_icon_style,"color":color,"living":s.living,"tier":s.performance_tier,"user":std::env::var("USERNAME").unwrap_or_default(),"pins":pins,"safe":private}),
            );
        }
        "open" => open(&app, key, Some(&window))?,
        "thumbnails" if window.label() == "living-menu" => {
            let _open = r.open.lock().map_err(|_| "Menu unavailable")?;
            if r.switch_active.load(Ordering::Acquire) && s.living.thumbnails {
                host::thumbs(&window, &value)?
            } else {
                host::clear_thumbs()
            }
        }
        "group" => {
            let menu = app
                .get_webview_window("living-menu")
                .ok_or("Menu unavailable")?;
            menu.emit("living:group", key).map_err(err)?;
            open(&app, "switch", Some(&window))?;
        }
        "hide" if window.label() == "living-menu" => {
            r.switch_active.store(false, Ordering::Release);
            host::clear_thumbs();
            let target = r.target.lock().unwrap().take();
            if let Some((prev, _)) = target {
                let _ = window::restore_focus(&window, Some(prev));
            }
            window.hide().map_err(err)?;
        }
        "paste" => {
            if private {
                return Err("Clipboard hidden".into());
            }
            let (previous, id) = r
                .target
                .lock()
                .unwrap()
                .take()
                .ok_or("Copied. No previous app.")?;
            window::restore_focus(&window, Some(previous))?;
            window.hide().map_err(err)?;
            std::thread::sleep(Duration::from_millis(110));
            host::paste(id)?;
        }
        "status" => return Ok(host::status()),
        "apps" => {
            let mut rows = r.catalog.lock().unwrap();
            if rows.is_empty() {
                *rows = host::apps();
            }
            return Ok(json!(*rows));
        }
        "windows" => {
            return Ok(if private {
                json!([])
            } else {
                json!(host::windows())
            })
        }
        "activate" | "close" if !private => {
            host::activate(key, action == "close", window.label() != "living-menu")?
        }
        "launch" | "pin" => {
            let target = key.to_owned();
            let found = r
                .catalog
                .lock()
                .unwrap()
                .iter()
                .find(|row| row["target"] == target)
                .cloned()
                .or_else(|| {
                    host::windows()
                        .into_iter()
                        .find(|row| row["target"] == target)
                });
            let pinned = s.start_drawer_pinned.iter().find(|p| p.target == target);
            if !crate::settings::taskbar_fields::is_safe_app_target(&target)
                || found.is_none() && pinned.is_none()
            {
                return Err("Unknown application".into());
            }
            if action == "launch" {
                host::launch(key)?;
            } else {
                let name = found
                    .as_ref()
                    .and_then(|row| row["app"].as_str().or(row["name"].as_str()))
                    .unwrap_or_default()
                    .to_string();
                let updated = crate::preferences::change(
                    &app,
                    move |old| {
                        let mut next = old.clone();
                        let pins = &mut next.start_drawer_pinned;
                        if pins.iter().any(|p| p.target == target) {
                            pins.retain(|p| p.target != target)
                        } else {
                            pins.push(PinnedApp { name, target })
                        }
                        Ok(next)
                    },
                    None,
                )?;
                app.emit("living:pins", &updated.start_drawer_pinned)
                    .map_err(err)?;
                return Ok(json!(updated.start_drawer_pinned));
            }
        }
        "networks" => return host::networks(key),
        "plans" => return host::plans(key),
        "radios" => return host::radios(key),
        "brightness" => return host::brightness(&window, value.as_u64()),
        "settings" => crate::studio::open(&app)?,
        "restore-taskbar" if window.label() == "living-menu" => {
            crate::taskbar::restore_native_taskbar_action(&app)?;
        }
        "quit" if window.label() == "living-menu" => {
            crate::taskbar::stop(&app);
            app.exit(0);
        }
        "snip" | "eyedropper" => crate::screen_tools::open_tool(&app, &action)?,
        "system" if window.label() == "living-menu" || key == "tray" => {
            let replace_active = r.guard.lock().unwrap_or_else(|e| e.into_inner()).is_some();
            host::action_with_replace(key, replace_active)?;
        }
        _ => return Err("Unsupported control".into()),
    }
    Ok(Value::Null)
}

#[test]
fn split_modules_release_their_window_space() {
    let mut cfg = crate::settings::taskbar_fields::Living::default();
    let full = bars(&cfg, 1920.);
    assert_eq!(full.len(), 4);
    cfg.telemetry = false;
    cfg.media = false;
    let compact = bars(&cfg, 1920.);
    assert_eq!(compact.len(), 2);
    assert!(compact[0].1 > full[2].1);
}
