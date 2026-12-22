//! Windows desktop-layer host for the single-WebView Living-Glass Widgets Engine.
//! All Win32 desktop-layer, cursor hit-testing, and lightweight system-glance calls
//! live strictly inside `platform/windows/`.
use std::sync::Mutex;
use windows_sys::Win32::{
    Foundation::{FILETIME, HWND, POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY},
    System::{
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::GetSystemTimes,
    },
    UI::WindowsAndMessaging::{
        GetCursorPos, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE,
        HWND_BOTTOM, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TRANSPARENT,
    },
};

/// Screen-space bounding rectangle `[x, y, w, h]` in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Pure hit-test helper: returns `true` when `(px, py)` falls inside any active widget rectangle.
pub fn point_in_any_widget_rect(px: i32, py: i32, rects: &[ScreenRect]) -> bool {
    rects.iter().any(|r| {
        r.w > 0
            && r.h > 0
            && px >= r.x
            && py >= r.y
            && px < r.x.saturating_add(r.w)
            && py < r.y.saturating_add(r.h)
    })
}

/// Pure memory usage percentage helper (`0..=100`).
pub fn compute_memory_percent(total_phys: u64, avail_phys: u64) -> u8 {
    if total_phys == 0 {
        return 0;
    }
    let used = total_phys.saturating_sub(avail_phys);
    let pct = ((used as u128).saturating_mul(100) + (total_phys as u128 / 2)) / (total_phys as u128);
    pct.min(100) as u8
}

/// Pure battery percentage helper (`0..=100`, or `None` when no battery / unknown `255`).
pub fn sanitize_battery_percent(raw_life_percent: u8, battery_flag: u8) -> Option<u8> {
    // 128 = no system battery, 255 = unknown status
    if (battery_flag & 128) != 0 || raw_life_percent == 255 {
        return None;
    }
    Some(raw_life_percent.min(100))
}

/// Pure CPU utilization percentage from two `(idle, kernel, user)` 100ns tick snapshots.
pub fn compute_cpu_percent(prev: (u64, u64, u64), curr: (u64, u64, u64)) -> u8 {
    let idle_d = curr.0.saturating_sub(prev.0);
    let kernel_d = curr.1.saturating_sub(prev.1);
    let user_d = curr.2.saturating_sub(prev.2);
    // On Windows, `kernel` includes `idle`.
    let total_d = kernel_d.saturating_add(user_d);
    if total_d == 0 {
        return 0;
    }
    let busy_d = total_d.saturating_sub(idle_d);
    let pct = ((busy_d as u128).saturating_mul(100) + (total_d as u128 / 2)) / (total_d as u128);
    pct.min(100) as u8
}

/// Returns the monitor work area `[x, y, width, height]` in physical pixels for the monitor
/// containing `(anchor_x, anchor_y)`, falling back to the primary monitor work area.
pub fn monitor_work_area(anchor_x: i32, anchor_y: i32) -> [i32; 4] {
    unsafe {
        let pt = POINT {
            x: anchor_x,
            y: anchor_y,
        };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        if !hmon.is_null() {
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                rcMonitor: RECT::default(),
                rcWork: RECT::default(),
                dwFlags: 0,
            };
            if GetMonitorInfoW(hmon, &mut mi) != 0 {
                let w = (mi.rcWork.right - mi.rcWork.left).max(1);
                let h = (mi.rcWork.bottom - mi.rcWork.top).max(1);
                return [mi.rcWork.left, mi.rcWork.top, w, h];
            }
        }
    }
    [0, 0, 1920, 1040]
}

/// Configures the widgets window as a bottom-layer desktop tool window (`WS_EX_TOOLWINDOW |
/// WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`, removing `WS_EX_APPWINDOW`) pinned at `HWND_BOTTOM`
/// across the target monitor work area `[x, y, width, height]`.
/// Never uses `SetWindowRgn`.
pub fn position_bottom_layer(
    hwnd: usize,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    if hwnd == 0 {
        return Err("Invalid widgets HWND.".into());
    }
    let h = hwnd as HWND;
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let next_ex =
            (ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT) & !WS_EX_APPWINDOW;
        SetWindowLongPtrW(h, GWL_EXSTYLE, next_ex as isize);

        SetWindowPos(
            h,
            HWND_BOTTOM,
            x,
            y,
            width.max(1),
            height.max(1),
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }
    Ok(())
}

