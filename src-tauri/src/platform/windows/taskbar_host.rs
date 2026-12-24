//! Windows 11 Floating Island Taskbar Host, Safe Native Taskbar Hide/Restore Failsafe,
//! Real Running App Enumeration, Cached Shell Icon Extraction (PNG Data URLs),
//! DWM Acrylic Backdrop for Start Menu, Safe Shell Alignment, Start Menu `.lnk` Discovery,
//! `Alt+Space` Global Hotkey, Quick System Status, and Safe Power Actions.
//!
//! Safety invariants:
//! - ZERO DLL injection into `explorer.exe`.
//! - ZERO `SetWindowRgn` calls.
//! - Triple-failsafe native taskbar restoration (`ShowWindow(SW_SHOW)`) on disable, tray click,
//!   Settings button, app quit, `Drop`, and panic guard.
//! - All Windows-only calls stay strictly inside `platform/windows/`.

use base64::Engine as _;
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    ffi::{c_void, OsStr},
    fs,
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex, OnceLock,
    },
};
use tauri::AppHandle;
use windows::Win32::{
    Media::Audio::{
        eMultimedia, eRender, Endpoints::IAudioEndpointVolume, IMMDeviceEnumerator,
        MMDeviceEnumerator,
    },
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
    },
};
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{
            CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush,
            GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MonitorFromWindow, SelectObject,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HMONITOR,
            MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
        },
        System::{
            Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
            Registry::{
                RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
                HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD,
            },
            Threading::{
                GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD,
                KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOD_ALT, MOD_NOREPEAT,
                SetFocus, VK_LBUTTON, VK_LWIN, VK_MENU, VK_RBUTTON, VK_RWIN,
            },
            Shell::{
                SHAppBarMessage, SHGetFileInfoW, SHParseDisplayName, ShellExecuteW, ABM_GETSTATE,
                ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
                SHGFI_PIDL,
            },
            WindowsAndMessaging::{
                CallNextHookEx, DestroyIcon, DispatchMessageW, DrawIconEx, EnumWindows,
                FindWindowW, GetClassNameW, GetCursorPos, GetForegroundWindow, GetMessageW,
                GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW,
                GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
                PeekMessageW, PostMessageW, SendMessageTimeoutW, SetForegroundWindow,
                SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, SetWindowsHookExW,
                ShowWindow, SwitchToThisWindow, LWA_ALPHA,
                SystemParametersInfoW, TranslateMessage, UnhookWindowsHookEx, DI_MASK, DI_NORMAL,
                GWL_EXSTYLE, GW_OWNER, HHOOK, HICON, HWND_BROADCAST, HWND_TOPMOST, KBDLLHOOKSTRUCT,
                MSG, PM_NOREMOVE, SMTO_ABORTIFHUNG, SPIF_SENDCHANGE, SPI_SETWORKAREA,
                SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
                SWP_SHOWWINDOW, SW_HIDE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNA,
                SW_SHOWNORMAL, WH_KEYBOARD_LL, WM_CLOSE, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP,
                WM_SETTINGCHANGE, WM_SYSKEYDOWN, WM_SYSKEYUP, WS_EX_APPWINDOW, WS_EX_LAYERED,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
            },
        },
    },
};

const WCA_ACCENT_POLICY: u32 = 19;
const ACCENT_DISABLED: u32 = 0;
const ACCENT_ENABLE_GRADIENT: u32 = 1;
const ACCENT_ENABLE_TRANSPARENTGRADIENT: u32 = 2;
const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;
const ACCENT_FLAG_DRAW_ALL_BORDERS: u32 = 2;

const DWMWA_CLOAKED: u32 = 14;
const SW_SHOWNOACTIVATE: i32 = 4;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWMSBT_NONE: u32 = 1;
const DWMSBT_TRANSIENTWINDOW: u32 = 3;

const EXPLORER_ADV_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const TASKBAR_AL_VALUE: &str = "TaskbarAl";

const HOTKEY_START_DRAWER: i32 = 0x51B1;
const VK_SPACE_KEY: u32 = 0x20;
const VK_F24_MASK: u16 = 0x87;
const LLKHF_INJECTED_MASK: u32 = 0x10 | 0x02;
const INPUT_TAG: usize = 0x5354574e;
const MAX_ICON_CACHE: usize = 512;

/// Resting height (in logical DIPs) of the Floating/Docked Island Taskbar window (96 DIP cuts
/// transparent swapchain pixels by ~64% vs 268 DIP; expands to `ISLAND_POPOVER_HEIGHT` only
/// while a context menu, grouped-window list, or `^` tray popover is open).
pub const ISLAND_WINDOW_HEIGHT: i32 = 96;
pub const DOCKED_WINDOW_HEIGHT: i32 = 96;
pub const ISLAND_POPOVER_HEIGHT: i32 = 268;
pub const ISLAND_BOTTOM_MARGIN: i32 = 0;
pub const ISLAND_PILL_HEIGHT: i32 = 58;

/// Returns the logical DIP height for the Island Taskbar HWND based on whether a popover/menu is open.
pub fn taskbar_window_height(popover_open: bool) -> i32 {
    if popover_open {
        ISLAND_POPOVER_HEIGHT
    } else {
        ISLAND_WINDOW_HEIGHT
    }
}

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

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
    fn GetLocalTime(lp_system_time: *mut SystemTime);
}

#[link(name = "user32")]
extern "system" {
    fn LockWorkStation() -> BOOL;
    fn GetDpiForWindow(hwnd: HWND) -> u32;
}

#[link(name = "powrprof")]
extern "system" {
    fn SetSuspendState(hibernate: u8, force: u8, wakeup_events_disabled: u8) -> u8;
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: HWND,
        dw_attribute: u32,
        pv_attribute: *const c_void,
        cb_attribute: u32,
    ) -> i32;
    fn DwmGetWindowAttribute(
        hwnd: HWND,
        dw_attribute: u32,
        pv_attribute: *mut c_void,
        cb_attribute: u32,
    ) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn GetUserNameW(lp_buffer: *mut u16, pcb_buffer: *mut u32) -> BOOL;
}

#[link(name = "wininet")]
extern "system" {
    fn InternetGetConnectedState(lpdw_flags: *mut u32, dw_reserved: u32) -> BOOL;
}

static SWCA_FN: OnceLock<Option<SetWindowCompositionAttributeFn>> = OnceLock::new();
static NATIVE_TASKBAR_HIDDEN: AtomicBool = AtomicBool::new(false);
static HIDDEN_TRAY_HWND: AtomicUsize = AtomicUsize::new(0);
static NEXT_OVERFLOW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
static OVERFLOW_CLEANUP: Mutex<Option<TrayStyle>> = Mutex::new(None);
static OVERFLOW_KEEP_VISIBLE_GEN: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static WINKEY_DEBUG: OnceLock<bool> = OnceLock::new();
static WORK_AREA_RECLAIMED: AtomicBool = AtomicBool::new(false);
static ORIGINAL_APPBAR: Mutex<Option<u32>> = Mutex::new(None);

fn appbar(hwnd: HWND, message: u32, state: u32) -> u32 {
    let mut data = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        lParam: state as isize,
        ..Default::default()
    };
    unsafe { SHAppBarMessage(message, &mut data) as u32 }
}

pub fn seed_appbar(state: u32) {
    ORIGINAL_APPBAR
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert(state);
}

pub fn saved_appbar() -> Option<u32> {
    *ORIGINAL_APPBAR.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn display_key() -> Option<String> {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW, MONITORINFOEXW};
    unsafe {
        let h = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of_val(&mi) as u32;
        if GetMonitorInfoW(h, &mut mi.monitorInfo) == 0 {
            return None;
        }
        let mut dev = DISPLAY_DEVICEW::default();
        dev.cb = std::mem::size_of_val(&dev) as u32;
        if EnumDisplayDevicesW(mi.szDevice.as_ptr(), 0, &mut dev, 1) == 0 {
            return None;
        }
        Some(format!(
            "{}:{:?}",
            String::from_utf16_lossy(&dev.DeviceID).trim_end_matches(char::from(0)),
            primary_monitor_rect()
        ))
    }
}
static ORIGINAL_WORK_AREA: Mutex<Option<([i32; 4], String)>> = Mutex::new(None);
static PANIC_HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);
static ICON_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

/// RAII guard for per-thread COM initialization (balanced `CoInitializeEx` / `CoUninitialize`).
pub struct ComThreadGuard {
    initialized: bool,
}

impl ComThreadGuard {
    pub fn new() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            initialized: hr.is_ok(),
        }
    }
}

impl Drop for ComThreadGuard {
    fn drop(&mut self) {
        if self.initialized {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn load_set_window_composition_attribute() -> Option<SetWindowCompositionAttributeFn> {
    *SWCA_FN.get_or_init(|| unsafe {
        let user32 = wide_null("user32.dll");
        let hmod = GetModuleHandleW(user32.as_ptr());
        if hmod.is_null() {
            return None;
        }
        let proc_name = b"SetWindowCompositionAttribute\0";
        let sym = GetProcAddress(hmod, proc_name.as_ptr());
        if sym.is_null() {
            None
        } else {
            Some(std::mem::transmute::<
                *mut c_void,
                SetWindowCompositionAttributeFn,
            >(sym))
        }
    })
}

/// Finds the primary monitor's `Shell_TrayWnd` (where the Floating Island Taskbar lives).
/// Secondary monitors (`Shell_SecondaryTrayWnd`) do not have an Island replacement and are
/// intentionally left untouched.
fn find_primary_taskbar_hwnd() -> Option<HWND> {
    unsafe {
        let primary_cls = wide_null("Shell_TrayWnd");
        let primary = FindWindowW(primary_cls.as_ptr(), null());
        if primary.is_null() {
            None
        } else {
            Some(primary)
        }
    }
}

/// Pure rectangle helper that extends the primary monitor's work area bottom to the full
/// monitor bottom (reclaiming the hidden taskbar gap) while preserving left/top/right bounds.
pub fn compute_reclaimed_work_area(mon_rect: [i32; 4], orig_work: [i32; 4]) -> [i32; 4] {
    [
        orig_work[0],
        orig_work[1],
        orig_work[2].max(orig_work[0] + 1),
        mon_rect[3].max(orig_work[3]),
    ]
}

/// Seeds the saved original primary work area `[left, top, right, bottom]` from a crash-recovery
/// marker so a relaunch after an unclean exit can still restore the exact pre-reclaim rect.
pub fn seed_saved_work_area(rect: [i32; 4]) {
    if rect[2] > rect[0] && rect[3] > rect[1] {
        let mut g = ORIGINAL_WORK_AREA.lock().unwrap_or_else(|e| e.into_inner());
        if g.is_none() {
            *g = display_key().map(|key| (rect, key));
        }
        WORK_AREA_RECLAIMED.store(true, Ordering::Release);
    }
}

/// Returns the saved original primary work area `[left, top, right, bottom]` if currently captured.
pub fn current_saved_work_area() -> Option<[i32; 4]> {
    ORIGINAL_WORK_AREA
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|(_, key)| display_key().as_ref() == Some(key))
        .map(|v| v.0)
}

/// Returns whether we have currently reclaimed the primary monitor's bottom taskbar work area.
pub fn is_work_area_reclaimed() -> bool {
    WORK_AREA_RECLAIMED.load(Ordering::Acquire)
}

/// Captures the exact original primary monitor `rcWork` (if not already saved) and expands
/// `SPI_SETWORKAREA` (`SPIF_SENDCHANGE`) to the full monitor height so maximized windows extend
/// cleanly to the bottom edge with zero empty gap.
pub fn reclaim_primary_work_area(persist: impl FnOnce() -> bool) -> Option<[i32; 4]> {
    ensure_panic_restore_hook();
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if hmon.is_null() {
            return current_saved_work_area();
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: RECT::default(),
            rcWork: RECT::default(),
            dwFlags: 0,
        };
        if GetMonitorInfoW(hmon, &mut mi) == 0 {
            return current_saved_work_area();
        }
        let mon = [
            mi.rcMonitor.left,
            mi.rcMonitor.top,
            mi.rcMonitor.right,
            mi.rcMonitor.bottom,
        ];
        let cur_work = [
            mi.rcWork.left,
            mi.rcWork.top,
            mi.rcWork.right,
            mi.rcWork.bottom,
        ];
        let orig = {
            let mut g = ORIGINAL_WORK_AREA.lock().unwrap_or_else(|e| e.into_inner());
            let key = display_key()?;
            if let Some((existing, _)) = g.as_ref().filter(|(_, k)| *k == key) {
                *existing
            } else {
                *g = Some((cur_work, key));
                cur_work
            }
        };
        let hwnd = find_primary_taskbar_hwnd()?;
        let state = appbar(hwnd, ABM_GETSTATE, 0);
        seed_appbar(state);
        if !persist() {
            return None;
        }
        WORK_AREA_RECLAIMED.store(true, Ordering::Release);
        if state & ABS_AUTOHIDE == 0 {
            appbar(hwnd, ABM_SETSTATE, ABS_AUTOHIDE);
        }
        let target = compute_reclaimed_work_area(mon, orig);
        if cur_work != target || state & ABS_AUTOHIDE == 0 {
            let mut rc = RECT {
                left: target[0],
                top: target[1],
                right: target[2],
                bottom: target[3],
            };
            if SystemParametersInfoW(
                SPI_SETWORKAREA,
                0,
                (&mut rc as *mut RECT).cast(),
                SPIF_SENDCHANGE,
            ) == 0
            {
                return None;
            }
        }
        Some(orig)
    }
}

/// Restores the exact saved original primary monitor `rcWork` via `SPI_SETWORKAREA`
/// (`SPIF_SENDCHANGE`). Safe to call repeatedly.
fn restore_primary_work_area() -> bool {
    let saved = current_saved_work_area();
    WORK_AREA_RECLAIMED.store(false, Ordering::Release);
    if let Some(orig) = saved {
        if orig[2] > orig[0] && orig[3] > orig[1] {
            let mut rc = RECT {
                left: orig[0],
                top: orig[1],
                right: orig[2],
                bottom: orig[3],
            };
            unsafe {
                if SystemParametersInfoW(
                    SPI_SETWORKAREA,
                    0,
                    (&mut rc as *mut RECT).cast(),
                    SPIF_SENDCHANGE,
                ) == 0
                {
                    return false;
                }
            }
        }
    }
    true
}

/// Installs a one-time panic hook that restores the native Windows taskbar and original work area
/// if the process ever panics while either is modified.
fn ensure_panic_restore_hook() {
    if PANIC_HOOK_INSTALLED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if NATIVE_TASKBAR_HIDDEN.load(Ordering::Acquire)
                || OVERFLOW_KEEP_VISIBLE_GEN.load(Ordering::Acquire) != 0
                || WORK_AREA_RECLAIMED.load(Ordering::Acquire)
            {
                restore_native_taskbar();
            }
            prev(info);
        }));
    }
}

