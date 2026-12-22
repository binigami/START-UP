//! Floating Living-Glass Island Taskbar Controller, Safe Native Taskbar Hide/Restore Failsafe,
//! Real Running App & Icon Engine, Safe Shell Alignment, and Lazy DWM-Blurred Start Menu.
//!
//! Guarantees:
//! - 0 MB RAM / 0% CPU when disabled (lazy `taskbar-island` and `start-drawer` WebViews are
//!   created ONLY when enabled/opened and destroyed cleanly when disabled).
//! - ZERO DLL injection into `explorer.exe`. ZERO `SetWindowRgn`.
//! - Triple-failsafe native taskbar restoration (`ShowWindow(SW_SHOW)`) on disable, tray menu
//!   click, Settings button, app quit, `Drop`, and panic guard.

use crate::{
    preferences::{self, settings_only},
    settings::{
        taskbar_fields::{
            clamp_taskbar_opacity, is_safe_app_target, normalize_hex_tint,
            normalize_maximized_style, normalize_taskbar_shape, normalize_taskbar_style,
            sanitize_pinned_apps, PinnedApp,
        },
        Reduce, Settings, Store,
    },
    skins::{manifest::SkinTokens, SkinStore},
};
use serde::Serialize;
use std::{
    collections::HashSet,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const START_DRAWER_WIDTH: i32 = 620;
const START_DRAWER_HEIGHT: i32 = 560;
const APP_CACHE_TTL_SECS: u64 = 45;

/// Pure ARGB -> Win32 `0xAABBGGRR` packer for native DWM backdrop tinting.
pub fn pack_accent_abgr(hex: &str, opacity: f32) -> u32 {
    let clean = normalize_hex_tint(hex);
    let raw = clean.strip_prefix('#').unwrap_or("0d1016");
    let r = u8::from_str_radix(&raw[0..2], 16).unwrap_or(0x0d) as u32;
    let g = u8::from_str_radix(&raw[2..4], 16).unwrap_or(0x10) as u32;
    let b = u8::from_str_radix(&raw[4..6], 16).unwrap_or(0x16) as u32;
    let a = (clamp_taskbar_opacity(opacity) * 255.0).round() as u32;
    ((a & 0xFF) << 24) | ((b & 0xFF) << 16) | ((g & 0xFF) << 8) | (r & 0xFF)
}

/// Pure resolver for desktop vs. dynamic maximized taskbar style.
pub fn resolve_effective_style(
    desktop_style: &str,
    dynamic_maximized: bool,
    maximized_style: &str,
    is_maximized: bool,
) -> String {
    let desk = normalize_taskbar_style(desktop_style);
    if desk == "normal" {
        return "normal".into();
    }
    if dynamic_maximized && is_maximized {
        normalize_maximized_style(maximized_style)
    } else {
        desk
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StartAppEntry {
    pub name: String,
    pub target: String,
    pub category: String,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PinnedAppWithIcon {
    pub name: String,
    pub target: String,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskbarRunningApp {
    pub hwnd: usize,
    pub pid: u32,
    pub title: String,
    pub exe_path: String,
    pub app_name: String,
    pub is_active: bool,
    pub is_minimized: bool,
    pub icon_data_url: Option<String>,
}

#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MergedTaskbarItem {
    pub id: String,
    pub name: String,
    pub title: String,
    pub target: String,
    pub pinned: bool,
    pub running: bool,
    pub is_active: bool,
    pub is_minimized: bool,
    pub hwnd: Option<usize>,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemStatus {
    pub wifi_connected: bool,
    pub volume_pct: Option<u8>,
    pub muted: bool,
    pub battery_pct: Option<u8>,
    pub charging: bool,
    pub time_label: String,
    pub date_label: String,
}

#[cfg_attr(not(test), allow(dead_code))]
fn app_identity_key(name: &str, path: &str) -> String {
    let p = path.trim().to_ascii_lowercase();
    if let Some(stem) = Path::new(&p).file_stem().and_then(|s| s.to_str()) {
        if !stem.is_empty() {
            return stem.to_string();
        }
    }
    name.trim().to_ascii_lowercase()
}

/// Pure helper that merges pinned apps with live running windows without duplicates,
/// preserving pinned order first and appending unpinned running windows afterward.
#[cfg_attr(not(test), allow(dead_code))]
pub fn merge_pinned_and_running(
    pinned: &[PinnedAppWithIcon],
    running: &[TaskbarRunningApp],
) -> Vec<MergedTaskbarItem> {
    let mut out = Vec::with_capacity(pinned.len() + running.len());
    let mut matched_running: HashSet<usize> = HashSet::new();

    for pin in pinned {
        let pin_target_l = pin.target.trim().to_ascii_lowercase();
        let pin_key = app_identity_key(&pin.name, &pin.target);
        let pin_name_l = pin.name.trim().to_ascii_lowercase();

        let match_idx = running.iter().enumerate().find_map(|(idx, r)| {
            if matched_running.contains(&idx) {
                return None;
            }
            let r_exe_l = r.exe_path.trim().to_ascii_lowercase();
            let r_key = app_identity_key(&r.app_name, &r.exe_path);
            let r_name_l = r.app_name.trim().to_ascii_lowercase();
            if (!r_exe_l.is_empty() && r_exe_l == pin_target_l)
                || (!pin_key.is_empty() && pin_key == r_key)
                || (!pin_name_l.is_empty() && pin_name_l == r_name_l)
            {
                Some(idx)
            } else {
                None
            }
        });

        if let Some(idx) = match_idx {
            matched_running.insert(idx);
            let r = &running[idx];
            out.push(MergedTaskbarItem {
                id: format!("pin:{}", pin_target_l),
                name: pin.name.clone(),
                title: r.title.clone(),
                target: pin.target.clone(),
                pinned: true,
                running: true,
                is_active: r.is_active,
                is_minimized: r.is_minimized,
                hwnd: Some(r.hwnd),
                icon_data_url: r.icon_data_url.clone().or_else(|| pin.icon_data_url.clone()),
            });
        } else {
            out.push(MergedTaskbarItem {
                id: format!("pin:{}", pin_target_l),
                name: pin.name.clone(),
                title: pin.name.clone(),
                target: pin.target.clone(),
                pinned: true,
                running: false,
                is_active: false,
                is_minimized: false,
                hwnd: None,
                icon_data_url: pin.icon_data_url.clone(),
            });
        }
    }

    for (idx, r) in running.iter().enumerate() {
        if matched_running.contains(&idx) {
            continue;
        }
        out.push(MergedTaskbarItem {
            id: format!("win:{}", r.hwnd),
            name: r.app_name.clone(),
            title: r.title.clone(),
            target: r.exe_path.clone(),
            pinned: false,
            running: true,
            is_active: r.is_active,
            is_minimized: r.is_minimized,
            hwnd: Some(r.hwnd),
            icon_data_url: r.icon_data_url.clone(),
        });
    }

    out
}

/// Pure safe filter for Start Menu app search results.
pub fn filter_start_apps(
    apps: &[StartAppEntry],
    query: &str,
    limit: usize,
) -> Vec<StartAppEntry> {
    let q = query.trim().to_ascii_lowercase();
    let max = limit.min(200);
    let mut scored: Vec<(u8, &StartAppEntry)> = apps
        .iter()
        .filter(|app| is_safe_app_target(&app.target))
        .filter_map(|app| {
            if q.is_empty() {
                return Some((2, app));
            }
            let name_l = app.name.to_ascii_lowercase();
            let cat_l = app.category.to_ascii_lowercase();
            if name_l.starts_with(&q) {
                Some((0, app))
            } else if name_l.contains(&q) {
                Some((1, app))
            } else if cat_l.contains(&q) {
                Some((2, app))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| {
            a.1.name
                .to_ascii_lowercase()
                .cmp(&b.1.name.to_ascii_lowercase())
        })
    });
    scored.into_iter().take(max).map(|(_, a)| a.clone()).collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskbarState {
    pub enabled: bool,
    pub shape: String,
    pub hide_native: bool,
    pub native_hidden: bool,
    pub wave_effect: bool,
    pub show_media: bool,
    pub style: String,
    pub effective_style: String,
    pub opacity: f32,
    pub tint_hex: String,
    pub effective_tint_hex: String,
    pub use_skin_tint: bool,
    pub dynamic_maximized: bool,
    pub maximized_style: String,
    pub any_maximized: bool,
    pub alignment: String,
    pub start_drawer_enabled: bool,
    pub start_drawer_open: bool,
    pub start_drawer_pinned: Vec<PinnedAppWithIcon>,
    pub reduce_motion: bool,
    pub skin_id: String,
    pub skin_name: String,
    pub tokens: SkinTokens,
    pub rim_accent: String,
    pub glow: String,
    pub drawer_bg: String,
    pub drawer_border: String,
    pub user_name: String,
    pub pc_name: String,
}

#[derive(Default)]
struct Inner {
    any_maximized: bool,
    island_hwnd: usize,
    island_spawning: bool,
    island_gen: u64,
    drawer_open: bool,
    drawer_spawning: bool,
    drawer_gen: u64,
    drawer_hwnd: usize,
    last_blur_hide_at: Option<Instant>,
    watcher_stop: Option<Arc<AtomicBool>>,
    watcher_thread: Option<JoinHandle<()>>,
    hotkey_tid: u32,
    hotkey_thread: Option<JoinHandle<()>>,
    hotkey_registered: bool,
    hotkey_error: Option<String>,
    cached_apps: Option<(Instant, Vec<StartAppEntry>)>,
}

impl Inner {
    fn take_watcher(&mut self) -> (Option<Arc<AtomicBool>>, Option<JoinHandle<()>>) {
        (self.watcher_stop.take(), self.watcher_thread.take())
    }

    fn take_hotkey(&mut self) -> (u32, Option<JoinHandle<()>>) {
        self.hotkey_registered = false;
        (
            std::mem::take(&mut self.hotkey_tid),
            self.hotkey_thread.take(),
        )
    }
}

#[derive(Default)]
pub struct TaskbarManager {
    inner: Mutex<Inner>,
}

impl TaskbarManager {
    fn stop_watcher_unlocked(&self) {
        let (flag, handle) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.take_watcher()
        };
        if let Some(f) = flag {
            f.store(true, Ordering::Release);
        }
        if let Some(h) = handle {
            let _ = h.join();
        }
    }

    fn stop_hotkey_unlocked(&self) {
        let (tid, handle) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.take_hotkey()
        };
        #[cfg(windows)]
        if tid != 0 {
            crate::platform::windows::taskbar_host::stop_hotkey_thread(tid);
        }
        #[cfg(not(windows))]
        let _ = tid;
        if let Some(h) = handle {
            let _ = h.join();
        }
    }

    /// Extracts all worker handles under lock, releases the mutex immediately, restores the
    /// native Windows taskbar if hidden by us, and joins worker threads outside the lock
    /// (preventing any shutdown deadlock if a worker acquires `self.inner`).
    fn stop_threads_and_restore(&self) {
        let ((flag, watcher), (tid, hotkey)) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.island_gen = g.island_gen.wrapping_add(1);
            g.drawer_gen = g.drawer_gen.wrapping_add(1);
            g.any_maximized = false;
            (g.take_watcher(), g.take_hotkey())
        };
        #[cfg(windows)]
        if crate::platform::windows::taskbar_host::is_native_taskbar_hidden() {
            crate::platform::windows::taskbar_host::restore_native_taskbar();
        }
        if let Some(f) = flag {
            f.store(true, Ordering::Release);
        }
        #[cfg(windows)]
        if tid != 0 {
            crate::platform::windows::taskbar_host::stop_hotkey_thread(tid);
        }
        #[cfg(not(windows))]
        let _ = tid;
        if let Some(h) = watcher {
            let _ = h.join();
        }
        if let Some(h) = hotkey {
            let _ = h.join();
        }
    }
}

impl Drop for TaskbarManager {
    fn drop(&mut self) {
        self.stop_threads_and_restore();
    }
}

fn current_user_and_pc() -> (String, String) {
    #[cfg(windows)]
    let user = crate::platform::windows::taskbar_host::current_windows_username();
    #[cfg(not(windows))]
    let user = std::env::var("USER").unwrap_or_else(|_| "User".into());

    let pc = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "Windows 11 PC".into());
    (user, pc)
}

fn resolve_taskbar_colors(
    app: &AppHandle,
    s: &Settings,
) -> (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    SkinTokens,
) {
    let skin_store = app.state::<SkinStore>();
    let resolved = skin_store.resolve_surface("taskbar", &s.skin_slots);
    let skin_tint = resolved
        .taskbar_tint_hex
        .clone()
        .unwrap_or_else(|| normalize_hex_tint(&resolved.tokens.surface_bg));
    let effective_tint = if s.taskbar_use_skin_tint {
        normalize_hex_tint(&skin_tint)
    } else {
        normalize_hex_tint(&s.taskbar_tint_hex)
    };
    let rim_accent = resolved
        .taskbar_rim_accent
        .clone()
        .unwrap_or_else(|| resolved.tokens.accent.clone());
    let glow = resolved
        .taskbar_glow
        .clone()
        .unwrap_or_else(|| resolved.tokens.glow.clone());
    let drawer_bg = resolved
        .taskbar_drawer_bg
        .clone()
        .unwrap_or_else(|| resolved.tokens.surface_bg.clone());
    let drawer_border = resolved
        .taskbar_drawer_border
        .clone()
        .unwrap_or_else(|| resolved.tokens.surface_border.clone());
    (
        effective_tint,
        rim_accent,
        glow,
        drawer_bg,
        drawer_border,
        resolved.skin_id,
        resolved.name,
        resolved.tokens,
    )
}

fn enrich_pinned_with_icons(pinned: &[PinnedApp]) -> Vec<PinnedAppWithIcon> {
    pinned
        .iter()
        .map(|p| {
            #[cfg(windows)]
            let icon_data_url =
                crate::platform::windows::taskbar_host::extract_icon_data_url(&p.target);
            #[cfg(not(windows))]
            let icon_data_url = None;
            PinnedAppWithIcon {
                name: p.name.clone(),
                target: p.target.clone(),
                icon_data_url,
            }
        })
        .collect()
}

pub fn build_state(app: &AppHandle, s: &Settings) -> TaskbarState {
    let mgr = app.state::<TaskbarManager>();
    let (any_maximized, drawer_open) = {
        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.any_maximized, g.drawer_open)
    };
    let (
        effective_tint_hex,
        rim_accent,
        glow,
        drawer_bg,
        drawer_border,
        skin_id,
        skin_name,
        tokens,
    ) = resolve_taskbar_colors(app, s);
    let effective_style = if !s.taskbar_enabled {
        "normal".into()
    } else {
        resolve_effective_style(
            &s.taskbar_style,
            s.taskbar_dynamic_maximized,
            &s.taskbar_maximized_style,
            any_maximized,
        )
    };
    #[cfg(windows)]
    let alignment = crate::platform::windows::taskbar_host::read_taskbar_alignment();
    #[cfg(not(windows))]
    let alignment = "center".to_string();

    #[cfg(windows)]
    let native_hidden = crate::platform::windows::taskbar_host::is_native_taskbar_hidden();
    #[cfg(not(windows))]
    let native_hidden = false;

    let (user_name, pc_name) = current_user_and_pc();
    TaskbarState {
        enabled: s.taskbar_enabled,
        shape: normalize_taskbar_shape(&s.taskbar_shape),
        hide_native: s.taskbar_hide_native,
        native_hidden,
        wave_effect: s.taskbar_wave_effect,
        show_media: s.taskbar_show_media,
        style: normalize_taskbar_style(&s.taskbar_style),
        effective_style,
        opacity: clamp_taskbar_opacity(s.taskbar_opacity),
        tint_hex: normalize_hex_tint(&s.taskbar_tint_hex),
        effective_tint_hex,
        use_skin_tint: s.taskbar_use_skin_tint,
        dynamic_maximized: s.taskbar_dynamic_maximized,
        maximized_style: normalize_maximized_style(&s.taskbar_maximized_style),
        any_maximized,
        alignment,
        start_drawer_enabled: s.start_drawer_enabled,
        start_drawer_open: drawer_open,
        start_drawer_pinned: enrich_pinned_with_icons(&s.start_drawer_pinned),
        reduce_motion: s.reduce_motion_mode == Reduce::On,
        skin_id,
        skin_name,
        tokens,
        rim_accent,
        glow,
        drawer_bg,
        drawer_border,
        user_name,
        pc_name,
    }
}

fn ensure_taskbar_island(app: &AppHandle, shape: &str, hide_native: bool) {
    let mgr = app.state::<TaskbarManager>();
    if let Some(win) = app.get_webview_window("taskbar-island") {
        #[cfg(windows)]
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = raw_hwnd.0 as usize;
            mgr.inner.lock().unwrap_or_else(|e| e.into_inner()).island_hwnd = hwnd;
            let shown = crate::platform::windows::taskbar_host::position_and_show_taskbar_island(
                hwnd, shape,
            );
            if shown {
                let _ = crate::platform::windows::taskbar_host::set_native_taskbar_visible(
                    !hide_native,
                );
            } else if crate::platform::windows::taskbar_host::is_native_taskbar_hidden() {
                crate::platform::windows::taskbar_host::restore_native_taskbar();
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (shape, hide_native);
            let _ = win.show();
        }
        return;
    }

    let spawn_gen = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.island_spawning {
            return;
        }
        g.island_spawning = true;
        g.island_gen
    };

    let app_clone = app.clone();
    let shape_owned = shape.to_string();
    let _ = thread::Builder::new()
        .name("taskbar-island-spawn".into())
        .spawn(move || {
            #[cfg(windows)]
            let logical_h = f64::from(crate::platform::windows::taskbar_host::ISLAND_WINDOW_HEIGHT);
            #[cfg(not(windows))]
            let logical_h = 160.0;

            let res = tauri::WebviewWindowBuilder::new(
                &app_clone,
                "taskbar-island",
                tauri::WebviewUrl::App("taskbar-island.html".into()),
            )
            .title("Start Up Island Taskbar")
            .decorations(false)
            .transparent(true)
            .skip_taskbar(true)
            .always_on_top(true)
            .resizable(false)
            .shadow(false)
            .visible(false)
            .inner_size(1040.0, logical_h)
            .build();

            let mgr = app_clone.state::<TaskbarManager>();
            let current_settings = app_clone.try_state::<Store>().map(|store| {
                store
                    .current
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            });
            let still_enabled = current_settings
                .as_ref()
                .is_some_and(|s| s.taskbar_enabled);

            match res {
                Ok(win) => {
                    let stale = {
                        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.island_spawning = false;
                        g.island_gen != spawn_gen || !still_enabled
                    };
                    if stale {
                        let _ = win.destroy();
                        return;
                    }

                    let mut island_shown = false;
                    #[cfg(windows)]
                    if let Ok(raw_hwnd) = win.hwnd() {
                        let hwnd = raw_hwnd.0 as usize;
                        mgr.inner
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .island_hwnd = hwnd;
                        island_shown =
                            crate::platform::windows::taskbar_host::position_and_show_taskbar_island(
                                hwnd,
                                &shape_owned,
                            );
                    }
                    #[cfg(not(windows))]
                    {
                        island_shown = win.show().is_ok();
                    }

                    #[cfg(windows)]
                    if island_shown {
                        let should_hide = current_settings
                            .as_ref()
                            .map(|s| s.taskbar_hide_native)
                            .unwrap_or(hide_native);
                        let _ = crate::platform::windows::taskbar_host::set_native_taskbar_visible(
                            !should_hide,
                        );
                    } else if crate::platform::windows::taskbar_host::is_native_taskbar_hidden() {
                        crate::platform::windows::taskbar_host::restore_native_taskbar();
                    }
                    #[cfg(not(windows))]
                    let _ = island_shown;

                    if let Some(s) = current_settings {
                        let st = build_state(&app_clone, &s);
                        let _ = app_clone.emit("taskbar:updated", &st);
                    }
                }
                Err(e) => {
                    eprintln!("[taskbar] spawn taskbar-island failed: {e}");
                    mgr.inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .island_spawning = false;
                    // Fail open: keep native Windows taskbar visible if Island creation fails.
                    #[cfg(windows)]
                    if crate::platform::windows::taskbar_host::is_native_taskbar_hidden() {
                        crate::platform::windows::taskbar_host::restore_native_taskbar();
                    }
                    if let Some(s) = current_settings {
                        let st = build_state(&app_clone, &s);
                        let _ = app_clone.emit("taskbar:updated", &st);
                    }
                }
            }
        });
}

