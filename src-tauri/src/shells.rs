//! Two native windows, one per shell. Hidden WebViews park their cursor worker.
#[cfg(windows)]
use crate::{
    features::notch::{behavior::classify, hover::Hover},
    platform::windows::window as native,
};
use crate::{
    features::notch::{
        behavior::Region,
        positioning::{
            resting_stage, wheel_in_stage, wheel_plan, Frame, Layout, Screen, Shell, WheelPlan,
        },
    },
    settings::{Placement, Profile, Reduce, Settings, Shape},
};
use serde::Serialize;
#[cfg(windows)]
use std::time::Instant;
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Condvar, Mutex, MutexGuard,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
#[cfg(not(windows))]
use tauri::{PhysicalPosition, PhysicalSize};
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
fn err(e: impl ToString) -> String {
    e.to_string()
}
#[derive(Serialize, Clone)]
pub struct MonitorInfo {
    pub id: String,
    pub label: String,
    pub primary: bool,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}
struct Display {
    info: MonitorInfo,
    full: Screen,
    work: Screen,
}
fn screens(app: &AppHandle) -> Result<Vec<Display>, String> {
    let primary = app.primary_monitor().map_err(err)?;
    app.available_monitors()
        .map_err(err)?
        .into_iter()
        .enumerate()
        .map(|(i, m)| {
            let p = m.position();
            let z = m.size();
            let scale = m.scale_factor();
            let work = m.work_area();
            if !scale.is_finite() || scale <= 0. || z.width == 0 || z.height == 0 {
                return Err("invalid monitor dimensions".into());
            }
            let id = m
                .name()
                .cloned()
                .unwrap_or_else(|| format!("display@{},{}", p.x, p.y));
            let is_primary = primary.as_ref().is_some_and(|pm| pm.position() == p);
            let info = MonitorInfo {
                id,
                label: format!("Display {} · {} × {}", i + 1, z.width, z.height),
                primary: is_primary,
                x: p.x,
                y: p.y,
                width: z.width,
                height: z.height,
                scale,
            };
            let full = Screen {
                x: p.x,
                y: p.y,
                w: z.width,
                h: z.height,
                scale,
            };
            let work = Screen {
                x: work.position.x,
                y: work.position.y,
                w: work.size.width,
                h: work.size.height,
                scale,
            };
            Ok(Display {
                info,
                full,
                work: if work.w == 0 || work.h == 0 {
                    full
                } else {
                    work
                },
            })
        })
        .collect()
}
pub fn monitors(app: &AppHandle) -> Result<Vec<MonitorInfo>, String> {
    Ok(screens(app)?.into_iter().map(|m| m.info).collect())
}
fn quiet(s: &Settings) -> bool {
    let quiet = s.motion_profile == Profile::Battery || s.reduce_motion_mode == Reduce::On;
    #[cfg(windows)]
    {
        quiet || !native::animation_enabled()
    }
    #[cfg(not(windows))]
    quiet
}
pub fn enabled(s: &Settings, k: Shell) -> bool {
    match k {
        Shell::Bar => s.bar_enabled,
        Shell::Dock => s.dock_enabled,
    }
}
#[derive(Clone, Copy)]
struct Drag {
    origin: [f64; 2],
    cursor: [i32; 2],
    frame: Frame,
}
/// A Win32 call/renderer notification can fail *after* partially doing its work.
/// Keep the last confirmed state separate from the newest request. A delayed
/// Hide may commit only its own ticket, never a subsequent Show's.
#[derive(Debug, Default)]
struct Visibility {
    shown: bool,
    wanted: bool,
    in_flight: bool,
    retry: bool,
    serial: u64,
}
impl Visibility {
    fn request(&mut self, target: bool, repair: bool) -> Option<u64> {
        if self.wanted == target
            && (self.in_flight || (!self.retry && self.shown == target && !repair))
        {
            return None;
        }
        self.wanted = target;
        self.serial = self.serial.wrapping_add(1);
        self.in_flight = true;
        self.retry = false;
        Some(self.serial)
    }
    fn finish(&mut self, ticket: u64, success: bool) {
        if self.serial == ticket {
            self.in_flight = false;
            self.retry = !success;
            if success {
                self.shown = self.wanted;
            }
        }
    }
    fn active(&self) -> bool {
        self.shown && self.wanted
    }
}
#[derive(Clone, Copy)]
enum Refresh {
    /// Initial layout happens while hidden. Ordinary user requests never wait
    /// indefinitely for a renderer that missed its first readiness handshake.
    Prepare,
    User,
    Ready,
    #[cfg(windows)]
    Display,
}
impl Refresh {
    fn show_enabled(self, enabled: bool, ready: bool) -> bool {
        enabled && (!matches!(self, Self::Prepare) || ready)
    }
}
struct Input {
    settings: Settings,
    ready: bool,
    visibility: Visibility,
    stopping: bool,
    regions: Vec<Region>,
    trigger: Option<Region>,
    expanded: bool,
    menu: bool,       // renderer-reported context menu (8.2)
    panel_open: bool, // primary bar menu or wheel
    context_host: bool,
    compression_editor: bool,
    compact: Option<Frame>, // authoritative return frame, never inferred from open wheel bounds
    keyboard: bool,
    #[cfg(windows)]
    previous_focus: Option<native::FocusTarget>,
    drag: Option<Drag>,
    frame: Option<Frame>,
    #[cfg(windows)]
    display_epoch: u64,
    hover_epoch: u64,
}
struct Lane {
    kind: Shell,
    win: WebviewWindow,
    inner: Mutex<Input>,
    wake: Condvar,
}
struct DockHandle {
    lane: Arc<Lane>,
    #[cfg(windows)]
    worker: Option<JoinHandle<()>>,
}
pub struct Desktop {
    bar: Arc<Lane>,
    dock: Mutex<Option<DockHandle>>,
    dock_gen: AtomicU64,
    dock_pending: std::sync::atomic::AtomicBool,
    bar_worker: Mutex<Option<JoinHandle<()>>>,
}
fn init_lane(
    k: Shell,
    win: WebviewWindow,
    s: &Settings,
) -> Result<(Arc<Lane>, Option<JoinHandle<()>>), String> {
    #[cfg(windows)]
    let hwnd = native::init(&win)?;
    let lane = Arc::new(Lane {
        kind: k,
        win,
        inner: Mutex::new(Input {
            settings: s.clone(),
            ready: false,
            visibility: Visibility::default(),
            stopping: false,
            regions: vec![],
            trigger: None,
            expanded: false,
            menu: false,
            panel_open: false,
            context_host: false,
            compression_editor: false,
            compact: None,
            keyboard: false,
            #[cfg(windows)]
            previous_focus: None,
            drag: None,
            frame: None,
            #[cfg(windows)]
            display_epoch: 0,
            hover_epoch: 0,
        }),
        wake: Condvar::new(),
    });
    #[cfg(windows)]
    let worker = {
        // Sampling alone can miss a very short outside click. If this
        // shell deliberately took keyboard focus, real OS deactivation
        // is also authoritative; do not hook or intercept other apps.
        let weak = Arc::downgrade(&lane);
        lane.win.on_window_event(move |event| {
            if !matches!(event, tauri::WindowEvent::Focused(false)) {
                return;
            }
            if let Some(l) = weak.upgrade() {
                let open = {
                    let i = lock(&l.inner);
                    i.keyboard
                        && i.visibility.active()
                        && !i.stopping
                        && (i.panel_open || i.context_host || i.menu)
                };
                if open {
                    if let Err(e) = l.win.emit_to(
                        l.kind.label(),
                        "shell:menu-close",
                        serde_json::json!({"reason": "outside"}),
                    ) {
                        eprintln!("[{}] native menu deactivation: {e}", l.kind.label());
                    }
                }
            }
        });
        let l = lane.clone();
        let (ready, rx) = std::sync::mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name(format!("{}-hit-test", k.label()))
            .spawn(move || match native::prepare_thread() {
                Ok(()) => {
                    if ready.send(Ok(())).is_ok() {
                        poll(l, hwnd);
                    }
                }
                Err(e) => {
                    let _ = ready.send(Err(e));
                }
            })
            .map_err(err)?;
        rx.recv()
            .map_err(|e| format!("initialize cursor worker: {e}"))??;
        Some(handle)
    };
    #[cfg(not(windows))]
    let worker = None;
    Ok((lane, worker))
}
pub(crate) fn adaptive_shell_poll_ms(
    kind: Shell,
    cursor_y: Option<i32>,
    monitor_top: i32,
    scale: f64,
    hovered: bool,
    expanded: bool,
    dragging: bool,
) -> u64 {
    if hovered || expanded || dragging {
        return 16;
    }
    if kind == Shell::Bar {
        if let Some(cy) = cursor_y {
            let band_px = (160.0 * scale.max(1.0)).round() as i32;
            if cy - monitor_top <= band_px {
                return 16;
            }
        }
    }
    60
}
pub(crate) fn should_spawn_dock(dock_enabled: bool) -> bool {
    dock_enabled
}
impl Desktop {
    pub fn start(app: &AppHandle, s: &Settings) -> Result<Self, String> {
        let win = app
            .get_webview_window(Shell::Bar.label())
            .ok_or_else(|| format!("missing {} window", Shell::Bar.label()))?;
        let (bar, bar_worker) = init_lane(Shell::Bar, win, s)?;
        Ok(Self {
            bar,
            dock: Mutex::new(None),
            dock_gen: AtomicU64::new(0),
            dock_pending: Default::default(),
            bar_worker: Mutex::new(bar_worker),
        })
    }
    fn lane_opt(&self, k: Shell) -> Option<Arc<Lane>> {
        match k {
            Shell::Bar => Some(self.bar.clone()),
            Shell::Dock => lock(&self.dock).as_ref().map(|d| d.lane.clone()),
        }
    }
    fn ensure_dock(&self, app: &AppHandle, s: &Settings) -> Result<Option<Arc<Lane>>, String> {
        if !should_spawn_dock(s.dock_enabled) {
            self.destroy_dock(app);
            return Ok(None);
        }
        if let Some(existing) = lock(&self.dock).as_ref() {
            return Ok(Some(existing.lane.clone()));
        }
        // Reconciliation runs on the dispatcher. A worker must own the build
        // and release the creation gate before dispatching the hidden HWND back.
        if self.dock_pending.swap(true, Ordering::AcqRel) {
            return Ok(None);
        }
        let app = app.clone();
        let gen = self.dock_gen.load(Ordering::Acquire);
        let spawn = thread::Builder::new().name("dock-open".into()).spawn(move || {
            let result = crate::studio::build_window(&app, "dock", "dock.html", |builder| {
                builder
                    .title("")
                    .inner_size(320., 300.)
                    .decorations(false)
                    .transparent(true)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .focusable(false)
                    .resizable(false)
                    .shadow(false)
            });
            if let Err(e) = crate::preferences::on_main(&app, move |app| {
                let desktop = app.state::<Desktop>();
                desktop.dock_pending.store(false, Ordering::Release);
                let settings = current_settings(app)?;
                if desktop.dock_gen.load(Ordering::Acquire) != gen || !settings.dock_enabled {
                    if let Ok(win) = result {
                        let _ = win.destroy();
                    }
                    if settings.dock_enabled && !lock(&desktop.bar.inner).stopping {
                        desktop.ensure_dock(app, &settings)?;
                    }
                    return Ok(());
                }
                let win = result?;
                if let Err(e) = desktop.attach_dock(win.clone(), &settings) {
                    let _ = win.destroy();
                    return Err(e);
                }
                desktop.reconcile(app, &settings, Some(Shell::Dock), Refresh::Prepare)
            }) {
                eprintln!("[shells] Dock initialization failed: {e}");
            }
        });
        if let Err(e) = spawn {
            self.dock_pending.store(false, Ordering::Release);
            return Err(format!("Cannot start Dock creation: {e}"));
        }
        Ok(None)
    }
    fn attach_dock(&self, win: WebviewWindow, s: &Settings) -> Result<(), String> {
        let (lane, worker) = init_lane(Shell::Dock, win, s)?;
        let mut slot = lock(&self.dock);
        *slot = Some(DockHandle {
            lane,
            #[cfg(windows)]
            worker,
        });
        #[cfg(not(windows))]
        let _ = worker;
        Ok(())
    }
    fn destroy_dock(&self, app: &AppHandle) {
        crate::wallpaper::set_interaction_pause(app, "dock", false);
        self.dock_gen.fetch_add(1, Ordering::AcqRel);
        let handle = lock(&self.dock).take();
        if let Some(h) = handle {
            let _ = release_keyboard(&h.lane);
            lock(&h.lane.inner).stopping = true;
            h.lane.wake.notify_one();
            #[cfg(windows)]
            if let Some(j) = h.worker {
                if j.join().is_err() {
                    eprintln!("[shells] dock cursor worker exited unexpectedly");
                }
            }
            let _ = h.lane.win.destroy();
        } else if !self.dock_pending.load(Ordering::Acquire) {
            if let Some(w) = app.get_webview_window("dock") {
                let _ = w.destroy();
            }
        }
    }
    pub fn stop(&self) {
        self.dock_gen.fetch_add(1, Ordering::AcqRel);
        lock(&self.bar.inner).stopping = true;
        self.bar.wake.notify_one();
        if let Some(j) = lock(&self.bar_worker).take() {
            if j.join().is_err() {
                eprintln!("[shells] bar cursor worker exited unexpectedly");
            }
        }
        if let Some(h) = lock(&self.dock).take() {
            lock(&h.lane.inner).stopping = true;
            h.lane.wake.notify_one();
            #[cfg(windows)]
            if let Some(j) = h.worker {
                if j.join().is_err() {
                    eprintln!("[shells] dock cursor worker exited unexpectedly");
                }
            }
        }
    }
    pub fn layout(&self, k: Shell) -> Result<Layout, String> {
        let Some(l) = self.lane_opt(k) else {
            return Err("shell placement not ready".into());
        };
        let res = lock(&l.inner)
            .frame
            .map(|f| f.layout)
            .ok_or_else(|| "shell placement not ready".to_string());
        res
    }
    /// Recheck a real OLE Enter/Drop in the same CSS coordinate space as
    /// shell_geometry. Cursor monitoring is sampled; a fast drag can cross
    /// an outline between two samples. Never mint a ticket on an empty pixel.
    pub fn accepts_drop(&self, k: Shell, xy: [f64; 2]) -> bool {
        let Some(l) = self.lane_opt(k) else {
            return false;
        };
        let i = lock(&l.inner);
        i.visibility.active()
            && !i.stopping
            && !i.compression_editor
            && !i.menu
            && i.frame.is_some_and(|f| {
                crate::features::notch::behavior::drop_hit(
                    xy,
                    [f.layout.width, f.layout.height],
                    &i.regions,
                )
            })
    }
    pub fn geometry(
        &self,
        k: Shell,
        regions: Vec<Region>,
        expanded: bool,
        menu: bool,
        trigger: Option<Region>,
        compression_editor: bool,
    ) -> Result<(), String> {
        if regions.len() > 16
            || regions.iter().any(|r| !r.valid())
            || trigger.is_some_and(|r| k != Shell::Bar || !r.valid())
        {
            return Err("invalid shell geometry".into());
        }
        let Some(l) = self.lane_opt(k) else {
            return Ok(());
        };
        let mut i = lock(&l.inner);
        let changed = i.expanded != expanded
            || i.menu != menu
            || i.trigger != trigger
            || i.compression_editor != compression_editor
            || i.regions != regions;
        i.compression_editor = compression_editor;
        i.trigger = trigger;
        i.regions = regions;
        i.expanded = expanded;
        i.menu = menu;
        if changed {
            l.wake.notify_one()
        }
        Ok(())
    }
    /// This runs on Tauri's UI dispatcher. Only an explicitly activated menu
    /// is focusable. Opening because of dwell, pin or launch cannot steal focus.
    pub fn menu_state(
        &self,
        app: &AppHandle,
        k: Shell,
        open: bool,
        context: bool,
        focus: bool,
    ) -> Result<Layout, String> {
        let Some(l) = self.lane_opt(k) else {
            return Err("shell is hidden".into());
        };
        let (was, desired, snapshot, s, old_context, old_panel) = {
            let i = lock(&l.inner);
            if open && (!enabled(&i.settings, k) || i.stopping) {
                return Err("shell is hidden".into());
            }
            (
                i.keyboard,
                i.visibility.wanted,
                i.compact.or(i.frame),
                i.settings.clone(),
                i.context_host,
                i.panel_open,
            )
        };
        let (wheel, ctx) = if context {
            (old_panel, open)
        } else {
            (open, old_context)
        };
        let current = snapshot.ok_or("shell placement not ready")?;
        // Re-query work area + DPI for each open/close, not every cursor tick.
        // The old compact anchor identifies the originating monitor even if the
        // expanded HWND had to shift inward at a screen edge.
        let compact = if k == Shell::Dock {
            let ms = screens(app)?;
            let d = display_at(&ms, current.anchor())
                .or_else(|| ms.iter().find(|m| m.info.primary))
                .or_else(|| ms.first())
                .ok_or("no display available")?;
            if d.work == current.screen {
                if !old_context && !old_panel {
                    let p = l.win.inner_position().map_err(err)?;
                    Frame {
                        x: p.x,
                        y: p.y,
                        ..current
                    }
                } else {
                    current
                }
            } else {
                resting_stage(k, &s, d.work)
            }
        } else {
            current
        };
        let target = if k == Shell::Dock && wheel {
            wheel_in_stage(compact, s.effective_wheel_radius(), s.wheel_safe_padding_px)
        } else {
            compact
        };
        // All normal phases have identical native bounds for Shell::Bar.
        // Skip redundant Win32 queries & shell:layout emits when Bar frame is unchanged.
        if k == Shell::Dock || current != target {
            place_checked(&l, target, true)?;
        }
        {
            let mut i = lock(&l.inner);
            i.panel_open = wheel;
            crate::wallpaper::set_interaction_pause(app, k.label(), wheel || ctx);
            i.context_host = ctx;
            i.compact = (wheel || ctx).then_some(compact);
            if k == Shell::Dock && (old_context != ctx || old_panel != wheel) {
                i.hover_epoch += 1;
            }
        }
        l.wake.notify_one();
        if open && focus && desired {
            if !was {
                #[cfg(windows)]
                {
                    lock(&l.inner).previous_focus = native::capture_focus(&l.win)?;
                }
                l.win.set_focusable(true).map_err(err)?;
                lock(&l.inner).keyboard = true;
            }
            #[cfg(windows)]
            native::ensure_shell_style(&l.win)?;
            l.win.set_focus().map_err(err)?;
        } else if was && !wheel && !ctx {
            release_keyboard(&l)?;
        }
        crate::studio::memory_target(&l.win, !wheel && !ctx);
        Ok(target.layout)
    }
    pub fn prepare_wheel(&self) -> Result<WheelPlan, String> {
        let Some(l) = self.lane_opt(Shell::Dock) else {
            return Err("Dock unavailable or being moved.".into());
        };
        let (mut c, radius, pad, compact) = {
            let i = lock(&l.inner);
            if !i.visibility.wanted || i.stopping || i.drag.is_some() {
                return Err("Dock unavailable or being moved.".into());
            }
            (
                i.compact
                    .or(i.frame)
                    .ok_or("Dock has not been positioned")?,
                i.settings.effective_wheel_radius(),
                i.settings.wheel_safe_padding_px,
                !i.panel_open && !i.context_host,
            )
        };
        if compact {
            let p = l.win.inner_position().map_err(err)?;
            c.x = p.x;
            c.y = p.y;
        }
        let h = wheel_in_stage(c, radius, pad);
        Ok(wheel_plan(c, h))
    }
    pub fn menu_origin(&self, k: Shell) -> [f64; 2] {
        let Some(l) = self.lane_opt(k) else {
            return [0., 0.];
        };
        let i = lock(&l.inner);
        if let (Some(old), Some(new)) = (i.compact, i.frame) {
            let a = old.anchor();
            let b = new.anchor();
            [
                (a[0] - b[0]) / new.screen.scale,
                (a[1] - b[1]) / new.screen.scale,
            ]
        } else {
            [0., 0.]
        }
    }
    pub fn ready(&self, app: &AppHandle, k: Shell) -> Result<Layout, String> {
        if let Some(l) = self.lane_opt(k) {
            let mut i = lock(&l.inner);
            if !i.ready {
                i.hover_epoch += 1;
            }
            i.ready = true;
        }
        let s = current_settings(app)?;
        self.reconcile(app, &s, Some(k), Refresh::Ready)?;
        self.layout(k)
    }
    pub fn prepare(&self, app: &AppHandle, s: &Settings) -> Result<(), String> {
        self.reconcile(app, s, None, Refresh::Prepare)
    }
    pub fn refresh(
        &self,
        app: &AppHandle,
        s: &Settings,
        _moved: Option<Shell>,
    ) -> Result<(), String> {
        self.reconcile(app, s, None, Refresh::User)
    }
    fn reconcile(
        &self,
        app: &AppHandle,
        s: &Settings,
        only: Option<Shell>,
        reason: Refresh,
    ) -> Result<(), String> {
        #[cfg(windows)]
        let display_epoch = native::display_epoch();
        let ms = screens(app)?;
        let primary = ms
            .iter()
            .find(|m| m.info.primary)
            .or_else(|| ms.first())
            .ok_or("no display available")?;
        let mut failures = Vec::new();
        for k in [Shell::Bar, Shell::Dock] {
            if only.is_some_and(|one| one != k) {
                continue;
            }
            let l = if k == Shell::Dock {
                match self.ensure_dock(app, s) {
                    Ok(Some(lane)) => lane,
                    Ok(None) => {
                        crate::conversion::invalidate(app, Shell::Dock);
                        continue;
                    }
                    Err(e) => {
                        failures.push(format!("{}: {e}", k.label()));
                        continue;
                    }
                }
            } else {
                self.bar.clone()
            };
            let display = if k == Shell::Dock {
                let i = lock(&l.inner);
                i.compact
                    .or(i.frame)
                    .and_then(|f| display_at(&ms, f.anchor()))
                    .unwrap_or(primary)
            } else if s.bar_monitor == "primary" {
                primary
            } else {
                ms.iter()
                    .find(|m| m.info.id == s.bar_monitor)
                    .unwrap_or(primary)
            };
            if !enabled(s, k)
                || !s.shelf_enabled && (!s.conversion_enabled
                || !(if k == Shell::Bar {
                    s.conversion_allow_on_bar
                } else {
                    s.conversion_allow_on_dock
                }))
            {
                crate::conversion::invalidate(app, k)
            }
            let target = resting_stage(
                k,
                s,
                if k == Shell::Bar {
                    display.full
                } else {
                    display.work
                },
            );
            #[cfg(windows)]
            let reflow = {
                let i = lock(&l.inner);
                i.frame.is_some() && i.display_epoch != display_epoch
            };
            #[cfg(not(windows))]
            let reflow = false;
            let result = reconcile_lane(&l, s, target, reason, reflow);
            if let Err(e) = result {
                failures.push(format!("{}: {e}", k.label()));
            } else {
                #[cfg(windows)]
                {
                    lock(&l.inner).display_epoch = display_epoch;
                }
            }
            l.wake.notify_one();
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(failures.join("; "))
        }
    }
    pub fn drag(&self, k: Shell, phase: &str) -> Result<Option<serde_json::Value>, String> {
        let Some(l) = self.lane_opt(k) else {
            return Ok(None);
        };
        if phase == "cancel" {
            let restore = {
                let mut i = lock(&l.inner);
                i.drag.take().map(|d| d.frame)
            };
            if let Some(f) = restore {
                place(&l, f)?;
            }
            l.wake.notify_one();
            return Ok(None);
        }
        #[cfg(windows)]
        let cp = native::cursor()?;
        #[cfg(not(windows))]
        let cp = {
            let p = l.win.cursor_position().map_err(err)?;
            [p.x as i32, p.y as i32]
        };
        // An active drag may cross a monitor edge. Only then enumerate displays;
        // keep the stable stored position as a fraction of the selected work area.
        let crossing = k == Shell::Dock && phase != "start" && {
            let i = lock(&l.inner);
            i.frame
                .is_some_and(|f| !contains_point(f.screen, [f64::from(cp[0]), f64::from(cp[1])]))
        };
        let destination = if crossing {
            let ms = screens(l.win.app_handle())?;
            display_at(&ms, [f64::from(cp[0]), f64::from(cp[1])]).map(|d| d.work)
        } else {
            None
        };
        let (f, patch) = {
            let mut i = lock(&l.inner);
            if !i.visibility.active()
                || (k == Shell::Dock && (i.panel_open || i.context_host))
                || (k == Shell::Bar
                    && (i.settings.bar_position != Placement::Custom
                        || i.settings.bar_shape != Shape::Island))
            {
                return Err("this shell cannot be dragged".into());
            }
            let f = i.frame.ok_or("shell not positioned")?;
            if phase == "start" {
                i.drag = Some(Drag {
                    origin: f.anchor(),
                    cursor: cp,
                    frame: f,
                });
                l.wake.notify_one();
                return Ok(None);
            }
            if phase != "move" && phase != "end" {
                return Err("invalid drag phase".into());
            }
            let Some(d) = i.drag else { return Ok(None) };
            let p = [
                d.origin[0] + (cp[0] as f64 - d.cursor[0] as f64),
                d.origin[1] + (cp[1] as f64 - d.cursor[1] as f64),
            ];
            let f = destination
                .filter(|_| k == Shell::Dock)
                .map_or(f, |m| resting_stage(k, &i.settings, m))
                .set_anchor(p);
            let patch = if phase == "end" {
                i.drag = None;
                let a = f.anchor();
                let p = f.fractions(if k == Shell::Dock && i.settings.dock_snap_edges {
                    crate::features::notch::positioning::snap(f, a)
                } else {
                    a
                });
                Some(match k {
                    Shell::Dock => serde_json::json!({"dock_x":p[0],"dock_y":p[1]}),
                    Shell::Bar => {
                        serde_json::json!({"island_custom_x":p[0],"island_custom_y":p[1]})
                    }
                })
            } else {
                None
            };
            (f, patch)
        };
        place(&l, f)?;
        l.wake.notify_one();
        Ok(patch)
    }
}
fn contains_point(m: Screen, [x, y]: [f64; 2]) -> bool {
    x >= f64::from(m.x)
        && y >= f64::from(m.y)
        && x < f64::from(m.x) + f64::from(m.w)
        && y < f64::from(m.y) + f64::from(m.h)
}
fn display_at(displays: &[Display], point: [f64; 2]) -> Option<&Display> {
    displays.iter().find(|m| contains_point(m.full, point))
}
fn release_keyboard(l: &Lane) -> Result<(), String> {
    if !lock(&l.inner).keyboard {
        return Ok(());
    }
    l.win.set_focusable(false).map_err(err)?;
    #[cfg(windows)]
    {
        native::ensure_shell_style(&l.win)?;
        let saved = lock(&l.inner).previous_focus.take();
        native::restore_focus(&l.win, saved)?;
    }
    lock(&l.inner).keyboard = false;
    Ok(())
}
fn current_settings(app: &AppHandle) -> Result<Settings, String> {
    let store = app.state::<crate::settings::Store>();
    let value = store
        .current
        .lock()
        .map_err(|_| "settings lock unavailable")?
        .clone();
    Ok(value)
}
fn reconcile_lane(
    l: &Arc<Lane>,
    s: &Settings,
    target: Frame,
    reason: Refresh,
    reflow: bool,
) -> Result<(), String> {
    let k = l.kind;
    // A repeated Show can also repair a native window hidden independently of
    // our cache. Query actual visibility outside the input mutex.
    let actual = if matches!(reason, Refresh::User | Refresh::Ready) {
        Some(l.win.is_visible().map_err(err)?)
    } else {
        None
    };
    let (target, wanted, was, ticket, changed) = {
        let mut i = lock(&l.inner);
        if i.settings.collapsed_click_through != s.collapsed_click_through
            || i.settings.hover_expand_delay_ms != s.hover_expand_delay_ms
            || i.settings.hidden_until_hover != s.hidden_until_hover
            || i.settings.slim_on_maximized != s.slim_on_maximized
            || i.settings.resting_content != s.resting_content
            || i.settings.bar_monitor != s.bar_monitor
            || i.settings.bar_shape != s.bar_shape
            || i.settings.bar_open_trigger != s.bar_open_trigger
            || i.settings.shelf_enabled!=s.shelf_enabled
            || i.settings.conversion_enabled != s.conversion_enabled
            || i.settings.conversion_allow_on_bar != s.conversion_allow_on_bar
            || i.settings.conversion_allow_on_dock != s.conversion_allow_on_dock
            || i.settings.wheel_trigger != s.wheel_trigger
            || reflow
        {
            i.hover_epoch += 1;
        }
        let old = i.frame;
        // Crossing DPI boundaries posts WM_DPICHANGED. drag() has already
        // converted the compact frame into the destination work area; do not
        // cancel that gesture and jump back to last-saved monitor fractions.
        // A genuinely removed/resized work area still cancels the stale drag.
        let drag_frame_valid = k == Shell::Dock && old.is_some_and(|f| f.screen == target.screen);
        if !enabled(s, k)
            || (k == Shell::Bar
                && (s.bar_position != Placement::Custom || s.bar_shape != Shape::Island))
            || (reflow && !drag_frame_valid)
        {
            i.drag = None;
        }
        let wanted = reason.show_enabled(enabled(s, k), i.ready);
        let was = i.visibility.shown;
        let ticket = i
            .visibility
            .request(wanted, actual.is_some_and(|v| v != wanted));
        if ticket.is_some() {
            if !wanted {
                crate::wallpaper::set_interaction_pause(l.win.app_handle(), k.label(), false);
                i.panel_open = false;
                i.context_host = false;
                i.compact = None;
            }
            i.menu = false;
            i.compression_editor = false;
            i.expanded = false;
            i.hover_epoch += 1;
        }
        let target = if k == Shell::Bar && (i.panel_open || i.context_host) {
            i.compact = Some(target);
            target
        } else if k == Shell::Dock && (i.panel_open || i.context_host) {
            let base = i
                .compact
                .filter(|f| {
                    f.screen == target.screen
                        && (f.w, f.h) == (target.w, target.h)
                        && !reflow
                        && i.settings.dock_x == s.dock_x
                        && i.settings.dock_y == s.dock_y
                        && i.settings.dock_orb_size_px == s.dock_orb_size_px
                        && i.settings.dock_hover_scale_pct == s.dock_hover_scale_pct
                })
                .unwrap_or(target);
            i.compact = Some(base);
            if i.panel_open {
                wheel_in_stage(base, s.effective_wheel_radius(), s.wheel_safe_padding_px)
            } else {
                base
            }
        } else {
            target
        };
        let changed = (old != Some(target) || reflow) && i.drag.is_none();
        i.settings = s.clone();
        (target, wanted, was, ticket, changed)
    };
    // Placement must finish while hidden before the first native Show.
    let result = (|| {
        if changed {
            // User dragging follows the actual pointer; its final snap, monitor
            // changes and user placement changes each take one bounds update.
            place_checked(l, target, reflow)?;
        }
        if let Some(ticket) = ticket {
            if wanted {
                let expanded = {
                    let i = lock(&l.inner);
                    i.panel_open || i.context_host
                };
                crate::studio::memory_target(&l.win, !expanded);
                l.win.show().map_err(err)?;
                #[cfg(windows)]
                native::ensure_shell_style(&l.win)?;
                l.win
                    .emit_to(k.label(), "shell:visibility", true)
                    .map_err(err)?;
            } else {
                release_keyboard(l)?;
                l.win.set_ignore_cursor_events(true).map_err(err)?;
                l.win
                    .emit_to(k.label(), "shell:visibility", false)
                    .map_err(err)?;
                if !quiet(s) && was {
                    defer_hide(l, ticket)?;
                    return Ok(());
                }
                l.win.hide().map_err(err)?;
                crate::studio::memory_target(&l.win, true);
            }
            lock(&l.inner).visibility.finish(ticket, true);
        } else if matches!(reason, Refresh::Ready | Refresh::User) {
            // A listener may have reconnected since the previous notification.
            l.win
                .emit_to(k.label(), "shell:visibility", wanted)
                .map_err(err)?;
        }
        Ok(())
    })();
    if result.is_err() {
        if let Some(ticket) = ticket {
            lock(&l.inner).visibility.finish(ticket, false);
        }
    }
    result
}
fn defer_hide(l: &Arc<Lane>, ticket: u64) -> Result<(), String> {
    let lane = l.clone();
    thread::Builder::new()
        .name("shell-fade-out".into())
        .spawn(move || {
            thread::sleep(Duration::from_millis(190));
            let l = lane.clone();
            if let Err(e) = lane.win.run_on_main_thread(move || {
                let valid = {
                    let i = lock(&l.inner);
                    i.visibility.serial == ticket && !i.visibility.wanted && !i.stopping
                };
                if valid {
                    let r = l.win.hide();
                    if r.is_ok() {
                        crate::studio::memory_target(&l.win, true);
                    }
                    lock(&l.inner).visibility.finish(ticket, r.is_ok());
                    if let Err(e) = r {
                        eprintln!("[{}] hide: {e}", l.kind.label());
                    }
                    l.wake.notify_one();
                }
            }) {
                lock(&lane.inner).visibility.finish(ticket, false);
                eprintln!("[{}] schedule hide: {e}", lane.kind.label());
            }
        })
        .map(|_| ())
        .map_err(err)
}
fn place(l: &Lane, f: Frame) -> Result<(), String> {
    place_checked(l, f, false)
}
fn place_checked(l: &Lane, f: Frame, validate_native: bool) -> Result<(), String> {
    let prev = lock(&l.inner).frame;
    let (position, size) = if validate_native {
        let p = l.win.outer_position().map_err(err)?;
        let z = l.win.outer_size().map_err(err)?;
        (Some((p.x, p.y)), Some((z.width, z.height)))
    } else {
        (prev.map(|v| (v.x, v.y)), prev.map(|v| (v.w, v.h)))
    };
    #[cfg(windows)]
    if position != Some((f.x, f.y)) || size != Some((f.w, f.h)) {
        native::place_atomic(&l.win, f.x, f.y, f.w, f.h)?;
    }
    #[cfg(not(windows))]
    if position != Some((f.x, f.y)) {
        l.win
            .set_position(PhysicalPosition::new(f.x, f.y))
            .map_err(err)?;
    }
    #[cfg(not(windows))]
    if size != Some((f.w, f.h)) {
        l.win.set_size(PhysicalSize::new(f.w, f.h)).map_err(err)?;
    }
    if validate_native || prev.map(|v| v.layout) != Some(f.layout) {
        l.win
            .emit_to(l.kind.label(), "shell:layout", f.layout)
            .map_err(err)?;
    }
    lock(&l.inner).frame = Some(f);
    Ok(())
}
#[cfg(windows)]
fn poll(l: Arc<Lane>, hwnd: usize) {
    let mut hover = Hover::default();
    let mut epoch = u64::MAX;
    let mut last_hover = None;
    let mut last_trigger_hover = None;
    // Keep the originating band alive during expansion while the pointer stays
    // in it. This prevents a zero-delay collapse/open loop in the transparent
    // gap above an Island or at the side of the expanding panel.
    let mut entry_bridge: Option<Region> = None;
    let mut last_ignore = None;
    let mut generation = u64::MAX;
    let mut last_error = None;
    let mut max = false;
    let mut next_fg = Instant::now();
    let mut next_display_request = Instant::now();
    let mut keys = (false, false);
    let mut file_intent = crate::features::notch::behavior::DragIntent::default();
    let mut menu_was = false;
    loop {
        let mut i = lock(&l.inner);
        while !i.stopping && !i.visibility.active() {
            i = l.wake.wait(i).unwrap_or_else(|e| e.into_inner())
        }
        if i.stopping {
            return;
        }
        // The HWND subclass records DPI/topology changes even while hidden.
        // Geometry work is event-driven; do not query monitors every 40 ms.
        if i.display_epoch != native::display_epoch() {
            let now = Instant::now();
            if now >= next_display_request {
                next_display_request = now + Duration::from_millis(500);
                let lane = l.clone();
                drop(i);
                if let Err(e) = l.win.run_on_main_thread(move || {
                    if lock(&lane.inner).stopping {
                        return;
                    }
                    let app = lane.win.app_handle();
                    let result = current_settings(app).and_then(|s| {
                        app.state::<Desktop>()
                            .reconcile(app, &s, Some(lane.kind), Refresh::Display)
                    });
                    if let Err(e) = result {
                        eprintln!("[{}] display update: {e}", lane.kind.label());
                    }
                }) {
                    eprintln!("[{}] schedule display update: {e}", l.kind.label());
                }
            } else {
                drop(i);
            }
            thread::sleep(Duration::from_millis(40));
            continue;
        }
        let Some(f) = i.frame else {
            drop(i);
            thread::sleep(Duration::from_millis(40));
            continue;
        };
        let now = Instant::now();
        if generation != i.visibility.serial {
            generation = i.visibility.serial;
            last_ignore = None;
            keys = (false, false);
            file_intent = Default::default();
            menu_was = false;
            next_fg = now;
        }
        if epoch != i.hover_epoch {
            epoch = i.hover_epoch;
            hover.reset();
            entry_bridge = None;
            last_trigger_hover = None;
            last_hover = None;
            last_ignore = None;
        }
        let raw = native::sample(hwnd);
        let mut error = raw.as_ref().err().cloned();
        let slim_mode = l.kind == Shell::Bar
            && (i.settings.hidden_until_hover
                || (i.settings.slim_on_maximized && max)
                || i.settings.resting_content == crate::settings::Content::Stealth);
        if !slim_mode
            || i.menu
            || i.drag.is_some()
            || i.settings.collapsed_click_through == crate::settings::ClickMode::PassthroughLocked
        {
            entry_bridge = None;
        }
        let reported = (slim_mode
            && !i.expanded
            && !i.menu
            && i.drag.is_none()
            && i.settings.collapsed_click_through != crate::settings::ClickMode::PassthroughLocked)
            .then_some(i.trigger)
            .flatten();
        let trigger = reported.or_else(|| i.expanded.then_some(entry_bridge).flatten());
        let hit = raw
            .as_ref()
            .ok()
            .map(|&(cp, rect)| classify(cp, rect, f.layout.width, f.screen, &i.regions, trigger))
            .unwrap_or_default();
        if !hit.band {
            entry_bridge = None;
        }
        let trigger_hot = reported.is_some() && (hit.band || hit.painted);
        let trigger_event = l.kind == Shell::Bar && last_trigger_hover != Some(trigger_hot);
        if trigger_event {
            last_trigger_hover = Some(trigger_hot);
        }
        // A wheel may still be growing, travelling, or closing. Its *painted*
        // outline plus the visible orb are authoritative, never its future radius.
        let editor = i.compression_editor;
        let main = if l.kind == Shell::Dock {
            hit.any_painted
        } else {
            hit.painted
        };
        let any = hit.any_painted;
        let mut outside = false;
        let mut dismiss = None;
        let watch = i.menu || i.panel_open || i.context_host || editor;
        if watch {
            let down = native::keys();
            let escape = menu_was && down.1 && !keys.1;
            let click_outside = menu_was && down.0 && !keys.0 && !any;
            outside = i.menu && (escape || click_outside);
            if !i.menu
                && ((!i.context_host && !editor && (escape || click_outside)) || editor && escape)
            {
                dismiss = Some(if escape { "escape" } else { "outside" });
            }
            keys = down;
        }
        menu_was = watch;
        let drag = i.drag.is_some();
        let mode = i.settings.collapsed_click_through;
        let (active, mut ignore) = if l.kind == Shell::Bar {
            hover.sample(
                mode,
                i.settings.hover_expand_delay_ms,
                main || hit.band,
                main,
                i.expanded,
                now,
            )
        } else {
            (main, !main)
        };
        if active && hit.band && reported.is_some() {
            entry_bridge = reported;
        }
        // Extended trigger geometry is only for dwell; it must never enable
        // clicks over Edge tabs or the address bar behind the transparent HWND.
        if (drag || i.menu && any)
            && (l.kind == Shell::Dock || mode != crate::settings::ClickMode::PassthroughLocked)
        {
            ignore = false;
        }
        // A real drop explicitly opened this editor. Even a locked resting pill
        // must permit editing here; the transparent surroundings stay pass-through.
        if editor {
            ignore = !hit.painted;
        }
        // A large transparent client must never become an OLE landing pad.
        // Observe the physical cursor even during Explorer's nested drag loop;
        // grant input only on visible artwork. Dwell bands remain hover-only.
        let conversion = i.settings.shelf_enabled || i.settings.conversion_enabled
            && match l.kind {
                Shell::Bar => i.settings.conversion_allow_on_bar,
                Shell::Dock => i.settings.conversion_allow_on_dock,
            };
        let physical_drag = file_intent.sample(
            conversion && native::left_down(),
            raw.as_ref().ok().map(|(p, _)| *p),
            f.screen.scale,
        );
        let held = conversion
            && (physical_drag || crate::conversion::dragging_files(l.win.app_handle(), l.kind));
        if held && !drag && !editor {
            ignore = !any;
        }
        // The attached editor/banner is an explicit interaction surface, even
        // when the resting trigger is locked or the WebView lost its mouseleave.
        let want_hover = if editor {
            hit.painted
        } else {
            !held && active || drag || i.menu
        };
        let hover_event = last_hover != Some(want_hover);
        let ignore_event = last_ignore != Some(ignore);
        if hover_event {
            last_hover = Some(want_hover);
        }
        if ignore_event {
            last_ignore = Some(ignore);
        }
        let max_event = if l.kind == Shell::Bar && i.settings.slim_on_maximized && now >= next_fg {
            next_fg = now + Duration::from_millis(500);
            native::maximized().and_then(|v| {
                let changed = v != max || hover_event;
                max = v;
                changed.then_some(v)
            })
        } else if !i.settings.slim_on_maximized && max {
            max = false;
            Some(false)
        } else {
            None
        };
        let generation = i.visibility.serial;
        let event_epoch = i.hover_epoch;
        drop(i);
        // WebView evaluation can wait for the UI thread. Post edges rather than
        // waiting for it from a worker that the same thread joins on Quit.
        if ignore_event
            || hover_event
            || trigger_event
            || outside
            || dismiss.is_some()
            || max_event.is_some()
        {
            let lane = l.clone();
            if let Err(e) = l.win.run_on_main_thread(move || {
                {
                    let i = lock(&lane.inner);
                    if i.stopping
                        || !i.visibility.active()
                        || generation != i.visibility.serial
                        || event_epoch != i.hover_epoch
                    {
                        return;
                    }
                }
                let result = (|| -> Result<(), String> {
                    if ignore_event {
                        lane.win.set_ignore_cursor_events(ignore).map_err(err)?;
                    }
                    let label = lane.kind.label();
                    if trigger_event {
                        lane.win
                            .emit_to(label, "notch:trigger-hover", trigger_hot)
                            .map_err(err)?;
                    }
                    if hover_event {
                        lane.win
                            .emit_to(
                                label,
                                "shell:hover",
                                serde_json::json!({"inside":want_hover}),
                            )
                            .map_err(err)?;
                    }
                    if outside {
                        lane.win.emit_to(label, "shell:outside", ()).map_err(err)?;
                    }
                    if let Some(reason) = dismiss {
                        lane.win
                            .emit_to(
                                label,
                                "shell:menu-close",
                                serde_json::json!({"reason":reason}),
                            )
                            .map_err(err)?;
                    }
                    if let Some(v) = max_event {
                        lane.win.emit_to(label, "shell:maximized", v).map_err(err)?;
                    }
                    Ok(())
                })();
                if let Err(e) = result {
                    eprintln!("[{}] input edge: {e}", lane.kind.label());
                    let mut i = lock(&lane.inner);
                    i.hover_epoch += 1;
                }
            }) {
                error = Some(format!("schedule cursor edge: {e}"));
                last_ignore = None;
                last_hover = None;
                last_trigger_hover = None;
            }
        }
        if last_error != error {
            if let Some(e) = &error {
                eprintln!("[{}] cursor monitor: {e}", l.kind.label())
            }
            last_error = error;
        }
        let cursor_y = raw.as_ref().ok().map(|&(cp, _)| cp[1]);
        let i = lock(&l.inner);
        if !i.stopping && i.visibility.active() {
            let poll_ms = adaptive_shell_poll_ms(
                l.kind,
                cursor_y,
                f.y,
                f.screen.scale,
                want_hover || trigger_hot,
                i.expanded || i.menu || i.panel_open,
                i.drag.is_some(),
            );
            drop(
                l.wake
                    .wait_timeout(i, Duration::from_millis(poll_ms))
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
    }
}

#[cfg(test)]
mod visibility_tests {
    use super::{Refresh, Visibility};
    #[test]
    fn cold_placement_is_hidden_but_an_explicit_show_does_not_require_the_handshake() {
        assert!(!Refresh::Prepare.show_enabled(true, false));
        assert!(Refresh::User.show_enabled(true, false));
        assert!(Refresh::Ready.show_enabled(true, true));
        assert!(!Refresh::User.show_enabled(false, true));
    }
    #[test]
    fn a_failed_native_show_or_hide_retries_on_the_same_requested_state() {
        let mut v = Visibility::default();
        let first = v.request(true, false).unwrap();
        v.finish(first, false);
        assert!(!v.shown && !v.active());
        let again = v.request(true, false).unwrap();
        v.finish(again, true);
        assert!(v.active());
        assert!(v.request(true, false).is_none());
        let hide = v.request(false, false).unwrap();
        assert!(v.shown && !v.active()); // fade in progress: confirmed HWND still shown
        assert!(v.request(false, false).is_none()); // reapply doesn't postpone the fade
        v.finish(hide, false);
        assert!(v.shown);
        let retry = v.request(false, false).unwrap();
        v.finish(retry, true);
        assert!(!v.shown);
    }
    #[test]
    fn an_old_fade_cannot_hide_a_reshown_shell_and_external_hide_can_be_repaired() {
        let mut v = Visibility::default();
        let show = v.request(true, false).unwrap();
        v.finish(show, true);
        let hide = v.request(false, false).unwrap();
        let show = v.request(true, false).unwrap();
        v.finish(show, true);
        v.finish(hide, true);
        assert!(v.active());
        let repair = v.request(true, true).unwrap();
        v.finish(repair, true);
        assert!(v.active());
    }
    #[test]
    fn adaptive_shell_poll_and_lazy_dock_policy() {
        use super::{adaptive_shell_poll_ms, should_spawn_dock, Shell};
        // Away from top edge (> 160 DIP): 60 ms idle polling
        assert_eq!(
            adaptive_shell_poll_ms(Shell::Bar, Some(400), 0, 1.0, false, false, false),
            60
        );
        // Approaching top hover band (<= 160 DIP): 16 ms responsive polling
        assert_eq!(
            adaptive_shell_poll_ms(Shell::Bar, Some(120), 0, 1.0, false, false, false),
            16
        );
        // High DPI (1.5x): 200 px is within 160 * 1.5 = 240 px band
        assert_eq!(
            adaptive_shell_poll_ms(Shell::Bar, Some(200), 0, 1.5, false, false, false),
            16
        );
        // Hovered / expanded / dragging always 16 ms
        assert_eq!(
            adaptive_shell_poll_ms(Shell::Bar, Some(800), 0, 1.0, true, false, false),
            16
        );
        assert_eq!(
            adaptive_shell_poll_ms(Shell::Dock, Some(800), 0, 1.0, false, false, false),
            60
        );
        assert_eq!(
            adaptive_shell_poll_ms(Shell::Dock, Some(800), 0, 1.0, false, true, false),
            16
        );
        // Lazy Dock: 0 Dock windows when disabled, spawned only when enabled
        assert!(!should_spawn_dock(false));
        assert!(should_spawn_dock(true));
    }
}
