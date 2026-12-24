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
            normalize_maximized_style, normalize_taskbar_icon_style, normalize_taskbar_mode,
            normalize_taskbar_notification_action, normalize_taskbar_shape,
            normalize_taskbar_style, sanitize_pinned_apps, PinnedApp,
        },
        Reduce, Settings, Store,
    },
    skins::{manifest::SkinTokens, SkinStore},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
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
const RECOVERY_MARKER_FILE: &str = "taskbar_recovery.json";

/// Tiny crash-recovery marker written ONLY while we actively hide `Shell_TrayWnd` or reclaim
/// `SPI_SETWORKAREA`, and deleted immediately on clean restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarRecoveryMarker {
    pub native_taskbar_hidden: bool,
    #[serde(default)]
    pub saved_appbar_state: Option<u32>,
    #[serde(default)]
    pub display: Option<String>,
    pub saved_work_area: Option<[i32; 4]>,
}

pub fn recovery_marker_path(config_dir: &Path) -> PathBuf {
    config_dir.join(RECOVERY_MARKER_FILE)
}

pub fn write_recovery_marker(path: &Path, marker: &TaskbarRecoveryMarker) -> bool {
    if !marker.native_taskbar_hidden
        && marker.saved_work_area.is_none()
        && marker.saved_appbar_state.is_none()
    {
        clear_recovery_marker(path);
        return true;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if read_recovery_marker(path).as_ref() == Some(marker) {
        return true;
    }
    let Ok(json) = serde_json::to_vec(marker) else {
        return false;
    };
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)
        .and_then(|_| fs::rename(tmp, path))
        .is_ok()
}

pub fn read_recovery_marker(path: &Path) -> Option<TaskbarRecoveryMarker> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn clear_recovery_marker(path: &Path) {
    let _ = fs::remove_file(path);
}

fn app_recovery_path(app: &AppHandle) -> Option<PathBuf> {
    app.path()
        .app_config_dir()
        .ok()
        .map(|d| recovery_marker_path(&d))
}

// Serialize every Explorer mutation. A stale watcher or pending WebView build
// may finish after Quit or Restore starts, but cannot hide Explorer again.
#[cfg(windows)]
use crate::platform::windows::taskbar_host as host;

#[cfg(windows)]
static SHELL_ENABLED: Mutex<bool> = Mutex::new(false);
static EXITING: AtomicBool = AtomicBool::new(false);

pub fn begin_shutdown() {
    EXITING.store(true, Ordering::Release);
}

pub fn recover_from_unclean_exit(app: &AppHandle) {
    if app_recovery_path(app).is_some_and(|p| p.exists()) {
        restore_native_taskbar_and_workarea_sync(app);
    }
}