fn destroy_taskbar_island(app: &AppHandle) {
    let mgr = app.state::<TaskbarManager>();
    let hwnd = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.island_gen = g.island_gen.wrapping_add(1);
        g.island_spawning = false;
        std::mem::take(&mut g.island_hwnd)
    };
    #[cfg(windows)]
    if hwnd != 0 {
        crate::platform::windows::taskbar_host::hide_taskbar_island(hwnd);
    }
    #[cfg(not(windows))]
    let _ = hwnd;

    if let Some(win) = app.get_webview_window("taskbar-island") {
        let _ = win.destroy();
    }
}

fn read_running_apps_platform() -> Vec<TaskbarRunningApp> {
    #[cfg(windows)]
    {
        crate::platform::windows::taskbar_host::enumerate_running_apps()
            .into_iter()
            .map(|r| TaskbarRunningApp {
                hwnd: r.hwnd,
                pid: r.pid,
                title: r.title,
                exe_path: r.exe_path,
                app_name: r.app_name,
                is_active: r.is_active,
                is_minimized: r.is_minimized,
                icon_data_url: r.icon_data_url,
            })
            .collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn read_system_status_platform() -> SystemStatus {
    #[cfg(windows)]
    {
        let st = crate::platform::windows::taskbar_host::read_system_status();
        SystemStatus {
            wifi_connected: st.wifi_connected,
            volume_pct: st.volume_pct,
            muted: st.muted,
            battery_pct: st.battery_pct,
            charging: st.charging,
            time_label: st.time_label,
            date_label: st.date_label,
        }
    }
    #[cfg(not(windows))]
    {
        SystemStatus {
            wifi_connected: true,
            volume_pct: None,
            muted: false,
            battery_pct: Some(100),
            charging: true,
            time_label: "12:00 pm".into(),
            date_label: "01/01/2026".into(),
        }
    }
}

fn ensure_taskbar_watcher(app: &AppHandle) {
    let mgr = app.state::<TaskbarManager>();
    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
    if g.watcher_thread.is_some() {
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = stop.clone();
    let app_handle = app.clone();
    match thread::Builder::new()
        .name("taskbar-island-watcher".into())
        .spawn(move || {
            #[cfg(windows)]
            let _com_guard = crate::platform::windows::taskbar_host::ComThreadGuard::new();

            let mut last_apps: Option<Vec<TaskbarRunningApp>> = None;
            let mut last_status: Option<SystemStatus> = None;
            while !stop_flag.load(Ordering::Acquire) {
                if let Some(store) = app_handle.try_state::<Store>() {
                    let s = store
                        .current
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone();
                    if s.taskbar_enabled {
                        let island_ready = app_handle
                            .try_state::<TaskbarManager>()
                            .is_some_and(|m| {
                                m.inner.lock().unwrap_or_else(|e| e.into_inner()).island_hwnd != 0
                            });

                        if island_ready {
                            let apps = read_running_apps_platform();
                            if last_apps.as_ref() != Some(&apps) {
                                let _ = app_handle.emit_to("taskbar-island", "taskbar:apps", &apps);
                                last_apps = Some(apps);
                            }

                            #[cfg(windows)]
                            let status = {
                                let st =
                                    crate::platform::windows::taskbar_host::read_system_status_in_com();
                                SystemStatus {
                                    wifi_connected: st.wifi_connected,
                                    volume_pct: st.volume_pct,
                                    muted: st.muted,
                                    battery_pct: st.battery_pct,
                                    charging: st.charging,
                                    time_label: st.time_label,
                                    date_label: st.date_label,
                                }
                            };
                            #[cfg(not(windows))]
                            let status = read_system_status_platform();

                            if last_status.as_ref() != Some(&status) {
                                let _ =
                                    app_handle.emit_to("taskbar-island", "taskbar:status", &status);
                                last_status = Some(status);
                            }

                            #[cfg(windows)]
                            let tray_changed =
                                crate::platform::windows::taskbar_host::reconcile_native_taskbar_visibility(
                                    s.taskbar_hide_native,
                                );
                            #[cfg(not(windows))]
                            let tray_changed = false;

                            #[cfg(windows)]
                            let any_max =
                                crate::platform::windows::taskbar_host::any_maximized_on_primary();
                            #[cfg(not(windows))]
                            let any_max = false;

                            if let Some(mgr) = app_handle.try_state::<TaskbarManager>() {
                                let max_changed = {
                                    let mut inner =
                                        mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                                    if inner.any_maximized != any_max {
                                        inner.any_maximized = any_max;
                                        true
                                    } else {
                                        false
                                    }
                                };
                                if max_changed || tray_changed {
                                    let st = build_state(&app_handle, &s);
                                    let _ = app_handle.emit("taskbar:updated", &st);
                                }
                            }
                        }
                    }
                }
                for _ in 0..20 {
                    if stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }) {
        Ok(handle) => {
            g.watcher_stop = Some(stop);
            g.watcher_thread = Some(handle);
        }
        Err(e) => {
            eprintln!("[taskbar] start island watcher failed: {e}");
        }
    }
}

fn ensure_start_hotkey(app: &AppHandle) {
    let mgr = app.state::<TaskbarManager>();
    let stale_handle = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref h) = g.hotkey_thread {
            if !h.is_finished() {
                return;
            }
            g.hotkey_tid = 0;
            g.hotkey_registered = false;
            g.hotkey_thread.take()
        } else {
            None
        }
    };
    if let Some(h) = stale_handle {
        let _ = h.join();
    }

    #[cfg(windows)]
    {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = app.clone();
        if let Ok(join) = thread::Builder::new()
            .name("start-drawer-hotkey-loop".into())
            .spawn(move || {
                crate::platform::windows::taskbar_host::listen_start_hotkey(handle, tx);
            })
        {
            match rx.recv() {
                Ok(Ok(tid)) => {
                    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.hotkey_tid = tid;
                    g.hotkey_thread = Some(join);
                    g.hotkey_registered = true;
                    g.hotkey_error = None;
                }
                Ok(Err(err)) => {
                    eprintln!("[taskbar] Alt+Space registration failed: {err}");
                    let _ = join.join();
                    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.hotkey_tid = 0;
                    g.hotkey_thread = None;
                    g.hotkey_registered = false;
                    g.hotkey_error = Some(err);
                }
                Err(_) => {
                    let _ = join.join();
                    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.hotkey_tid = 0;
                    g.hotkey_thread = None;
                    g.hotkey_registered = false;
                    g.hotkey_error = Some("Hotkey listener exited before signaling readiness.".into());
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

fn destroy_start_drawer(app: &AppHandle) {
    let mgr = app.state::<TaskbarManager>();
    let hwnd = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.drawer_gen = g.drawer_gen.wrapping_add(1);
        g.drawer_open = false;
        g.drawer_spawning = false;
        g.last_blur_hide_at = None;
        std::mem::take(&mut g.drawer_hwnd)
    };
    #[cfg(windows)]
    if hwnd != 0 {
        crate::platform::windows::taskbar_host::hide_start_drawer(hwnd);
    }
    #[cfg(not(windows))]
    let _ = hwnd;

    if let Some(win) = app.get_webview_window("start-drawer") {
        let _ = win.destroy();
    }
}

/// Reconciles the Floating Living-Glass Island Taskbar, native Windows taskbar visibility,
/// and Start Menu hotkey/WebView with Settings.
/// Guarantees 0 MB RAM / 0% CPU when disabled and immediate native restore on disable.
pub fn configure(app: &AppHandle, s: &Settings) {
    let mgr = app.state::<TaskbarManager>();

    if !s.taskbar_enabled {
        mgr.stop_watcher_unlocked();
        {
            let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.any_maximized = false;
        }
        destroy_taskbar_island(app);
        #[cfg(windows)]
        if crate::platform::windows::taskbar_host::is_native_taskbar_hidden() {
            crate::platform::windows::taskbar_host::restore_native_taskbar();
        }
    } else {
        let shape = normalize_taskbar_shape(&s.taskbar_shape);
        ensure_taskbar_island(app, &shape, s.taskbar_hide_native);
        ensure_taskbar_watcher(app);
    }

    if !s.start_drawer_enabled {
        mgr.stop_hotkey_unlocked();
        destroy_start_drawer(app);
    } else {
        ensure_start_hotkey(app);
    }

    if !s.taskbar_enabled && !s.start_drawer_enabled {
        {
            let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.cached_apps = None;
        }
        #[cfg(windows)]
        crate::platform::windows::taskbar_host::clear_icon_cache();
    }

    let state = build_state(app, s);
    let _ = app.emit("taskbar:updated", &state);
}

/// Clean shutdown on app exit / tray quit: stops threads without holding mutex, destroys
/// Island + Start Drawer, clears caches, and restores native Windows taskbar if hidden by us.
pub fn stop(app: &AppHandle) {
    if let Some(mgr) = app.try_state::<TaskbarManager>() {
        mgr.stop_threads_and_restore();
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.cached_apps = None;
    }
    destroy_taskbar_island(app);
    destroy_start_drawer(app);
    #[cfg(windows)]
    crate::platform::windows::taskbar_host::clear_icon_cache();
}

/// Tray & emergency failsafe action: restores native Windows taskbar immediately
/// and disables Island Taskbar hiding.
pub fn restore_native_taskbar_action(app: &AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    crate::platform::windows::taskbar_host::restore_native_taskbar();
    preferences::change(
        app,
        |s| {
            let mut n = s.clone();
            n.taskbar_enabled = false;
            n.taskbar_hide_native = false;
            Ok(n)
        },
        None,
    )
    .map(|_| ())
}

fn hide_start_drawer_internal(app: &AppHandle, from_blur: bool) {
    let mgr = app.state::<TaskbarManager>();
    let hwnd = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.drawer_open = false;
        if from_blur {
            g.last_blur_hide_at = Some(Instant::now());
        } else {
            g.last_blur_hide_at = None;
        }
        g.drawer_hwnd
    };
    #[cfg(windows)]
    if hwnd != 0 {
        crate::platform::windows::taskbar_host::hide_start_drawer(hwnd);
    }
    #[cfg(not(windows))]
    let _ = hwnd;

    if let Some(win) = app.get_webview_window("start-drawer") {
        let _ = win.hide();
    }
    if let Some(store) = app.try_state::<Store>() {
        let s = store
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let st = build_state(app, &s);
        let _ = app.emit("taskbar:updated", &st);
    }
}

/// Hides the Living-Glass Start Drawer (called on Escape, blur, or after launching an app).
pub fn hide_start_drawer(app: &AppHandle) {
    hide_start_drawer_internal(app, false);
}

/// Lazily opens or hides the Living-Glass Start Drawer with real Win32 DWM blur backdrop.
pub fn toggle_start_drawer(app: &AppHandle) -> Result<bool, String> {
    let mgr = app.state::<TaskbarManager>();
    let (is_open, recent_blur) = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        let recent = !g.drawer_open
            && g.last_blur_hide_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(250));
        if recent {
            g.last_blur_hide_at = None;
        }
        (g.drawer_open, recent)
    };
    if is_open {
        hide_start_drawer(app);
        return Ok(false);
    }
    if recent_blur {
        return Ok(false);
    }

    let (island_active, backdrop_abgr) = if let Some(store) = app.try_state::<Store>() {
        let s = store
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let (effective_tint, ..) = resolve_taskbar_colors(app, &s);
        (
            s.taskbar_enabled,
            pack_accent_abgr(&effective_tint, s.taskbar_opacity.clamp(0.45, 0.85)),
        )
    } else {
        (false, pack_accent_abgr("#0d1016", 0.65))
    };

    if let Some(win) = app.get_webview_window("start-drawer") {
        #[cfg(windows)]
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = raw_hwnd.0 as usize;
            {
                let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.drawer_hwnd = hwnd;
                g.drawer_open = true;
            }
            crate::platform::windows::taskbar_host::position_and_show_start_drawer(
                hwnd,
                START_DRAWER_WIDTH,
                START_DRAWER_HEIGHT,
                island_active,
                backdrop_abgr,
            );
        }
        #[cfg(not(windows))]
        {
            let _ = (island_active, backdrop_abgr);
            mgr.inner.lock().unwrap_or_else(|e| e.into_inner()).drawer_open = true;
            let _ = win.show();
            let _ = win.set_focus();
        }
        if let Some(store) = app.try_state::<Store>() {
            let s = store
                .current
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            let st = build_state(app, &s);
            let _ = app.emit("taskbar:updated", &st);
        }
        return Ok(true);
    }

    let spawn_gen = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.drawer_spawning {
            return Ok(true);
        }
        g.drawer_spawning = true;
        g.drawer_gen
    };

    let app_clone = app.clone();
    let _ = thread::Builder::new()
        .name("start-drawer-spawn".into())
        .spawn(move || {
            let res = tauri::WebviewWindowBuilder::new(
                &app_clone,
                "start-drawer",
                tauri::WebviewUrl::App("start-drawer.html".into()),
            )
            .title("Start Up Start Menu")
            .decorations(false)
            .transparent(true)
            .skip_taskbar(true)
            .always_on_top(true)
            .resizable(false)
            .shadow(false)
            .visible(false)
            .inner_size(
                f64::from(START_DRAWER_WIDTH),
                f64::from(START_DRAWER_HEIGHT),
            )
            .build();

            let mgr = app_clone.state::<TaskbarManager>();
            let current_settings = app_clone.try_state::<Store>().map(|store| {
                store
                    .current
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            });
            let still_allowed = current_settings
                .as_ref()
                .is_none_or(|s| s.start_drawer_enabled || s.taskbar_enabled);

            match res {
                Ok(win) => {
                    let stale = {
                        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.drawer_spawning = false;
                        g.drawer_gen != spawn_gen || !still_allowed
                    };
                    if stale {
                        let _ = win.destroy();
                        return;
                    }

                    #[cfg(windows)]
                    if let Ok(raw_hwnd) = win.hwnd() {
                        let hwnd = raw_hwnd.0 as usize;
                        {
                            let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                            g.drawer_hwnd = hwnd;
                            g.drawer_open = true;
                        }
                        crate::platform::windows::taskbar_host::position_and_show_start_drawer(
                            hwnd,
                            START_DRAWER_WIDTH,
                            START_DRAWER_HEIGHT,
                            island_active,
                            backdrop_abgr,
                        );
                    }
                    #[cfg(not(windows))]
                    {
                        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.drawer_open = true;
                        let _ = win.show();
                        let _ = win.set_focus();
                    }

                    let app_blur = app_clone.clone();
                    win.on_window_event(move |event| {
                        if let tauri::WindowEvent::Focused(false) = event {
                            hide_start_drawer_internal(&app_blur, true);
                        }
                    });

                    if let Some(s) = current_settings {
                        let st = build_state(&app_clone, &s);
                        let _ = app_clone.emit("taskbar:updated", &st);
                    }
                }
                Err(e) => {
                    eprintln!("[taskbar] spawn start-drawer failed: {e}");
                    mgr.inner
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .drawer_spawning = false;
                }
            }
        });

    Ok(true)
}

fn drawer_island_or_settings(win: &WebviewWindow) -> Result<(), String> {
    if matches!(win.label(), "start-drawer" | "taskbar-island" | "settings") {
        Ok(())
    } else {
        Err("Start Menu, Island Taskbar, or Settings window required.".into())
    }
}

fn shell_drawer_or_settings(win: &WebviewWindow) -> Result<(), String> {
    if matches!(
        win.label(),
        "notch" | "dock" | "settings" | "start-drawer" | "taskbar-island"
    ) {
        Ok(())
    } else {
        Err("Local shell or Settings window required.".into())
    }
}

/// Returns the full discovered Start Menu shortcut catalog WITHOUT resolving icons yet
/// so `start_drawer_apps` can filter the full catalog first and lazily extract icons only
/// for the returned page slice.
fn cached_apps(mgr: &TaskbarManager) -> Vec<StartAppEntry> {
    {
        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((ts, ref list)) = g.cached_apps {
            if ts.elapsed().as_secs() < APP_CACHE_TTL_SECS {
                return list.clone();
            }
        }
    }
    #[cfg(windows)]
    let fresh: Vec<StartAppEntry> =
        crate::platform::windows::taskbar_host::discover_start_menu_apps()
            .into_iter()
            .filter(|a| is_safe_app_target(&a.target))
            .map(|a| StartAppEntry {
                name: a.name,
                target: a.target,
                category: a.category,
                icon_data_url: None,
            })
            .collect();
    #[cfg(not(windows))]
    let fresh: Vec<StartAppEntry> = Vec::new();

    {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.cached_apps = Some((Instant::now(), fresh.clone()));
    }
    fresh
}

#[tauri::command]
pub fn taskbar_state(app: AppHandle, window: WebviewWindow) -> Result<TaskbarState, String> {
    shell_drawer_or_settings(&window)?;
    let s = app
        .state::<Store>()
        .current
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .clone();
    Ok(build_state(&app, &s))
}

#[tauri::command]
pub fn taskbar_running_apps(window: WebviewWindow) -> Result<Vec<TaskbarRunningApp>, String> {
    drawer_island_or_settings(&window)?;
    Ok(read_running_apps_platform())
}

#[tauri::command]
pub fn taskbar_system_status(window: WebviewWindow) -> Result<SystemStatus, String> {
    drawer_island_or_settings(&window)?;
    Ok(read_system_status_platform())
}

#[tauri::command]
pub fn taskbar_focus_window(window: WebviewWindow, hwnd: usize) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    #[cfg(windows)]
    {
        crate::platform::windows::taskbar_host::focus_or_toggle_window(hwnd)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        Ok(())
    }
}

#[tauri::command]
pub fn taskbar_close_window(window: WebviewWindow, hwnd: usize) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    #[cfg(windows)]
    {
        crate::platform::windows::taskbar_host::close_window(hwnd)
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        Ok(())
    }
}

