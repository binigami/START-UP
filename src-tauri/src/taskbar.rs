//! Native Windows Taskbar & Start settings controller. Legacy replacement-shell
//! preferences and command names are retained only for backward compatibility.
use crate::{
    preferences::{self, settings_only},
    settings::{taskbar_fields::{clamp_taskbar_opacity, normalize_hex_tint, normalize_maximized_style, normalize_taskbar_style}, Settings, Store},
};
#[cfg(windows)]
use crate::{platform::windows::taskbar_host as host, skins::SkinStore};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(windows,test))]
use std::{fs, path::{Path, PathBuf}};
#[cfg(windows)]
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewWindow};

static EXITING: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskbarRecoveryMarker {
    pub native_taskbar_hidden: bool,
    #[serde(default)]
    pub saved_appbar_state: Option<u32>,
    #[serde(default)]
    pub display: Option<String>,
    pub saved_work_area: Option<[i32; 4]>,
}
#[cfg(any(windows,test))]
fn recovery_marker_path(config_dir: &Path) -> PathBuf { config_dir.join("taskbar_recovery.json") }
#[cfg(any(windows,test))]
fn read_recovery_marker(path: &Path) -> Result<TaskbarRecoveryMarker, String> {
    use std::io::Read;
    let mut raw = Vec::new();
    fs::File::open(path).map_err(|e| e.to_string())?.take(16 * 1024 + 1).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    if raw.len() > 16 * 1024 { return Err("Legacy recovery journal exceeds size limit.".into()); }
    serde_json::from_slice(&raw).map_err(|e| e.to_string())
}
#[cfg(windows)]
fn recover_legacy(app: &AppHandle) {
    let Ok(dir) = app.path().app_config_dir() else { return };
    let path = recovery_marker_path(&dir);
    if !path.exists() { return; }
    match read_recovery_marker(&path).and_then(|marker| host::recover_legacy(&marker)) {
        Ok(()) => if let Err(e) = fs::remove_file(&path) { eprintln!("[taskbar] Could not clear recovery marker: {e}"); },
        Err(e) => eprintln!("[taskbar] Legacy recovery pending (marker retained): {e}"),
    }
}
pub fn recover_from_unclean_exit(app: &AppHandle) {
    #[cfg(windows)]
    recover_legacy(app);
    #[cfg(not(windows))]
    let _ = app;
}
pub fn begin_shutdown() { EXITING.store(true, Ordering::Release); }

