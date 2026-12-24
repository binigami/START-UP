//! Living-Glass Desktop Widgets Engine: single lazy WebView host (0 MB RAM / 0% CPU
//! when disabled), zero-SetWindowRgn selective click-through, occlusion auto-pause,
//! Quick Scratchpad & Pinned Snippets, lightweight System Glance, and `.startskin`
//! widgets slot hot-swap.
use crate::{
    preferences,
    settings::{
        widget_fields::{
            clamp_placement, clamp_snap_grid, clamp_widget_opacity, normalize_widget_items,
            sanitize_pinned_snippets, PinnedSnippet, WidgetPlacement, MAX_SNIPPET_VALUE_CHARS,
        },
        Reduce, Settings, Store,
    },
    shells,
    skins::{manifest::SkinTokens, SkinStore},
};
use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WidgetsPowerState {
    pub occluded: bool,
    pub reason: String,
}

impl Default for WidgetsPowerState {
    fn default() -> Self {
        Self {
            occluded: false,
            reason: "active".into(),
        }
    }
}

/// Pure occlusion evaluator for desktop widgets.
pub fn evaluate_widgets_occlusion(is_fullscreen: bool, is_maximized: bool) -> WidgetsPowerState {
    if is_fullscreen {
        WidgetsPowerState {
            occluded: true,
            reason: "fullscreen".into(),
        }
    } else if is_maximized {
        WidgetsPowerState {
            occluded: true,
            reason: "maximized".into(),
        }
    } else {
        WidgetsPowerState {
            occluded: false,
            reason: "active".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemGlance {
    pub cpu_pct: u8,
    pub ram_pct: u8,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub battery_pct: Option<u8>,
    pub battery_charging: bool,
    pub on_battery: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WidgetsState {
    pub enabled: bool,
    pub locked: bool,
    pub snap_grid: u16,
    pub opacity: f32,
    pub monitor: String,
    pub edit_mode: bool,
    pub viewport: [f64; 4],
    pub occluded: bool,
    pub reduce_motion: bool,
    pub items: Vec<WidgetPlacement>,
    pub scratchpad_text: String,
    pub pinned_snippets: Vec<PinnedSnippet>,
    pub skin_id: String,
    pub skin_name: String,
    pub tokens: SkinTokens,
    pub card_bg: String,
    pub card_border: String,
    pub accent: String,
    pub glow: String,
    pub clock_style: String,
    pub radius_scale: f64,
    pub power_state: WidgetsPowerState,
}

#[cfg(windows)]
use crate::platform::windows::widgets_host::ScreenRect;

#[cfg(not(windows))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Default)]
struct Inner {
    active_hwnd: usize,
    work_area: [i32; 4],
    scale: f64,
    last_positioned_rect: Option<[i32; 4]>,
    hit_rects: Vec<ScreenRect>,
    edit_mode: bool,
    dragging: bool,
    last_power_state: WidgetsPowerState,
    spawning: bool,
    watcher_stop: Option<Arc<AtomicBool>>,
    watcher_thread: Option<JoinHandle<()>>,
}

#[derive(Default)]
pub struct WidgetsManager {
    inner: Mutex<Inner>,
}

fn should_run(s: &Settings) -> bool {
    s.widgets_enabled && s.widgets_items.iter().any(|w| w.enabled)
}

fn resolve_work_area(app: &AppHandle, monitor_id: &str) -> ([i32; 4], f64) {
    let mut anchor = (0i32, 0i32);
    let mut scale = 1.0f64;
    if let Ok(list) = shells::monitors(app) {
        let chosen = if monitor_id == "primary" {
            list.iter().find(|m| m.primary).or_else(|| list.first())
        } else {
            list.iter()
                .find(|m| m.id == monitor_id)
                .or_else(|| list.iter().find(|m| m.primary))
                .or_else(|| list.first())
        };
        if let Some(m) = chosen {
            anchor = (m.x + 8, m.y + 8);
            scale = if m.scale.is_finite() && m.scale > 0.25 {
                m.scale
            } else {
                1.0
            };
            #[cfg(not(windows))]
            return ([m.x, m.y, m.width as i32, m.height as i32], scale);
        }
    }
    #[cfg(windows)]
    {
        let rect = crate::platform::windows::widgets_host::monitor_work_area(anchor.0, anchor.1);
        (rect, scale)
    }
    #[cfg(not(windows))]
    {
        let _ = anchor;
        ([0, 0, 1920, 1040], scale)
    }
}

fn compute_hit_rects(items: &[WidgetPlacement], work_area: [i32; 4], scale: f64) -> Vec<ScreenRect> {
    let s = if scale.is_finite() && scale > 0.25 {
        scale
    } else {
        1.0
    };
    items
        .iter()
        .filter(|w| w.enabled)
        .map(|w| ScreenRect {
            x: work_area[0].saturating_add((f64::from(w.x) * s).round() as i32),
            y: work_area[1].saturating_add((f64::from(w.y) * s).round() as i32),
            w: (f64::from(w.w) * s).round().max(1.0) as i32,
            h: (f64::from(w.h) * s).round().max(1.0) as i32,
        })
        .collect()
}

impl Inner {
    fn bounds(&self) -> [i32; 4] {
        let [x,y,w,h] = self.work_area;
        if self.edit_mode || self.dragging || self.hit_rects.is_empty() || w <= 0 || h <= 0 {
            return self.work_area;
        }
        let pad = (16.0*self.scale).ceil() as i32;
        let (mut l,mut t,mut r,mut b) = (x+w,y+h,x,y);
        for card in &self.hit_rects {
            l = l.min(card.x.saturating_sub(pad)).max(x);
            t = t.min(card.y.saturating_sub(pad)).max(y);
            r = r.max(card.x.saturating_add(card.w).saturating_add(pad)).min(x+w);
            b = b.max(card.y.saturating_add(card.h).saturating_add(pad)).min(y+h);
        }
        if r <= l || b <= t { self.work_area } else { [l,t,r-l,b-t] }
    }

    fn viewport(&self) -> [f64;4] {
        let [x,y,w,h] = self.work_area;
        let [l,t,_,_] = self.bounds();
        [l-x,t-y,w,h].map(|v| f64::from(v)/self.scale.max(0.25))
    }
}

#[test]
fn tight_viewport_preserves_desktop_coordinates() {
    let mut g = Inner {
        work_area: [-1920,40,1920,1000], scale: 1.5,
        hit_rects: vec![ScreenRect{x:-1890,y:50,w:300,h:200},ScreenRect{x:-1400,y:500,w:200,h:300}],
        ..Default::default()
    };
    assert_eq!(g.bounds(),[-1914,40,738,784]);
    assert_eq!(g.viewport()[0],4.0);
    g.dragging = true;
    assert_eq!(g.bounds(),g.work_area);
    g.dragging = false;
    g.edit_mode = true;
    assert_eq!(g.bounds(),g.work_area);
}

pub fn build_state(app: &AppHandle, s: &Settings) -> WidgetsState {
    let manager = app.state::<WidgetsManager>();
    let (edit_mode, power_state, viewport) = {
        let g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.edit_mode, g.last_power_state.clone(), g.viewport())
    };

    let skin_store = app.state::<SkinStore>();
    let resolved = skin_store.resolve_surface("widgets", &s.skin_slots);
    let card_bg = resolved
        .widgets_card_bg
        .clone()
        .unwrap_or_else(|| resolved.tokens.surface_bg.clone());
    let card_border = resolved
        .widgets_card_border
        .clone()
        .unwrap_or_else(|| resolved.tokens.surface_border.clone());
    let accent = resolved
        .widgets_accent
        .clone()
        .unwrap_or_else(|| resolved.tokens.accent.clone());
    let glow = resolved
        .widgets_glow
        .clone()
        .unwrap_or_else(|| resolved.tokens.glow.clone());
    let clock_style = resolved
        .widgets_clock_style
        .clone()
        .unwrap_or_else(|| "studio-clean".into());
    let radius_scale = resolved
        .widgets_radius_scale
        .unwrap_or(resolved.tokens.radius_scale);

    WidgetsState {
        enabled: s.widgets_enabled,
        locked: s.widgets_locked,
        snap_grid: clamp_snap_grid(s.widgets_snap_grid),
        opacity: clamp_widget_opacity(s.widgets_opacity),
        monitor: s.widgets_monitor.clone(),
        edit_mode,
        viewport,
        occluded: power_state.occluded,
        reduce_motion: s.reduce_motion_mode == Reduce::On,
        items: s.widgets_items.clone(),
        scratchpad_text: s.scratchpad_text.clone(),
        pinned_snippets: s.pinned_snippets.clone(),
        skin_id: resolved.skin_id,
        skin_name: resolved.name,
        tokens: resolved.tokens,
        card_bg,
        card_border,
        accent,
        glow,
        clock_style,
        radius_scale,
        power_state,
    }
}

pub(crate) fn adaptive_widgets_poll_ms(occluded: bool) -> u64 {
    if occluded { 500 } else { 120 }
}

fn ensure_watcher(app: &AppHandle) {
    let manager = app.state::<WidgetsManager>();
    let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
    if g.watcher_thread.is_some() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let app_handle = app.clone();
    match thread::Builder::new()
        .name("widgets-host-watcher".into())
        .spawn(move || {
            let mut tick: u32 = 0;
            #[cfg(windows)]
            let mut last_click_through: Option<bool> = None;
            #[cfg(windows)]
            let mut last_occluded: Option<bool> = None;
            while !stop_flag.load(Ordering::Acquire) {
                #[cfg(windows)]
                let occluded = poll_host_once(
                    &app_handle,
                    tick,
                    &mut last_click_through,
                    &mut last_occluded,
                );
                #[cfg(not(windows))]
                let occluded = poll_host_once(&app_handle, tick);
                tick = tick.wrapping_add(1);
                let sleep_ms = adaptive_widgets_poll_ms(occluded);
                let slice_ms = 40u64;
                let steps = (sleep_ms / slice_ms).max(1);
                for _ in 0..steps {
                    if stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(slice_ms));
                }
            }
        }) {
        Ok(handle) => {
            g.watcher_stop = Some(stop);
            g.watcher_thread = Some(handle);
        }
        Err(e) => {
            eprintln!("[widgets] start watcher failed: {e}");
        }
    }
}

fn stop_watcher(manager: &WidgetsManager) {
    let (stop, handle) = {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.watcher_stop.take(), g.watcher_thread.take())
    };
    if let Some(flag) = stop {
        flag.store(true, Ordering::Release);
    }
    if let Some(h) = handle {
        let _ = h.join();
    }
}

#[cfg(windows)]
fn poll_host_once(
    app: &AppHandle,
    tick: u32,
    last_click_through: &mut Option<bool>,
    last_occluded: &mut Option<bool>,
) -> bool {
    let Some(manager) = app.try_state::<WidgetsManager>() else {
        return false;
    };
    let (hwnd, work_area, bounds, hit_rects, edit_mode, prev_power) = {
        let g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        (
            g.active_hwnd,
            g.work_area,
            g.bounds(),
            g.hit_rects.clone(),
            g.edit_mode || g.dragging,
            g.last_power_state.clone(),
        )
    };
    if hwnd == 0 {
        *last_click_through = None;
        *last_occluded = None;
        return false;
    }

    // Check foreground occlusion every ~4th tick (~480ms when visible, every tick when occluded).
    let power_state = if tick.is_multiple_of(4) || prev_power.occluded {
        let (is_fs, is_max, covered) =
            crate::platform::windows::wallpaper_host::foreground_occlusion(work_area);
        // Pause rendering under large normal windows but retain input on exposed cards.
        let next = if covered && !edit_mode {
            WidgetsPowerState { occluded: true, reason: "covered".into() }
        } else {
            evaluate_widgets_occlusion(is_fs, is_max)
        };
        let changed = {
            let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.last_power_state != next {
                g.last_power_state = next.clone();
                true
            } else {
                false
            }
        };
        if changed {
            let _ = app.emit("widgets:power_state", &next);
            if let Some(win) = app.get_webview_window("widgets") {
                if next.occluded && next.reason != "covered" {
                    crate::studio::memory_target(&win, true);
                    crate::studio::suspend_webview(&win);
                } else {
                    crate::studio::resume_webview(&win);
                    crate::studio::memory_target(&win, false);
                }
            }
        }
        next
    } else {
        prev_power
    };

    let occlusion_changed = *last_occluded != Some(power_state.occluded);
    *last_occluded = Some(power_state.occluded);

    if power_state.occluded && power_state.reason != "covered" {
        if *last_click_through != Some(true) {
            crate::platform::windows::widgets_host::set_click_through(hwnd, true);
            *last_click_through = Some(true);
        }
        return true;
    }
    let cursor_over_widget = edit_mode
        || crate::platform::windows::widgets_host::cursor_pos().is_some_and(|(px, py)| {
            crate::platform::windows::widgets_host::point_in_any_widget_rect(px, py, &hit_rects)
        });
    let want_click_through = !cursor_over_widget;
    if *last_click_through != Some(want_click_through) {
        crate::platform::windows::widgets_host::set_click_through(hwnd, want_click_through);
        *last_click_through = Some(want_click_through);
    }
    // Repair desktop Z-order strictly on occlusion exit / initial attach, never every 270 ms.
    if occlusion_changed {
        crate::platform::windows::widgets_host::ensure_visible_on_desktop(hwnd, bounds);
    }
    false
}

#[cfg(not(windows))]
fn poll_host_once(app: &AppHandle, tick: u32) -> bool {
    let Some(manager) = app.try_state::<WidgetsManager>() else {
        return false;
    };
    let (hwnd, prev_power) = {
        let g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.active_hwnd, g.last_power_state.clone())
    };
    if hwnd == 0 {
        return false;
    }
    let _ = tick;
    prev_power.occluded
}