/// Safely hides or shows ONLY the primary native Windows 11 taskbar (`Shell_TrayWnd`)
/// using `ShowWindow`. Returns whether the native primary taskbar is currently hidden by us.
pub fn set_native_taskbar_visible(visible: bool) -> bool {
    if !visible {
        ensure_panic_restore_hook();
        if OVERFLOW_KEEP_VISIBLE_GEN.load(Ordering::Acquire) != 0 {
            return true;
        }
        if let Some(hwnd) = find_primary_taskbar_hwnd() {
            unsafe {
                ShowWindow(hwnd, SW_HIDE);
            }
            HIDDEN_TRAY_HWND.store(hwnd as usize, Ordering::Release);
            NATIVE_TASKBAR_HIDDEN.store(true, Ordering::Release);
            true
        } else {
            HIDDEN_TRAY_HWND.store(0, Ordering::Release);
            NATIVE_TASKBAR_HIDDEN.store(false, Ordering::Release);
            false
        }
    } else {
        if NATIVE_TASKBAR_HIDDEN.load(Ordering::Acquire) {
            restore_native_taskbar();
        }
        false
    }
}

// Retain the original snapshot through every mode switch until Explorer is restored.
fn restore_appbar(hwnd: HWND) -> bool {
    WORK_AREA_RECLAIMED.store(false, Ordering::Release);
    let Some(saved) = saved_appbar() else {
        return true;
    };
    let target = saved & ABS_AUTOHIDE;
    for _ in 0..3 {
        appbar(hwnd, ABM_SETSTATE, target);
        if appbar(hwnd, ABM_GETSTATE, 0) & ABS_AUTOHIDE == target {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}

/// Restores saved AppBar auto-hide state and `SPI_SETWORKAREA` WITHOUT leaving
/// `Shell_TrayWnd` visible. Used when switching from Floating+Reclaim to Floating(no-reclaim)
/// or Docked Glass while keeping our custom Taskbar active (zero double taskbar).
pub fn restore_work_area_only() -> bool {
    let Some(hwnd) = find_primary_taskbar_hwnd() else {
        return false;
    };
    let _cleanup = OVERFLOW_CLEANUP.lock().unwrap_or_else(|e| e.into_inner());
    let appbar_ok = restore_appbar(hwnd);
    if OVERFLOW_KEEP_VISIBLE_GEN.load(Ordering::Acquire) == 0 {
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
    HIDDEN_TRAY_HWND.store(hwnd as usize, Ordering::Release);
    NATIVE_TASKBAR_HIDDEN.store(true, Ordering::Release);
    appbar_ok && restore_primary_work_area()
}

/// Reconciles native primary taskbar visibility after `explorer.exe` restarts or reappearing
/// `Shell_TrayWnd` handles. Returns `true` if `is_native_taskbar_hidden()` changed.
pub fn reconcile_native_taskbar_visibility(should_hide: bool) -> bool {
    let was_hidden = NATIVE_TASKBAR_HIDDEN.load(Ordering::Acquire);
    if !should_hide {
        if was_hidden {
            restore_native_taskbar();
            return true;
        }
        return false;
    }

    match find_primary_taskbar_hwnd() {
        Some(hwnd) => {
            if OVERFLOW_KEEP_VISIBLE_GEN.load(Ordering::Acquire) != 0 {
                return false;
            }
            let tracked = HIDDEN_TRAY_HWND.load(Ordering::Acquire);
            let visible_now = unsafe { IsWindowVisible(hwnd) != 0 };
            if visible_now || tracked != (hwnd as usize) || !was_hidden {
                ensure_panic_restore_hook();
                if WORK_AREA_RECLAIMED.load(Ordering::Acquire)
                    && saved_appbar().is_some()
                    && appbar(hwnd, ABM_GETSTATE, 0) & ABS_AUTOHIDE == 0
                {
                    appbar(hwnd, ABM_SETSTATE, ABS_AUTOHIDE);
                }
                unsafe {
                    ShowWindow(hwnd, SW_HIDE);
                }
                HIDDEN_TRAY_HWND.store(hwnd as usize, Ordering::Release);
                NATIVE_TASKBAR_HIDDEN.store(true, Ordering::Release);
            }
            !was_hidden
        }
        None => {
            HIDDEN_TRAY_HWND.store(0, Ordering::Release);
            NATIVE_TASKBAR_HIDDEN.store(false, Ordering::Release);
            was_hidden
        }
    }
}

/// Returns true if we are currently hiding the native Windows taskbar.
pub fn is_native_taskbar_hidden() -> bool {
    NATIVE_TASKBAR_HIDDEN.load(Ordering::Acquire)
}

pub fn rescue_secondary() {
    unsafe {
        EnumWindows(Some(restore_secondary_tray_cb), 0);
    }
}
unsafe extern "system" fn restore_secondary_tray_cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    if hwnd.is_null() {
        return 1;
    }
    let mut cls_buf = [0u16; 64];
    let len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
    if len > 0 {
        let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
        if cls == "Shell_SecondaryTrayWnd" && IsWindowVisible(hwnd) == 0 {
            let _ = apply_to_hwnd(hwnd, "normal", 0);
            ShowWindow(hwnd, SW_SHOW);
            let _ = InvalidateRect(hwnd, null(), 1);
        }
    }
    1
}

/// Restore our primary taskbar and matching work area. Secondary bars are untouched except during explicit rescue.
/// Never relies on cached HWNDs or in-memory `was_hidden` flags.
pub fn restore_native_taskbar() -> bool {
    let mut saved = OVERFLOW_CLEANUP.lock().unwrap_or_else(|e| e.into_inner());
    let style_ok = finish_overflow(&mut saved);
    let Some(hwnd) = find_primary_taskbar_hwnd() else {
        return false;
    };
    let appbar_ok = restore_appbar(hwnd);
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
        );
        InvalidateRect(hwnd, null(), 1);

        if IsWindowVisible(hwnd) == 0 {
            return false;
        }
    }
    if !appbar_ok || !restore_primary_work_area() || !style_ok {
        return false;
    }
    *ORIGINAL_APPBAR.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ORIGINAL_WORK_AREA.lock().unwrap_or_else(|e| e.into_inner()) = None;
    HIDDEN_TRAY_HWND.store(0, Ordering::Release);
    NATIVE_TASKBAR_HIDDEN.store(false, Ordering::Release);
    true
}