/// Keeps the widgets HWND pinned at `HWND_BOTTOM` without activating or stealing focus.
pub fn keep_at_bottom(hwnd: usize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        SetWindowPos(
            hwnd as HWND,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

/// Toggles `WS_EX_TRANSPARENT` cleanly for zero-`SetWindowRgn` selective click-through.
/// When `click_through` is `true`, clicks pass straight through to desktop icons/menus.
/// When `click_through` is `false`, the cursor is over an active widget (or Arrange Mode)
/// and can interact with widget controls or drag handles.
pub fn set_click_through(hwnd: usize, click_through: bool) {
    if hwnd == 0 {
        return;
    }
    let h = hwnd as HWND;
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let has_transparent = (ex & WS_EX_TRANSPARENT) != 0;
        let has_noactivate = (ex & WS_EX_NOACTIVATE) != 0;
        if has_transparent == click_through && has_noactivate == click_through {
            return;
        }
        let next_ex = if click_through {
            (ex | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT) & !WS_EX_APPWINDOW
        } else {
            // Clear WS_EX_NOACTIVATE alongside WS_EX_TRANSPARENT so Quick Scratchpad
            // and snippet inputs can receive keyboard focus cleanly on click.
            (ex | WS_EX_TOOLWINDOW) & !(WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_APPWINDOW)
        };
        SetWindowLongPtrW(h, GWL_EXSTYLE, next_ex as isize);
        SetWindowPos(
            h,
            HWND_BOTTOM,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Hides the widgets window cleanly during teardown.
pub fn hide_window(hwnd: usize) {
    if hwnd == 0 {
        return;
    }
    unsafe {
        ShowWindow(hwnd as HWND, SW_HIDE);
    }
}

/// Returns the current cursor position in physical screen coordinates.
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

/// Lightweight native system metrics snapshot (zero WMI / zero subprocess spawning).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NativeSystemGlance {
    pub cpu_pct: u8,
    pub ram_pct: u8,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub battery_pct: Option<u8>,
    pub battery_charging: bool,
    pub on_battery: bool,
}

static PREV_CPU_TIMES: Mutex<Option<(u64, u64, u64)>> = Mutex::new(None);

fn filetime_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

/// Samples real Windows CPU %, RAM %, and Battery % using `GetSystemTimes`,
/// `GlobalMemoryStatusEx`, and `GetSystemPowerStatus`.
pub fn sample_system_glance() -> NativeSystemGlance {
    let cpu_pct = unsafe {
        let mut idle = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        if GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0 {
            let curr = (filetime_u64(idle), filetime_u64(kernel), filetime_u64(user));
            let mut guard = PREV_CPU_TIMES.lock().unwrap_or_else(|e| e.into_inner());
            let pct = guard.map(|prev| compute_cpu_percent(prev, curr)).unwrap_or(0);
            *guard = Some(curr);
            pct
        } else {
            0
        }
    };

    let (ram_pct, ram_used_mb, ram_total_mb) = unsafe {
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut mem) != 0 {
            let total = mem.ullTotalPhys;
            let avail = mem.ullAvailPhys;
            let used = total.saturating_sub(avail);
            let pct = if mem.dwMemoryLoad <= 100 {
                mem.dwMemoryLoad as u8
            } else {
                compute_memory_percent(total, avail)
            };
            (pct, used / (1024 * 1024), total / (1024 * 1024))
        } else {
            (0, 0, 0)
        }
    };

    let (battery_pct, battery_charging, on_battery) = unsafe {
        let mut pwr = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut pwr) != 0 {
            let pct = sanitize_battery_percent(pwr.BatteryLifePercent, pwr.BatteryFlag);
            let charging = (pwr.BatteryFlag & 8) != 0 || (pwr.ACLineStatus == 1 && pct.is_some());
            let on_bat = pwr.ACLineStatus == 0;
            (pct, charging, on_bat)
        } else {
            (None, false, false)
        }
    };

    NativeSystemGlance {
        cpu_pct,
        ram_pct,
        ram_used_mb,
        ram_total_mb,
        battery_pct,
        battery_charging,
        on_battery,
    }
}