fn teardown(app: &AppHandle) {
    let Some(manager) = app.try_state::<WidgetsManager>() else {
        return;
    };
    stop_watcher(&manager);
    let hwnd = {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.last_power_state = WidgetsPowerState::default();
        g.last_positioned_rect = None;
        g.hit_rects.clear();
        g.edit_mode = false;
        g.dragging = false;
        std::mem::take(&mut g.active_hwnd)
    };
    #[cfg(windows)]
    if hwnd != 0 {
        crate::platform::windows::widgets_host::hide_window(hwnd);
    }
    #[cfg(not(windows))]
    let _ = hwnd;

    if let Some(win) = app.get_webview_window("widgets") {
        let _ = win.destroy();
    }
}

/// Reconciles the single lazy Desktop Widgets WebView with current Settings.
/// Guarantees 0 MB RAM / 0% CPU when `widgets_enabled` is false or no widgets are enabled.
pub fn configure(app: &AppHandle, s: &Settings) {
    if !should_run(s) {
        teardown(app);
        let state = build_state(app, s);
        for label in ["widgets","settings"] {let _ = app.emit_to(label,"widgets:updated", &state);}
        return;
    }

    let (work_area, scale) = resolve_work_area(app, &s.widgets_monitor);
    let hit_rects = compute_hit_rects(&s.widgets_items, work_area, scale);
    let manager = app.state::<WidgetsManager>();
    let needs_spawn = {
        let mut g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.work_area = work_area;
        g.scale = scale;
        g.hit_rects = hit_rects;
        if app.get_webview_window("widgets").is_none() && !g.spawning {
            g.spawning = true;
            true
        } else {
            false
        }
    };

    ensure_watcher(app);

    if needs_spawn {
        let app_clone = app.clone();
        let _ = thread::Builder::new()
            .name("widgets-spawn".into())
            .spawn(move || {
                #[allow(unused_mut)]
                let mut builder = tauri::WebviewWindowBuilder::new(
                    &app_clone,
                    "widgets",
                    tauri::WebviewUrl::App("widgets.html".into()),
                )
                .title("")
                .decorations(false)
                .transparent(true)
                .skip_taskbar(true)
                .focusable(true)
                .resizable(false)
                .shadow(false)
                .visible(false);
                #[cfg(windows)]
                {
                    builder = builder.additional_browser_args(crate::studio::WEBVIEW2_LOW_MEM_ARGS);
                }
                let res = builder.build();

                let mgr = app_clone.state::<WidgetsManager>();
                match res {
                    Ok(win) => {
                        let current_settings = app_clone
                            .state::<Store>()
                            .current
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .clone();
                        if !should_run(&current_settings) {
                            let _ = win.destroy();
                            mgr.inner.lock().unwrap_or_else(|e| e.into_inner()).spawning = false;
                            return;
                        }
                        let cur_rect = mgr
                            .inner
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .bounds();
                        #[cfg(windows)]
                        {
                            let _ = crate::platform::windows::window::configure_overlay_window(&win);
                        }
                        #[cfg(windows)]
                        if let Ok(raw_hwnd) = win.hwnd() {
                            let hwnd = raw_hwnd.0 as usize;
                            {
                                let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                g.active_hwnd = hwnd;
                                g.hit_rects = compute_hit_rects(
                                    &current_settings.widgets_items,
                                    g.work_area,
                                    g.scale,
                                );
                            }
                            if let Err(e) =
                                crate::platform::windows::widgets_host::position_bottom_layer(
                                    hwnd,
                                    cur_rect[0],
                                    cur_rect[1],
                                    cur_rect[2],
                                    cur_rect[3],
                                )
                            {
                                eprintln!("[widgets] position_bottom_layer failed: {e}");
                            } else {
                                mgr.inner
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .last_positioned_rect = Some(cur_rect);
                            }
                        }
                        #[cfg(not(windows))]
                        let _ = cur_rect;
                        mgr.inner.lock().unwrap_or_else(|e| e.into_inner()).spawning = false;
                        let st = build_state(&app_clone, &current_settings);
                        for label in ["widgets","settings"] {let _ = app_clone.emit_to(label,"widgets:updated", &st);}
                    }
                    Err(e) => {
                        eprintln!("[widgets] create window failed: {e}");
                        mgr.inner.lock().unwrap_or_else(|e| e.into_inner()).spawning = false;
                    }
                }
            });
    } else {
        #[cfg(windows)]
        {
            let (hwnd, needs_pos, work_area) = {
                let g = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
                (g.active_hwnd, g.last_positioned_rect != Some(g.bounds()), g.bounds())
            };
            if hwnd != 0
                && needs_pos
                && crate::platform::windows::widgets_host::position_bottom_layer(
                    hwnd,
                    work_area[0],
                    work_area[1],
                    work_area[2],
                    work_area[3],
                )
                .is_ok()
            {
                manager
                    .inner
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .last_positioned_rect = Some(work_area);
            }
        }
        let state = build_state(app, s);
        for label in ["widgets","settings"] {let _ = app.emit_to(label,"widgets:updated", &state);}
    }
}