/// Applies the requested composition style (`normal`, `clear`, `blur`, `acrylic`, `opaque`)
/// and packed `0xAABBGGRR` color to a single HWND.
fn apply_to_hwnd(hwnd: HWND, style: &str, abgr: u32) -> bool {
    let Some(swca) = load_set_window_composition_attribute() else {
        return false;
    };
    let (accent_state, accent_flags, gradient_color) = match style {
        "clear" => (
            ACCENT_ENABLE_TRANSPARENTGRADIENT,
            ACCENT_FLAG_DRAW_ALL_BORDERS,
            0x0000_0000,
        ),
        "blur" => (ACCENT_ENABLE_BLURBEHIND, ACCENT_FLAG_DRAW_ALL_BORDERS, abgr),
        "acrylic" => {
            let safe_abgr = if (abgr >> 24) == 0 {
                abgr | 0x0100_0000
            } else {
                abgr
            };
            (
                ACCENT_ENABLE_ACRYLICBLURBEHIND,
                ACCENT_FLAG_DRAW_ALL_BORDERS,
                safe_abgr,
            )
        }
        "opaque" => (
            ACCENT_ENABLE_GRADIENT,
            ACCENT_FLAG_DRAW_ALL_BORDERS,
            abgr | 0xFF00_0000,
        ),
        _ => (ACCENT_DISABLED, 0, 0),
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

    unsafe {
        let ok = swca(hwnd, &mut data) != 0;
        if accent_state == ACCENT_DISABLED {
            let _ = InvalidateRect(hwnd, null(), 1);
        }
        ok
    }
}

/// Applies real native Win32 DWM rounded corners + glass finish (`clear`, `blur`, `acrylic`,
/// `opaque`) directly to our `start-drawer` HWND.
pub fn apply_start_drawer_backdrop(hwnd: usize, style: &str, abgr: u32) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd as HWND;
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
    match style {
        "clear" => {
            unsafe {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&none as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
            }
            let _ = apply_to_hwnd(h, "normal", 0);
        }
        "opaque" => {
            unsafe {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&none as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
            }
            let _ = apply_to_hwnd(h, "normal", 0);
        }
        "blur" => {
            unsafe {
                let none = DWMSBT_NONE;
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&none as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
            }
            let _ = apply_to_hwnd(h, "blur", abgr);
        }
        _ => {
            let dwm_hr = unsafe {
                let backdrop = DWMSBT_TRANSIENTWINDOW;
                DwmSetWindowAttribute(
                    h,
                    DWMWA_SYSTEMBACKDROP_TYPE,
                    (&backdrop as *const u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                )
            };
            if dwm_hr < 0 {
                let _ = apply_to_hwnd(h, "acrylic", abgr);
            }
        }
    }
}

pub fn is_click_through(hwnd: usize) -> bool {
    unsafe { GetWindowLongPtrW(hwnd as HWND, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0 }
}

// Preserve a preexisting layered window, adding the layered style when
// required for cross-process transparent hit testing (as in Tao).
static ADDED_LAYER: AtomicUsize = AtomicUsize::new(0);

fn island_style(h: HWND, ex: u32, pass: bool) -> u32 {
    let base = crate::platform::windows::window::sanitize_overlay_exstyle(ex | WS_EX_NOACTIVATE);
    if pass {
        if ex & WS_EX_LAYERED == 0 {
            ADDED_LAYER.store(h as usize, Ordering::Release);
        }
        base | WS_EX_TRANSPARENT | WS_EX_LAYERED
    } else if ADDED_LAYER.swap(0, Ordering::AcqRel) == h as usize {
        base & !(WS_EX_TRANSPARENT | WS_EX_LAYERED)
    } else {
        base & !WS_EX_TRANSPARENT
    }
}

/// Toggles `WS_EX_TRANSPARENT` cleanly on the Taskbar Island HWND (zero `SetWindowRgn`) so
/// bottom app controls stay 100% clickable while the Floating Island is retracted to its slim
/// bottom trigger strip.
pub fn set_island_click_through(hwnd: usize, click_through: bool) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd as HWND;
    unsafe {
        if IsWindow(h) == 0 {
            return;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let has_trans = (ex & WS_EX_TRANSPARENT) != 0;
        if has_trans == click_through {
            return;
        }
        let next_ex = island_style(h, ex, click_through);
        SetWindowLongPtrW(h, GWL_EXSTYLE, next_ex as isize);
        SetWindowPos(
            h,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

pub fn pointer_pressed() -> bool {
    unsafe { GetAsyncKeyState(VK_LBUTTON as i32) < 0 || GetAsyncKeyState(VK_RBUTTON as i32) < 0 }
}

/// Returns the current physical cursor position `(x, y)` via `GetCursorPos`.
pub fn cursor_pos() -> Option<(i32, i32)> {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) != 0 {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }
}

/// Full-width 7 DIP bottom-edge wake band across the entire primary monitor width.
/// Keeps everything above `monitor.bottom - scaled(7)` strictly click-through while retracted.
pub fn island_slim_trigger_hit(cursor_x: i32, cursor_y: i32, mon: [i32; 4], dpi: u32) -> bool {
    let strip_h = scale_dip(7, dpi).max(1).min(mon[3].max(1));
    let left = mon[0];
    let right = mon[0].saturating_add(mon[2].max(1));
    let bottom = mon[1].saturating_add(mon[3].max(1));
    let top = bottom - strip_h;
    cursor_x >= left && cursor_x < right && cursor_y >= top && cursor_y < bottom
}

// WebView client coordinates in physical pixels: left, top, right, bottom, radius.
fn surface_hit(x: f64, y: f64, [l, t, r, b, radius]: [f64; 5]) -> bool {
    if x < l || x >= r || y < t || y >= b {
        return false;
    }
    let dx = (radius - (x - l).min(r - x)).max(0.0);
    let dy = (radius - (y - t).min(b - y)).max(0.0);
    dx * dx + dy * dy <= radius * radius
}

pub fn cursor_over_surfaces(hwnd: usize, surfaces: &[[f64; 5]]) -> bool {
    let Some((x, y)) = cursor_pos() else {
        return false;
    };
    let mut rc = RECT::default();
    if unsafe { GetWindowRect(hwnd as HWND, &mut rc) } == 0 {
        return false;
    }
    surfaces
        .iter()
        .any(|&rect| surface_hit((x - rc.left) as f64, (y - rc.top) as f64, rect))
}

/// Returns whether the cursor is currently inside the primary monitor's slim trigger strip.
pub fn is_cursor_in_slim_trigger(hwnd: usize) -> bool {
    let Some((cx, cy)) = cursor_pos() else {
        return false;
    };
    let dpi = if hwnd != 0 {
        window_dpi(hwnd as HWND)
    } else {
        96
    };
    let mon = primary_monitor_rect();
    island_slim_trigger_hit(cx, cy, mon, dpi)
}

/// Returns true when the cursor is within `band_dip` logical pixels of the primary monitor's bottom edge.
pub fn is_cursor_near_bottom_edge(hwnd: usize, band_dip: i32) -> bool {
    let mut pt = POINT { x: 0, y: 0 };
    if unsafe { GetCursorPos(&mut pt) } == 0 {
        return false;
    }
    let dpi = if hwnd != 0 {
        window_dpi(hwnd as HWND)
    } else {
        96
    };
    let mon = primary_monitor_rect();
    let band_px = scale_dip(band_dip.max(16), dpi);
    pt.y >= mon[1] + mon[3] - band_px
}

/// Converts a logical DIP measurement to physical pixels for a given Win32 DPI (`96..=384`).
pub fn scale_dip(dip: i32, dpi: u32) -> i32 {
    let safe_dpi = dpi.clamp(96, 384);
    ((dip as f64) * (safe_dpi as f64 / 96.0)).round() as i32
}

fn window_dpi(hwnd: HWND) -> u32 {
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi >= 96 {
        dpi
    } else {
        96
    }
}

/// Pure DIP-aware geometry solver for the Floating Island Taskbar window `[x, y, width, height]`
/// at its resting height (`96 DIP`).
pub fn compute_island_rect(mon: [i32; 4], shape: &str, dpi: u32) -> [i32; 4] {
    compute_island_rect_for_popover(mon, shape, dpi, false)
}

/// Pure DIP-aware geometry solver for the Island Taskbar window `[x, y, width, height]`,
/// expanding from `96 DIP` (resting) to `268 DIP` only while a popover or context menu is open.
pub fn compute_island_rect_for_popover(
    mon: [i32; 4],
    shape: &str,
    dpi: u32,
    popover_open: bool,
) -> [i32; 4] {
    let max_w = mon[2].max(1);
    let max_h = mon[3].max(1);
    let (width, bottom_margin) = match shape {
        "compact" => {
            let side = scale_dip(48, dpi);
            let min_w = scale_dip(520, dpi).min(max_w);
            let max_clamped = scale_dip(820, dpi).min(max_w);
            let avail = (max_w - side).max(min_w);
            (
                avail.clamp(min_w, max_clamped.max(min_w)),
                scale_dip(ISLAND_BOTTOM_MARGIN, dpi),
            )
        }
        "docked" => (max_w, 0),
        _ => {
            let side = scale_dip(40, dpi);
            let min_w = scale_dip(640, dpi).min(max_w);
            let max_clamped = scale_dip(1120, dpi).min(max_w);
            let avail = (max_w - side).max(min_w);
            (
                avail.clamp(min_w, max_clamped.max(min_w)),
                scale_dip(ISLAND_BOTTOM_MARGIN, dpi),
            )
        }
    };
    let logical_h = taskbar_window_height(popover_open);
    let height = scale_dip(logical_h, dpi).min(max_h);
    let x = mon[0] + ((max_w - width) / 2).max(0);
    let y = mon[1] + (max_h - height - bottom_margin).max(0);
    [x, y, width, height]
}

/// Pure DIP-aware geometry solver for the Start Drawer window `[x, y, width, height]`,
/// always clamped inside the target monitor / work area.
pub fn compute_start_drawer_rect(
    area: [i32; 4],
    logical_width: i32,
    logical_height: i32,
    island_active: bool,
    dpi: u32,
) -> [i32; 4] {
    let pad = scale_dip(16, dpi);
    let max_w = (area[2] - pad).max(240).min(area[2].max(1));
    let max_h = (area[3] - pad * 2).max(240).min(area[3].max(1));
    let width = scale_dip(logical_width, dpi).clamp(240.min(max_w), max_w);
    let height = scale_dip(logical_height, dpi).clamp(240.min(max_h), max_h);
    let gap = scale_dip(14, dpi);
    let x = area[0] + ((area[2] - width) / 2).max(0);
    let raw_y = if island_active {
        let clearance = scale_dip(ISLAND_BOTTOM_MARGIN + ISLAND_PILL_HEIGHT, dpi) + gap;
        area[1] + area[3] - clearance - height
    } else {
        area[1] + area[3] - gap - height
    };
    let min_y = area[1] + pad.min((area[3] - height).max(0));
    let max_y = area[1] + (area[3] - height).max(0);
    let y = raw_y.clamp(min_y.min(max_y), max_y);
    [x, y, width, height]
}

/// Returns the primary monitor full bounds `[x, y, width, height]` in physical pixels.
pub fn primary_monitor_rect() -> [i32; 4] {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if !hmon.is_null() {
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                rcMonitor: RECT::default(),
                rcWork: RECT::default(),
                dwFlags: 0,
            };
            if GetMonitorInfoW(hmon, &mut mi) != 0 {
                let w = (mi.rcMonitor.right - mi.rcMonitor.left).max(1);
                let h = (mi.rcMonitor.bottom - mi.rcMonitor.top).max(1);
                return [mi.rcMonitor.left, mi.rcMonitor.top, w, h];
            }
        }
    }
    [0, 0, 1920, 1080]
}

/// Positions the Floating Living-Glass Island Taskbar at the bottom center of the primary
/// monitor with `WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE` and generous top
/// transparent headroom for the liquid-glass hover wave, tooltip pill, and context menu.
pub fn position_and_show_taskbar_island(hwnd: usize, shape: &str) -> bool {
    if hwnd == 0 {
        return false;
    }
    let h = hwnd as HWND;
    let dpi = window_dpi(h);
    let mon = primary_monitor_rect();
    let [x, y, width, height] = compute_island_rect(mon, shape, dpi);
    unsafe {
        if IsWindow(h) == 0 {
            return false;
        }
        crate::platform::windows::window::apply_borderless_transparent_hwnd(h);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let next_ex = island_style(h, ex, true);
        SetWindowLongPtrW(h, GWL_EXSTYLE, next_ex as isize);
        let positioned = SetWindowPos(
            h,
            HWND_TOPMOST,
            x,
            y,
            width,
            height,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        ) != 0;
        ShowWindow(h, SW_SHOWNA);
        positioned && IsWindowVisible(h) != 0
    }
}

/// Dynamically resizes the Island Taskbar HWND between `96 DIP` (resting) and `268 DIP`
/// (popover/context-menu open) without stealing focus.
pub fn set_taskbar_island_popover_height(hwnd: usize, shape: &str, popover_open: bool) -> bool {
    if hwnd == 0 {
        return false;
    }
    let h = hwnd as HWND;
    let dpi = window_dpi(h);
    let mon = primary_monitor_rect();
    let [x, y, width, height] = compute_island_rect_for_popover(mon, shape, dpi, popover_open);
    unsafe {
        if IsWindow(h) == 0 {
            return false;
        }
        SetWindowPos(
            h,
            HWND_TOPMOST,
            x,
            y,
            width,
            height,
            SWP_NOACTIVATE | SWP_NOZORDER,
        ) != 0
    }
}

/// Hides the Floating Island Taskbar window cleanly.
pub fn hide_taskbar_island(hwnd: usize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        ShowWindow(hwnd as HWND, SW_HIDE);
    }
}

pub fn drawer_visible(hwnd: usize) -> bool {
    hwnd != 0 && unsafe { IsWindowVisible(hwnd as HWND) != 0 }
}

pub fn drawer_focused(hwnd: usize) -> bool {
    hwnd != 0 && unsafe { GetForegroundWindow() as usize == hwnd }
}

pub fn external_foreground() -> Option<(usize, u32)> {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        if GetWindowThreadProcessId(h, &mut pid) == 0
            || pid == std::process::id()
            || find_primary_taskbar_hwnd() == Some(h)
        {
            return None;
        }
        Some((h as usize, pid))
    }
}

fn foreground_unlock_input() -> INPUT {
    key_input(VK_MENU, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP)
}

fn focus_start_drawer(h: HWND) {
    use windows_sys::Win32::{
        System::Threading::AttachThreadInput, UI::WindowsAndMessaging::BringWindowToTop,
    };
    // The swallowed Win press did not grant foreground permission. Never send Alt down.
    inject_keys(&[foreground_unlock_input()]);
    unsafe {
        let drawer = GetWindowThreadProcessId(h, null_mut());
        let fg = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        let attached = fg != 0 && fg != drawer && AttachThreadInput(drawer, fg, 1) != 0;
        BringWindowToTop(h);
        SetWindowPos(
            h,
            HWND_TOPMOST,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
        SetForegroundWindow(h);
        SetFocus(h);
        if attached {
            AttachThreadInput(drawer, fg, 0);
        }
        if GetForegroundWindow() != h {
            SwitchToThisWindow(h, 1);
        }
    }
}

fn raise_foreground(h: HWND) {
    use windows_sys::Win32::{
        System::Threading::AttachThreadInput, UI::WindowsAndMessaging::BringWindowToTop,
    };
    unsafe {
        // The dispatch worker may have no input queue yet.
        PeekMessageW(&mut MSG::default(), null_mut(), 0, 0, PM_NOREMOVE);
        let current = GetCurrentThreadId();
        let fg = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        let attached = fg != 0 && fg != current && AttachThreadInput(current, fg, 1) != 0;
        let target = GetWindowThreadProcessId(h, null_mut());
        let joined = target != 0
            && target != fg
            && target != current
            && AttachThreadInput(current, target, 1) != 0;
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if joined {
            AttachThreadInput(current, target, 0);
        }
        if attached {
            AttachThreadInput(current, fg, 0);
        }
    }
}

pub fn restore_foreground((hwnd, pid): (usize, u32)) {
    if verify_target(hwnd as HWND, pid).is_ok()
        && drawer_visible(hwnd)
        && find_primary_taskbar_hwnd() != Some(hwnd as HWND)
    {
        raise_foreground(hwnd as HWND);
    }
}

/// Positions the Living-Glass Start Menu centered just above the Floating Island Taskbar
/// (or above the native taskbar work area when the Island is off), applying real DWM blur
/// and `WS_EX_TOOLWINDOW`.
pub fn position_and_show_start_drawer(
    hwnd: usize,
    width: i32,
    height: i32,
    island_active: bool,
    style: &str,
    backdrop_abgr: u32,
) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd as HWND;
    let dpi = window_dpi(h);
    let area = if island_active {
        primary_monitor_rect()
    } else {
        crate::platform::windows::widgets_host::monitor_work_area(0, 0)
    };
    let [x, y, phys_w, phys_h] = compute_start_drawer_rect(area, width, height, island_active, dpi);
    unsafe {
        crate::platform::windows::window::apply_borderless_transparent_hwnd(h);
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let next_ex = crate::platform::windows::window::sanitize_overlay_exstyle(ex)
            & !(WS_EX_NOACTIVATE | WS_EX_TRANSPARENT);
        SetWindowLongPtrW(h, GWL_EXSTYLE, next_ex as isize);
        SetWindowPos(
            h,
            HWND_TOPMOST,
            x,
            y,
            phys_w,
            phys_h,
            SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        );
    }
    apply_start_drawer_backdrop(hwnd, style, backdrop_abgr);
    unsafe {
        ShowWindow(h, SW_SHOWNORMAL);
    }
    focus_start_drawer(h);
}

