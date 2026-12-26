//! Explorer recovery and supported native preferences.
use crate::taskbar::{NativePreference, NativePreferences};
use std::{
    ffi::{c_void, OsStr},
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            EnumDisplayDevicesW, GetMonitorInfoW, InvalidateRect, MonitorFromPoint,
            DISPLAY_DEVICEW, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTOPRIMARY,
        },
        System::Registry::{
            RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
            KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD,
        },
        UI::{
            Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA},
            WindowsAndMessaging::*,
        },
    },
};

const EXPLORER_ADV: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const WCA_ACCENT_POLICY: u32 = 19;
#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}
#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut c_void,
    cb_data: usize,
}
type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(hwnd: HWND, attribute: u32, data: *mut c_void, size: u32) -> i32;
}
static SWCA: OnceLock<Option<SetWindowCompositionAttributeFn>> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn composition() -> Option<SetWindowCompositionAttributeFn> {
    *SWCA.get_or_init(|| unsafe {
        let module = GetModuleHandleW(wide("user32.dll").as_ptr());
        if module.is_null() {
            return None;
        }
        let proc = GetProcAddress(module, c"SetWindowCompositionAttribute".as_ptr().cast());
        (!proc.is_null())
            .then(|| std::mem::transmute::<*mut c_void, SetWindowCompositionAttributeFn>(proc))
    })
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}
fn is_taskbar(hwnd: HWND) -> bool {
    matches!(
        class_name(hwnd).as_str(),
        "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}
pub(super) fn taskbars() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, context: LPARAM) -> BOOL {
        if is_taskbar(hwnd) {
            (*(context as *mut Vec<HWND>)).push(hwnd);
        }
        1
    }
    let mut bars = Vec::new();
    unsafe { EnumWindows(Some(collect), (&mut bars as *mut Vec<HWND>) as LPARAM) };
    bars
}
pub(super) fn primary() -> Result<HWND, String> {
    let h = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) };
    if h.is_null() {
        Err("Windows Explorer taskbar unavailable.".into())
    } else {
        Ok(h)
    }
}
pub(super) fn appbar(hwnd: HWND, message: u32, state: u32) -> u32 {
    let mut data = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        lParam: state as isize,
        ..Default::default()
    };
    unsafe { SHAppBarMessage(message, &mut data) as u32 }
}

fn apply_to_hwnd(hwnd: HWND, style: &str, abgr: u32) -> bool {
    // Always revalidate the HWND and its class immediately before changing it.
    if !is_taskbar(hwnd) {
        return false;
    }
    apply_accent(hwnd, style, abgr)
}

pub(super) fn frost_menu(hwnd: HWND, finish: &str, color: u32) {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == std::process::id() {
        apply_accent(hwnd, finish, color);
    }
}

pub(super) fn clear_composition(hwnd: HWND) {
    frost_menu(hwnd, "normal", 0);
}

fn apply_accent(hwnd: HWND, style: &str, abgr: u32) -> bool {
    let Some(swca) = composition() else {
        return false;
    };
    let (accent_state, accent_flags, gradient_color) = match style {
        "clear" => (2, 2, 0),
        "translucent" => (2, 2, abgr),
        "blur" => (3, 2, abgr),
        "acrylic" => (
            4,
            2,
            if abgr >> 24 == 0 {
                abgr | 0x0100_0000
            } else {
                abgr
            },
        ),
        "opaque" => (1, 2, abgr | 0xFF00_0000),
        _ => (0, 0, 0),
    };
    let mut policy = AccentPolicy {
        accent_state,
        accent_flags,
        gradient_color,
        animation_id: 0,
    };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: (&mut policy as *mut AccentPolicy).cast(),
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe { swca(hwnd, &mut data) != 0 }
}

/// Cleans only the composition accent, not native shell preferences.
pub fn restore_backdrop() -> Result<(), String> {
    let bars = taskbars();
    if bars.is_empty() {
        return Err("Windows taskbar not available.".into());
    }
    let mut ok = true;
    for h in bars {
        ok &= apply_to_hwnd(h, "normal", 0);
    }
    if ok {
        Ok(())
    } else {
        Err("Windows rejected taskbar backdrop restoration.".into())
    }
}