pub fn stop(app: &AppHandle) {
    teardown(app);
}

fn widgets_or_settings(win: &WebviewWindow) -> Result<(), String> {
    if matches!(win.label(), "settings" | "widgets") {
        Ok(())
    } else {
        Err("Widgets or Settings window required.".into())
    }
}

#[tauri::command]
pub fn widgets_state(app: AppHandle, window: WebviewWindow) -> Result<WidgetsState, String> {
    widgets_or_settings(&window)?;
    let s = app
        .state::<Store>()
        .current
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .clone();
    Ok(build_state(&app, &s))
}

#[tauri::command]
pub fn widgets_update_layout(
    app: AppHandle,
    window: WebviewWindow,
    items: Vec<WidgetPlacement>,
) -> Result<Settings, String> {
    widgets_or_settings(&window)?;
    let (work_area, scale) = {
        let mgr = app.state::<WidgetsManager>();
        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.work_area[2] > 0 && g.work_area[3] > 0 {
            (g.work_area, if g.scale > 0.25 { g.scale } else { 1.0 })
        } else {
            let monitor = app
                .state::<Store>()
                .current
                .lock()
                .map(|s| s.widgets_monitor.clone())
                .unwrap_or_else(|_| "primary".into());
            resolve_work_area(&app, &monitor)
        }
    };
    let logical_w = (f64::from(work_area[2]) / scale).round().max(320.0) as i32;
    let logical_h = (f64::from(work_area[3]) / scale).round().max(240.0) as i32;
    let clamped: Vec<WidgetPlacement> = normalize_widget_items(items)
        .into_iter()
        .map(|it| clamp_placement(it, logical_w, logical_h))
        .collect();

    // Update hit-test rectangles immediately before disk save returns.
    {
        let mgr = app.state::<WidgetsManager>();
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.hit_rects = compute_hit_rects(&clamped, work_area, scale);
    }

    preferences::change(
        &app,
        move |s| {
            let mut n = s.clone();
            n.widgets_items = clamped;
            Ok(n)
        },
        None,
    )
}