/// Hides the Living-Glass Start Drawer window cleanly.
pub fn hide_start_drawer(hwnd: usize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        ShowWindow(hwnd as HWND, SW_HIDE);
    }
}

/// Live top-level taskbar-eligible window entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunningApp {
    pub hwnd: usize,
    pub pid: u32,
    pub title: String,
    pub exe_path: String,
    pub app_name: String,
    pub is_active: bool,
    pub is_minimized: bool,
    pub icon_data_url: Option<String>,
}

struct EnumRunningCtx {
    own_pid: u32,
    foreground: HWND,
    out: Vec<RunningApp>,
}

fn query_process_exe_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(handle);
        if ok && len > 0 {
            Some(String::from_utf16_lossy(&buf[..len as usize]))
        } else {
            None
        }
    }
}

fn friendly_app_name(exe_path: &str, title: &str) -> String {
    if let Some(stem) = Path::new(exe_path).file_stem().and_then(|s| s.to_str()) {
        let clean = stem.trim();
        if !clean.is_empty() && !clean.eq_ignore_ascii_case("applicationframehost") {
            let lower = clean.to_ascii_lowercase();
            return match lower.as_str() {
                "msedge" => "Microsoft Edge".into(),
                "chrome" => "Google Chrome".into(),
                "firefox" => "Firefox".into(),
                "brave" => "Brave".into(),
                "opera" => "Opera".into(),
                "code" => "Visual Studio Code".into(),
                "devenv" => "Visual Studio".into(),
                "explorer" => "File Explorer".into(),
                "windowsterminal" | "wt" => "Windows Terminal".into(),
                "powershell" | "pwsh" => "PowerShell".into(),
                "notepad" => "Notepad".into(),
                "spotify" => "Spotify".into(),
                "discord" => "Discord".into(),
                "whatsapp" => "WhatsApp".into(),
                "telegram" => "Telegram".into(),
                "slack" => "Slack".into(),
                "obsidian" => "Obsidian".into(),
                "notion" => "Notion".into(),
                "vlc" => "VLC".into(),
                "steam" => "Steam".into(),
                "winstore.app" => "Microsoft Store".into(),
                "ms-teams" | "msteams" => "Microsoft Teams".into(),
                _ => {
                    let mut chars = clean.chars();
                    match chars.next() {
                        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                        None => clean.to_string(),
                    }
                }
            };
        }
    }
    title.chars().take(48).collect()
}

unsafe extern "system" fn enum_running_apps_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut EnumRunningCtx);
    if ctx.out.len() >= 128 {
        return 0;
    }
    if hwnd.is_null() || IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut pid = 0u32;
    if GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid == ctx.own_pid {
        return 1;
    }

    let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
    if (ex & WS_EX_TOOLWINDOW) != 0 && (ex & WS_EX_APPWINDOW) == 0 {
        return 1;
    }
    if !GetWindow(hwnd, GW_OWNER).is_null() && (ex & WS_EX_APPWINDOW) == 0 {
        return 1;
    }

    let mut cloaked: u32 = 0;
    let hr = DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        (&mut cloaked as *mut u32).cast(),
        std::mem::size_of::<u32>() as u32,
    );
    if hr == 0 && cloaked != 0 {
        return 1;
    }

    let mut title_buf = [0u16; 256];
    let title_len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
    if title_len <= 0 {
        return 1;
    }
    let title = String::from_utf16_lossy(&title_buf[..title_len as usize])
        .trim()
        .to_string();
    if title.is_empty() {
        return 1;
    }

    let mut cls_buf = [0u16; 64];
    let cls_len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
    if cls_len > 0 {
        let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
        if matches!(
            cls.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "Windows.UI.Core.CoreWindow"
        ) {
            return 1;
        }
    }

    let exe_path = query_process_exe_path(pid).unwrap_or_default();
    let app_name = friendly_app_name(&exe_path, &title);
    let icon_data_url = if !exe_path.is_empty() {
        extract_icon_data_url(&exe_path)
    } else {
        None
    };

    ctx.out.push(RunningApp {
        hwnd: hwnd as usize,
        pid,
        title,
        exe_path,
        app_name,
        is_active: hwnd == ctx.foreground,
        is_minimized: IsIconic(hwnd) != 0,
        icon_data_url,
    });
    1
}

/// Enumerates visible top-level taskbar-eligible Windows applications.
pub fn enumerate_running_apps() -> Vec<RunningApp> {
    let mut ctx = EnumRunningCtx {
        own_pid: std::process::id(),
        foreground: unsafe { GetForegroundWindow() },
        out: Vec::new(),
    };
    unsafe {
        EnumWindows(
            Some(enum_running_apps_cb),
            (&mut ctx as *mut EnumRunningCtx) as LPARAM,
        );
    }
    ctx.out
}

/// Focuses, restores, or minimizes a running top-level window cleanly.
pub fn focus_or_toggle_window(hwnd: usize, expected: u32, focus_only: bool) -> Result<(), String> {
    if hwnd == 0 {
        return Err("Invalid window handle.".into());
    }
    let h = hwnd as HWND;
    unsafe {
        if IsWindow(h) == 0 {
            return Err("Window is no longer open.".into());
        }
        verify_target(h, expected)?;
        if !focus_only && GetForegroundWindow() == h && IsIconic(h) == 0 {
            ShowWindow(h, SW_MINIMIZE);
            if IsIconic(h) == 0 {
                return Err(CONTROL_DENIED.into());
            }
        } else {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            verify_target(h, expected)?;
            if SetForegroundWindow(h) == 0 {
                return Err(CONTROL_DENIED.into());
            }
        }
    }
    Ok(())
}

const CONTROL_DENIED: &str = "Windows denied the action. The app may be running as Administrator.";

fn verify_target(h: HWND, expected: u32) -> Result<(), String> {
    let mut pid = 0;
    if unsafe { GetWindowThreadProcessId(h, &mut pid) } == 0
        || pid != expected
        || pid == std::process::id()
    {
        return Err("Window changed or closed. Try again.".into());
    }
    Ok(())
}

/// Requests a running top-level window to close cleanly via `WM_CLOSE`.
pub fn close_window(hwnd: usize, expected: u32) -> Result<(), String> {
    if hwnd == 0 {
        return Err("Invalid window handle.".into());
    }
    let h = hwnd as HWND;
    unsafe {
        if IsWindow(h) == 0 {
            return Err("Window is no longer open.".into());
        }
        verify_target(h, expected)?;
        if PostMessageW(h, WM_CLOSE, 0, 0) == 0 {
            return Err(CONTROL_DENIED.into());
        }
    }
    Ok(())
}

/// Clears the in-memory shell icon cache (called when both Island Taskbar and Start Drawer
/// are disabled so idle memory returns to 0 MB).
pub fn clear_icon_cache() {
    if let Some(cache) = ICON_CACHE.get() {
        if let Ok(mut g) = cache.lock() {
            g.clear();
            g.shrink_to_fit();
        }
    }
}

/// Extracts a 32x32 PNG data URL (`data:image/png;base64,...`) for a local `.exe` or `.lnk`
/// using Win32 `SHGetFileInfoW` + `DrawIconEx` + `GetDIBits`, cached in memory.
pub fn extract_icon_data_url(path: &str) -> Option<String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let key = trimmed.to_ascii_lowercase();
    let cache = ICON_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(hit) = g.get(&key) {
            return hit.clone();
        }
    }

    let extracted = extract_icon_png_uncached(trimmed);
    if let Ok(mut g) = cache.lock() {
        if g.len() >= MAX_ICON_CACHE {
            let remove_count = g.len() / 2;
            let keys: Vec<String> = g.keys().take(remove_count).cloned().collect();
            for k in keys {
                g.remove(&k);
            }
        }
        g.insert(key, extracted.clone());
    }
    extracted
}

struct IconGuard(HICON);
impl Drop for IconGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DestroyIcon(self.0);
            }
        }
    }
}

struct DcGuard(HDC);
impl Drop for DcGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteDC(self.0);
            }
        }
    }
}

struct BitmapGuard(HBITMAP);
impl Drop for BitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteObject(self.0.cast());
            }
        }
    }
}

/// Pure 32-bit BGRA DIB -> RGBA pixel converter preserving full-color RGB + alpha channels,
/// with optional legacy `DI_MASK` fallback when all alpha bytes are zero.
pub fn bgra_dib_to_rgba(bgra: &[u8], mask_bgra: Option<&[u8]>) -> Vec<u8> {
    let pixel_count = bgra.len() / 4;
    let mut rgba = vec![0u8; pixel_count * 4];
    let any_alpha = bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    let mask_valid = mask_bgra.filter(|m| m.len() >= pixel_count * 4);

    for i in 0..pixel_count {
        let off = i * 4;
        let b = bgra[off];
        let g = bgra[off + 1];
        let r = bgra[off + 2];
        let a = bgra[off + 3];
        rgba[off] = r;
        rgba[off + 1] = g;
        rgba[off + 2] = b;
        rgba[off + 3] = if any_alpha {
            a
        } else if let Some(mask) = mask_valid {
            // In a white-initialized DIB drawn with DI_MASK, opaque icon pixels are 0 (black)
            // and transparent background pixels remain 255 (white).
            if mask[off] < 128 || mask[off + 1] < 128 || mask[off + 2] < 128 {
                255
            } else {
                0
            }
        } else if r != 0 || g != 0 || b != 0 {
            255
        } else {
            0
        };
    }
    rgba
}

