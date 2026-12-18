//! Two native windows, one per shell. Hidden WebViews park their cursor worker.
#[cfg(windows)]
use crate::{
    features::notch::{behavior::classify, hover::Hover},
    platform::windows::window as native,
};
use crate::{
    features::notch::{
        behavior::Region,
        positioning::{frame, Frame, Layout, Screen, Shell},
    },
    settings::{Placement, Profile, Reduce, Settings, Shape},
};
use serde::Serialize;
#[cfg(windows)]
use std::time::Instant;
use std::{
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::{self, JoinHandle},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};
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
    if s.motion_profile == Profile::Battery || s.reduce_motion_mode == Reduce::On {
        return true;
    }
    #[cfg(windows)]
    {
        if s.reduce_motion_mode == Reduce::System {
            return !native::animation_enabled();
        }
    }
    false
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
struct Input {
    settings: Settings,
    ready: bool,
    visible: bool,
    stopping: bool,
    regions: Vec<Region>,
    trigger: Option<Region>,
    expanded: bool,
    menu: bool,
    drag: Option<Drag>,
    frame: Option<Frame>,
    hide_seq: u64,
    move_seq: u64,
    hover_epoch: u64,
}
struct Lane {
    kind: Shell,
    win: WebviewWindow,
    inner: Mutex<Input>,
    wake: Condvar,
}
pub struct Desktop {
    lanes: [Arc<Lane>; 2],
    workers: Mutex<Vec<JoinHandle<()>>>,
}
impl Desktop {
    pub fn start(app: &AppHandle, s: &Settings) -> Result<Self, String> {
        let mut all = Vec::new();
        let mut threads = Vec::new();
        for k in [Shell::Bar, Shell::Dock] {
            let win = app
                .get_webview_window(k.label())
                .ok_or_else(|| format!("missing {} window", k.label()))?;
            #[cfg(windows)]
            let hwnd = native::init(&win)?;
            let lane = Arc::new(Lane {
                kind: k,
                win,
                inner: Mutex::new(Input {
                    settings: s.clone(),
                    ready: false,
                    visible: false,
                    stopping: false,
                    regions: vec![],
                    trigger: None,
                    expanded: false,
                    menu: false,
                    drag: None,
                    frame: None,
                    hide_seq: 0,
                    move_seq: 0,
                    hover_epoch: 0,
                }),
                wake: Condvar::new(),
            });
            #[cfg(windows)]
            {
                let l = lane.clone();
                let (ready, rx) = std::sync::mpsc::sync_channel(1);
                threads.push(
                    thread::Builder::new()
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
                        .map_err(err)?,
                );
                rx.recv()
                    .map_err(|e| format!("initialize cursor worker: {e}"))??;
            }
            all.push(lane);
        }
        let lanes = all.try_into().map_err(|_| "shell count mismatch")?;
        Ok(Self {
            lanes,
            workers: Mutex::new(threads),
        })
    }
    fn lane(&self, k: Shell) -> &Arc<Lane> {
        &self.lanes[k.idx()]
    }
    pub fn stop(&self) {
        for l in &self.lanes {
            lock(&l.inner).stopping = true;
            l.wake.notify_one()
        }
        for j in lock(&self.workers).drain(..) {
            if j.join().is_err() {
                eprintln!("[shells] cursor worker exited unexpectedly")
            }
        }
    }
    pub fn layout(&self, k: Shell) -> Result<Layout, String> {
        lock(&self.lane(k).inner)
            .frame
            .map(|f| f.layout)
            .ok_or("shell placement not ready".into())
    }
    pub fn geometry(
        &self,
        k: Shell,
        regions: Vec<Region>,
        expanded: bool,
        menu: bool,
        trigger: Option<Region>,
    ) -> Result<(), String> {
        if regions.len() > 16
            || regions.iter().any(|r| !r.valid())
            || trigger.is_some_and(|r| k != Shell::Bar || !r.valid())
        {
            return Err("invalid shell geometry".into());
        }
        let l = self.lane(k);
        let mut i = lock(&l.inner);
        let changed = i.expanded != expanded || i.menu != menu || i.trigger != trigger;
        i.trigger = trigger;
        i.regions = regions;
        i.expanded = expanded;
        i.menu = menu;
        if changed {
            l.wake.notify_one()
        }
        Ok(())
    }
    pub fn ready(&self, app: &AppHandle, k: Shell) -> Result<Layout, String> {
        let l = self.lane(k);
        let s = {
            let mut i = lock(&l.inner);
            i.ready = true;
            i.hover_epoch += 1;
            i.settings.clone()
        };
        self.refresh(app, &s, None)?;
        self.layout(k)
    }
    pub fn refresh(
        &self,
        app: &AppHandle,
        s: &Settings,
        glide: Option<Shell>,
    ) -> Result<(), String> {
        let ms = screens(app)?;
        let primary = ms
            .iter()
            .find(|m| m.info.primary)
            .or_else(|| ms.first())
            .ok_or("no display available")?;
        for k in [Shell::Bar, Shell::Dock] {
            let l = self.lane(k);
            let display = if k == Shell::Dock || s.bar_monitor == "primary" {
                primary
            } else {
                ms.iter()
                    .find(|m| m.info.id == s.bar_monitor)
                    .unwrap_or(primary)
            };
            let target = frame(
                k,
                s,
                if k == Shell::Bar {
                    display.full
                } else {
                    display.work
                },
            );
            let (old, desired, was, seq, changed) = {
                let mut i = lock(&l.inner);
                if i.settings.collapsed_click_through != s.collapsed_click_through
                    || i.settings.hover_expand_delay_ms != s.hover_expand_delay_ms
                    || i.settings.hidden_until_hover != s.hidden_until_hover
                    || i.settings.slim_on_maximized != s.slim_on_maximized
                    || i.settings.resting_content != s.resting_content
                    || i.settings.bar_monitor != s.bar_monitor
                    || i.settings.bar_shape != s.bar_shape
                {
                    i.hover_epoch += 1;
                }
                if (!s.bar_enabled
                    || s.bar_position != Placement::Custom
                    || s.bar_shape != Shape::Island)
                    && k == Shell::Bar
                    || !s.dock_enabled && k == Shell::Dock
                {
                    i.drag = None;
                }
                let old = i.frame;
                let desired = i.ready && enabled(s, k);
                let was = i.visible;
                if desired != was {
                    i.hide_seq += 1;
                    i.visible = desired;
                    i.menu = false;
                    i.expanded = false;
                    i.hover_epoch += 1;
                }
                let changed = old != Some(target) && i.drag.is_none();
                if changed {
                    i.move_seq += 1;
                }
                i.settings = s.clone();
                (old, desired, was, i.hide_seq, changed)
            };
            if changed {
                if glide == Some(k)
                    && was
                    && desired
                    && !quiet(s)
                    && old.is_some_and(|f| f.screen == target.screen)
                {
                    animate(l.clone(), old.unwrap(), target)?
                } else {
                    place(l, target)?;
                }
            }
            if desired != was {
                if desired {
                    l.win.show().map_err(err)?;
                    #[cfg(windows)]
                    native::ensure_shell_style(&l.win)?;
                    l.win
                        .emit_to(l.kind.label(), "shell:visibility", true)
                        .map_err(err)?;
                } else {
                    l.win.set_ignore_cursor_events(true).map_err(err)?;
                    l.win
                        .emit_to(l.kind.label(), "shell:visibility", false)
                        .map_err(err)?;
                    let wait = if quiet(s) { 0 } else { 190 };
                    if wait == 0 {
                        l.win.hide().map_err(err)?
                    } else {
                        let lane = l.clone();
                        thread::spawn(move || {
                            thread::sleep(Duration::from_millis(wait));
                            let l = lane.clone();
                            let _ = lane.win.run_on_main_thread(move || {
                                let should = {
                                    let i = lock(&l.inner);
                                    !i.visible && i.hide_seq == seq && !i.stopping
                                };
                                if should {
                                    if let Err(e) = l.win.hide() {
                                        eprintln!("[shells] hide: {e}")
                                    }
                                }
                            });
                        });
                    }
                }
            }
            l.wake.notify_one();
        }
        Ok(())
    }
    pub fn drag(&self, k: Shell, phase: &str) -> Result<Option<serde_json::Value>, String> {
        let l = self.lane(k);
        if phase == "cancel" {
            let restore = {
                let mut i = lock(&l.inner);
                i.drag.take().map(|d| d.frame)
            };
            if let Some(f) = restore {
                place(l, f)?;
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
        let (f, patch) = {
            let mut i = lock(&l.inner);
            if !i.visible
                || (k == Shell::Bar
                    && (i.settings.bar_position != Placement::Custom
                        || i.settings.bar_shape != Shape::Island))
            {
                return Err("this shell cannot be dragged".into());
            }
            let f = i.frame.ok_or("shell not positioned")?;
            if phase == "start" {
                i.move_seq += 1;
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
            let f = d.frame.set_anchor(p);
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
        place(l, f)?;
        l.wake.notify_one();
        Ok(patch)
    }
}
fn place(l: &Lane, f: Frame) -> Result<(), String> {
    let prev = lock(&l.inner).frame;
    if prev.map(|v| (v.x, v.y)) != Some((f.x, f.y)) {
        l.win
            .set_position(PhysicalPosition::new(f.x, f.y))
            .map_err(err)?;
    }
    if prev.map(|v| (v.w, v.h)) != Some((f.w, f.h)) {
        l.win.set_size(PhysicalSize::new(f.w, f.h)).map_err(err)?;
    }
    lock(&l.inner).frame = Some(f);
    if prev.map(|v| v.layout) != Some(f.layout) {
        l.win
            .emit_to(l.kind.label(), "shell:layout", f.layout)
            .map_err(err)?;
    }
    Ok(())
}
fn animate(l: Arc<Lane>, start: Frame, goal: Frame) -> Result<(), String> {
    let seq = lock(&l.inner).move_seq;
    let a = start.anchor();
    let b = goal.anchor();
    thread::Builder::new()
        .name("dock-edge-glide".into())
        .spawn(move || {
            for n in 1..=13 {
                thread::sleep(Duration::from_millis(15));
                let lane = l.clone();
                {
                    let i = lock(&l.inner);
                    if i.move_seq != seq || !i.visible || i.stopping {
                        return;
                    }
                }
                let t = n as f64 / 13.;
                let q = 1. - (1. + 8. * t) * (-8. * t).exp();
                let f = if n == 13 {
                    goal
                } else {
                    goal.set_anchor([a[0] + (b[0] - a[0]) * q, a[1] + (b[1] - a[1]) * q])
                };
                if l.win
                    .run_on_main_thread(move || {
                        let valid = {
                            let i = lock(&lane.inner);
                            i.move_seq == seq && i.visible && !i.stopping
                        };
                        if valid {
                            if let Err(e) = place(&lane, f) {
                                eprintln!("[dock] snap: {e}")
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .map(|_| ())
        .map_err(err)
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
    let mut keys = (false, false);
    let mut menu_was = false;
    loop {
        let mut i = lock(&l.inner);
        while !i.stopping && (!i.visible || !i.ready) {
            i = l.wake.wait(i).unwrap_or_else(|e| e.into_inner())
        }
        if i.stopping {
            return;
        }
        let Some(f) = i.frame else {
            drop(i);
            thread::sleep(Duration::from_millis(40));
            continue;
        };
        let now = Instant::now();
        if generation != i.hide_seq {
            generation = i.hide_seq;
            last_ignore = None;
            keys = (false, false);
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
            .ok()
            .map(|(cp, rect)| classify(cp, rect, f.layout.width, f.screen, &i.regions, trigger))
            .unwrap_or_default();
        if !hit.band {
            entry_bridge = None;
        }
        let trigger_hot = reported.is_some() && (hit.band || hit.painted);
        let trigger_event = l.kind == Shell::Bar && last_trigger_hover != Some(trigger_hot);
        if trigger_event {
            last_trigger_hover = Some(trigger_hot);
        }
        let main = hit.painted;
        let any = hit.any_painted;
        let mut outside = false;
        if i.menu {
            let down = native::keys();
            outside = menu_was && ((down.1 && !keys.1) || (down.0 && !keys.0 && !any));
            keys = down;
        }
        menu_was = i.menu;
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
        let want_hover = active || drag || i.menu;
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
        let generation = i.hide_seq;
        let event_epoch = i.hover_epoch;
        drop(i);
        // WebView evaluation can wait for the UI thread. Post edges rather than
        // waiting for it from a worker that the same thread joins on Quit.
        if ignore_event || hover_event || trigger_event || outside || max_event.is_some() {
            let lane = l.clone();
            if let Err(e) = l.win.run_on_main_thread(move || {
                {
                    let i = lock(&lane.inner);
                    if i.stopping
                        || !i.visible
                        || generation != i.hide_seq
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
        let i = lock(&l.inner);
        if !i.stopping && i.visible {
            drop(
                l.wake
                    .wait_timeout(i, Duration::from_millis(40))
                    .unwrap_or_else(|e| e.into_inner()),
            );
        }
    }
}