#[tauri::command]
pub fn widgets_scratchpad_save(
    app: AppHandle,
    window: WebviewWindow,
    text: Option<String>,
    snippets: Option<Vec<PinnedSnippet>>,
) -> Result<Settings, String> {
    widgets_or_settings(&window)?;
    if let Some(t) = &text {
        crate::settings::widget_fields::validate_note(t)?;
    }
    if snippets.as_ref().is_some_and(|v| v.len() > 24) {
        return Err("Limit reached (24/24) — remove a snippet first".into());
    }
    let bounded_text = text;
    let bounded_snippets = snippets.map(sanitize_pinned_snippets);
    preferences::change(
        &app,
        move |s| {
            let mut n = s.clone();
            if let Some(t) = bounded_text {
                n.scratchpad_text = t;
            }
            if let Some(snips) = bounded_snippets {
                n.pinned_snippets = snips;
            }
            Ok(n)
        },
        None,
    )
}

#[tauri::command]
pub fn widgets_copy_snippet(window: WebviewWindow, value: String) -> Result<(), String> {
    widgets_or_settings(&window)?;
    let trimmed: String = value.chars().take(MAX_SNIPPET_VALUE_CHARS).collect();
    if trimmed.trim().is_empty() {
        return Err("Snippet value is empty.".into());
    }
    #[cfg(windows)]
    {
        crate::platform::windows::transfer::copy(&crate::clipboard::Content::Text(trimmed))
    }
    #[cfg(not(windows))]
    {
        let _ = trimmed;
        Ok(())
    }
}