fn draw_icon_to_32bit_dib(
    hdc: HDC,
    hicon: HICON,
    size: usize,
    flags: u32,
    init_fill: u8,
) -> Option<Vec<u8>> {
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32), // top-down 32-bit BGRA
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        },
        bmiColors: [unsafe { std::mem::zeroed() }],
    };

    let mut bits: *mut c_void = null_mut();
    let hbmp = unsafe { CreateDIBSection(hdc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    if hbmp.is_null() || bits.is_null() {
        return None;
    }
    let _bmp_guard = BitmapGuard(hbmp);
    let byte_len = size * size * 4;
    unsafe {
        std::ptr::write_bytes(bits.cast::<u8>(), init_fill, byte_len);
        let prev = SelectObject(hdc, hbmp.cast());
        let drawn = DrawIconEx(
            hdc,
            0,
            0,
            hicon,
            size as i32,
            size as i32,
            0,
            null_mut(),
            flags,
        ) != 0;
        let _ = GdiFlush();
        SelectObject(hdc, prev);
        if !drawn {
            return None;
        }
        let slice = std::slice::from_raw_parts(bits.cast::<u8>(), byte_len);
        Some(slice.to_vec())
    }
}

fn extract_icon_png_uncached(path: &str) -> Option<String> {
    let wide = wide_null(path);
    let _com = ComThreadGuard::new();
    let mut pidl = null_mut();
    let mut flags = SHGFI_ICON | SHGFI_LARGEICON;
    let source = if path.starts_with("shell:AppsFolder") {
        if unsafe { SHParseDisplayName(wide.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) } < 0 {
            return None;
        }
        flags |= SHGFI_PIDL;
        pidl.cast_const().cast()
    } else {
        wide.as_ptr()
    };
    let mut shfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let res = unsafe {
        SHGetFileInfoW(
            source,
            0,
            &mut shfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if !pidl.is_null() {
        unsafe {
            windows_sys::Win32::System::Com::CoTaskMemFree(pidl.cast());
        }
    }
    if res == 0 || shfi.hIcon.is_null() {
        return None;
    }
    let icon_guard = IconGuard(shfi.hIcon);

    let hdc = unsafe { CreateCompatibleDC(null_mut()) };
    if hdc.is_null() {
        return None;
    }
    let _dc_guard = DcGuard(hdc);

    let size = 32usize;
    let bgra = draw_icon_to_32bit_dib(hdc, icon_guard.0, size, DI_NORMAL, 0x00)?;
    let any_alpha = bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
    let mask_bgra = if any_alpha {
        None
    } else {
        draw_icon_to_32bit_dib(hdc, icon_guard.0, size, DI_MASK, 0xFF)
    };
    let rgba = bgra_dib_to_rgba(&bgra, mask_bgra.as_deref());

    let mut png_bytes = Vec::with_capacity(2048);
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    if image::ImageEncoder::write_image(
        encoder,
        &rgba,
        size as u32,
        size as u32,
        image::ExtendedColorType::Rgba8,
    )
    .is_err()
    {
        return None;
    }

    let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
    Some(format!("data:image/png;base64,{b64}"))
}

/// Reads the current Windows user name via `GetUserNameW` (with `USERNAME` fallback).
pub fn current_windows_username() -> String {
    let mut buf = [0u16; 128];
    let mut len = buf.len() as u32;
    let ok = unsafe { GetUserNameW(buf.as_mut_ptr(), &mut len) } != 0;
    if ok && len > 1 {
        let name = String::from_utf16_lossy(&buf[..(len - 1) as usize])
            .trim()
            .to_string();
        if !name.is_empty() {
            return name;
        }
    }
    std::env::var("USERNAME").unwrap_or_else(|_| "User".into())
}

/// Lightweight system status snapshot for the Floating Island Taskbar status cluster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SystemStatusSnapshot {
    pub wifi_connected: bool,
    pub volume_pct: Option<u8>,
    pub muted: bool,
    pub battery_pct: Option<u8>,
    pub charging: bool,
    pub time_label: String,
    pub date_label: String,
}

/// Reads default render endpoint volume & mute assuming COM is already initialized on the
/// calling thread. Returns `None` when no audio endpoint is available instead of fabricating values.
fn read_volume_and_mute_in_com() -> Option<(u8, bool)> {
    unsafe {
        let enumerator =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .ok()?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?;
        let endpoint = device
            .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)
            .ok()?;
        let level = endpoint
            .GetMasterVolumeLevelScalar()
            .ok()
            .map(|v| (v * 100.0).round().clamp(0.0, 100.0) as u8)?;
        let muted = endpoint.GetMute().ok().map(|b| b.as_bool())?;
        Some((level, muted))
    }
}

/// Reads lightweight Wi-Fi, volume, mute, battery, charging, time, and date status
/// assuming the calling thread already holds a `ComThreadGuard`.
pub fn read_system_status_in_com() -> SystemStatusSnapshot {
    let mut net_flags = 0u32;
    let wifi_connected = unsafe { InternetGetConnectedState(&mut net_flags, 0) } != 0;

    let (volume_pct, muted) = match read_volume_and_mute_in_com() {
        Some((pct, m)) => (Some(pct), m),
        None => (None, false),
    };

    let mut ps: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    let (battery_pct, charging) = if unsafe { GetSystemPowerStatus(&mut ps) } != 0 {
        let pct = crate::platform::windows::widgets_host::sanitize_battery_percent(
            ps.BatteryLifePercent,
            ps.BatteryFlag,
        );
        (pct, ps.ACLineStatus == 1)
    } else {
        (None, false)
    };

    let mut st = SystemTime::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    let is_pm = st.hour >= 12;
    let h12 = match st.hour % 12 {
        0 => 12,
        h => h,
    };
    let time_label = format!(
        "{}:{:02} {}",
        h12,
        st.minute,
        if is_pm { "pm" } else { "am" }
    );
    let date_label = format!("{:02}/{:02}/{}", st.day, st.month, st.year);

    SystemStatusSnapshot {
        wifi_connected,
        volume_pct,
        muted,
        battery_pct,
        charging,
        time_label,
        date_label,
    }
}

/// One-shot helper for IPC callers: initializes COM with an RAII guard for this call.
pub fn read_system_status() -> SystemStatusSnapshot {
    let _com = ComThreadGuard::new();
    read_system_status_in_com()
}

/// Detects whether any non-shell maximized or borderless fullscreen window covers the primary monitor.
pub fn any_maximized_on_primary() -> bool {
    struct MaxCheckCtx {
        target_monitor: HMONITOR,
        own_pid: u32,
        found_maximized: bool,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam as *mut MaxCheckCtx);
        if hwnd.is_null() || IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
            return 1;
        }
        let mut pid = 0u32;
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0 || pid == ctx.own_pid {
            return 1;
        }
        let mut cls_buf = [0u16; 64];
        let len = GetClassNameW(hwnd, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        if len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
            if matches!(
                cls.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "NotifyIconOverflowWindow"
                    | "Windows.UI.Core.CoreWindow"
            ) {
                return 1;
            }
        }
        if IsZoomed(hwnd) != 0
            && MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) == ctx.target_monitor
        {
            ctx.found_maximized = true;
            return 0;
        }
        1
    }

    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    if hmon.is_null() {
        return false;
    }
    let mut ctx = MaxCheckCtx {
        target_monitor: hmon,
        own_pid: std::process::id(),
        found_maximized: false,
    };
    unsafe {
        EnumWindows(Some(cb), (&mut ctx as *mut MaxCheckCtx) as LPARAM);
    }
    ctx.found_maximized
}

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/// Reads Windows 11 Taskbar alignment from `HKCU\...\Explorer\Advanced\TaskbarAl`.
/// Returns `"left"` when `0`, otherwise `"center"`.
pub fn read_taskbar_alignment() -> String {
    let subkey = wide_null(EXPLORER_ADV_SUBKEY);
    let val_name = wide_null(TASKBAR_AL_VALUE);
    let mut hkey: HKEY = null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS || hkey.is_null() {
        return "center".into();
    }
    let _guard = RegKeyGuard(hkey);
    let mut reg_type: u32 = 0;
    let mut data: u32 = 1;
    let mut byte_len: u32 = std::mem::size_of::<u32>() as u32;
    let q = unsafe {
        RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            null_mut(),
            &mut reg_type,
            (&mut data as *mut u32).cast::<u8>(),
            &mut byte_len,
        )
    };
    if q == ERROR_SUCCESS && reg_type == REG_DWORD && data == 0 {
        "left".into()
    } else {
        "center".into()
    }
}

/// Sets Windows 11 Taskbar alignment (`"center"` -> 1, `"left"` -> 0) and notifies Explorer cleanly.
pub fn set_taskbar_alignment(align: &str) -> Result<String, String> {
    let (norm, dword): (&str, u32) = match align.trim().to_ascii_lowercase().as_str() {
        "left" => ("left", 0),
        "center" => ("center", 1),
        _ => return Err("Taskbar alignment must be 'center' or 'left'.".into()),
    };

    let subkey = wide_null(EXPLORER_ADV_SUBKEY);
    let val_name = wide_null(TASKBAR_AL_VALUE);
    let mut hkey: HKEY = null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS || hkey.is_null() {
        return Err(format!(
            "Could not open Windows Explorer Taskbar registry key (error {status})."
        ));
    }
    let _guard = RegKeyGuard(hkey);

    let set_status = unsafe {
        RegSetValueExW(
            hkey,
            val_name.as_ptr(),
            0,
            REG_DWORD,
            (&dword as *const u32).cast::<u8>(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    if set_status != ERROR_SUCCESS {
        return Err(format!(
            "Could not update Windows Taskbar alignment (registry error {set_status})."
        ));
    }

    let section = wide_null("TraySettings");
    let mut res: usize = 0;
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            section.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            500,
            &mut res,
        );
    }

    Ok(norm.to_string())
}

/// Discovered Windows Start Menu application shortcut entry.
#[derive(Debug, Clone)]
pub struct DiscoveredApp {
    pub name: String,
    pub target: String,
    pub category: String,
}

const MAX_DISCOVERED_APPS: usize = 1000;
const MAX_SCAN_DEPTH: usize = 4;

fn scan_start_menu_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    seen: &mut HashSet<String>,
    out: &mut Vec<DiscoveredApp>,
) {
    if depth > MAX_SCAN_DEPTH || out.len() >= MAX_DISCOVERED_APPS {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= MAX_DISCOVERED_APPS {
            break;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            scan_start_menu_dir(root, &path, depth + 1, seen, out);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = stem.trim();
        if name.is_empty() || name.len() > 80 {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower.contains("uninstall")
            || lower.contains("readme")
            || lower.contains("license")
            || lower.contains("release notes")
            || lower.contains("documentation")
            || lower.starts_with("help ")
        {
            continue;
        }
        if !seen.insert(lower) {
            continue;
        }
        let category = path
            .parent()
            .and_then(|p| p.strip_prefix(root).ok())
            .and_then(|rel| rel.components().next())
            .and_then(|c| c.as_os_str().to_str())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Apps".into());
        if let Some(target) = path.to_str() {
            out.push(DiscoveredApp {
                name: name.to_string(),
                target: target.to_string(),
                category,
            });
        }
    }
}

/// Scans the user's real Windows Taskbar pinned shortcuts directory
/// (`%AppData%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\*.lnk`)
/// so existing pinned Windows apps appear automatically in our Island/Docked Taskbar and
/// seed the Start Menu Pinned grid on first use.
fn shortcut_pins() -> Vec<DiscoveredApp> {
    let Ok(ad) = std::env::var("APPDATA") else {
        return Vec::new();
    };
    let dir =
        PathBuf::from(ad).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(&dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = stem.trim();
        if name.is_empty() || name.len() > 80 {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !seen.insert(lower) {
            continue;
        }
        if let Some(target) = path.to_str() {
            out.push(DiscoveredApp {
                name: name.to_string(),
                target: target.to_string(),
                category: "Taskbar".into(),
            });
        }
    }
    out.sort_by_key(|a| a.name.to_ascii_lowercase());
    out
}

/// Resolve the shortcut for matching only. Launch the original link so that
/// its arguments, working directory and custom icon remain intact.
pub fn shortcut_executable(target: &str) -> Option<String> {
    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ},
            UI::Shell::{IShellLinkW, ShellLink},
        },
    };
    if !target.to_ascii_lowercase().ends_with(".lnk") {
        return None;
    }
    let _com = ComThreadGuard::new();
    let mut buf = [0u16; 1024];
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(PCWSTR(wide_null(target).as_ptr()), STGM_READ)
            .ok()?;
        link.GetPath(&mut buf, null_mut(), 0).ok()?;
    }
    let path = String::from_utf16_lossy(&buf[..buf.iter().position(|ch| *ch == 0)?]).to_lowercase();
    path.ends_with(".exe").then_some(path)
}

fn shell_name(
    item: &windows::Win32::UI::Shell::IShellItem,
    kind: windows::Win32::UI::Shell::SIGDN,
) -> Option<String> {
    unsafe {
        let ptr = item.GetDisplayName(kind).ok()?;
        if ptr.is_null() {
            return None;
        }
        let value = ptr.to_string().ok();
        windows_sys::Win32::System::Com::CoTaskMemFree(ptr.0.cast());
        value
    }
}

fn taskband_bytes() -> Option<Vec<u8>> {
    let mut key = null_mut();
    let path = wide_null(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband");
    let value = wide_null("Favorites");
    let mut kind = 0;
    let mut size = 0;
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        ) != ERROR_SUCCESS
            || key.is_null()
        {
            return None;
        }
        let _guard = RegKeyGuard(key);
        if RegQueryValueExW(
            key,
            value.as_ptr(),
            null_mut(),
            &mut kind,
            null_mut(),
            &mut size,
        ) != ERROR_SUCCESS
            || kind != windows_sys::Win32::System::Registry::REG_BINARY
            || size > 4 * 1024 * 1024
        {
            return None;
        }
        let mut data = vec![0; size as usize];
        if RegQueryValueExW(
            key,
            value.as_ptr(),
            null_mut(),
            &mut kind,
            data.as_mut_ptr(),
            &mut size,
        ) != ERROR_SUCCESS
        {
            return None;
        }
        data.truncate(size as usize);
        Some(data)
    }
}

fn taskband_pidls(mut bytes: &[u8]) -> Vec<&[u8]> {
    let mut items = Vec::new();
    while bytes.len() >= 5 && bytes[0] == 0 {
        let len = u32::from_le_bytes(bytes[1..5].try_into().unwrap()) as usize;
        bytes = &bytes[5..];
        let Some(pidl) = bytes.get(..len) else { break };
        bytes = &bytes[len..];
        let mut rest = pidl;
        while rest.len() >= 2 {
            let cb = u16::from_le_bytes([rest[0], rest[1]]) as usize;
            if cb == 0 && rest.len() == 2 && len > 2 {
                items.push(pidl);
                break;
            }
            if cb < 2 || cb > rest.len() {
                break;
            }
            rest = &rest[cb..];
        }
    }
    items
}

pub fn discover_windows_taskbar_pins() -> Vec<DiscoveredApp> {
    use windows::Win32::UI::Shell::{
        IShellItem, SHCreateItemFromIDList, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_FILESYSPATH,
        SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
    };
    let _com = ComThreadGuard::new();
    let shortcuts = shortcut_pins();
    let catalog = discover_start_menu_apps();
    let data = taskband_bytes().unwrap_or_default();
    let mut pins = Vec::new();
    for pidl in taskband_pidls(&data) {
        // Own aligned storage until the Shell finishes consuming the validated PIDL.
        let aligned: Vec<u16> = pidl
            .chunks(2)
            .map(|p| u16::from_le_bytes([p[0], *p.get(1).unwrap_or(&0)]))
            .collect();
        let Ok(item) = (unsafe { SHCreateItemFromIDList::<IShellItem>(aligned.as_ptr().cast()) })
        else {
            continue;
        };
        let Some(display) = shell_name(&item, SIGDN_NORMALDISPLAY) else {
            continue;
        };
        let name = display.trim_end_matches(".lnk");
        let absolute = shell_name(&item, SIGDN_DESKTOPABSOLUTEPARSING).unwrap_or_default();
        let relative = shell_name(&item, SIGDN_PARENTRELATIVEPARSING).unwrap_or_default();
        let file = shell_name(&item, SIGDN_FILESYSPATH)
            .or_else(|| Some(absolute.clone()))
            .filter(|p| {
                crate::settings::taskbar_fields::is_safe_app_target(p) && Path::new(p).is_file()
            });
        let matched = shortcuts.iter().chain(catalog.iter()).find(|app| {
            let id = app.target.rsplit('\\').next().unwrap_or_default();
            app.name.eq_ignore_ascii_case(name)
                || (!id.is_empty() && (relative.eq_ignore_ascii_case(id) || absolute.ends_with(id)))
        });
        if let Some(target) = file.or_else(|| matched.map(|a| a.target.clone())) {
            pins.push(DiscoveredApp {
                name: matched.map_or_else(|| name.to_string(), |a| a.name.clone()),
                target,
                category: "Taskbar".into(),
            });
        }
    }
    pins.extend(shortcuts);
    let mut seen = HashSet::new();
    pins.retain(|p| seen.insert(p.name.trim().to_lowercase()));
    pins
}