#[tauri::command]
pub fn taskbar_open_explorer(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    hide_start_drawer(&app);
    #[cfg(windows)]
    {
        crate::platform::windows::taskbar_host::open_file_explorer()
    }
    #[cfg(not(windows))]
    {
        Ok(())
    }
}

#[tauri::command]
pub fn taskbar_open_notifications(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    let _ = app.emit("notch:open-notifications", ());
    Ok(())
}

#[tauri::command]
pub fn taskbar_set_alignment(
    app: AppHandle,
    window: WebviewWindow,
    alignment: String,
) -> Result<String, String> {
    settings_only(&window)?;
    #[cfg(windows)]
    let updated = crate::platform::windows::taskbar_host::set_taskbar_alignment(&alignment)?;
    #[cfg(not(windows))]
    let updated = match alignment.trim().to_ascii_lowercase().as_str() {
        "left" => "left".to_string(),
        "center" => "center".to_string(),
        _ => return Err("Taskbar alignment must be 'center' or 'left'.".into()),
    };
    let s = app
        .state::<Store>()
        .current
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .clone();
    let st = build_state(&app, &s);
    let _ = app.emit("taskbar:updated", &st);
    Ok(updated)
}

#[tauri::command]
pub fn taskbar_revert_now(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    #[cfg(windows)]
    crate::platform::windows::taskbar_host::restore_native_taskbar();
    preferences::change(
        &app,
        |s| {
            let mut n = s.clone();
            n.taskbar_enabled = false;
            n.taskbar_hide_native = false;
            n.taskbar_style = "normal".into();
            Ok(n)
        },
        None,
    )
}

