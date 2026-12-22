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
        Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, POINT, RECT},
        Graphics::Gdi::{
            CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits,
            GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MonitorFromWindow, SelectObject,
            BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HMONITOR, MONITORINFO,
            MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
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
            Input::KeyboardAndMouse::{RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_NOREPEAT},
            Shell::{SHGetFileInfoW, ShellExecuteW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON},
            WindowsAndMessaging::{
                DestroyIcon, DispatchMessageW, DrawIconEx, EnumWindows, FindWindowW,
                GetClassNameW, GetForegroundWindow, GetMessageW, GetWindow, GetWindowLongPtrW,
                GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
                IsZoomed, PeekMessageW, PostMessageW, SendMessageTimeoutW, SetForegroundWindow,
                SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage, DI_NORMAL,
                GWL_EXSTYLE, GW_OWNER, HWND_BROADCAST, HWND_TOPMOST, MSG, PM_NOREMOVE,
                SMTO_ABORTIFHUNG, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
                SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNA, SW_SHOWNORMAL, WM_CLOSE, WM_HOTKEY,
                WM_SETTINGCHANGE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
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
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWCP_ROUND: u32 = 2;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
const DWMSBT_TRANSIENTWINDOW: u32 = 3;

const EXPLORER_ADV_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const TASKBAR_AL_VALUE: &str = "TaskbarAl";

const HOTKEY_START_DRAWER: i32 = 0x51B1;
const VK_SPACE_KEY: u32 = 0x20;
const MAX_ICON_CACHE: usize = 512;

/// Height (in logical DIPs) of the Floating Island Taskbar window including top transparent
/// headroom for the liquid-glass cursor wave crest, floating hover tooltip pill, and context menu.
pub const ISLAND_WINDOW_HEIGHT: i32 = 160;
pub const ISLAND_BOTTOM_MARGIN: i32 = 8;
pub const ISLAND_PILL_HEIGHT: i32 = 58;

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

/// Installs a one-time panic hook that restores the native Windows taskbar if the process
/// ever panics while `Shell_TrayWnd` is hidden.
fn ensure_panic_restore_hook() {
    if PANIC_HOOK_INSTALLED
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            if NATIVE_TASKBAR_HIDDEN.load(Ordering::Acquire) {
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
            let tracked = HIDDEN_TRAY_HWND.load(Ordering::Acquire);
            let visible_now = unsafe { IsWindowVisible(hwnd) != 0 };
            if visible_now || tracked != (hwnd as usize) || !was_hidden {
                ensure_panic_restore_hook();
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

/// Unconditionally restores the primary native Windows taskbar (`SW_SHOW` + `ACCENT_DISABLED`).
pub fn restore_native_taskbar() {
    if let Some(hwnd) = find_primary_taskbar_hwnd() {
        let _ = apply_to_hwnd(hwnd, "normal", 0);
        unsafe {
            ShowWindow(hwnd, SW_SHOW);
        }
    }
    HIDDEN_TRAY_HWND.store(0, Ordering::Release);
    NATIVE_TASKBAR_HIDDEN.store(false, Ordering::Release);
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

/// Applies real native Win32 DWM rounded corners + Acrylic/Blur backdrop directly to our
/// `start-drawer` HWND so real desktop/app content behind the Start Menu blurs smoothly.
pub fn apply_start_drawer_backdrop(hwnd: usize, abgr: u32) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd as HWND;
    let dwm_hr = unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            h,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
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

/// Pure DIP-aware geometry solver for the Floating Island Taskbar window `[x, y, width, height]`.
pub fn compute_island_rect(mon: [i32; 4], shape: &str, dpi: u32) -> [i32; 4] {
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
    let height = scale_dip(ISLAND_WINDOW_HEIGHT, dpi).min(max_h);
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
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let next_ex = (ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) & !WS_EX_APPWINDOW;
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

/// Hides the Floating Island Taskbar window cleanly.
pub fn hide_taskbar_island(hwnd: usize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        ShowWindow(hwnd as HWND, SW_HIDE);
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
    let [x, y, phys_w, phys_h] =
        compute_start_drawer_rect(area, width, height, island_active, dpi);
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let next_ex = (ex | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW;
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
    apply_start_drawer_backdrop(hwnd, backdrop_abgr);
    unsafe {
        ShowWindow(h, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(h);
    }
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
                "code" => "Visual Studio Code".into(),
                "explorer" => "File Explorer".into(),
                "windowsterminal" | "wt" => "Windows Terminal".into(),
                "powershell" | "pwsh" => "PowerShell".into(),
                "notepad" => "Notepad".into(),
                "spotify" => "Spotify".into(),
                "discord" => "Discord".into(),
                "whatsapp" => "WhatsApp".into(),
                "steam" => "Steam".into(),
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
    if ctx.out.len() >= 32 {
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
pub fn focus_or_toggle_window(hwnd: usize) -> Result<(), String> {
    if hwnd == 0 {
        return Err("Invalid window handle.".into());
    }
    let h = hwnd as HWND;
    unsafe {
        if IsWindow(h) == 0 {
            return Err("Window is no longer open.".into());
        }
        let fg = GetForegroundWindow();
        if fg == h && IsIconic(h) == 0 {
            ShowWindow(h, SW_MINIMIZE);
        } else if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        } else {
            let _ = SetForegroundWindow(h);
        }
    }
    Ok(())
}

/// Requests a running top-level window to close cleanly via `WM_CLOSE`.
pub fn close_window(hwnd: usize) -> Result<(), String> {
    if hwnd == 0 {
        return Err("Invalid window handle.".into());
    }
    let h = hwnd as HWND;
    unsafe {
        if IsWindow(h) == 0 {
            return Err("Window is no longer open.".into());
        }
        let mut pid = 0u32;
        if GetWindowThreadProcessId(h, &mut pid) != 0 && pid == std::process::id() {
            return Err("Cannot close Start Up internal window.".into());
        }
        let _ = PostMessageW(h, WM_CLOSE, 0, 0);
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

fn extract_icon_png_uncached(path: &str) -> Option<String> {
    let wide = wide_null(path);
    let mut shfi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let res = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            &mut shfi,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if res == 0 || shfi.hIcon.is_null() {
        return None;
    }

    let hicon = shfi.hIcon;
    let size = 32usize;
    let mut bgra = vec![0u8; size * size * 4];
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32), // top-down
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

    let ok = unsafe {
        let hdc = CreateCompatibleDC(null_mut());
        if hdc.is_null() {
            false
        } else {
            let bmp = CreateCompatibleBitmap(hdc, size as i32, size as i32);
            if bmp.is_null() {
                DeleteDC(hdc);
                false
            } else {
                let prev = SelectObject(hdc, bmp);
                let drawn = DrawIconEx(
                    hdc,
                    0,
                    0,
                    hicon,
                    size as i32,
                    size as i32,
                    0,
                    null_mut(),
                    DI_NORMAL,
                ) != 0;
                // Win32 GetDIBits requires the bitmap to NOT be selected into any DC.
                SelectObject(hdc, prev);
                let lines = if drawn {
                    GetDIBits(
                        hdc,
                        bmp,
                        0,
                        size as u32,
                        bgra.as_mut_ptr().cast(),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    )
                } else {
                    0
                };
                DeleteObject(bmp);
                DeleteDC(hdc);
                lines == size as i32
            }
        }
    };

    unsafe {
        DestroyIcon(hicon);
    }

    if !ok {
        return None;
    }

    let (bgra_chunks, _) = bgra.as_chunks::<4>();
    let any_alpha = bgra_chunks.iter().any(|px| px[3] != 0);
    let mut rgba = vec![0u8; bgra.len()];
    let (rgba_chunks, _) = rgba.as_chunks_mut::<4>();
    for (src, dst) in bgra_chunks.iter().zip(rgba_chunks.iter_mut()) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = if any_alpha {
            src[3]
        } else if src[0] != 0 || src[1] != 0 || src[2] != 0 {
            255
        } else {
            0
        };
    }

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
    out.sort_by_key(|a| a.name.to_ascii_lowercase());
    out
}

/// Opens Windows File Explorer cleanly.
pub fn open_file_explorer() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Could not open File Explorer: {e}"))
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
        "lnk" => {
            let verb = wide_null("open");
            let file = wide_null(target.to_str().ok_or("Unsupported target path encoding.")?);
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
                Err(format!("Windows could not launch shortcut ({res})."))
            } else {
                Ok(())
            }
        }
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

/// Listens for the global `Alt+Space` hotkey to toggle the Living-Glass Start Drawer.
/// Materializes the Win32 message queue via `PeekMessageW` and completes `RegisterHotKey`
/// BEFORE signaling readiness back to the spawner so `PostThreadMessageW(WM_QUIT)` can
/// never race startup.
pub fn listen_start_hotkey(app: AppHandle, ready: std::sync::mpsc::Sender<Result<u32, String>>) {
    unsafe {
        let mut msg = MSG::default();
        // Force creation of this thread's Win32 message queue before exposing `tid`.
        let _ = PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        let tid = GetCurrentThreadId();
        let _ = UnregisterHotKey(null_mut(), HOTKEY_START_DRAWER);
        let registered = RegisterHotKey(
            null_mut(),
            HOTKEY_START_DRAWER,
            MOD_ALT | MOD_NOREPEAT,
            VK_SPACE_KEY,
        ) != 0;

        if !registered {
            let _ = ready.send(Err(
                "Alt+Space is already registered by another app.".into(),
            ));
            return;
        }

        let _ = ready.send(Ok(tid));

        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY && (msg.wParam as i32) == HOTKEY_START_DRAWER {
                let handle = app.clone();
                let _ = std::thread::Builder::new()
                    .name("start-drawer-hotkey".into())
                    .spawn(move || {
                        let _ = crate::taskbar::toggle_start_drawer(&handle);
                    });
            } else {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        UnregisterHotKey(null_mut(), HOTKEY_START_DRAWER);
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
        assert_eq!(r200[3], scale_dip(ISLAND_WINDOW_HEIGHT, 192));
        assert_eq!(r200[1], 2160 - scale_dip(ISLAND_WINDOW_HEIGHT, 192));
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