fn apps_folder_items() -> windows::core::Result<Vec<DiscoveredApp>> {
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, SHGetKnownFolderItem,
        KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
    };
    let _com = ComThreadGuard::new();
    let mut apps = Vec::new();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let iter: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut slot = [None];
            if iter.Next(&mut slot, None).is_err() {
                break;
            }
            let Some(item) = slot[0].take() else {
                break;
            };
            let (Some(display), Some(id)) = (
                shell_name(&item, SIGDN_NORMALDISPLAY),
                shell_name(&item, SIGDN_PARENTRELATIVEPARSING),
            ) else {
                continue;
            };
            let target = if crate::settings::taskbar_fields::is_safe_app_target(&id) {
                id
            } else {
                format!(r"shell:AppsFolder\{id}")
            };
            apps.push(DiscoveredApp {
                name: display,
                target,
                category: "Apps".into(),
            });
        }
    }
    Ok(apps)
}

fn merge_catalog(
    mut shortcuts: Vec<DiscoveredApp>,
    apps: Vec<DiscoveredApp>,
) -> Vec<DiscoveredApp> {
    shortcuts.extend(apps);
    // Prefer packaged IDs for Store apps and real shortcuts for desktop apps.
    shortcuts.sort_by_key(|a| !a.target.contains('!'));
    let mut names = HashSet::new();
    shortcuts.retain(|a| {
        let key = a.name.split_whitespace().collect::<String>().to_lowercase();
        !key.is_empty()
            && crate::settings::taskbar_fields::is_safe_app_target(&a.target)
            && names.insert(key)
    });
    shortcuts.sort_by_key(|a| a.name.to_lowercase());
    shortcuts
}

/// Scans standard Windows Start Menu Programs folders (`%ProgramData%` and `%AppData%`)
/// with bounded depth and count.
pub fn discover_start_menu_apps() -> Vec<DiscoveredApp> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(pd) = std::env::var("ProgramData") {
        let p = PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs");
        if p.is_dir() {
            roots.push(p);
        }
    }
    if let Ok(ad) = std::env::var("APPDATA") {
        let p = PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs");
        if p.is_dir() {
            roots.push(p);
        }
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for root in &roots {
        scan_start_menu_dir(root, root, 0, &mut seen, &mut out);
    }
    merge_catalog(out, apps_folder_items().unwrap_or_default())
}

/// Opens Windows File Explorer cleanly.
pub fn open_file_explorer() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open File Explorer: {e}"))
}

pub fn launch_shell_item(target: &str) -> Result<(), String> {
    let verb = wide_null("open");
    let file = wide_null(target);
    let res = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize;
    if res <= 32 {
        Err(format!("Windows could not open this app ({res})."))
    } else {
        Ok(())
    }
}

/// Launches a strictly pre-validated local `.lnk` or `.exe` target without invoking a shell.
pub fn launch_local_target(target: &Path) -> Result<(), String> {
    crate::platform::windows::storage::local_drive(target)?;
    let meta = fs::symlink_metadata(target).map_err(|e| format!("Inspect app target: {e}"))?;
    if !meta.is_file() || crate::platform::windows::storage::linked(&meta) {
        return Err("App target must be a regular local file.".into());
    }
    let ext = target
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "exe" => std::process::Command::new(target)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not launch application: {e}")),
        "lnk" => launch_shell_item(target.to_str().ok_or("Unsupported target path encoding.")?),
        _ => Err("Only local .lnk shortcuts and .exe applications can be launched.".into()),
    }
}

/// Safe Windows power action (`lock` or `sleep`).
pub fn execute_power_action(action: &str) -> Result<(), String> {
    match action {
        "lock" => {
            let ok = unsafe { LockWorkStation() };
            if ok == 0 {
                Err("Windows could not lock the workstation.".into())
            } else {
                Ok(())
            }
        }
        "sleep" => {
            let ok = unsafe { SetSuspendState(0, 0, 0) };
            if ok == 0 {
                Err("Windows could not enter sleep mode.".into())
            } else {
                Ok(())
            }
        }
        _ => Err("Unsupported power action.".into()),
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
struct WinKeyStateMachine {
    win_held: Option<u16>,
    chord_forwarded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyAction {
    Pass,
    Swallow,
    Forward(u16),
    ReleaseChord(u16),
    Toggle,
}

impl WinKeyStateMachine {
    /// Processes a low-level keyboard event.
    /// `our_injected` is true ONLY when `dwExtraInfo == INPUT_TAG` (our own `Win+A`, `Win+N`,
    /// or deferred chord `Win` injections).
    fn event(&mut self, down: bool, vk: u16, our_injected: bool) -> KeyAction {
        use KeyAction::*;
        if our_injected {
            return Pass;
        }
        if matches!(vk, VK_LWIN | VK_RWIN) {
            if down {
                if self.win_held.is_none() {
                    self.win_held = Some(vk);
                    self.chord_forwarded = false;
                }
                return Swallow;
            }
            if self.win_held == Some(vk) {
                self.win_held = None;
                return if std::mem::take(&mut self.chord_forwarded) {
                    ReleaseChord(vk)
                } else {
                    Toggle
                };
            }
            // Swallow orphan/mismatched physical Win UP so a stray release can never
            // open Windows' native Start Menu.
            return Swallow;
        } else if down && !self.chord_forwarded {
            if let Some(win) = self.win_held {
                self.chord_forwarded = true;
                return Forward(win);
            }
        }
        Pass
    }
}

fn key_input(vk: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: flags,
                dwExtraInfo: INPUT_TAG,
                ..Default::default()
            },
        },
    }
}

#[cfg(test)]
thread_local! { static SEND_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

fn inject_keys(inputs: &[INPUT]) -> bool {
    #[cfg(test)]
    {
        let _ = inputs;
        SEND_CALLS.set(SEND_CALLS.get() + 1);
        true
    }
    #[cfg(not(test))]
    unsafe {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        ) == inputs.len() as u32
    }
}

/// Sends a tagged `Win+<letter>` chord (`dwExtraInfo = INPUT_TAG`) so our `WH_KEYBOARD_LL`
/// hook passes it straight through to Windows natively.
fn send_tagged_win_chord(letter_vk: u16) -> bool {
    inject_keys(&[
        key_input(VK_LWIN, KEYEVENTF_EXTENDEDKEY),
        key_input(letter_vk, 0),
        key_input(letter_vk, KEYEVENTF_KEYUP),
        key_input(VK_LWIN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ])
}

/// Opens Windows 11's native Quick Settings panel (`Win+A`) via tagged `SendInput`.
pub fn open_quick_settings() -> Result<(), String> {
    if send_tagged_win_chord(b'A' as u16) {
        Ok(())
    } else {
        Err("Could not open Windows Quick Settings.".into())
    }
}

/// Opens Windows 11's native Calendar & Notification Center (`Win+N`) via tagged `SendInput`.
pub fn open_notification_center() -> Result<(), String> {
    if send_tagged_win_chord(b'N' as u16) {
        Ok(())
    } else {
        Err("Could not open Windows Notification Center.".into())
    }
}

fn invoke_win11_chevron_uia(tray_hwnd: HWND) -> bool {
    use windows::core::{IUnknown, Interface};
    use windows::Win32::{
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::Accessibility::{
            CUIAutomation, IUIAutomation, IUIAutomationInvokePattern, TreeScope_Subtree,
            UIA_ClassNamePropertyId, UIA_InvokePatternId,
        },
    };
    let _com = ComThreadGuard::new();
    let run = || -> windows::core::Result<bool> {
        unsafe {
            let unk: IUnknown = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let uia: IUIAutomation = unk.cast()?;
            let root = uia.ElementFromHandle(windows::Win32::Foundation::HWND(tray_hwnd))?;
            let cond = uia.CreatePropertyCondition(
                UIA_ClassNamePropertyId,
                &windows::Win32::System::Variant::VARIANT::from("SystemTray.NormalButton"),
            )?;
            let arr = root.FindAll(TreeScope_Subtree, &cond)?;
            let mut fallback = None;
            for i in 0..arr.Length()? {
                let Ok(el) = arr.GetElement(i) else { continue };
                let Ok(inv) = el
                    .GetCurrentPattern(UIA_InvokePatternId)
                    .and_then(|p| p.cast::<IUIAutomationInvokePattern>())
                else {
                    continue;
                };
                if el
                    .CurrentName()
                    .is_ok_and(|s| s.to_string().eq_ignore_ascii_case("Show Hidden Icons"))
                {
                    return Ok(inv.Invoke().is_ok());
                }
                fallback.get_or_insert(inv);
            }
            Ok(fallback.is_some_and(|inv| inv.Invoke().is_ok()))
        }
    };
    run().unwrap_or(false)
}

fn is_overflow_flyout_visible() -> bool {
    unsafe {
        for cls in ["TopLevelWindowForOverflowXamlIsland", "NotifyIconOverflowWindow"] {
            let h = FindWindowW(wide_null(cls).as_ptr(), null());
            if !h.is_null() && IsWindowVisible(h) != 0 {
                let mut cloaked: u32 = 0;
                let hr = DwmGetWindowAttribute(
                    h,
                    DWMWA_CLOAKED,
                    (&mut cloaked as *mut u32).cast(),
                    std::mem::size_of::<u32>() as u32,
                );
                if hr != 0 || cloaked == 0 {
                    return true;
                }
            }
        }
    }
    false
}

struct TrayStyle {
    hwnd: usize,
    pid: u32,
    exstyle: isize,
    alpha_applied: bool,
}

// Called under OVERFLOW_CLEANUP by both the watcher and synchronous shell rescue.
fn finish_overflow(saved: &mut Option<TrayStyle>) -> bool {
    let Some(style) = saved.as_ref() else {
        return true;
    };
    let h = style.hwnd as HWND;
    if verify_target(h, style.pid).is_ok() {
        unsafe {
            ShowWindow(h, SW_HIDE);
            let opaque = SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA) != 0;
            SetWindowLongPtrW(h, GWL_EXSTYLE, style.exstyle);
            // Retain the snapshot for rescue if Explorer rejected the restoration.
            if GetWindowLongPtrW(h, GWL_EXSTYLE) != style.exstyle
                || (style.alpha_applied && !opaque && style.exstyle as u32 & WS_EX_LAYERED != 0)
            {
                return false;
            }
        }
    }
    *saved = None;
    OVERFLOW_KEEP_VISIBLE_GEN.store(0, Ordering::Release);
    true
}

struct OverflowSession {
    generation: u64,
}

impl Drop for OverflowSession {
    fn drop(&mut self) {
        let mut saved = OVERFLOW_CLEANUP.lock().unwrap_or_else(|e| e.into_inner());
        if OVERFLOW_KEEP_VISIBLE_GEN.load(Ordering::Acquire) != self.generation {
            return;
        }
        if !finish_overflow(&mut saved) {
            drop(saved);
            restore_native_taskbar();
        }
    }
}