pub fn pack_accent_abgr(hex: &str, opacity: f32) -> u32 {
    let clean = normalize_hex_tint(hex);
    let raw = clean.strip_prefix('#').unwrap_or("0d1016");
    let r = u8::from_str_radix(&raw[0..2], 16).unwrap_or(0x0d) as u32;
    let g = u8::from_str_radix(&raw[2..4], 16).unwrap_or(0x10) as u32;
    let b = u8::from_str_radix(&raw[4..6], 16).unwrap_or(0x16) as u32;
    let a = (clamp_taskbar_opacity(opacity) * 255.0).round() as u32;
    (a << 24) | (b << 16) | (g << 8) | r
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleOptions {
    pub desktop: String,
    pub dynamic_maximized: bool,
    pub maximized: String,
    pub abgr: u32,
}
impl StyleOptions {
    pub fn effective_style(&self, maximized: bool, start_open: bool) -> String {
        if self.desktop == "normal" { return "normal".into(); }
        if start_open { return "opaque".into(); }
        if self.dynamic_maximized && maximized {
            normalize_maximized_style(&self.maximized)
        } else { normalize_taskbar_style(&self.desktop) }
    }
}

/// Each reset signal applies even an identical style; the last requested style
/// tells us nothing about Explorer's current composition state.
pub fn apply_on_reset<T>(options: &StyleOptions, start_open: bool, bars: impl IntoIterator<Item = (T, bool)>, mut apply: impl FnMut(T, &str, u32) -> bool) -> usize {
    bars.into_iter().map(|(bar, maximized)| {
        usize::from(!apply(bar, &options.effective_style(maximized, start_open), options.abgr))
    }).sum()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativePreference { Alignment, AutoHide, Search, TaskView, Widgets, StartLayout, Recent, Recommendations }
impl NativePreference {
    pub const ALL: [Self; 8] = [Self::Alignment, Self::AutoHide, Self::Search, Self::TaskView, Self::Widgets, Self::StartLayout, Self::Recent, Self::Recommendations];
    pub fn valid(self, value: u32) -> bool {
        value <= match self { Self::StartLayout => 2, Self::Search => 3, _ => 1 }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct NativePreferences {
    pub alignment: Option<u32>,
    pub auto_hide: Option<u32>,
    pub search: Option<u32>,
    pub task_view: Option<u32>,
    pub widgets: Option<u32>,
    pub start_layout: Option<u32>,
    pub recent: Option<u32>,
    pub recommendations: Option<u32>,
    pub warnings: Vec<String>,
}
impl NativePreferences {
    pub fn put(&mut self, key: NativePreference, value: Option<u32>) {
        *match key {
            NativePreference::Alignment => &mut self.alignment,
            NativePreference::AutoHide => &mut self.auto_hide,
            NativePreference::Search => &mut self.search,
            NativePreference::TaskView => &mut self.task_view,
            NativePreference::Widgets => &mut self.widgets,
            NativePreference::StartLayout => &mut self.start_layout,
            NativePreference::Recent => &mut self.recent,
            NativePreference::Recommendations => &mut self.recommendations,
        } = value;
    }
}

#[derive(Default)]
pub struct TaskbarManager {
    #[cfg(windows)]
    worker: Mutex<Option<host::Watcher>>,
    #[cfg(windows)]
    error: Mutex<Option<String>>,
}
#[cfg(windows)]
fn style_options(app: &AppHandle, s: &Settings) -> StyleOptions {
    let token = app.state::<SkinStore>().resolve_surface("taskbar", &s.skin_slots);
    let tint = if s.taskbar_use_skin_tint {
        token.taskbar_tint_hex.unwrap_or(token.tokens.surface_bg)
    } else { s.taskbar_tint_hex.clone() };
    StyleOptions {
        desktop: normalize_taskbar_style(&s.taskbar_style),
        dynamic_maximized: s.taskbar_dynamic_maximized,
        maximized: normalize_maximized_style(&s.taskbar_maximized_style),
        abgr: pack_accent_abgr(&tint, s.taskbar_opacity),
    }
}

pub fn configure(app: &AppHandle, s: &Settings) {
    #[cfg(windows)]
    {
        let mgr = app.state::<TaskbarManager>();
        let mut worker = mgr.worker.lock().unwrap_or_else(|e| e.into_inner());
        let error = if !s.taskbar_enabled || s.taskbar_style == "normal" || EXITING.load(Ordering::Acquire) {
            worker.take().and_then(|w| w.shutdown().err())
        } else {
            let options = style_options(app, s);
            if let Some(w) = worker.as_mut() {
                if let Err(e) = w.update(options.clone()) {
                    eprintln!("[taskbar] {e}; restarting event receiver");
                    drop(worker.take());
                }
            }
            if worker.is_none() {
                match host::Watcher::start(options) {
                    Ok(w) => { *worker = Some(w); None }
                    Err(e) => Some(e),
                }
            } else { None }
        };
        *mgr.error.lock().unwrap_or_else(|e| e.into_inner()) = error;
    }
    #[cfg(not(windows))]
    let _ = (app, s);
}

/// Synchronously stop the event worker before restoring the normal backdrop.
/// Never reset native alignment, Start, Search, or auto-hide preferences.
pub fn restore_native_taskbar_and_workarea_sync(app: &AppHandle) {
    #[cfg(windows)]
    if let Some(mgr) = app.try_state::<TaskbarManager>() {
        drop(mgr.worker.lock().unwrap_or_else(|e| e.into_inner()).take());
    }
    #[cfg(not(windows))]
    let _ = app;
}
pub fn stop(app: &AppHandle) {
    begin_shutdown();
    restore_native_taskbar_and_workarea_sync(app);
}
pub fn restore_native_taskbar_action(app: &AppHandle) -> Result<(), String> {
    restore_native_taskbar_and_workarea_sync(app);
    preferences::change(app, |s| {
        let mut n = s.clone();
        n.taskbar_enabled = false;
        n.taskbar_style = "normal".into();
        Ok(n)
    }, None)?;
    #[cfg(windows)]
    host::restore_backdrop()?;
    Ok(())
}

#[derive(Serialize)]
pub struct TaskbarState {
    enabled: bool,
    style: String,
    alignment: String,
    native: NativePreferences,
    error: Option<String>,
}
#[tauri::command]
pub fn taskbar_state(app: AppHandle, window: WebviewWindow) -> Result<TaskbarState, String> {
    settings_only(&window)?;
    let s = app.state::<Store>().current.lock().map_err(|_| "Settings unavailable.")?.clone();
    #[cfg(windows)]
    let (native, error) = {
        let mgr = app.state::<TaskbarManager>();
        let worker = mgr.worker.lock().unwrap_or_else(|e| e.into_inner());
        let err = mgr.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
            .or_else(|| worker.as_ref().and_then(host::Watcher::error));
        (host::read_native_preferences(), err)
    };
    #[cfg(not(windows))]
    let (native, error) = (NativePreferences::default(), Some("Native taskbar controls require Windows.".into()));
    Ok(TaskbarState {
        enabled: s.taskbar_enabled,
        style: if s.taskbar_enabled { s.taskbar_style } else { "normal".into() },
        alignment: if native.alignment == Some(0) { "left" } else { "center" }.into(),
        native,
        error,
    })
}
#[tauri::command]
pub fn taskbar_set_native(window: WebviewWindow, key: NativePreference, value: u32) -> Result<(), String> {
    settings_only(&window)?;
    if !key.valid(value) { return Err("Invalid native preference value.".into()); }
    #[cfg(windows)]
    return host::set_native_preference(key, value);
    #[cfg(not(windows))]
    Err("Native taskbar controls require Windows.".into())
}
#[tauri::command]
pub fn taskbar_set_alignment(app: AppHandle, window: WebviewWindow, alignment: String) -> Result<String, String> {
    let _ = app;
    let value = match alignment.as_str() { "left" => 0, "center" => 1, _ => return Err("Alignment must be center or left.".into()) };
    taskbar_set_native(window, NativePreference::Alignment, value)?;
    Ok(alignment)
}
#[tauri::command]
pub fn taskbar_revert_now(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    restore_native_taskbar_action(&app)?;
    Ok(app.state::<Store>().current.lock().map_err(|_| "Settings unavailable.")?.clone())
}

// Retired commands intentionally preserve names and argument shape. No legacy
// renderer can create a replacement window, manipulate another HWND, launch
// arbitrary executables, or intercept the Windows Start key.
const RETIRED: &str = "Replacement taskbar / Start Drawer retired. Use the native Windows shell.";
#[tauri::command]
pub fn taskbar_island_ready(window: WebviewWindow, app: AppHandle) -> Result<(), String> {
    let _ = (window, app);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_running_apps(app: AppHandle, window: WebviewWindow) -> Result<serde_json::Value, String> {
    let _ = (app, window);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_system_status(window: WebviewWindow) -> Result<serde_json::Value, String> {
    let _ = window;
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_focus_window(window: WebviewWindow, hwnd: usize, pid: u32, focus_only: Option<bool>) -> Result<(), String> {
    let _ = (window, hwnd, pid, focus_only);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_close_window(window: WebviewWindow, hwnd: usize, pid: u32) -> Result<(), String> {
    let _ = (window, hwnd, pid);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_open_explorer(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let _ = (app, window);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_open_notifications(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let _ = (app, window);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_tray_action(app: AppHandle, window: WebviewWindow, action: String) -> Result<(), String> {
    let _ = (app, window, action);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_set_slim(app: AppHandle, window: WebviewWindow, slim: bool, surfaces: Option<Vec<[f64;5]>>) -> Result<(), String> {
    let _ = (app, window, slim, surfaces);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_toggle(app: AppHandle, window: WebviewWindow, open: Option<bool>) -> Result<bool, String> {
    let _ = (app, window, open);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_apps(app: AppHandle, window: WebviewWindow, query: Option<String>) -> Result<serde_json::Value, String> {
    let _ = (app, window, query);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_launch(app: AppHandle, window: WebviewWindow, target: String) -> Result<(), String> {
    let _ = (app, window, target);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_power(app: AppHandle, window: WebviewWindow, action: String) -> Result<(), String> {
    let _ = (app, window, action);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_open_settings(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let _ = (app, window);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_pin_toggle(app: AppHandle, window: WebviewWindow, name: String, target: String) -> Result<Settings, String> {
    let _ = (app, window, name, target);
    Err(RETIRED.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_preference_bounds() {
        assert!(NativePreference::StartLayout.valid(2));
        assert!(!NativePreference::StartLayout.valid(3));
        assert!(NativePreference::Search.valid(3));
        assert!(!NativePreference::Search.valid(4));
        for key in NativePreference::ALL { assert!(!key.valid(u32::MAX)); }
    }
    #[test]
    fn packed_accent_and_dynamic_states() {
        assert_eq!(pack_accent_abgr("#112233", 0.5), 0x80332211);
        let options = StyleOptions { desktop: "translucent".into(), dynamic_maximized: true, maximized: "acrylic".into(), abgr: 0 };
        assert_eq!(options.effective_style(false, false), "translucent");
        assert_eq!(options.effective_style(true, false), "acrylic");
        assert_eq!(options.effective_style(false, true), "opaque");
    }
    #[test]
    fn reset_event_forces_identical_style_for_every_native_bar() {
        let opts = StyleOptions { desktop: "clear".into(), dynamic_maximized: true, maximized: "opaque".into(), abgr: 42 };
        let mut calls = Vec::new();
        for _ in 0..2 {
            assert_eq!(apply_on_reset(&opts, false, [(1,false),(2,true)], |h, style, c| { calls.push((h, style.to_owned(), c)); true }), 0);
        }
        assert_eq!(calls, vec![(1,"clear".into(),42),(2,"opaque".into(),42),(1,"clear".into(),42),(2,"opaque".into(),42)]);
    }
    #[test]
    fn legacy_marker_load_and_missing_read() {
        let tmp = tempfile::tempdir().unwrap();
        let path = recovery_marker_path(tmp.path());
        assert!(read_recovery_marker(&path).is_err());
        fs::write(&path, r#"{"native_taskbar_hidden":true,"saved_work_area":[0,0,1920,1040]}"#).unwrap();
        assert!(read_recovery_marker(&path).unwrap().native_taskbar_hidden);
    }
}