#[tauri::command]
pub fn start_drawer_toggle(
    app: AppHandle,
    window: WebviewWindow,
    open: Option<bool>,
) -> Result<bool, String> {
    shell_drawer_or_settings(&window)?;
    match open {
        Some(false) => {
            hide_start_drawer(&app);
            Ok(false)
        }
        Some(true) => {
            let is_open = app
                .state::<TaskbarManager>()
                .inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .drawer_open;
            if is_open {
                Ok(true)
            } else {
                toggle_start_drawer(&app)
            }
        }
        None => toggle_start_drawer(&app),
    }
}

#[tauri::command]
pub fn start_drawer_apps(
    app: AppHandle,
    window: WebviewWindow,
    query: Option<String>,
) -> Result<Vec<StartAppEntry>, String> {
    drawer_island_or_settings(&window)?;
    let mgr = app.state::<TaskbarManager>();
    let all = cached_apps(&mgr);
    let mut page = filter_start_apps(&all, query.as_deref().unwrap_or(""), 120);
    #[cfg(windows)]
    for entry in &mut page {
        if entry.icon_data_url.is_none() {
            entry.icon_data_url =
                crate::platform::windows::taskbar_host::extract_icon_data_url(&entry.target);
        }
    }
    Ok(page)
}

#[tauri::command]
pub fn start_drawer_launch(
    app: AppHandle,
    window: WebviewWindow,
    target: String,
) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    let clean = target.trim();
    if !is_safe_app_target(clean) {
        return Err("Blocked unsafe application target path.".into());
    }
    #[cfg(windows)]
    crate::platform::windows::taskbar_host::launch_local_target(Path::new(clean))?;
    #[cfg(not(windows))]
    let _ = Path::new(clean);
    hide_start_drawer(&app);
    Ok(())
}