pub fn open_tray_overflow() -> Result<(), String> {
    let hwnd = find_primary_taskbar_hwnd().ok_or("Windows Explorer is unavailable.")?;
    if !NATIVE_TASKBAR_HIDDEN.load(Ordering::Acquire) {
        return invoke_overflow(hwnd);
    }
    let mut pid = 0;
    if unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0 {
        return Err("Windows Explorer is unavailable.".into());
    }
    let generation = NEXT_OVERFLOW.fetch_add(1, Ordering::Relaxed).max(1);
    {
        let mut saved = OVERFLOW_CLEANUP.lock().unwrap_or_else(|e| e.into_inner());
        if !NATIVE_TASKBAR_HIDDEN.load(Ordering::Acquire)
            || OVERFLOW_KEEP_VISIBLE_GEN
                .compare_exchange(0, generation, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return Ok(());
        }
        unsafe {
            let exstyle = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let style = saved.insert(TrayStyle {
                hwnd: hwnd as usize,
                pid,
                exstyle,
                alpha_applied: false,
            });
            SetWindowLongPtrW(
                hwnd,
                GWL_EXSTYLE,
                exstyle | (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize,
            );
            // Explorer can reject alpha changes. Still let UIA invoke the chevron.
            style.alpha_applied = SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA) != 0;
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        }
    }
    let session = OverflowSession { generation };
    invoke_overflow(hwnd)?;
    std::thread::Builder::new()
        .name("tray-overflow-watch".into())
        .spawn(move || {
            let _session = session;
            let mut seen = false;
            for tick in 0..250 {
                std::thread::sleep(std::time::Duration::from_millis(120));
                if OVERFLOW_KEEP_VISIBLE_GEN.load(Ordering::Acquire) != generation {
                    break;
                }
                if is_overflow_flyout_visible() {
                    seen = true;
                } else if seen || tick >= 10 {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn invoke_overflow(hwnd: HWND) -> Result<(), String> {
    // 1. Modern Windows 11 XAML Taskbar chevron via UIAutomation
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(600);
    loop {
        if invoke_win11_chevron_uia(hwnd) {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    // 2. Classic TrayNotifyWnd -> Button fallback
    unsafe {
        let tray = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW(
            hwnd,
            null_mut(),
            wide_null("TrayNotifyWnd").as_ptr(),
            null(),
        );
        if !tray.is_null() {
            let chevron = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW(
                tray,
                null_mut(),
                wide_null("Button").as_ptr(),
                null(),
            );
            if !chevron.is_null()
                && IsWindowVisible(chevron) != 0
                && PostMessageW(
                    chevron,
                    windows_sys::Win32::UI::WindowsAndMessaging::BM_CLICK,
                    0,
                    0,
                ) != 0
            {
                return Ok(());
            }
        }
    }

    Err("Could not open Windows tray overflow.".into())
}

fn chord_forward_inputs(win: u16) -> [INPUT; 3] {
    // Mask Win DOWN with VK_F24 (0x87) tagged with INPUT_TAG so a cancelled or
    // modifier-only chord can never degrade into a solo Start Menu tap in Explorer.
    [
        key_input(win, KEYEVENTF_EXTENDEDKEY),
        key_input(VK_F24_MASK, 0),
        key_input(VK_F24_MASK, KEYEVENTF_KEYUP),
    ]
}

fn chord_release_inputs(win: u16) -> [INPUT; 3] {
    // Always inject a tagged VK_F24 (0x87) down+up immediately before releasing Win
    // so Windows 11 Explorer never interprets a chord release as a solo Win tap.
    [
        key_input(VK_F24_MASK, 0),
        key_input(VK_F24_MASK, KEYEVENTF_KEYUP),
        key_input(win, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ]
}

pub fn winkey_debug_enabled() -> bool {
    *WINKEY_DEBUG.get_or_init(|| std::env::var_os("STARTUP_WINKEY_DEBUG").is_some_and(|v| v == "1"))
}

enum StartDispatch {
    Toggle(Option<std::time::Instant>),
    Trace(&'static str, &'static str),
}

thread_local! {
    static HOOK_STATE: std::cell::Cell<WinKeyStateMachine> =
        const { std::cell::Cell::new(WinKeyStateMachine { win_held: None, chord_forwarded: false }) };
    static PRESS_START: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
    static HOOK_TOGGLE_TX: std::cell::RefCell<Option<std::sync::mpsc::SyncSender<StartDispatch>>> =
        const { std::cell::RefCell::new(None) };
}

fn trace_win(event: &'static str, action: &'static str) {
    if WINKEY_DEBUG.get() == Some(&true) {
        HOOK_TOGGLE_TX.with(|slot| {
            if let Some(tx) = slot.borrow().as_ref() {
                let _ = tx.try_send(StartDispatch::Trace(event, action));
            }
        });
    }
}

/// Zero-lock, zero-blocking `WH_KEYBOARD_LL` processor. Never acquires a mutex, never spawns
/// a thread, and never calls Tauri APIs inside the hook callback.
fn deferred_event_on_hook_thread(
    down: bool,
    vk: u16,
    our_injected: bool,
) -> (KeyAction, bool) {
    if our_injected {
        return (KeyAction::Pass, false);
    }
    let action = HOOK_STATE.with(|cell| {
        let mut st = cell.get();
        if down && matches!(vk, VK_LWIN | VK_RWIN) && st.win_held.is_none() {
            PRESS_START.set(Some(std::time::Instant::now()));
            trace_win("WinDown", "swallow");
        }
        let act = st.event(down, vk, false);
        cell.set(st);
        act
    });
    let swallowed = match action {
        KeyAction::Pass => false,
        KeyAction::Swallow => true,
        KeyAction::Forward(win) => {
            if !inject_keys(&chord_forward_inputs(win)) {
                HOOK_STATE.with(|cell| {
                    let mut st = cell.get();
                    st.win_held = None;
                    st.chord_forwarded = false;
                    cell.set(st);
                });
            }
            false
        }
        KeyAction::ReleaseChord(win) => {
            trace_win("WinUp", "release_chord");
            let _ = inject_keys(&chord_release_inputs(win));
            true
        }
        KeyAction::Toggle => {
            HOOK_TOGGLE_TX.with(|slot| {
                if let Some(tx) = slot.borrow().as_ref() {
                    let _ = tx.try_send(StartDispatch::Toggle(PRESS_START.take()));
                }
            });
            true
        }
    };
    (action, swallowed)
}

unsafe extern "system" fn win_key_ll_proc(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0 && l != 0 {
        let kb = &*(l as *const KBDLLHOOKSTRUCT);
        let msg = w as u32;
        if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP) {
            let vk = kb.vkCode as u16;
            // Synthetic focus/modifier events cannot start a physical chord.
            let injected = kb.flags & LLKHF_INJECTED_MASK != 0;
            let bypass =
                injected && (kb.dwExtraInfo == INPUT_TAG || !matches!(vk, VK_LWIN | VK_RWIN));
            let (_, swallowed) = deferred_event_on_hook_thread(
                matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN),
                vk,
                bypass,
            );
            if swallowed {
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

const UPDATE_ALT_SPACE: u32 = 0x8000 + 72;

pub fn update_alt_space(tid: u32, enabled: bool) -> bool {
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
            tid, UPDATE_ALT_SPACE, enabled as usize, 0,
        ) != 0
    }
}

/// Listens for the global `Alt+Space` hotkey and/or solo Windows-key (`WH_KEYBOARD_LL`) hook
/// to toggle the Living-Glass Start Drawer. Materializes the Win32 message queue via
/// `PeekMessageW` BEFORE signaling readiness back to the spawner so `PostThreadMessageW(WM_QUIT)`
/// can never race startup, and cleanly unregisters/unhooks on exit.
pub fn listen_start_hotkey(
    app: AppHandle,
    enable_win_key: bool,
    enable_alt_space: bool,
    ready: std::sync::mpsc::Sender<Result<u32, String>>,
) {
    let (toggle_tx, toggle_rx) = std::sync::mpsc::sync_channel::<StartDispatch>(32);
    let dispatch_handle = if enable_win_key || enable_alt_space {
        let app_dispatch = app.clone();
        std::thread::Builder::new()
            .name("start-drawer-toggle-dispatch".into())
            .spawn(move || {
                while let Ok(message) = toggle_rx.recv() {
                    match message {
                        StartDispatch::Toggle(press) => {
                            let _ = crate::taskbar::toggle_start_drawer_from_winkey(
                                &app_dispatch,
                                press,
                            );
                        }
                        StartDispatch::Trace(event, action) => {
                            crate::taskbar::trace_win_state(&app_dispatch, event, action);
                        }
                    }
                }
            })
            .ok()
    } else {
        drop(toggle_rx);
        None
    };

    unsafe {
        let mut msg = MSG::default();
        // Force creation of this thread's Win32 message queue before exposing `tid`.
        let _ = PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        let tid = GetCurrentThreadId();

        let mut alt_registered = false;
        if enable_alt_space {
            let _ = UnregisterHotKey(null_mut(), HOTKEY_START_DRAWER);
            alt_registered = RegisterHotKey(
                null_mut(),
                HOTKEY_START_DRAWER,
                MOD_ALT | MOD_NOREPEAT,
                VK_SPACE_KEY,
            ) != 0;
        }

        let mut hhook: HHOOK = null_mut();
        if enable_win_key {
            winkey_debug_enabled();
            HOOK_STATE.with(|cell| cell.set(WinKeyStateMachine::default()));
            HOOK_TOGGLE_TX.with(|slot| *slot.borrow_mut() = Some(toggle_tx.clone()));
            hhook = SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(win_key_ll_proc),
                GetModuleHandleW(null()),
                0,
            );
            if hhook.is_null() {
                HOOK_TOGGLE_TX.with(|slot| *slot.borrow_mut() = None);
            }
        }

        if hhook.is_null() && (enable_win_key || !alt_registered) {
            if alt_registered {
                UnregisterHotKey(null_mut(), HOTKEY_START_DRAWER);
            }
            drop(toggle_tx);
            if let Some(h) = dispatch_handle {
                let _ = h.join();
            }
            let _ = ready.send(Err(
                "Could not register Start Menu keyboard trigger (Alt+Space / Win key).".into(),
            ));
            return;
        }

        let _ = ready.send(Ok(tid));

        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == UPDATE_ALT_SPACE {
                if alt_registered {
                    UnregisterHotKey(null_mut(), HOTKEY_START_DRAWER);
                }
                alt_registered = msg.wParam != 0 && RegisterHotKey(
                    null_mut(), HOTKEY_START_DRAWER, MOD_ALT | MOD_NOREPEAT, VK_SPACE_KEY,
                ) != 0;
            } else if alt_registered
                && msg.message == WM_HOTKEY
                && (msg.wParam as i32) == HOTKEY_START_DRAWER
            {
                let _ = toggle_tx.try_send(StartDispatch::Toggle(None));
            } else {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if !hhook.is_null() {
            HOOK_STATE.with(|slot| {
                let state = slot.get();
                if let Some(win) = state.win_held.filter(|_| state.chord_forwarded) {
                    inject_keys(&chord_release_inputs(win));
                }
            });
            let _ = UnhookWindowsHookEx(hhook);
            HOOK_TOGGLE_TX.with(|slot| *slot.borrow_mut() = None);
            HOOK_STATE.with(|cell| cell.set(WinKeyStateMachine::default()));
        }
        if alt_registered {
            UnregisterHotKey(null_mut(), HOTKEY_START_DRAWER);
        }
    }
    drop(toggle_tx);
    if let Some(h) = dispatch_handle {
        let _ = h.join();
    }
}

/// Posts `WM_QUIT` to the Start Drawer hotkey thread so it unregisters cleanly.
pub fn stop_hotkey_thread(tid: u32) {
    if tid == 0 {
        return;
    }
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW(
            tid,
            windows_sys::Win32::UI::WindowsAndMessaging::WM_QUIT,
            0,
            0,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreground_unlock_is_tagged_extended_alt_up() {
        let input = foreground_unlock_input();
        assert_eq!(input.r#type, INPUT_KEYBOARD);
        let key = unsafe { input.Anonymous.ki };
        assert_eq!(key.wVk, VK_MENU);
        assert_eq!(key.dwFlags, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
        assert_eq!(key.dwExtraInfo, INPUT_TAG);
    }

    #[test]
    fn scale_dip_and_island_rect_scale_across_dpis() {
        assert_eq!(scale_dip(100, 96), 100);
        assert_eq!(scale_dip(100, 144), 150);
        assert_eq!(scale_dip(100, 192), 200);
        // Clamp out-of-range DPI safely
        assert_eq!(scale_dip(100, 0), 100);

        // 1920x1080 @ 100% DPI
        let r100 = compute_island_rect([0, 0, 1920, 1080], "island", 96);
        assert_eq!(r100[2], 1120);
        assert_eq!(r100[3], ISLAND_WINDOW_HEIGHT);
        assert_eq!(r100[0], (1920 - 1120) / 2);
        assert_eq!(r100[1], 1080 - ISLAND_WINDOW_HEIGHT - ISLAND_BOTTOM_MARGIN);

        // 2880x1800 @ 150% DPI (144)
        let r150 = compute_island_rect([0, 0, 2880, 1800], "island", 144);
        assert_eq!(r150[2], 1680);
        assert_eq!(r150[3], scale_dip(ISLAND_WINDOW_HEIGHT, 144));
        assert_eq!(
            r150[1],
            1800 - scale_dip(ISLAND_WINDOW_HEIGHT, 144) - scale_dip(ISLAND_BOTTOM_MARGIN, 144)
        );

        // 3840x2160 @ 200% DPI (192)
        let r200 = compute_island_rect([0, 0, 3840, 2160], "docked", 192);
        assert_eq!(r200[0], 0);
        assert_eq!(r200[2], 3840);
        assert_eq!(r200[3], scale_dip(DOCKED_WINDOW_HEIGHT, 192));
        assert_eq!(r200[1], 2160 - scale_dip(DOCKED_WINDOW_HEIGHT, 192));

        // Resting 96 DIP vs Popover 268 DIP height math
        assert_eq!(taskbar_window_height(false), 96);
        assert_eq!(taskbar_window_height(true), 268);
        let pop100 = compute_island_rect_for_popover([0, 0, 1920, 1080], "island", 96, true);
        assert_eq!(pop100[3], 268);
        assert_eq!(pop100[1], 1080 - 268 - ISLAND_BOTTOM_MARGIN);
    }

    #[test]
    fn bgra_icon_conversion_preserves_full_color_rgba_and_legacy_mask() {
        // 2x1 32-bit BGRA pixels: red (B=10, G=40, R=240, A=255) and blue (B=230, G=120, R=20, A=180)
        let bgra = vec![10, 40, 240, 255, 230, 120, 20, 180];
        let rgba = bgra_dib_to_rgba(&bgra, None);
        assert_eq!(rgba, vec![240, 40, 10, 255, 20, 120, 230, 180]);
        // Assert pixels are genuinely colored (not washed out to white #FFFFFF)
        assert_ne!(&rgba[0..3], &[255, 255, 255]);
        assert_ne!(&rgba[4..7], &[255, 255, 255]);

        // Legacy 0-alpha icon with DI_MASK: pixel 0 opaque (mask=0), pixel 1 transparent (mask=255)
        let legacy_bgra = vec![30, 180, 60, 0, 0, 0, 0, 0];
        let mask_bgra = vec![0, 0, 0, 0, 255, 255, 255, 255];
        let legacy_rgba = bgra_dib_to_rgba(&legacy_bgra, Some(&mask_bgra));
        assert_eq!(legacy_rgba, vec![60, 180, 30, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn apps_folder_merges_shortcuts_and_finds_store_apps() {
        let id = r"shell:AppsFolder\5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App";
        let item = |name: &str, target: &str| DiscoveredApp {
            name: name.into(),
            target: target.into(),
            category: "Apps".into(),
        };
        let list = merge_catalog(
            vec![item(" WhatsApp ", r"C:\Start\WhatsApp.lnk")],
            vec![item("WhatsApp", id)],
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].target, id);
        let apps = [crate::taskbar::StartAppEntry {
            name: list[0].name.clone(),
            target: id.into(),
            category: "Apps".into(),
            icon_data_url: None,
        }];
        assert_eq!(
            crate::taskbar::filter_start_apps(&apps, "WhatsApp", 10),
            apps
        );
    }

    #[test]
    fn apps_folder_packaged_icon_smoke() {
        // Headless Windows workers may have no provisioned Store apps.
        if std::env::var_os("STARTUP_TEST_APPS_FOLDER").is_none() {
            return;
        }
        let apps = apps_folder_items().expect("enumerate AppsFolder");
        let packaged: Vec<_> = apps
            .iter()
            .filter(|app| {
                app.target.starts_with("shell:")
                    && app.target.contains('!')
                    && crate::settings::taskbar_fields::is_safe_app_target(&app.target)
            })
            .collect();
        assert!(
            !packaged.is_empty(),
            "no valid packaged IDs in {} items",
            apps.len()
        );
        assert!(packaged.iter().any(|app| extract_icon_data_url(&app.target)
            .is_some_and(|icon| icon.starts_with("data:image/png;base64,"))));
    }

    #[test]
    fn work_area_reclaim_and_slim_trigger_math() {
        let mon = [0, 0, 1920, 1080];
        let orig_work = [0, 0, 1920, 1032];
        let reclaimed = compute_reclaimed_work_area(mon, orig_work);
        assert_eq!(reclaimed, [0, 0, 1920, 1080]);
        // Preserves top/left docked margins while expanding bottom
        assert_eq!(
            compute_reclaimed_work_area([0, 0, 2560, 1440], [0, 32, 2560, 1392]),
            [0, 32, 2560, 1440]
        );

        for dpi in [96, 144, 192] {
            let bottom = 1080;
            // Above the bottom 7 DIP band stays click-through.
            assert!(!island_slim_trigger_hit(
                960,
                bottom - scale_dip(30, dpi),
                mon,
                dpi
            ));
            assert!(!island_slim_trigger_hit(
                960,
                bottom - scale_dip(7, dpi) - 1,
                mon,
                dpi
            ));
            // Full-width wake: left edge, center, and right edge all wake within bottom 7 DIP.
            for x in [0, 100, 960, 1850, 1919] {
                assert!(island_slim_trigger_hit(
                    x,
                    bottom - scale_dip(7, dpi),
                    mon,
                    dpi
                ));
                assert!(island_slim_trigger_hit(x, bottom - 1, mon, dpi));
            }
            // Outside monitor X bounds does not wake.
            assert!(!island_slim_trigger_hit(-1, bottom - 1, mon, dpi));
            assert!(!island_slim_trigger_hit(1920, bottom - 1, mon, dpi));
        }
        let pill = [600., 1010., 1320., 1066., 22.];
        assert!(surface_hit(960., 1030., pill));
        assert!(!surface_hit(960., 1009., pill));
        assert!(!surface_hit(600., 1010., pill));
        assert!(!surface_hit(500., 1040., pill));
    }

    #[test]
    fn click_open_then_solo_win_close_open_close() {
        let (tx, rx) = std::sync::mpsc::sync_channel(3);
        HOOK_TOGGLE_TX.with(|slot| *slot.borrow_mut() = Some(tx));
        SEND_CALLS.set(0);
        let mut open = true;
        let mut forwarded = 0;
        for (key, expected) in [(VK_LWIN, false), (VK_RWIN, true), (VK_LWIN, false)] {
            let kb = KBDLLHOOKSTRUCT {
                vkCode: key.into(),
                ..Default::default()
            };
            let events = if key == VK_RWIN {
                [WM_SYSKEYDOWN, WM_SYSKEYUP]
            } else {
                [WM_KEYDOWN, WM_KEYUP]
            };
            for msg in events {
                let result =
                    unsafe { win_key_ll_proc(0, msg as WPARAM, &kb as *const _ as LPARAM) };
                forwarded += usize::from(result != 1);
            }
            assert!(rx
                .try_iter()
                .any(|event| matches!(event, StartDispatch::Toggle(Some(_)))));
            open = crate::taskbar::should_open_drawer(open, false);
            assert_eq!(open, expected);
        }
        HOOK_TOGGLE_TX.with(|slot| *slot.borrow_mut() = None);
        assert_eq!((forwarded, SEND_CALLS.get()), (0, 0));
    }

    #[test]
    fn deferred_win_open_close_chords_and_injected_filter() {
        use KeyAction::*;
        let mut state = WinKeyStateMachine::default();
        let mut drawer_open = false;
        // ZERO solo Win down or up events are ever passed to Windows!
        for press in 1..=6 {
            assert_eq!(state.event(true, VK_LWIN, false), Swallow);
            assert_eq!(state.event(true, VK_LWIN, false), Swallow); // auto-repeat swallowed
            if press == 2 {
                // Focus loss may close the drawer before dispatch. The hook
                // remains armed across synthetic events and physical repeats.
                drawer_open = false;
                assert_eq!(state.event(true, 0x12, true), Pass);
                assert_eq!(state.event(false, 0x12, true), Pass);
                assert_eq!(state.event(true, VK_LWIN, false), Swallow);
            }
            assert_eq!(state.event(false, VK_LWIN, false), Toggle);
            drawer_open = crate::taskbar::should_open_drawer(drawer_open, press == 2);
            assert_eq!(drawer_open, press % 2 == 1);
            assert_eq!(state.win_held, None);
            assert!(!state.chord_forwarded);
        }
        // Right Win key also toggles cleanly without leaking.
        assert_eq!(state.event(true, VK_RWIN, false), Swallow);
        assert_eq!(state.event(false, VK_RWIN, false), Toggle);

        // Orphan physical Win UP is swallowed so it can never leak native Start.
        assert_eq!(state.event(false, VK_LWIN, false), Swallow);

        // Our own tagged Win+A (Quick Settings) and Win+N (Notification Center) pass straight through.
        for letter in [b'A' as u16, b'N' as u16] {
            assert_eq!(state.event(true, VK_LWIN, true), Pass);
            assert_eq!(state.event(true, letter, true), Pass);
            assert_eq!(state.event(false, letter, true), Pass);
            assert_eq!(state.event(false, VK_LWIN, true), Pass);
            assert_eq!(state.win_held, None);
        }

        // Physical chords (Win+D, Win+E, Win+R, Win+V, Win+L, Win+Shift, Win+Arrow) inject
        // Win DOWN on chord key and release cleanly via ReleaseChord without sticking.
        for vk in [b'D' as u16, b'E' as u16, b'R' as u16, b'V' as u16, b'L' as u16, 16, 37] {
            assert_eq!(state.event(true, VK_LWIN, false), Swallow);
            assert_eq!(state.event(true, vk, false), Forward(VK_LWIN));
            assert_eq!(state.event(true, VK_LWIN, true), Pass);
            assert_eq!(state.event(true, VK_LWIN, false), Swallow);
            if vk == 16 {
                assert_eq!(state.event(true, b'S' as u16, false), Pass);
                assert_eq!(state.event(false, b'S' as u16, false), Pass);
            }
            assert_eq!(state.event(false, vk, false), Pass);
            assert_eq!(state.event(false, VK_LWIN, false), ReleaseChord(VK_LWIN));
            assert_eq!(state.event(false, VK_LWIN, true), Pass);
            assert!(!state.chord_forwarded && state.win_held.is_none());
        }

        // Verify chord forward & release sequences always mask Win with tagged VK_F24 (0x87)
        let fwd = chord_forward_inputs(VK_LWIN);
        let rel = chord_release_inputs(VK_LWIN);
        unsafe {
            assert_eq!(fwd[0].Anonymous.ki.wVk, VK_LWIN);
            assert_eq!(fwd[1].Anonymous.ki.wVk, VK_F24_MASK);
            assert_eq!(fwd[2].Anonymous.ki.wVk, VK_F24_MASK);
            assert_eq!(fwd[2].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
            assert_eq!(fwd[0].Anonymous.ki.dwExtraInfo, INPUT_TAG);
            assert_eq!(rel[0].Anonymous.ki.wVk, VK_F24_MASK);
            assert_eq!(rel[1].Anonymous.ki.wVk, VK_F24_MASK);
            assert_eq!(rel[1].Anonymous.ki.dwFlags, KEYEVENTF_KEYUP);
            assert_eq!(rel[2].Anonymous.ki.wVk, VK_LWIN);
            assert_eq!(
                rel[2].Anonymous.ki.dwFlags,
                KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
            );
            assert_eq!(rel[2].Anonymous.ki.dwExtraInfo, INPUT_TAG);
        }
    }

    #[test]
    fn taskband_record_bounds() {
        let valid = [0, 6, 0, 0, 0, 4, 0, 1, 2, 0, 0, 255];
        assert_eq!(taskband_pidls(&valid).len(), 1);
        for i in 0..11 {
            assert!(taskband_pidls(&valid[..i]).is_empty());
        }
        for (i, v) in [(1, 255), (5, 1), (5, 255), (9, 2)] {
            let mut bad = valid;
            bad[i] = v;
            assert!(taskband_pidls(&bad).is_empty());
        }
        if std::env::var_os("STARTUP_TEST_APPS_FOLDER").is_some() {
            let bytes = taskband_bytes().unwrap_or_default();
            let pins = discover_windows_taskbar_pins();
            eprintln!(
                "Taskband records {}, resolved with shortcuts {}",
                taskband_pidls(&bytes).len(),
                pins.len()
            );
            if !bytes.is_empty() {
                assert!(!pins.is_empty());
            }
        }
    }

    #[test]
    fn compute_start_drawer_rect_clamps_inside_monitor_at_high_dpi() {
        // 1920x1080 @ 150% DPI: 620x560 logical -> 930x840 physical, fits cleanly
        let r150 = compute_start_drawer_rect([0, 0, 1920, 1080], 620, 560, true, 144);
        assert_eq!(r150[2], 930);
        assert_eq!(r150[3], 840);
        assert!(r150[0] >= 0 && r150[0] + r150[2] <= 1920);
        assert!(r150[1] >= 0 && r150[1] + r150[3] <= 1080);

        // Small 1366x768 @ 200% DPI: 620x560 logical -> 1240x1120 physical -> must clamp inside 768
        let r_small = compute_start_drawer_rect([0, 0, 1366, 768], 620, 560, true, 192);
        assert!(r_small[2] <= 1366);
        assert!(r_small[3] < 768);
        assert!(r_small[1] >= 0);
        assert!(r_small[1] + r_small[3] <= 768);
    }

    #[test]
    fn friendly_app_name_normalizes_known_exes_and_falls_back_to_title() {
        assert_eq!(
            friendly_app_name(r"C:\Program Files\VSCode\Code.exe", "main.rs"),
            "Visual Studio Code"
        );
        assert_eq!(
            friendly_app_name(r"C:\Windows\System32\ApplicationFrameHost.exe", "Settings"),
            "Settings"
        );
        assert_eq!(
            friendly_app_name(r"C:\Apps\customTool.exe", "Window"),
            "CustomTool"
        );
    }
}