#[tauri::command]
pub fn widgets_system_glance(window: WebviewWindow) -> Result<SystemGlance, String> {
    widgets_or_settings(&window)?;
    #[cfg(windows)]
    {
        let g = crate::platform::windows::widgets_host::sample_system_glance();
        Ok(SystemGlance {
            cpu_pct: g.cpu_pct,
            ram_pct: g.ram_pct,
            ram_used_mb: g.ram_used_mb,
            ram_total_mb: g.ram_total_mb,
            battery_pct: g.battery_pct,
            battery_charging: g.battery_charging,
            on_battery: g.on_battery,
        })
    }
    #[cfg(not(windows))]
    {
        Ok(SystemGlance {
            cpu_pct: 0,
            ram_pct: 0,
            ram_used_mb: 0,
            ram_total_mb: 0,
            battery_pct: None,
            battery_charging: false,
            on_battery: false,
        })
    }
}

#[tauri::command]
pub fn widgets_set_edit_mode(
    app: AppHandle,
    window: WebviewWindow,
    edit_mode: bool,
    dragging: Option<bool>,
) -> Result<bool, String> {
    widgets_or_settings(&window)?;
    let mgr = app.state::<WidgetsManager>();
    {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(active) = dragging { g.dragging = active; } else { g.edit_mode = edit_mode; }
        #[cfg(windows)]
        if g.active_hwnd != 0 && edit_mode {
            crate::platform::windows::widgets_host::set_click_through(g.active_hwnd, false);
        }
    }
    let s = app
        .state::<Store>()
        .current
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .clone();
    configure(&app, &s);
    Ok(edit_mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{
        widget_fields::{
            MAX_PINNED_SNIPPETS, MAX_SCRATCHPAD_BYTES, MAX_SNIPPET_VALUE_CHARS, MIN_WIDGET_H,
            MIN_WIDGET_W,
        },
        SkinSlots,
    };
    use serde_json::json;

    #[test]
    fn widget_settings_defaults_clamping_and_bounds() {
        let def = Settings::default();
        assert!(!def.widgets_enabled);
        assert!(!def.widgets_locked);
        assert_eq!(def.widgets_snap_grid, 12);
        assert!((def.widgets_opacity - 0.92).abs() < 1e-5);
        assert_eq!(def.widgets_monitor, "primary");
        assert_eq!(def.widgets_items.len(), 5);
        assert!(def.scratchpad_text.is_empty());
        assert!(def.pinned_snippets.is_empty());

        // Opacity clamping 0.5..=1.0
        let hi = def.patch(json!({ "widgets_opacity": 2.5 })).unwrap();
        assert!((hi.widgets_opacity - 1.0).abs() < 1e-6);
        let lo = def.patch(json!({ "widgets_opacity": 0.1 })).unwrap();
        assert!((lo.widgets_opacity - 0.5).abs() < 1e-6);

        // Placement bounds clamping
        let clamped = clamp_placement(
            WidgetPlacement {
                id: "clock".into(),
                kind: "clock".into(),
                enabled: true,
                x: -50,
                y: 9999,
                w: 50,
                h: 20,
            },
            1920,
            1040,
        );
        assert_eq!(clamped.x, 0);
        assert_eq!(clamped.w, MIN_WIDGET_W);
        assert_eq!(clamped.h, MIN_WIDGET_H);
        assert_eq!(clamped.y, 1040 - MIN_WIDGET_H);

        // Scratchpad 16 KiB cap (including multi-byte UTF-8 boundary safety)
        let huge = "a".repeat(MAX_SCRATCHPAD_BYTES + 2048);
        let bounded = crate::settings::widget_fields::clamp_scratchpad_text(&huge);
        assert_eq!(bounded.len(), MAX_SCRATCHPAD_BYTES);

        // Pinned snippets max-24 and 1024-char value cap
        let mut many = Vec::new();
        for i in 0..35 {
            many.push(PinnedSnippet {
                id: format!("s{i}"),
                label: format!("Snippet {i}"),
                value: "x".repeat(MAX_SNIPPET_VALUE_CHARS + 200),
            });
        }
        let cleaned = sanitize_pinned_snippets(many);
        assert_eq!(cleaned.len(), MAX_PINNED_SNIPPETS);
        assert!(cleaned
            .iter()
            .all(|s| s.value.chars().count() == MAX_SNIPPET_VALUE_CHARS));

        // Lenient deserialization on invalid JSON types
        let bad = serde_json::from_value::<Settings>(json!({
            "widgets_enabled": "yes",
            "widgets_locked": 123,
            "widgets_snap_grid": "bad",
            "widgets_opacity": "nan",
            "widgets_monitor": "",
            "widgets_items": "broken",
            "scratchpad_text": 42,
            "pinned_snippets": "broken"
        }))
        .unwrap()
        .normalize();
        assert!(!bad.widgets_enabled);
        assert!(!bad.widgets_locked);
        assert_eq!(bad.widgets_snap_grid, 12);
        assert!((bad.widgets_opacity - 0.92).abs() < 1e-5);
        assert_eq!(bad.widgets_monitor, "primary");
        assert_eq!(bad.widgets_items.len(), 5);
    }

    #[test]
    fn hit_test_rects_and_occlusion_auto_pause() {
        #[cfg(windows)]
        {
            use crate::platform::windows::widgets_host::{point_in_any_widget_rect, ScreenRect};
            let rects = vec![
                ScreenRect {
                    x: 40,
                    y: 50,
                    w: 280,
                    h: 160,
                },
                ScreenRect {
                    x: 340,
                    y: 50,
                    w: 300,
                    h: 220,
                },
            ];
            assert!(point_in_any_widget_rect(40, 50, &rects));
            assert!(point_in_any_widget_rect(180, 120, &rects));
            assert!(point_in_any_widget_rect(639, 269, &rects));
            assert!(!point_in_any_widget_rect(39, 50, &rects));
            assert!(!point_in_any_widget_rect(320, 120, &rects));
            assert!(!point_in_any_widget_rect(640, 270, &rects));
            assert!(!point_in_any_widget_rect(100, 100, &[]));
        }

        let active = evaluate_widgets_occlusion(false, false);
        assert!(!active.occluded);
        assert_eq!(active.reason, "active");

        let fs = evaluate_widgets_occlusion(true, true);
        assert!(fs.occluded);
        assert_eq!(fs.reason, "fullscreen");

        let max = evaluate_widgets_occlusion(false, true);
        assert!(max.occluded);
        assert_eq!(max.reason, "maximized");
    }

    #[test]
    fn system_glance_percentage_bounds() {
        #[cfg(windows)]
        {
            use crate::platform::windows::widgets_host::{
                compute_cpu_percent, compute_memory_percent, sanitize_battery_percent,
            };
            assert_eq!(compute_memory_percent(0, 0), 0);
            assert_eq!(compute_memory_percent(16_000, 8_000), 50);
            assert_eq!(compute_memory_percent(16_000, 0), 100);
            assert_eq!(compute_memory_percent(16_000, 32_000), 0);

            assert_eq!(sanitize_battery_percent(85, 1), Some(85));
            assert_eq!(sanitize_battery_percent(150, 1), Some(100));
            assert_eq!(sanitize_battery_percent(255, 1), None);
            assert_eq!(sanitize_battery_percent(80, 128), None);

            assert_eq!(compute_cpu_percent((100, 200, 100), (100, 200, 100)), 0);
            assert_eq!(compute_cpu_percent((100, 200, 100), (150, 300, 200)), 75);
            assert_eq!(compute_cpu_percent((100, 200, 100), (100, 300, 200)), 100);
        }
    }

    #[test]
    fn startskin_widgets_slot_persistence_and_mix_and_match() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());

        let mut slots = SkinSlots::default();
        slots.set("notch", "solar-ki".into());
        slots.set("dock", "chrono-core".into());
        slots.set("widgets", "apex-gt".into());

        // Verify persistence via Settings::patch
        let patched = Settings::default()
            .patch(json!({ "skin_slots": slots }))
            .unwrap();
        assert_eq!(patched.skin_slots.widgets, "apex-gt");
        assert_eq!(patched.skin_slots.notch, "solar-ki");
        assert_eq!(patched.skin_slots.dock, "chrono-core");

        // Verify independent resolution of widgets surface
        let resolved_w = store.resolve_surface("widgets", &patched.skin_slots);
        assert_eq!(resolved_w.skin_id, "apex-gt");
        assert_eq!(resolved_w.widgets_accent.as_deref(), Some("#ff3b4e"));
        assert_eq!(
            resolved_w.widgets_clock_style.as_deref(),
            Some("cockpit-mono")
        );

        let resolved_n = store.resolve_surface("notch", &patched.skin_slots);
        assert_eq!(resolved_n.skin_id, "solar-ki");
    }

    #[test]
    fn adaptive_widgets_polling_relaxes_when_visible_and_occluded() {
        assert_eq!(adaptive_widgets_poll_ms(false), 120);
        assert_eq!(adaptive_widgets_poll_ms(true), 500);
    }
}