pub(super) fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    (unsafe { DwmGetWindowAttribute(hwnd, 14, (&mut value as *mut u32).cast(), 4) } >= 0)
        && value != 0
}
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}
fn registry_location(key: NativePreference) -> (&'static str, &'static str) {
    use NativePreference::*;
    match key {
        Alignment => (EXPLORER_ADV, "TaskbarAl"),
        AutoHide => unreachable!("AppBar API, not registry"),
    }
}
fn open_key(subkey: &str, access: u32) -> Result<Key, u32> {
    let mut key = null_mut();
    let code = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide(subkey).as_ptr(),
            0,
            access,
            &mut key,
        )
    };
    if code == ERROR_SUCCESS && !key.is_null() {
        Ok(Key(key))
    } else {
        Err(code)
    }
}
fn read(key: NativePreference) -> Result<Option<u32>, String> {
    if key == NativePreference::AutoHide {
        return Ok(Some(u32::from(
            appbar(primary()?, ABM_GETSTATE, 0) & ABS_AUTOHIDE != 0,
        )));
    }
    let (subkey, name) = registry_location(key);
    let handle = match open_key(subkey, KEY_QUERY_VALUE) {
        Ok(key) => key,
        Err(ERROR_FILE_NOT_FOUND) => return Ok(None),
        Err(code) => return Err(format!("Read {name}: registry error {code}.")),
    };
    let mut kind = 0;
    let mut value = 0u32;
    let mut size = 4;
    let code = unsafe {
        RegQueryValueExW(
            handle.0,
            wide(name).as_ptr(),
            null_mut(),
            &mut kind,
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if code != ERROR_SUCCESS || size != 4 || kind != REG_DWORD || !key.valid(value) {
        return Err(format!(
            "Read {name}: unsupported registry type/value or error {code}."
        ));
    }
    Ok(Some(value))
}
pub fn read_native_preferences() -> NativePreferences {
    let mut prefs = NativePreferences::default();
    for key in NativePreference::ALL {
        match read(key) {
            Ok(value) => prefs.put(key, value),
            Err(error) => prefs.warnings.push(error),
        }
    }
    prefs
}
pub fn set_native_preference(key: NativePreference, value: u32) -> Result<(), String> {
    if !key.valid(value) {
        return Err("Invalid native preference value.".into());
    }
    if key == NativePreference::AutoHide {
        let hwnd = primary()?;
        let old = appbar(hwnd, ABM_GETSTATE, 0);
        let new = (old & !ABS_AUTOHIDE) | if value == 0 { 0 } else { ABS_AUTOHIDE };
        appbar(hwnd, ABM_SETSTATE, new);
        if appbar(hwnd, ABM_GETSTATE, 0) & ABS_AUTOHIDE != new & ABS_AUTOHIDE {
            return Err("Windows did not apply taskbar auto-hide.".into());
        }
        return Ok(());
    }
    let (subkey, name) = registry_location(key);
    let handle =
        open_key(subkey, KEY_SET_VALUE).map_err(|e| format!("Open {name}: registry error {e}."))?;
    let code = unsafe {
        RegSetValueExW(
            handle.0,
            wide(name).as_ptr(),
            0,
            REG_DWORD,
            (&value as *const u32).cast(),
            4,
        )
    };
    if code != ERROR_SUCCESS {
        return Err(format!("Write {name}: registry error {code}."));
    }
    if read(key)? != Some(value) {
        return Err(format!("Windows did not persist {name}."));
    }
    let section = wide("TraySettings");
    let mut result = 0;
    // The write has already succeeded even if Explorer is busy. Surface the
    // refresh failure honestly; the persisted preference may take effect later.
    if unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            section.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            100,
            &mut result,
        )
    } == 0
    {
        return Err(format!("{name} was saved, but Windows did not confirm refresh. It may apply after reopening Start or Explorer."));
    }
    Ok(())
}

/// Legacy recovery only: the saved rectangle is accepted solely on an exact
/// physical monitor identity match. No ordinary styling path changes work area.
pub fn display_key() -> Option<String> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of_val(&mi) as u32;
        if GetMonitorInfoW(monitor, &mut mi.monitorInfo) == 0 {
            return None;
        }
        let mut dev = DISPLAY_DEVICEW::default();
        dev.cb = std::mem::size_of_val(&dev) as u32;
        if EnumDisplayDevicesW(mi.szDevice.as_ptr(), 0, &mut dev, 1) == 0 {
            return None;
        }
        let r = mi.monitorInfo.rcMonitor;
        Some(format!(
            "{}:{:?}",
            String::from_utf16_lossy(&dev.DeviceID).trim_end_matches(char::from(0)),
            [r.left, r.top, r.right, r.bottom]
        ))
    }
}