#[tauri::command]
pub fn start_drawer_power(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    let norm = action.trim().to_ascii_lowercase();
    if !matches!(norm.as_str(), "lock" | "sleep") {
        return Err("Power action must be 'lock' or 'sleep'.".into());
    }
    hide_start_drawer(&app);
    #[cfg(windows)]
    crate::platform::windows::taskbar_host::execute_power_action(&norm)?;
    Ok(())
}

#[tauri::command]
pub fn start_drawer_open_settings(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    hide_start_drawer(&app);
    preferences::open(&app)
}

#[tauri::command]
pub fn start_drawer_pin_toggle(
    app: AppHandle,
    window: WebviewWindow,
    name: String,
    target: String,
) -> Result<Settings, String> {
    drawer_island_or_settings(&window)?;
    let clean_target = target.trim().to_string();
    if !is_safe_app_target(&clean_target) {
        return Err("Cannot pin an unsafe application path.".into());
    }
    let clean_name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect();
    if clean_name.is_empty() {
        return Err("Application name is empty.".into());
    }
    preferences::change(
        &app,
        move |s| {
            let mut n = s.clone();
            let key = clean_target.to_ascii_lowercase();
            if let Some(pos) = n
                .start_drawer_pinned
                .iter()
                .position(|p| p.target.to_ascii_lowercase() == key)
            {
                n.start_drawer_pinned.remove(pos);
            } else {
                n.start_drawer_pinned.push(PinnedApp {
                    name: clean_name,
                    target: clean_target,
                });
                n.start_drawer_pinned = sanitize_pinned_apps(n.start_drawer_pinned);
            }
            Ok(n)
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{
        taskbar_fields::{is_valid_hex_tint, MAX_START_DRAWER_PINNED},
        SkinSlots,
    };
    use serde_json::json;

    #[test]
    fn taskbar_settings_defaults_clamping_hex_and_lenient_deserialization() {
        let def = Settings::default();
        assert!(!def.taskbar_enabled);
        assert_eq!(def.taskbar_shape, "island");
        assert!(def.taskbar_hide_native);
        assert!(def.taskbar_wave_effect);
        assert!(def.taskbar_show_media);
        assert_eq!(def.taskbar_style, "acrylic");
        assert!((def.taskbar_opacity - 0.55).abs() < 1e-5);
        assert_eq!(def.taskbar_tint_hex, "#0d1016");
        assert!(def.taskbar_use_skin_tint);
        assert!(def.taskbar_dynamic_maximized);
        assert_eq!(def.taskbar_maximized_style, "opaque");
        assert!(!def.start_drawer_enabled);
        assert!(def.start_drawer_pinned.is_empty());

        // Shape validation
        assert_eq!(normalize_taskbar_shape("island"), "island");
        assert_eq!(normalize_taskbar_shape("COMPACT"), "compact");
        assert_eq!(normalize_taskbar_shape("docked"), "docked");
        assert_eq!(normalize_taskbar_shape("floating-invalid"), "island");

        // Opacity clamping 0.0..=1.0
        let hi = def.patch(json!({ "taskbar_opacity": 2.4 })).unwrap();
        assert!((hi.taskbar_opacity - 1.0).abs() < 1e-6);
        let lo = def.patch(json!({ "taskbar_opacity": -0.5 })).unwrap();
        assert!((lo.taskbar_opacity - 0.0).abs() < 1e-6);

        // Hex tint validation
        assert!(is_valid_hex_tint("#0d1016"));
        assert!(is_valid_hex_tint("#FF3B4E"));
        assert!(!is_valid_hex_tint("#fff"));
        assert!(!is_valid_hex_tint("red; background:url(x)"));
        assert_eq!(normalize_hex_tint("#FF3B4E"), "#ff3b4e");
        assert_eq!(normalize_hex_tint("invalid"), "#0d1016");

        // Lenient deserialization on invalid JSON types
        let bad = serde_json::from_value::<Settings>(json!({
            "taskbar_enabled": "yes",
            "taskbar_shape": "triangle",
            "taskbar_hide_native": "nope",
            "taskbar_wave_effect": 42,
            "taskbar_show_media": "maybe",
            "taskbar_style": "rainbow",
            "taskbar_opacity": "nan",
            "taskbar_tint_hex": "not-hex",
            "taskbar_use_skin_tint": 99,
            "taskbar_dynamic_maximized": "nope",
            "taskbar_maximized_style": "clear",
            "start_drawer_enabled": 1,
            "start_drawer_pinned": "broken"
        }))
        .unwrap()
        .normalize();
        assert!(!bad.taskbar_enabled);
        assert_eq!(bad.taskbar_shape, "island");
        assert!(bad.taskbar_hide_native);
        assert!(bad.taskbar_wave_effect);
        assert!(bad.taskbar_show_media);
        assert_eq!(bad.taskbar_style, "acrylic");
        assert!((bad.taskbar_opacity - 0.55).abs() < 1e-5);
        assert_eq!(bad.taskbar_tint_hex, "#0d1016");
        assert!(bad.taskbar_use_skin_tint);
        assert!(bad.taskbar_dynamic_maximized);
        assert_eq!(bad.taskbar_maximized_style, "opaque");
        assert!(!bad.start_drawer_enabled);
        assert!(bad.start_drawer_pinned.is_empty());
    }

    #[test]
    fn merge_pinned_and_running_dedups_and_preserves_active_state() {
        let pinned = vec![
            PinnedAppWithIcon {
                name: "Visual Studio Code".into(),
                target: r"C:\Apps\VSCode\Code.exe".into(),
                icon_data_url: Some("data:image/png;base64,PIN1".into()),
            },
            PinnedAppWithIcon {
                name: "Spotify".into(),
                target: r"C:\ProgramData\Start\Spotify.lnk".into(),
                icon_data_url: Some("data:image/png;base64,PIN2".into()),
            },
        ];
        let running = vec![
            TaskbarRunningApp {
                hwnd: 101,
                pid: 4001,
                title: "taskbar.rs - Visual Studio Code".into(),
                exe_path: r"C:\Apps\VSCode\Code.exe".into(),
                app_name: "Visual Studio Code".into(),
                is_active: true,
                is_minimized: false,
                icon_data_url: Some("data:image/png;base64,RUN1".into()),
            },
            TaskbarRunningApp {
                hwnd: 202,
                pid: 4002,
                title: "Windows PowerShell".into(),
                exe_path: r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe".into(),
                app_name: "PowerShell".into(),
                is_active: false,
                is_minimized: true,
                icon_data_url: None,
            },
        ];

        let merged = merge_pinned_and_running(&pinned, &running);
        assert_eq!(merged.len(), 3);

        // First: pinned + running VS Code merged without duplication
        assert_eq!(merged[0].name, "Visual Studio Code");
        assert!(merged[0].pinned);
        assert!(merged[0].running);
        assert!(merged[0].is_active);
        assert_eq!(merged[0].hwnd, Some(101));
        assert_eq!(
            merged[0].icon_data_url.as_deref(),
            Some("data:image/png;base64,RUN1")
        );

        // Second: pinned but not running Spotify
        assert_eq!(merged[1].name, "Spotify");
        assert!(merged[1].pinned);
        assert!(!merged[1].running);
        assert_eq!(merged[1].hwnd, None);

        // Third: unpinned running PowerShell appended
        assert_eq!(merged[2].name, "PowerShell");
        assert!(!merged[2].pinned);
        assert!(merged[2].running);
        assert!(merged[2].is_minimized);
        assert_eq!(merged[2].hwnd, Some(202));
    }

    #[test]
    fn pack_accent_abgr_and_dynamic_maximized_resolution() {
        assert_eq!(pack_accent_abgr("#ff3b4e", 1.0), 0xFF4E_3BFF);
        assert_eq!(pack_accent_abgr("#0d1016", 0.0), 0x0016_100D);
        assert_eq!(pack_accent_abgr("#112233", 0.5), 0x8033_2211);
        assert_eq!(pack_accent_abgr("bad", 1.0), 0xFF16_100D);

        assert_eq!(
            resolve_effective_style("clear", true, "opaque", false),
            "clear"
        );
        assert_eq!(
            resolve_effective_style("clear", true, "opaque", true),
            "opaque"
        );
        assert_eq!(
            resolve_effective_style("acrylic", false, "opaque", true),
            "acrylic"
        );
        assert_eq!(
            resolve_effective_style("normal", true, "opaque", true),
            "normal"
        );
    }

    #[test]
    fn start_menu_app_search_and_target_safety() {
        assert!(is_safe_app_target(
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Chrome.lnk"
        ));
        assert!(is_safe_app_target(r"D:\Apps\VSCode\Code.exe"));

        for bad in [
            "",
            r"\\server\share\evil.exe",
            r"C:\Windows\..\System32\cmd.exe",
            r"C:\Apps\run.bat",
            r"C:\Apps\script.ps1",
            "https://evil.example/app.exe",
            r"C:\Apps\app.exe & calc.exe",
            r"C:\Apps\app.exe; whoami",
            r"C:\Apps\app.exe | dir",
            "cmd.exe",
        ] {
            assert!(
                !is_safe_app_target(bad),
                "expected unsafe target rejected: {bad}"
            );
        }

        let mut many = Vec::new();
        many.push(PinnedApp {
            name: "Evil".into(),
            target: r"\\evil\share\bad.exe".into(),
        });
        for i in 0..24 {
            many.push(PinnedApp {
                name: format!("App {i}"),
                target: format!(r"C:\ProgramData\Start\App{i}.lnk"),
            });
        }
        let cleaned = sanitize_pinned_apps(many);
        assert_eq!(cleaned.len(), MAX_START_DRAWER_PINNED);
        assert!(cleaned.iter().all(|a| a.name != "Evil"));

        let catalog = vec![
            StartAppEntry {
                name: "Visual Studio Code".into(),
                target: r"C:\ProgramData\Start\VSCode.lnk".into(),
                category: "Dev".into(),
                icon_data_url: None,
            },
            StartAppEntry {
                name: "Codecs Tool".into(),
                target: r"C:\ProgramData\Start\Codecs.lnk".into(),
                category: "Media".into(),
                icon_data_url: None,
            },
            StartAppEntry {
                name: "Unsafe".into(),
                target: r"C:\Bad\..\evil.exe".into(),
                category: "Dev".into(),
                icon_data_url: None,
            },
        ];
        let hits = filter_start_apps(&catalog, "code", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].name, "Codecs Tool");
        assert_eq!(hits[1].name, "Visual Studio Code");

        // Full catalog search finds apps past index 120 before slicing
        let mut large_catalog = Vec::with_capacity(260);
        for i in 0..250 {
            large_catalog.push(StartAppEntry {
                name: format!("Alpha App {i:03}"),
                target: format!(r"C:\ProgramData\Start\Alpha{i}.lnk"),
                category: "Apps".into(),
                icon_data_url: None,
            });
        }
        large_catalog.push(StartAppEntry {
            name: "Zebra Studio".into(),
            target: r"C:\ProgramData\Start\ZebraStudio.lnk".into(),
            category: "Design".into(),
            icon_data_url: None,
        });
        let z_hits = filter_start_apps(&large_catalog, "zebra", 120);
        assert_eq!(z_hits.len(), 1);
        assert_eq!(z_hits[0].name, "Zebra Studio");
    }

    #[test]
    fn taskbar_manager_stop_does_not_deadlock_when_watcher_locks_inner() {
        let mgr = Arc::new(TaskbarManager::default());
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = stop.clone();
        let mgr_clone = mgr.clone();

        let handle = thread::spawn(move || {
            while !stop_clone.load(Ordering::Acquire) {
                {
                    let mut g = mgr_clone.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.any_maximized = !g.any_maximized;
                }
                thread::sleep(Duration::from_millis(5));
            }
            // Also acquire inner once during shutdown to prove stop_threads_and_restore
            // released the mutex before joining.
            let mut g = mgr_clone.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.any_maximized = false;
        });

        {
            let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.watcher_stop = Some(stop);
            g.watcher_thread = Some(handle);
        }

        thread::sleep(Duration::from_millis(20));
        mgr.stop_threads_and_restore();

        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        assert!(g.watcher_thread.is_none());
        assert!(!g.any_maximized);
    }

    #[test]
    fn startskin_taskbar_slot_validation_and_six_surface_mix_and_match() {
        let tmp = tempfile::tempdir().unwrap();
        let store = SkinStore::new(tmp.path());

        for id in ["default", "apex-gt", "solar-ki", "chrono-core"] {
            let (m, _, _) = store.find(id).unwrap();
            assert!(m.surfaces.contains(&"taskbar".to_string()));
            assert!(m.taskbar.is_some());
        }

        let mut slots = SkinSlots::default();
        slots.set("notch", "solar-ki".into());
        slots.set("dock", "chrono-core".into());
        slots.set("settings", "apex-gt".into());
        slots.set("wallpaper", "solar-ki".into());
        slots.set("widgets", "chrono-core".into());
        slots.set("taskbar", "apex-gt".into());

        assert_eq!(store.resolve_surface("notch", &slots).skin_id, "solar-ki");
        assert_eq!(store.resolve_surface("dock", &slots).skin_id, "chrono-core");
        assert_eq!(store.resolve_surface("settings", &slots).skin_id, "apex-gt");
        assert_eq!(
            store.resolve_surface("wallpaper", &slots).skin_id,
            "solar-ki"
        );
        assert_eq!(
            store.resolve_surface("widgets", &slots).skin_id,
            "chrono-core"
        );
        let tb = store.resolve_surface("taskbar", &slots);
        assert_eq!(tb.skin_id, "apex-gt");
        assert_eq!(tb.taskbar_tint_hex.as_deref(), Some("#1c0c12"));
        assert_eq!(tb.taskbar_rim_accent.as_deref(), Some("#ff3b4e"));
    }
}
