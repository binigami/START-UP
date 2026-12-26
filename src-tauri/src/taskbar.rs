#[cfg(windows)]
use crate::platform::windows::taskbar_host as host;
#[cfg(test)]
use crate::settings::taskbar_fields::{clamp_taskbar_opacity, normalize_hex_tint};
use crate::{
    preferences::{self, settings_only},
    settings::{Settings, Store},
};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(windows, test))]
use std::{
    fs,
    path::{Path, PathBuf},
};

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
#[cfg(any(windows, test))]
fn recovery_marker_path(config_dir: &Path) -> PathBuf {
    config_dir.join("taskbar_recovery.json")
}
#[cfg(any(windows, test))]
pub(crate) fn read_recovery_marker(path: &Path) -> Result<TaskbarRecoveryMarker, String> {
    use std::io::Read;
    let mut raw = Vec::new();
    fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(16 * 1024 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() > 16 * 1024 {
        return Err("Legacy recovery journal exceeds size limit.".into());
    }
    serde_json::from_slice(&raw).map_err(|e| e.to_string())
}
#[cfg(windows)]
fn recover_legacy(app: &AppHandle) {
    let Ok(dir) = app.path().app_config_dir() else {
        return;
    };
    let path = recovery_marker_path(&dir);
    if !path.exists() {
        return;
    }
    match read_recovery_marker(&path).and_then(|marker| {
        if crate::platform::windows::living_host::restore(&marker) {
            Ok(())
        } else {
            Err("Explorer still unavailable".into())
        }
    }) {
        Ok(()) => {
            if let Err(e) = fs::remove_file(&path) {
                eprintln!("[taskbar] Could not clear recovery marker: {e}");
            }
        }
        Err(e) => eprintln!("[taskbar] Legacy recovery pending (marker retained): {e}"),
    }
}
pub fn recover_from_unclean_exit(app: &AppHandle) {
    #[cfg(windows)]
    recover_legacy(app);
    #[cfg(not(windows))]
    let _ = app;
}
pub fn begin_shutdown() {
    EXITING.store(true, Ordering::Release);
}

#[cfg(test)]
pub fn pack_accent_abgr(hex: &str, opacity: f32) -> u32 {
    let clean = normalize_hex_tint(hex);
    let raw = clean.strip_prefix('#').unwrap_or("0d1016");
    let r = u8::from_str_radix(&raw[0..2], 16).unwrap_or(0x0d) as u32;
    let g = u8::from_str_radix(&raw[2..4], 16).unwrap_or(0x10) as u32;
    let b = u8::from_str_radix(&raw[4..6], 16).unwrap_or(0x16) as u32;
    let a = (clamp_taskbar_opacity(opacity) * 255.0).round() as u32;
    (a << 24) | (b << 16) | (g << 8) | r
}

pub fn exiting() -> bool {
    EXITING.load(Ordering::Acquire)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativePreference {
    Alignment,
    AutoHide,
}
impl NativePreference {
    pub const ALL: [Self; 2] = [Self::Alignment, Self::AutoHide];
    pub fn valid(self, value: u32) -> bool {
        value <= 1
    }
}
#[derive(Debug, Default, Serialize)]
pub struct NativePreferences {
    pub alignment: Option<u32>,
    pub auto_hide: Option<u32>,
    pub warnings: Vec<String>,
}
impl NativePreferences {
    pub fn put(&mut self, key: NativePreference, value: Option<u32>) {
        *match key {
            NativePreference::Alignment => &mut self.alignment,
            NativePreference::AutoHide => &mut self.auto_hide,
        } = value;
    }
}

// Keep the persisted flags compatible with the first Living Glass release.
// Only the master controls whether windows exist.
#[cfg(any(windows, test))]
pub(crate) fn replace_native(living: &crate::settings::taskbar_fields::Living) -> bool {
    living.enabled && living.replace
}

pub fn configure(app: &AppHandle, s: &Settings) {
    #[cfg(windows)]
    crate::living::configure(app, s);
}
pub fn restore_native_taskbar_and_workarea_sync(app: &AppHandle) {
    #[cfg(windows)]
    crate::living::stop(app);
}
pub fn stop(app: &AppHandle) {
    begin_shutdown();
    restore_native_taskbar_and_workarea_sync(app);
}
pub fn restore_native_taskbar_action(app: &AppHandle) -> Result<(), String> {
    #[cfg(windows)]
    crate::living::disable(app);
    preferences::change(
        app,
        |s| {
            let mut n = s.clone();
            n.living.enabled = false;
            n.living.replace = false;
            n.taskbar_enabled = false;
            n.taskbar_style = "normal".into();
            Ok(n)
        },
        None,
    )?;
    #[cfg(windows)]
    crate::living::verify_restore(app)?;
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
    let s = app
        .state::<Store>()
        .current
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .clone();
    #[cfg(windows)]
    let (native, error) = {
        let err = crate::living::failure(&app);
        (host::read_native_preferences(), err)
    };
    #[cfg(not(windows))]
    let (native, error) = (
        NativePreferences::default(),
        Some("Native taskbar controls require Windows.".into()),
    );
    Ok(TaskbarState {
        enabled: s.living.enabled,
        style: if s.living.enabled {
            s.taskbar_style
        } else {
            "normal".into()
        },
        alignment: if native.alignment == Some(0) {
            "left"
        } else {
            "center"
        }
        .into(),
        native,
        error,
    })
}
#[tauri::command]
pub fn taskbar_set_native(
    window: WebviewWindow,
    key: NativePreference,
    value: u32,
) -> Result<(), String> {
    settings_only(&window)?;
    if !key.valid(value) {
        return Err("Invalid native preference value.".into());
    }
    #[cfg(windows)]
    {
        if key == NativePreference::AutoHide
            && window
                .state::<Store>()
                .current
                .lock()
                .map_err(|_| "Settings unavailable")?
                .living
                .replace
        {
            return Err("Switch to Safe Preview before changing native auto-hide".into());
        }
        host::set_native_preference(key, value)
    }
    #[cfg(not(windows))]
    Err("Native taskbar controls require Windows.".into())
}
#[tauri::command]
pub fn taskbar_set_alignment(
    app: AppHandle,
    window: WebviewWindow,
    alignment: String,
) -> Result<String, String> {
    let _ = app;
    let value = match alignment.as_str() {
        "left" => 0,
        "center" => 1,
        _ => return Err("Alignment must be center or left.".into()),
    };
    taskbar_set_native(window, NativePreference::Alignment, value)?;
    Ok(alignment)
}
#[tauri::command]
pub fn taskbar_revert_now(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    restore_native_taskbar_action(&app)?;
    Ok(app
        .state::<Store>()
        .current
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .clone())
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
pub fn taskbar_running_apps(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<serde_json::Value, String> {
    let _ = (app, window);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_system_status(window: WebviewWindow) -> Result<serde_json::Value, String> {
    let _ = window;
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_focus_window(
    window: WebviewWindow,
    hwnd: usize,
    pid: u32,
    focus_only: Option<bool>,
) -> Result<(), String> {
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
pub fn taskbar_tray_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
) -> Result<(), String> {
    let _ = (app, window, action);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn taskbar_set_slim(
    app: AppHandle,
    window: WebviewWindow,
    slim: bool,
    surfaces: Option<Vec<[f64; 5]>>,
) -> Result<(), String> {
    let _ = (app, window, slim, surfaces);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_toggle(
    app: AppHandle,
    window: WebviewWindow,
    open: Option<bool>,
) -> Result<bool, String> {
    let _ = (app, window, open);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_apps(
    app: AppHandle,
    window: WebviewWindow,
    query: Option<String>,
) -> Result<serde_json::Value, String> {
    let _ = (app, window, query);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_launch(
    app: AppHandle,
    window: WebviewWindow,
    target: String,
) -> Result<(), String> {
    let _ = (app, window, target);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_power(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
) -> Result<(), String> {
    let _ = (app, window, action);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_open_settings(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    let _ = (app, window);
    Err(RETIRED.into())
}

#[tauri::command]
pub fn start_drawer_pin_toggle(
    app: AppHandle,
    window: WebviewWindow,
    name: String,
    target: String,
) -> Result<Settings, String> {
    let _ = (app, window, name, target);
    Err(RETIRED.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn visibility_mode_keeps_master_enabled() {
        let mut s = Settings::default();
        s.living.enabled = true;
        for replace in [false, true, false] {
            let mut next = s.living.clone();
            next.replace = replace;
            s = s.patch(serde_json::json!({"living":next})).unwrap();
            assert!(s.living.enabled);
            assert_eq!(replace_native(&s.living), replace);
        }
        s.living.enabled = false;
        s.living.replace = true;
        assert!(!replace_native(&s.living));
    }
    #[test]
    fn native_preference_bounds() {
        for key in NativePreference::ALL {
            assert!(key.valid(1));
            assert!(!key.valid(2));
        }
        assert_eq!(pack_accent_abgr("#112233", 0.5), 0x80332211);
    }
    #[test]
    fn legacy_marker_load_and_missing_read() {
        let tmp = tempfile::tempdir().unwrap();
        let path = recovery_marker_path(tmp.path());
        assert!(read_recovery_marker(&path).is_err());
        fs::write(
            &path,
            r#"{"native_taskbar_hidden":true,"saved_work_area":[0,0,1920,1040]}"#,
        )
        .unwrap();
        assert!(read_recovery_marker(&path).unwrap().native_taskbar_hidden);
    }
}

fn reset(s: &Settings) -> Settings {
    let d = Settings::default();
    let mut next = s.clone();
    next.living = d.living;
    next.taskbar_enabled = false;
    next.taskbar_style = d.taskbar_style;
    next.taskbar_opacity = d.taskbar_opacity;
    next.taskbar_tint_hex = d.taskbar_tint_hex;
    next.taskbar_use_skin_tint = d.taskbar_use_skin_tint;
    next.taskbar_dynamic_maximized = d.taskbar_dynamic_maximized;
    next.taskbar_maximized_style = d.taskbar_maximized_style;
    next.taskbar_icon_style = d.taskbar_icon_style;
    next.skin_slots.taskbar = d.skin_slots.taskbar;
    next
}
#[tauri::command]
pub fn taskbar_reset(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    settings_only(&window)?;
    let next = preferences::change(&app, |s| Ok(reset(s)), None)?;
    tauri::Emitter::emit(&app, "skins:updated", &next.skin_slots).map_err(|e| e.to_string())?;
    Ok(next)
}
#[test]
fn reset_and_geometry() {
    let mut s = Settings::default();
    s.living.enabled = true;
    s.living.replace = true;
    s.living.margin = 99;
    s.living.density = "invalid".into();
    s.living.normalize();
    assert_eq!((s.living.height(), s.living.lift()), (52., 20.));
    for (density, height) in [("compact", 44.), ("standard", 52.), ("comfortable", 60.)] {
        s.living.density = density.into();
        s.living.margin = -1;
        s.living.normalize();
        assert_eq!((s.living.height(), s.living.lift()), (height, 4.));
    }
    s.living.layout = crate::settings::taskbar_fields::Layout::Docked;
    assert_eq!(s.living.lift(), 0.);
    s.taskbar_opacity = 0.7;
    s.bar_enabled = false;
    let result = reset(&s);
    assert_eq!(result.living, Settings::default().living);
    assert_eq!(result.taskbar_opacity, Settings::default().taskbar_opacity);
    assert!(!result.bar_enabled);
}