pub fn recover_legacy(marker: &crate::taskbar::TaskbarRecoveryMarker) -> Result<(), String> {
    let hwnd = primary()?;
    if let Some(state) = marker.saved_appbar_state {
        let target = state & ABS_AUTOHIDE;
        let current = appbar(hwnd, ABM_GETSTATE, 0);
        if current & ABS_AUTOHIDE != target {
            appbar(hwnd, ABM_SETSTATE, (current & !ABS_AUTOHIDE) | target);
        }
        // Verify at the end. A failed AppBar call must never skip SW_SHOW.
    }
    if marker.native_taskbar_hidden {
        for bar in taskbars() {
            unsafe {
                let ex = GetWindowLongW(bar, GWL_EXSTYLE) as u32;
                if ex & WS_EX_TRANSPARENT != 0 {
                    SetWindowLongW(bar, GWL_EXSTYLE, (ex & !WS_EX_TRANSPARENT) as i32);
                }
                if zero_alpha(bar) {
                    SetLayeredWindowAttributes(bar, 0, 255, LWA_ALPHA);
                }
                ShowWindow(bar, SW_SHOW);
                SetWindowPos(
                    bar,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE
                        | SWP_NOSIZE
                        | SWP_NOZORDER
                        | SWP_SHOWWINDOW
                        | SWP_FRAMECHANGED
                        | SWP_NOACTIVATE,
                );
                InvalidateRect(bar, null(), 1);
            }
        }
    }
    let backdrop = restore_backdrop();
    if let Some([left, top, right, bottom]) = marker.saved_work_area {
        if marker.display.is_some() && marker.display == display_key() {
            let monitor =
                unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
                return Err("Legacy display unavailable.".into());
            }
            let r = info.rcMonitor;
            if left < r.left
                || top < r.top
                || right > r.right
                || bottom > r.bottom
                || left >= right
                || top >= bottom
            {
                return Err("Legacy work-area rectangle invalid; recovery marker retained.".into());
            }
            let mut saved = RECT {
                left,
                top,
                right,
                bottom,
            };
            // Sole permitted SPI_SETWORKAREA mutation: undo an older build's
            // persisted reclamation, never reclaim or alter a current layout.
            if unsafe {
                SystemParametersInfoW(
                    SPI_SETWORKAREA,
                    0,
                    (&mut saved as *mut RECT).cast(),
                    SPIF_SENDCHANGE,
                )
            } == 0
            {
                return Err("Windows rejected legacy work-area restoration.".into());
            }
            let mut actual = RECT::default();
            if unsafe {
                SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut actual as *mut RECT).cast(), 0)
            } == 0
                || [actual.left, actual.top, actual.right, actual.bottom]
                    != [left, top, right, bottom]
            {
                return Err("Work area verification failed".into());
            }
        } else {
            return Err(
                "Original display no longer matches; restart Explorer and inspect recovery marker."
                    .into(),
            );
        }
    }
    backdrop?;
    if !verified(marker) {
        return Err("Explorer restoration pending".into());
    }
    Ok(())
}
fn zero_alpha(h: HWND) -> bool {
    let (mut alpha, mut flags) = (255, 0);
    unsafe {
        GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0
            && GetLayeredWindowAttributes(h, null_mut(), &mut alpha, &mut flags) != 0
            && flags & LWA_ALPHA != 0
            && alpha == 0
    }
}
pub(super) fn verified(m: &crate::taskbar::TaskbarRecoveryMarker) -> bool {
    let Ok(h) = primary() else { return false };
    m.saved_appbar_state
        .is_none_or(|state| appbar(h, ABM_GETSTATE, 0) & ABS_AUTOHIDE == state & ABS_AUTOHIDE)
        && taskbars().into_iter().chain([h]).all(|bar| unsafe {
            IsWindowVisible(bar) != 0
                && GetWindowLongW(bar, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT == 0
                && !zero_alpha(bar)
        })
}