pub fn restore_native_taskbar_and_workarea_sync(app: &AppHandle) {
    #[cfg(windows)]
    {
        let mut enabled = SHELL_ENABLED.lock().unwrap_or_else(|e| e.into_inner());
        *enabled = false;
        let path = app_recovery_path(app);
        if let Some(marker) = path.as_deref().and_then(read_recovery_marker) {
            if let Some(state) = marker.saved_appbar_state {
                host::seed_appbar(state);
            }
            if let Some(rect) = marker
                .saved_work_area
                .filter(|_| marker.display.is_some() && marker.display == host::display_key())
            {
                host::seed_saved_work_area(rect);
            }
        }
        let restored = (0..3).any(|attempt| {
            if attempt > 0 {
                thread::sleep(Duration::from_millis(50));
            }
            host::restore_native_taskbar()
        });
        if restored {
            if let Some(path) = path {
                clear_recovery_marker(&path);
            }
        } else {
            eprintln!("[taskbar] Explorer restore pending, retaining recovery marker");
        }
    }
}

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
pub struct WindowEntry {
    pub pid: u32,
    pub hwnd: usize,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskbarRunningApp {
    pub windows: Vec<WindowEntry>,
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
    pub windows: Vec<WindowEntry>,
    pub window_count: usize,
    pub id: String,
    pub name: String,
    pub title: String,
    pub target: String,
    pub pinned: bool,
    pub running: bool,
    pub is_active: bool,
    pub is_minimized: bool,
    pub hwnd: Option<usize>,
    pub pid: Option<u32>,
    pub icon_data_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemStatus {
    pub wifi_connected: Option<bool>,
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

type ShortcutTargets = std::collections::HashMap<String, String>;

/// Pure helper that merges pinned apps with live running windows without duplicates,
/// preserving pinned order first and appending unpinned running windows afterward.
#[cfg_attr(not(test), allow(dead_code))]
pub fn merge_pinned_and_running(
    pinned: &[PinnedAppWithIcon],
    running: &[TaskbarRunningApp],
    shortcuts: &ShortcutTargets,
) -> Vec<MergedTaskbarItem> {
    let mut out = Vec::with_capacity(pinned.len() + running.len());
    let mut matched_running: HashSet<usize> = HashSet::new();

    for pin in pinned {
        let pin_target_l = shortcuts
            .get(&pin.target)
            .unwrap_or(&pin.target)
            .trim()
            .to_ascii_lowercase();
        let pin_key = app_identity_key(&pin.name, &pin.target);
        let pin_name_l = normalized_app_name(&pin.name);

        let match_idx = running.iter().enumerate().find_map(|(idx, r)| {
            if matched_running.contains(&idx) {
                return None;
            }
            let r_exe_l = r.exe_path.trim().to_ascii_lowercase();
            let r_key = app_identity_key(&r.app_name, &r.exe_path);
            let r_name_l = normalized_app_name(&r.app_name);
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
                windows: r.windows.clone(),
                window_count: r.windows.len().max(1),
                is_active: r.is_active,
                is_minimized: r.is_minimized,
                hwnd: Some(r.hwnd),
                pid: Some(r.pid),
                icon_data_url: r
                    .icon_data_url
                    .clone()
                    .or_else(|| pin.icon_data_url.clone()),
            });
        } else {
            out.push(MergedTaskbarItem {
                id: format!("pin:{}", pin_target_l),
                name: pin.name.clone(),
                title: pin.name.clone(),
                target: pin.target.clone(),
                pinned: true,
                running: false,
                windows: vec![],
                window_count: 0,
                is_active: false,
                is_minimized: false,
                hwnd: None,
                pid: None,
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
            windows: r.windows.clone(),
            window_count: r.windows.len().max(1),
            is_active: r.is_active,
            is_minimized: r.is_minimized,
            hwnd: Some(r.hwnd),
            pid: Some(r.pid),
            icon_data_url: r.icon_data_url.clone(),
        });
    }

    out
}

/// Pure safe filter for Start Menu app search results.
pub fn filter_start_apps(apps: &[StartAppEntry], query: &str, limit: usize) -> Vec<StartAppEntry> {
    let mut q = query.trim().to_lowercase();
    if matches!(q.as_str(), "vs code" | "vscode") {
        q = "visual studio code".into();
    }
    let max = limit.min(200);
    let mut scored: Vec<(u8, &StartAppEntry)> = apps
        .iter()
        .filter(|app| is_safe_app_target(&app.target))
        .filter_map(|app| {
            if q.is_empty() {
                return Some((2, app));
            }
            let name_l = app.name.to_lowercase();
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
    scored
        .into_iter()
        .take(max)
        .map(|(_, a)| a.clone())
        .collect()
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskbarState {
    pub enabled: bool,
    pub mode: String,
    pub auto_slim: bool,
    pub slim_indicator_visible: bool,
    pub notification_action: String,
    pub reclaim_work_area: bool,
    pub icon_style: String,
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
    pub start_menu_win_key: bool,
    pub start_menu_alt_space: bool,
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
    island_slim: bool,
    island_popover_open: bool,
    surfaces: Vec<[f64; 5]>,
    drawer_open: bool,
    drawer_spawning: bool,
    drawer_gen: u64,
    drawer_hide_gen: u64,
    drawer_hwnd: usize,
    last_blur_hide_at: Option<Instant>,
    drawer_shown_at: Option<Instant>,
    previous_foreground: Option<(usize, u32)>,
    watcher_stop: Option<Arc<AtomicBool>>,
    watcher_thread: Option<JoinHandle<()>>,
    hotkey_tid: u32,
    hotkey_thread: Option<JoinHandle<()>>,
    hotkey_registered: bool,
    hotkey_win_key: bool,
    hotkey_alt_space: bool,
    hotkey_error: Option<String>,
    native_pins: Option<(Instant, Vec<PinnedApp>, ShortcutTargets)>,
    cached_apps: Option<(Instant, Vec<StartAppEntry>)>,
    pins_seeded: bool,
}

impl Inner {
    fn visible_drawer(&self) -> bool {
        #[cfg(windows)]
        {
            host::drawer_visible(self.drawer_hwnd)
        }
        #[cfg(not(windows))]
        {
            self.drawer_open
        }
    }

    fn take_watcher(&mut self) -> (Option<Arc<AtomicBool>>, Option<JoinHandle<()>>) {
        (self.watcher_stop.take(), self.watcher_thread.take())
    }

    fn take_hotkey(&mut self) -> (u32, Option<JoinHandle<()>>) {
        self.hotkey_registered = false;
        self.hotkey_win_key = false;
        self.hotkey_alt_space = false;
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
        if crate::platform::windows::taskbar_host::is_native_taskbar_hidden()
            || crate::platform::windows::taskbar_host::is_work_area_reclaimed()
        {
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

fn enrich_pinned_with_icons(app: &AppHandle, pinned: &[PinnedApp]) -> Vec<PinnedAppWithIcon> {
    pinned
        .iter()
        .filter(|p| verified_target(app, &p.target))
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

fn effective_shape(s: &Settings) -> String {
    if normalize_taskbar_mode(&s.taskbar_mode) == "docked" {
        "docked".into()
    } else {
        let raw = normalize_taskbar_shape(&s.taskbar_shape);
        if raw == "compact" {
            "compact".into()
        } else {
            "island".into()
        }
    }
}

fn discover_initial_windows_pins(mgr: &TaskbarManager) -> Vec<PinnedApp> {
    #[cfg(windows)]
    {
        let mut pins: Vec<PinnedApp> =
            crate::platform::windows::taskbar_host::discover_windows_taskbar_pins()
                .into_iter()
                .filter(|a| is_safe_app_target(&a.target))
                .map(|a| PinnedApp {
                    name: a.name,
                    target: a.target,
                })
                .collect();
        if pins.len() < 12 {
            for app in cached_apps(mgr) {
                if pins.len() >= 12 {
                    break;
                }
                if matches!(
                    app.name.to_lowercase().as_str(),
                    "microsoft edge"
                        | "file explorer"
                        | "microsoft store"
                        | "terminal"
                        | "windows terminal"
                        | "settings"
                        | "calculator"
                        | "whatsapp"
                        | "visual studio code"
                        | "steam"
                        | "google chrome"
                ) && !pins.iter().any(|p| p.name.eq_ignore_ascii_case(&app.name))
                    && is_safe_app_target(&app.target)
                {
                    pins.push(PinnedApp {
                        name: app.name,
                        target: app.target,
                    });
                }
            }
        }
        sanitize_pinned_apps(pins)
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

fn ensure_pinned_seeded(app: &AppHandle, s: &Settings) -> Vec<PinnedApp> {
    if !s.start_drawer_pinned.is_empty() {
        return s.start_drawer_pinned.clone();
    }
    let mgr = app.state::<TaskbarManager>();
    let should_seed = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.pins_seeded {
            false
        } else {
            g.pins_seeded = true;
            true
        }
    };
    if !should_seed {
        return app
            .state::<Store>()
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .start_drawer_pinned
            .clone();
    }
    let seeded = discover_initial_windows_pins(&mgr);
    if seeded.is_empty() {
        return seeded;
    }
    if let Some(store) = app.try_state::<Store>() {
        let mut cur = store.current.lock().unwrap_or_else(|e| e.into_inner());
        if cur.start_drawer_pinned.is_empty() {
            cur.start_drawer_pinned = seeded.clone();
            let _ = crate::settings::persist(&store.path, cur.clone());
        }
    }
    seeded
}

pub fn build_state(app: &AppHandle, s: &Settings) -> TaskbarState {
    let mgr = app.state::<TaskbarManager>();
    let (any_maximized, drawer_open) = {
        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.any_maximized, g.visible_drawer())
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
    let mode = normalize_taskbar_mode(&s.taskbar_mode);
    let shape = effective_shape(s);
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

    let pinned_source = if s.taskbar_enabled || s.start_drawer_enabled {
        ensure_pinned_seeded(app, s)
    } else {
        s.start_drawer_pinned.clone()
    };

    let (user_name, pc_name) = current_user_and_pc();
    TaskbarState {
        enabled: s.taskbar_enabled,
        mode,
        auto_slim: s.taskbar_auto_slim,
        slim_indicator_visible: s.taskbar_slim_indicator_visible,
        notification_action: normalize_taskbar_notification_action(&s.taskbar_notification_action),
        reclaim_work_area: s.taskbar_reclaim_work_area,
        icon_style: normalize_taskbar_icon_style(&s.taskbar_icon_style),
        shape,
        hide_native: s.taskbar_enabled,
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
        start_menu_win_key: s.start_menu_win_key,
        start_menu_alt_space: s.start_menu_alt_space,
        start_drawer_open: drawer_open,
        start_drawer_pinned: enrich_pinned_with_icons(app, &pinned_source),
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

/// Pure single-source-of-truth policy for native Windows taskbar visibility & work area.
/// Rule 1: Whenever `taskbar_enabled && island_shown`, `Shell_TrayWnd` MUST stay hidden in BOTH
/// `floating` AND `docked` modes regardless of `reclaim_work_area` (zero double taskbars).
/// Rule 2: `reclaim_work_area` only reclaims the bottom work area in `floating` mode; in `docked`
/// mode or when `reclaim_work_area == false`, the normal bottom work area is kept while
/// `Shell_TrayWnd` stays hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeTaskbarPolicy {
    pub hide_native_tray: bool,
    pub reclaim_work_area: bool,
}

pub fn evaluate_native_taskbar_policy(
    taskbar_enabled: bool,
    island_shown: bool,
    mode: &str,
    reclaim_work_area: bool,
) -> NativeTaskbarPolicy {
    if !taskbar_enabled || !island_shown {
        return NativeTaskbarPolicy {
            hide_native_tray: false,
            reclaim_work_area: false,
        };
    }
    let is_floating = normalize_taskbar_mode(mode) == "floating";
    NativeTaskbarPolicy {
        hide_native_tray: true,
        reclaim_work_area: is_floating && reclaim_work_area,
    }
}

#[cfg(windows)]
fn apply_work_area_policy(app: &AppHandle, s: &Settings, island_shown: bool) {
    let mut enabled = SHELL_ENABLED.lock().unwrap_or_else(|e| e.into_inner());
    if !*enabled || EXITING.load(Ordering::Acquire) {
        return;
    }
    let Some(path) = app_recovery_path(app) else {
        return;
    };
    let policy = evaluate_native_taskbar_policy(
        s.taskbar_enabled,
        island_shown,
        &s.taskbar_mode,
        s.taskbar_reclaim_work_area,
    );
    if !policy.hide_native_tray {
        *enabled = false;
        if host::restore_native_taskbar() {
            clear_recovery_marker(&path);
        }
        return;
    }

    // If work area was previously reclaimed (e.g. switched Floating+Reclaim -> Docked or
    // toggled Maximize Windows to Full Screen OFF), restore ONLY the work area + AppBar state
    // while keeping Shell_TrayWnd strictly hidden (zero double taskbar).
    if !policy.reclaim_work_area
        && (host::is_work_area_reclaimed() || host::saved_appbar().is_some())
        && !host::restore_work_area_only()
    {
        // Keep the recovery file intact until both Explorer and SPI have restored.
        return;
    }

    let persist = || {
        write_recovery_marker(
            &path,
            &TaskbarRecoveryMarker {
                native_taskbar_hidden: true,
                display: host::display_key(),
                saved_work_area: host::current_saved_work_area(),
                saved_appbar_state: host::saved_appbar(),
            },
        )
    };
    let ready = if policy.reclaim_work_area {
        host::reclaim_primary_work_area(persist).is_some()
    } else {
        persist()
    };
    if ready {
        host::set_native_taskbar_visible(false);
    } else {
        *enabled = false;
        host::restore_native_taskbar();
    }
}

static READY: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
pub fn island_lost(app: &AppHandle) {
    if let Some(manager) = app.try_state::<TaskbarManager>() {
        manager
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .island_hwnd = 0;
    }
    if READY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
        .is_some()
    {
        restore_native_taskbar_and_workarea_sync(app);
    }
}
#[tauri::command]
pub fn taskbar_island_ready(window: WebviewWindow, app: AppHandle) -> Result<(), String> {
    if window.label() != "taskbar-island" {
        return Err("Island required".into());
    }
    let first = READY
        .lock()
        .map_err(|_| "Island unavailable")?
        .replace(std::time::Instant::now())
        .is_none();
    if first {
        let s = crate::shelf::config(&app);
        if s.taskbar_enabled {
            ensure_taskbar_island(&app, &s);
        }
    }
    Ok(())
}

fn ensure_taskbar_island(app: &AppHandle, s: &Settings) {
    let mgr = app.state::<TaskbarManager>();
    let mode = normalize_taskbar_mode(&s.taskbar_mode);
    let shape = effective_shape(s);
    // Both modes reserve transparent popover space. Only the SVG is tinted.
    if let Some(win) = app.get_webview_window("taskbar-island") {
        #[cfg(windows)]
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = raw_hwnd.0 as usize;
            {
                let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.island_hwnd = hwnd;
                if mode == "docked" || !s.taskbar_auto_slim {
                    g.island_slim = false;
                }
            }
            let shown = crate::platform::windows::taskbar_host::position_and_show_taskbar_island(
                hwnd, &shape,
            );
            if READY.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                apply_work_area_policy(app, s, shown);
            }
        }
        #[cfg(not(windows))]
        {
            let _ = (mode, shape);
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
    let shape_owned = shape;
    let _ = thread::Builder::new()
        .name("taskbar-island-spawn".into())
        .spawn(move || {
            #[cfg(windows)]
            let logical_h = if shape_owned == "docked" {
                f64::from(crate::platform::windows::taskbar_host::DOCKED_WINDOW_HEIGHT)
            } else {
                f64::from(crate::platform::windows::taskbar_host::ISLAND_WINDOW_HEIGHT)
            };
            #[cfg(not(windows))]
            let logical_h = 160.0;

            #[allow(unused_mut)]
            let mut builder = tauri::WebviewWindowBuilder::new(
                &app_clone,
                "taskbar-island",
                tauri::WebviewUrl::App("taskbar-island.html".into()),
            )
            .title("")
            .decorations(false)
            .transparent(true)
            .skip_taskbar(true)
            .always_on_top(true)
            .resizable(false)
            .shadow(false)
            .visible(false)
            .inner_size(1040.0, logical_h);
            #[cfg(windows)]
            {
                builder = builder.additional_browser_args(crate::studio::WEBVIEW2_LOW_MEM_ARGS);
            }
            let res = builder.build();

            let mgr = app_clone.state::<TaskbarManager>();
            let current_settings = app_clone.try_state::<Store>().map(|store| {
                store
                    .current
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            });
            let still_enabled = current_settings.as_ref().is_some_and(|s| s.taskbar_enabled);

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
                    #[cfg(windows)]
                    {
                        let _ = crate::platform::windows::window::configure_overlay_window(&win);
                    }

                    if let Some(s) = current_settings {
                        ensure_taskbar_island(&app_clone, &s);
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
                    if crate::platform::windows::taskbar_host::is_native_taskbar_hidden()
                        || crate::platform::windows::taskbar_host::is_work_area_reclaimed()
                    {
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
    READY.lock().unwrap_or_else(|e| e.into_inner()).take();
    let mgr = app.state::<TaskbarManager>();
    let hwnd = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.island_gen = g.island_gen.wrapping_add(1);
        g.island_spawning = false;
        g.surfaces.clear();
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

fn group_windows(rows: impl Iterator<Item = TaskbarRunningApp>) -> Vec<TaskbarRunningApp> {
    let mut groups: Vec<TaskbarRunningApp> = Vec::new();
    for mut row in rows {
        let child = WindowEntry {
            pid: row.pid,
            hwnd: row.hwnd,
            title: row.title.clone(),
        };
        if let Some(group) = groups.iter_mut().find(|g| {
            !row.exe_path.is_empty()
                && g.exe_path.eq_ignore_ascii_case(&row.exe_path)
                && (!row
                    .exe_path
                    .to_ascii_lowercase()
                    .ends_with("applicationframehost.exe")
                    || g.app_name == row.app_name)
        }) {
            group.windows.push(child);
            group.is_minimized &= row.is_minimized;
            if row.is_active {
                group.is_active = true;
                group.hwnd = row.hwnd;
                group.pid = row.pid;
                group.title = row.title;
            }
        } else {
            row.windows.push(child);
            groups.push(row);
        }
    }
    groups
}

fn normalized_app_name(name: &str) -> String {
    let key = name.split_whitespace().collect::<String>().to_lowercase();
    match key.as_str() {
        "windowsterminal" => "terminal".into(),
        "windowspowershell" => "powershell".into(),
        "vscode" => "visualstudiocode".into(),
        "explorer" => "fileexplorer".into(),
        other if other.starts_with("visualstudio20") => "visualstudio".into(),
        _ => key,
    }
}

fn island_items(app: &AppHandle, s: &Settings) -> Vec<MergedTaskbarItem> {
    let mgr = app.state::<TaskbarManager>();
    let cached = mgr
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .native_pins
        .clone();
    let (mut pins, shortcuts) = match cached {
        Some((at, list, links)) if at.elapsed().as_secs() < APP_CACHE_TTL_SECS => (list, links),
        _ => {
            #[cfg(windows)]
            let native = host::discover_windows_taskbar_pins()
                .into_iter()
                .filter(|p| is_safe_app_target(&p.target))
                .map(|p| PinnedApp {
                    name: p.name,
                    target: p.target,
                })
                .collect::<Vec<_>>();
            #[cfg(not(windows))]
            let native = Vec::new();
            #[cfg(windows)]
            let links: ShortcutTargets = native
                .iter()
                .chain(&s.start_drawer_pinned)
                .filter_map(|p| {
                    host::shortcut_executable(&p.target).map(|exe| (p.target.clone(), exe))
                })
                .collect();
            #[cfg(not(windows))]
            let links = ShortcutTargets::new();
            mgr.inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .native_pins = Some((Instant::now(), native.clone(), links.clone()));
            (native, links)
        }
    };
    pins.extend(s.start_drawer_pinned.iter().cloned());
    let mut names = HashSet::new();
    let mut targets = HashSet::new();
    pins.retain(|p| {
        names.insert(normalized_app_name(&p.name))
            && targets.insert(shortcuts.get(&p.target).unwrap_or(&p.target).to_lowercase())
    });
    merge_pinned_and_running(
        &enrich_pinned_with_icons(app, &pins),
        &read_running_apps_platform(),
        &shortcuts,
    )
}

fn read_running_apps_platform() -> Vec<TaskbarRunningApp> {
    #[cfg(windows)]
    {
        group_windows(
            host::enumerate_running_apps()
                .into_iter()
                .map(|r| TaskbarRunningApp {
                    windows: Vec::new(),
                    hwnd: r.hwnd,
                    pid: r.pid,
                    title: r.title,
                    exe_path: r.exe_path,
                    app_name: r.app_name,
                    is_active: r.is_active,
                    is_minimized: r.is_minimized,
                    icon_data_url: r.icon_data_url,
                }),
        )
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
            wifi_connected: Some(st.wifi_connected),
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
            wifi_connected: None,
            volume_pct: None,
            muted: false,
            battery_pct: None,
            charging: false,
            time_label: String::new(),
            date_label: String::new(),
        }
    }
}

pub(crate) fn adaptive_taskbar_pointer_poll_ms(
    near_bottom_edge: bool,
    hovering_island: bool,
    menu_open: bool,
) -> u64 {
    if near_bottom_edge || hovering_island || menu_open {
        16
    } else {
        55
    }
}

// Sample independently of icon extraction, COM and audio polling. Only the HWND
// owner thread changes styles, and it rechecks the pointer before accepting hits.
#[cfg(windows)]
fn track_island_pointer(app: AppHandle, stop: Arc<AtomicBool>) {
    let pending = Arc::new(AtomicBool::new(false));
    let mut pressed = false;
    let mut next_sleep_ms = 55u64;
    while !stop.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(next_sleep_ms));
        let mgr = app.state::<TaskbarManager>();
        let (hwnd, slim, menu, hit) = {
            let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
            (
                g.island_hwnd,
                g.island_slim,
                g.surfaces.len() > 1,
                !g.island_slim
                    && g.island_hwnd != 0
                    && host::cursor_over_surfaces(g.island_hwnd, &g.surfaces),
            )
        };
        if hwnd == 0 {
            next_sleep_ms = 55;
            continue;
        }
        let near_bottom = host::is_cursor_near_bottom_edge(hwnd, 48);
        next_sleep_ms = adaptive_taskbar_pointer_poll_ms(near_bottom, hit, menu);
        let down = menu && host::pointer_pressed();
        if down && !pressed && !hit {
            let _ = app.emit_to("taskbar-island", "taskbar:dismiss", ());
        }
        pressed = down;
        if slim && host::is_cursor_in_slim_trigger(hwnd) {
            let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.island_slim && g.island_hwnd == hwnd {
                g.island_slim = false;
                drop(g);
                let _ = app.emit_to("taskbar-island", "taskbar:slim", false);
            }
        }
        if host::is_click_through(hwnd) == hit && !pending.swap(true, Ordering::AcqRel) {
            let done = pending.clone();
            let handle = app.clone();
            if app
                .run_on_main_thread(move || {
                    let mgr = handle.state::<TaskbarManager>();
                    let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if g.island_hwnd == hwnd {
                        let pass = g.island_slim || !host::cursor_over_surfaces(hwnd, &g.surfaces);
                        drop(g);
                        host::set_island_click_through(hwnd, pass);
                    }
                    done.store(false, Ordering::Release);
                })
                .is_err()
            {
                break;
            }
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

            let mut last_apps: Option<Vec<MergedTaskbarItem>> = None;
            let mut last_status: Option<SystemStatus> = None;
            let mut waiting_since=None;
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
                            let heartbeat = *READY.lock().unwrap_or_else(|e| e.into_inner());
                            let last = heartbeat.unwrap_or_else(|| *waiting_since.get_or_insert_with(Instant::now));
                            if last.elapsed() > Duration::from_secs(8) {
                                crate::record_error("island_timeout");
                                restore_native_taskbar_and_workarea_sync(&app_handle);
                                destroy_taskbar_island(&app_handle);
                                waiting_since = None;
                                continue;
                            }
                            if heartbeat.is_some() { waiting_since = None; }
                            let apps = island_items(&app_handle,&s);
                            if last_apps.as_ref() != Some(&apps) {
                                let _ = app_handle.emit_to("taskbar-island", "taskbar:apps", &apps);
                                last_apps = Some(apps);
                            }

                            #[cfg(windows)]
                            let status = {
                                let st =
                                    crate::platform::windows::taskbar_host::read_system_status_in_com();
                                SystemStatus {
                                    wifi_connected: Some(st.wifi_connected),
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
                            let tray_changed = {
                                let enabled = SHELL_ENABLED.lock().unwrap_or_else(|e| e.into_inner());
                                *enabled
                                    && !EXITING.load(Ordering::Acquire)
                                    && s.taskbar_enabled
                                    && app_recovery_path(&app_handle).is_some_and(|p| p.exists())
                                    && heartbeat.is_some()
                                    && host::reconcile_native_taskbar_visibility(true)
                            };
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
                // Steady-state refresh every 2.5 s (50 * 50 ms) to minimize idle CPU.
                for _ in 0..50 {
                    if stop_flag.load(Ordering::Acquire) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }) {
        Ok(handle) => {
            #[cfg(windows)]
            {
                let app = app.clone();
                let flag = stop.clone();
                thread::spawn(move || track_island_pointer(app, flag));
            }
            g.watcher_stop = Some(stop);
            g.watcher_thread = Some(handle);
        }
        Err(e) => {
            eprintln!("[taskbar] start island watcher failed: {e}");
        }
    }
}

fn ensure_start_hotkey(app: &AppHandle, enable_win_key: bool, enable_alt_space: bool) {
    let mgr = app.state::<TaskbarManager>();
    if !enable_win_key && !enable_alt_space {
        mgr.stop_hotkey_unlocked();
        return;
    }

    #[cfg(windows)]
    if enable_win_key {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.hotkey_win_key && g.hotkey_thread.as_ref().is_some_and(|h| !h.is_finished()) {
            if g.hotkey_alt_space == enable_alt_space {
                return;
            }
            if crate::platform::windows::taskbar_host::update_alt_space(g.hotkey_tid, enable_alt_space) {
                g.hotkey_alt_space = enable_alt_space;
                return;
            }
        }
    }
    let needs_restart = {
        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.hotkey_thread.as_ref().is_some_and(|h| !h.is_finished())
            && (g.hotkey_win_key != enable_win_key || g.hotkey_alt_space != enable_alt_space)
    };
    if needs_restart {
        mgr.stop_hotkey_unlocked();
    }

    let stale_handle = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref h) = g.hotkey_thread {
            if !h.is_finished() {
                return;
            }
            g.hotkey_tid = 0;
            g.hotkey_registered = false;
            g.hotkey_win_key = false;
            g.hotkey_alt_space = false;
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
                crate::platform::windows::taskbar_host::listen_start_hotkey(
                    handle,
                    enable_win_key,
                    enable_alt_space,
                    tx,
                );
            })
        {
            match rx.recv() {
                Ok(Ok(tid)) => {
                    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.hotkey_tid = tid;
                    g.hotkey_thread = Some(join);
                    g.hotkey_registered = true;
                    g.hotkey_win_key = enable_win_key;
                    g.hotkey_alt_space = enable_alt_space;
                    g.hotkey_error = None;
                }
                Ok(Err(err)) => {
                    eprintln!("[taskbar] Start Menu hotkey registration failed: {err}");
                    let _ = join.join();
                    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.hotkey_tid = 0;
                    g.hotkey_thread = None;
                    g.hotkey_registered = false;
                    g.hotkey_win_key = false;
                    g.hotkey_alt_space = false;
                    g.hotkey_error = Some(err);
                }
                Err(_) => {
                    let _ = join.join();
                    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.hotkey_tid = 0;
                    g.hotkey_thread = None;
                    g.hotkey_registered = false;
                    g.hotkey_win_key = false;
                    g.hotkey_alt_space = false;
                    g.hotkey_error =
                        Some("Hotkey listener exited before signaling readiness.".into());
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (app, enable_win_key, enable_alt_space);
}

fn destroy_start_drawer(app: &AppHandle) {
    let mgr = app.state::<TaskbarManager>();
    let hwnd = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.drawer_gen = g.drawer_gen.wrapping_add(1);
        g.drawer_open = false;
        crate::wallpaper::set_interaction_pause(app, "start-drawer", false);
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
        restore_native_taskbar_and_workarea_sync(app);
        mgr.stop_watcher_unlocked();
        {
            let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.any_maximized = false;
            g.island_slim = false;
        }
        destroy_taskbar_island(app);
    } else {
        #[cfg(windows)]
        {
            *SHELL_ENABLED.lock().unwrap_or_else(|e| e.into_inner()) = true;
        }
        ensure_taskbar_island(app, s);
        ensure_taskbar_watcher(app);
    }

    if !s.start_drawer_enabled {
        mgr.stop_hotkey_unlocked();
        destroy_start_drawer(app);
    } else {
        ensure_start_hotkey(app, s.start_menu_win_key, s.start_menu_alt_space);
    }

    if !s.taskbar_enabled && !s.start_drawer_enabled {
        {
            let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.native_pins = None;
            g.cached_apps = None;
        }
        #[cfg(windows)]
        crate::platform::windows::taskbar_host::clear_icon_cache();
    }

    let state = build_state(app, s);
    let _ = app.emit("taskbar:updated", &state);
}

/// Clean shutdown on app exit / tray quit: synchronously restores native Windows taskbar +
/// original work area first, stops threads without holding mutex, destroys Island + Start Drawer,
/// and clears caches.
pub fn stop(app: &AppHandle) {
    begin_shutdown();
    restore_native_taskbar_and_workarea_sync(app);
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

/// Tray & emergency failsafe action: restores native Windows taskbar and original work area
/// immediately and disables Island Taskbar hiding.
pub fn restore_native_taskbar_action(app: &AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    host::rescue_secondary();
    restore_native_taskbar_and_workarea_sync(app);
    preferences::change(
        app,
        |s| {
            let mut n = s.clone();
            n.taskbar_enabled = false;
            Ok(n)
        },
        None,
    )
    .map(|_| ())
}

fn hide_start_drawer_internal(app: &AppHandle, from_blur: bool) {
    let mgr = app.state::<TaskbarManager>();
    let (hwnd, hide_gen, previous) = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        if from_blur {
            if !g.drawer_open || !g.visible_drawer() {
                return;
            }
            if g.drawer_shown_at
                .is_some_and(|t| t.elapsed() < Duration::from_millis(350))
            {
                return;
            }
        }
        g.drawer_open = false;
        crate::wallpaper::set_interaction_pause(app, "start-drawer", false);
        g.drawer_hide_gen = g.drawer_hide_gen.wrapping_add(1);
        if from_blur {
            g.last_blur_hide_at = Some(Instant::now());
        } else {
            g.last_blur_hide_at = None;
        }
        (
            g.drawer_hwnd,
            g.drawer_hide_gen,
            g.previous_foreground.take(),
        )
    };
    #[cfg(windows)]
    if hwnd != 0 {
        let restore = !from_blur && host::drawer_focused(hwnd);
        host::hide_start_drawer(hwnd);
        if let Some(target) = previous.filter(|_| restore) {
            host::restore_foreground(target);
        }
    }
    #[cfg(not(windows))]
    let _ = (hwnd, previous);

    if let Some(win) = app.get_webview_window("start-drawer") {
        #[cfg(not(windows))]
        let _ = win.hide();
        crate::studio::memory_target(&win, true);
        crate::studio::suspend_webview(&win);
        // Destroy the hidden Start Drawer WebView after 45 s of continuous inactivity.
        let app_clone = app.clone();
        let _ = thread::Builder::new()
            .name("start-drawer-idle-reap".into())
            .spawn(move || {
                for _ in 0..45 {
                    thread::sleep(Duration::from_secs(1));
                    let still_idle = app_clone.try_state::<TaskbarManager>().is_some_and(|m| {
                        let g = m.inner.lock().unwrap_or_else(|e| e.into_inner());
                        !g.visible_drawer() && g.drawer_hide_gen == hide_gen
                    });
                    if !still_idle {
                        return;
                    }
                }
                let should_destroy = app_clone.try_state::<TaskbarManager>().is_some_and(|m| {
                    let mut g = m.inner.lock().unwrap_or_else(|e| e.into_inner());
                    if !g.visible_drawer() && g.drawer_hide_gen == hide_gen {
                        g.drawer_hwnd = 0;
                        g.drawer_gen = g.drawer_gen.wrapping_add(1);
                        true
                    } else {
                        false
                    }
                });
                if should_destroy {
                    if let Some(w) = app_clone.get_webview_window("start-drawer") {
                        let _ = w.destroy();
                    }
                }
            });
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

#[cfg(windows)]
pub fn trace_win_state(app: &AppHandle, event: &str, action: &str) {
    let mgr = app.state::<TaskbarManager>();
    let (open, focused) = {
        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.visible_drawer(), host::drawer_focused(g.drawer_hwnd))
    };
    eprintln!("[winkey] event={event} action={action} drawer_was_open={open} drawer_now_open={open} show_ok=na fg_ok={focused}");
}

#[cfg(windows)]
pub fn toggle_start_drawer_from_winkey(
    app: &AppHandle,
    press: Option<Instant>,
) -> Result<bool, String> {
    let mgr = app.state::<TaskbarManager>();
    let before = mgr
        .inner
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .visible_drawer();
    let result = toggle_drawer(app, press);
    if press.is_some() && host::winkey_debug_enabled() {
        let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        let now = g.visible_drawer();
        let action = if before { "close" } else { "open" };
        let show_ok = result.is_ok() && now != before;
        let fg_ok = host::drawer_focused(g.drawer_hwnd) == now;
        eprintln!("[winkey] event=WinUp action={action} drawer_was_open={before} drawer_now_open={now} show_ok={show_ok} fg_ok={fg_ok}");
    }
    result
}

#[cfg(windows)]
fn show_drawer(
    app: &AppHandle,
    win: &WebviewWindow,
    island: bool,
    style: &str,
    tint: u32,
) -> Result<(), String> {
    // Wry executes inline on the UI thread. Both worker paths need the actual
    // result before publishing visibility and sampling foreground ownership.
    let (done, result) = std::sync::mpsc::channel();
    let window = win.clone();
    let style = style.to_owned();
    app.run_on_main_thread(move || {
        let _ = done.send(show_drawer_on_main(&window, island, &style, tint));
    })
    .map_err(|e| e.to_string())?;
    result
        .recv_timeout(Duration::from_secs(2))
        .map_err(|e| e.to_string())?
}

#[cfg(windows)]
fn show_drawer_on_main(
    win: &WebviewWindow,
    island: bool,
    style: &str,
    tint: u32,
) -> Result<(), String> {
    let app = win.app_handle();
    win.set_focusable(true).map_err(|e| e.to_string())?;
    win.set_ignore_cursor_events(false)
        .map_err(|e| e.to_string())?;
    let hwnd = win.hwnd().map_err(|e| e.to_string())?.0 as usize;
    let mgr = app.state::<TaskbarManager>();
    {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.drawer_hwnd = hwnd;
        g.drawer_shown_at = Some(Instant::now());
        g.drawer_hide_gen = g.drawer_hide_gen.wrapping_add(1);
    }
    host::position_and_show_start_drawer(
        hwnd,
        START_DRAWER_WIDTH,
        START_DRAWER_HEIGHT,
        island,
        style,
        tint,
    );
    if host::drawer_focused(hwnd) {
        // Route typing from the native host into the WebView2 search field.
        let _ = win.as_ref().set_focus();
    }
    let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
    g.drawer_open = g.visible_drawer();
    g.drawer_shown_at = Some(Instant::now());
    crate::wallpaper::set_interaction_pause(app, "start-drawer", g.drawer_open);
    if !g.drawer_open {
        return Err("Windows did not show the Start Menu.".into());
    }
    Ok(())
}

// A blur during this press has already performed the close. A blur before
// Win-down belongs to a previous interaction, even on a very quick reopen.
fn blur_closed_this_press(blur: Option<Instant>, press: Option<Instant>) -> bool {
    blur.is_some_and(|at| {
        press.map_or_else(|| at.elapsed() < Duration::from_millis(250), |down| at >= down)
    })
}

pub(crate) fn should_open_drawer(is_open: bool, recent_blur: bool) -> bool {
    !is_open && !recent_blur
}

/// Lazily opens or hides the Living-Glass Start Drawer with real Win32 DWM blur backdrop.
pub fn toggle_start_drawer(app: &AppHandle) -> Result<bool, String> {
    toggle_drawer(app, None)
}

fn toggle_drawer(app: &AppHandle, press: Option<Instant>) -> Result<bool, String> {
    let mgr = app.state::<TaskbarManager>();
    let (is_open, recent_blur) = {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.drawer_open = g.visible_drawer();
        let recent = !g.drawer_open && blur_closed_this_press(g.last_blur_hide_at, press);
        if recent {
            g.last_blur_hide_at = None;
        }
        (g.drawer_open, recent)
    };
    if !should_open_drawer(is_open, recent_blur) {
        if is_open {
            hide_start_drawer(app);
        }
        return Ok(false);
    }

    #[cfg(windows)]
    {
        let previous = host::external_foreground();
        mgr.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .previous_foreground = previous;
    }
    let (island_active, drawer_style, backdrop_abgr) = if let Some(store) = app.try_state::<Store>()
    {
        let s = store
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let (effective_tint, ..) = resolve_taskbar_colors(app, &s);
        let style = normalize_taskbar_style(&s.taskbar_style);
        (
            s.taskbar_enabled,
            style,
            pack_accent_abgr(&effective_tint, s.taskbar_opacity),
        )
    } else {
        (
            false,
            "acrylic".to_string(),
            pack_accent_abgr("#0d1016", 0.65),
        )
    };

    if let Some(win) = app.get_webview_window("start-drawer") {
        crate::studio::resume_webview(&win);
        crate::studio::memory_target(&win, false);
        #[cfg(windows)]
        show_drawer(app, &win, island_active, &drawer_style, backdrop_abgr)?;
        #[cfg(not(windows))]
        {
            let _ = (island_active, &drawer_style, backdrop_abgr);
            mgr.inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .drawer_open = true;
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
    let (complete, ready) = std::sync::mpsc::channel();
    thread::Builder::new()
        .name("start-drawer-spawn".into())
        .spawn(move || {
            #[allow(unused_mut)]
            let mut builder = tauri::WebviewWindowBuilder::new(
                &app_clone,
                "start-drawer",
                tauri::WebviewUrl::App("start-drawer.html".into()),
            )
            .title("")
            .decorations(false)
            .transparent(true)
            .skip_taskbar(true)
            .always_on_top(true)
            .resizable(false)
            .shadow(false)
            .visible(false)
            .focused(false)
            .inner_size(
                f64::from(START_DRAWER_WIDTH),
                f64::from(START_DRAWER_HEIGHT),
            );
            #[cfg(windows)]
            {
                builder = builder.additional_browser_args(crate::studio::WEBVIEW2_LOW_MEM_ARGS);
            }
            let res = builder.build();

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
                    {
                        let _ = crate::platform::windows::window::configure_overlay_window(&win);
                    }
                    #[cfg(windows)]
                    if let Err(e) = show_drawer(
                        &app_clone,
                        &win,
                        island_active,
                        &drawer_style,
                        backdrop_abgr,
                    ) {
                        eprintln!("[taskbar] {e}");
                    }
                    #[cfg(not(windows))]
                    {
                        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                        g.drawer_open = true;
                        crate::wallpaper::set_interaction_pause(&app_clone, "start-drawer", true);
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
            let _ = complete.send(());
        })
        .map_err(|e| {
            mgr.inner
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .drawer_spawning = false;
            e.to_string()
        })?;
    // Only the dispatcher may wait for WebView creation. Never block the UI thread.
    if press.is_some() {
        let _ = ready.recv_timeout(Duration::from_secs(2));
        return Ok(mgr
            .inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .visible_drawer());
    }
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
pub fn taskbar_running_apps(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Vec<MergedTaskbarItem>, String> {
    drawer_island_or_settings(&window)?;
    Ok(island_items(&app, &crate::shelf::config(&app)))
}

#[tauri::command]
pub fn taskbar_system_status(window: WebviewWindow) -> Result<SystemStatus, String> {
    drawer_island_or_settings(&window)?;
    Ok(read_system_status_platform())
}

#[tauri::command]
pub fn taskbar_focus_window(
    window: WebviewWindow,
    hwnd: usize,
    pid: u32,
    focus_only: Option<bool>,
) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    #[cfg(windows)]
    {
        crate::platform::windows::taskbar_host::focus_or_toggle_window(
            hwnd,
            pid,
            focus_only.unwrap_or(false),
        )
    }
    #[cfg(not(windows))]
    {
        let _ = hwnd;
        Ok(())
    }
}

#[tauri::command]
pub fn taskbar_close_window(window: WebviewWindow, hwnd: usize, pid: u32) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    #[cfg(windows)]
    {
        crate::platform::windows::taskbar_host::close_window(hwnd, pid)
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
    let action = app
        .try_state::<Store>()
        .map(|st| {
            normalize_taskbar_notification_action(
                &st.current
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .taskbar_notification_action,
            )
        })
        .unwrap_or_else(|| "windows".into());
    if action == "notch" {
        let _ = app.emit("notch:open-notifications", ());
        Ok(())
    } else {
        #[cfg(windows)]
        {
            host::open_notification_center()
        }
        #[cfg(not(windows))]
        {
            let _ = app.emit("notch:open-notifications", ());
            Ok(())
        }
    }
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
pub fn taskbar_tray_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
) -> Result<(), String> {
    if window.label() != "taskbar-island" {
        return Err("Island Taskbar required.".into());
    }
    match action.as_str() {
        #[cfg(windows)]
        "overflow" => {
            let _guard = SHELL_ENABLED.lock().unwrap_or_else(|e| e.into_inner());
            host::open_tray_overflow()
        }
        #[cfg(windows)]
        "quick_settings" => host::open_quick_settings(),
        #[cfg(windows)]
        "calendar" => host::open_notification_center(),
        #[cfg(not(windows))]
        "overflow" | "quick_settings" | "calendar" => Ok(()),
        "settings" => preferences::open(&app),
        "restore" => restore_native_taskbar_action(&app),
        "quit" => {
            begin_shutdown();
            restore_native_taskbar_and_workarea_sync(&app);
            stop(&app);
            app.exit(0);
            Ok(())
        }
        _ => Err("Unsupported taskbar action.".into()),
    }
}

#[tauri::command]
pub fn taskbar_revert_now(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    #[cfg(windows)]
    host::rescue_secondary();
    restore_native_taskbar_and_workarea_sync(&app);
    preferences::change(
        &app,
        |s| {
            let mut n = s.clone();
            n.taskbar_enabled = false;
            n.taskbar_style = "normal".into();
            Ok(n)
        },
        None,
    )
}

#[tauri::command]
pub fn taskbar_set_slim(
    app: AppHandle,
    window: WebviewWindow,
    slim: bool,
    surfaces: Option<Vec<[f64; 5]>>,
) -> Result<(), String> {
    if window.label() != "taskbar-island" {
        return Err("Island Taskbar required.".into());
    }
    let (allow_slim, shape) = app
        .try_state::<Store>()
        .map(|st| {
            let s = st.current.lock().unwrap_or_else(|e| e.into_inner());
            let allow = s.taskbar_enabled
                && normalize_taskbar_mode(&s.taskbar_mode) == "floating"
                && s.taskbar_auto_slim;
            (allow, effective_shape(&s))
        })
        .unwrap_or((false, "island".to_string()));
    let next_slim = slim && allow_slim;
    let next_surfaces: Vec<[f64; 5]> = surfaces.unwrap_or_default().into_iter().take(3).collect();
    let popover_open = next_surfaces.len() > 1;
    let (hwnd, popover_changed) = {
        let mgr = app.state::<TaskbarManager>();
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.island_slim = next_slim;
        g.surfaces = next_surfaces;
        let changed = g.island_popover_open != popover_open;
        g.island_popover_open = popover_open;
        (g.island_hwnd, changed)
    };
    #[cfg(windows)]
    if hwnd != 0 {
        if popover_changed {
            host::set_taskbar_island_popover_height(hwnd, &shape, popover_open);
        }
        if next_slim {
            host::set_island_click_through(hwnd, true);
        }
    }
    #[cfg(not(windows))]
    let _ = (hwnd, shape, popover_changed);
    Ok(())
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
                .visible_drawer();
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

fn verified_target(app: &AppHandle, target: &str) -> bool {
    is_safe_app_target(target)
        && (!target.starts_with("shell:")
            || cached_apps(&app.state::<TaskbarManager>())
                .iter()
                .any(|a| a.target == target))
}

#[tauri::command]
pub fn start_drawer_launch(
    app: AppHandle,
    window: WebviewWindow,
    target: String,
) -> Result<(), String> {
    drawer_island_or_settings(&window)?;
    let clean = target.trim();
    if !verified_target(&app, clean) {
        return Err("Blocked unsafe application target path.".into());
    }
    #[cfg(windows)]
    if clean.starts_with("shell:") {
        host::launch_shell_item(clean)?;
    } else {
        host::launch_local_target(Path::new(clean))?;
    }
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
    if !verified_target(&app, &clean_target) {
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
        assert_eq!(def.taskbar_mode, "floating");
        assert!(def.taskbar_auto_slim);
        assert!(def.taskbar_slim_indicator_visible);
        assert_eq!(def.taskbar_notification_action, "windows");
        assert!(def.taskbar_reclaim_work_area);
        assert_eq!(def.taskbar_icon_style, "original");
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
        assert!(def.start_menu_win_key);
        assert!(def.start_menu_alt_space);
        assert!(def.start_drawer_pinned.is_empty());

        // Mode & icon style validation
        assert_eq!(normalize_taskbar_mode("floating"), "floating");
        assert_eq!(normalize_taskbar_mode("DOCKED"), "docked");
        assert_eq!(normalize_taskbar_mode("invalid"), "floating");
        assert_eq!(normalize_taskbar_icon_style("original"), "original");
        assert_eq!(normalize_taskbar_icon_style("MONOCHROME"), "monochrome");
        assert_eq!(normalize_taskbar_icon_style("neon"), "original");
        assert_eq!(normalize_taskbar_notification_action("windows"), "windows");
        assert_eq!(normalize_taskbar_notification_action("NOTCH"), "notch");
        assert_eq!(normalize_taskbar_notification_action("invalid"), "windows");

        // Patch round-trip for Step 27A fields
        let patched = def
            .patch(json!({
                "taskbar_slim_indicator_visible": false,
                "taskbar_notification_action": "notch"
            }))
            .unwrap();
        assert!(!patched.taskbar_slim_indicator_visible);
        assert_eq!(patched.taskbar_notification_action, "notch");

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
            "taskbar_mode": "upside-down",
            "taskbar_auto_slim": "maybe",
            "taskbar_reclaim_work_area": 123,
            "taskbar_icon_style": "rainbow",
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
            "start_menu_win_key": "nope",
            "start_menu_alt_space": "nope",
            "start_drawer_pinned": "broken"
        }))
        .unwrap()
        .normalize();
        assert!(!bad.taskbar_enabled);
        assert_eq!(bad.taskbar_mode, "floating");
        assert!(bad.taskbar_auto_slim);
        assert!(bad.taskbar_reclaim_work_area);
        assert_eq!(bad.taskbar_icon_style, "original");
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
        assert!(bad.start_menu_win_key);
        assert!(bad.start_menu_alt_space);
        assert!(bad.start_drawer_pinned.is_empty());
    }

    #[test]
    fn native_taskbar_hide_policy_never_allows_double_taskbars() {
        // Floating + Reclaim ON -> hide native AND reclaim work area
        assert_eq!(
            evaluate_native_taskbar_policy(true, true, "floating", true),
            NativeTaskbarPolicy {
                hide_native_tray: true,
                reclaim_work_area: true,
            }
        );
        // Floating + Reclaim OFF -> STILL hide native, keep normal work area
        assert_eq!(
            evaluate_native_taskbar_policy(true, true, "floating", false),
            NativeTaskbarPolicy {
                hide_native_tray: true,
                reclaim_work_area: false,
            }
        );
        // Docked Glass (reclaim true or false) -> STILL hide native, keep normal work area
        assert_eq!(
            evaluate_native_taskbar_policy(true, true, "docked", true),
            NativeTaskbarPolicy {
                hide_native_tray: true,
                reclaim_work_area: false,
            }
        );
        assert_eq!(
            evaluate_native_taskbar_policy(true, true, "docked", false),
            NativeTaskbarPolicy {
                hide_native_tray: true,
                reclaim_work_area: false,
            }
        );
        // Disabled or Island not shown -> restore native & work area
        assert_eq!(
            evaluate_native_taskbar_policy(false, true, "floating", true),
            NativeTaskbarPolicy {
                hide_native_tray: false,
                reclaim_work_area: false,
            }
        );
        assert_eq!(
            evaluate_native_taskbar_policy(true, false, "docked", false),
            NativeTaskbarPolicy {
                hide_native_tray: false,
                reclaim_work_area: false,
            }
        );
    }

    #[test]
    fn legacy_recovery_marker_does_not_guess_appbar_state() {
        let legacy: TaskbarRecoveryMarker = serde_json::from_value(json!({
            "native_taskbar_hidden": true, "saved_work_area": [0,0,1920,1032]
        }))
        .unwrap();
        assert_eq!(legacy.saved_appbar_state, None);
    }

    #[test]
    fn recovery_marker_lifecycle_persists_and_clears_cleanly() {
        let tmp = tempfile::tempdir().unwrap();
        let path = recovery_marker_path(tmp.path());
        assert!(read_recovery_marker(&path).is_none());

        let marker = TaskbarRecoveryMarker {
            native_taskbar_hidden: true,
            saved_appbar_state: Some(0),
            display: None,
            saved_work_area: Some([0, 0, 1920, 1032]),
        };
        write_recovery_marker(&path, &marker);
        assert_eq!(read_recovery_marker(&path), Some(marker.clone()));
        for state in [0, 1, 2, 3] {
            let original = TaskbarRecoveryMarker {
                saved_appbar_state: Some(state),
                ..marker.clone()
            };
            assert!(write_recovery_marker(&path, &original));
            assert_eq!(read_recovery_marker(&path), Some(original));
        }

        // Writing an all-restored marker removes the file cleanly.
        write_recovery_marker(
            &path,
            &TaskbarRecoveryMarker {
                native_taskbar_hidden: false,
                saved_appbar_state: None,
                display: None,
                saved_work_area: None,
            },
        );
        assert!(read_recovery_marker(&path).is_none());

        // Explicit clear also removes the file.
        write_recovery_marker(
            &path,
            &TaskbarRecoveryMarker {
                native_taskbar_hidden: true,
                saved_appbar_state: None,
                display: None,
                saved_work_area: None,
            },
        );
        assert!(read_recovery_marker(&path).is_some());
        clear_recovery_marker(&path);
        assert!(read_recovery_marker(&path).is_none());
    }

    #[test]
    fn win_press_ignores_old_blur_but_never_bounces_after_mid_press_blur() {
        let down = Instant::now();
        let old = down - Duration::from_millis(1);
        let during = down + Duration::from_millis(1);
        assert!(!blur_closed_this_press(Some(old), Some(down)));
        assert!(blur_closed_this_press(Some(during), Some(down)));
        assert!(!blur_closed_this_press(None, Some(down)));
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
                windows: Vec::new(),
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
                windows: Vec::new(),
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

        let groups = group_windows((1..=4).map(|hwnd| TaskbarRunningApp {
            hwnd,
            is_active: hwnd == 4,
            ..running[1].clone()
        }));
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].windows.len(), 4);
        assert_eq!(groups[0].hwnd, 4);
        let merged = merge_pinned_and_running(&pinned, &running, &ShortcutTargets::new());
        assert_eq!(merged.len(), 3);
        let renamed = PinnedAppWithIcon {
            name: "Editor".into(),
            target: r"C:\Tools\Editor.lnk".into(),
            icon_data_url: None,
        };
        let links = ShortcutTargets::from([(renamed.target.clone(), running[0].exe_path.clone())]);
        let by_path = merge_pinned_and_running(&[renamed], &running, &links);
        assert_eq!(by_path.len(), 2);
        assert!(by_path[0].pinned && by_path[0].running);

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
        assert_eq!(merged[1].window_count, 0);
        assert_eq!(merged[0].window_count, 1);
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
            r"shell:AppsFolder\..\calc.exe",
            r"shell:AppsFolder\fake!App & cmd",
            r"shell:AppsFolder\http://example.org",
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

    #[test]
    fn adaptive_taskbar_pointer_polling_and_webview2_args_consistency() {
        // Away from bottom edge and not hovering -> 55 ms low-CPU poll
        assert_eq!(adaptive_taskbar_pointer_poll_ms(false, false, false), 55);
        // Near bottom wake zone, hovering island, or menu open -> 16 ms responsive poll
        assert_eq!(adaptive_taskbar_pointer_poll_ms(true, false, false), 16);
        assert_eq!(adaptive_taskbar_pointer_poll_ms(false, true, false), 16);
        assert_eq!(adaptive_taskbar_pointer_poll_ms(false, false, true), 16);

        // Verify tauri.conf.json static notch window matches WEBVIEW2_LOW_MEM_ARGS
        // and has no eager static dock window.
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let windows = conf["app"]["windows"].as_array().unwrap();
        assert_eq!(windows.len(), 1);
        assert_eq!(windows[0]["label"].as_str(), Some("notch"));
        assert_eq!(
            windows[0]["additionalBrowserArgs"].as_str(),
            Some(crate::studio::WEBVIEW2_LOW_MEM_ARGS)
        );
    }
}
