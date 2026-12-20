//! All native code is scoped to our own two shell HWNDs. Never clip a surface.
use tauri::WebviewWindow;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    UI::{
        HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON},
        WindowsAndMessaging::{
            GetCursorPos, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsZoomed,
        },
    },
};
pub fn init(win: &WebviewWindow) -> Result<usize, String> {
    let hwnd = win.hwnd().map_err(|e| e.to_string())?.0;
    if hwnd.is_null() {
        return Err("null shell HWND".into());
    }
    install_shell_guard(hwnd)?;
    ensure_shell_style(win)?;
    win.set_ignore_cursor_events(true)
        .map_err(|e| e.to_string())?;
    Ok(hwnd as usize)
}
pub fn prepare_thread() -> Result<(), String> {
    if unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.is_null()
    {
        Err(format!(
            "cursor DPI awareness: {}",
            std::io::Error::last_os_error()
        ))
    } else {
        Ok(())
    }
}
pub fn cursor() -> Result<[i32; 2], String> {
    let mut p = POINT::default();
    if unsafe { GetCursorPos(&mut p) } == 0 {
        Err(format!("GetCursorPos: {}", std::io::Error::last_os_error()))
    } else {
        Ok([p.x, p.y])
    }
}
pub fn sample(hwnd: usize) -> Result<([i32; 2], [i32; 4]), String> {
    let p = cursor()?;
    let mut r = RECT::default();
    if unsafe { GetWindowRect(hwnd as HWND, &mut r) } == 0 {
        return Err(format!(
            "GetWindowRect: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok((p, [r.left, r.top, r.right, r.bottom]))
}
// Ignore our own windows (e.g. Settings): retain the last foreign foreground state.
pub fn maximized() -> Option<bool> {
    unsafe {
        let w = GetForegroundWindow();
        if w.is_null() {
            return Some(false);
        }
        let mut pid = 0;
        if GetWindowThreadProcessId(w, &mut pid) == 0 || pid == std::process::id() {
            return None;
        }
        Some(IsZoomed(w) != 0)
    }
}
pub fn left_down() -> bool {
    unsafe { GetAsyncKeyState(VK_LBUTTON as i32) < 0 }
}
pub fn keys() -> (bool, bool) {
    unsafe {
        (
            GetAsyncKeyState(VK_LBUTTON as i32) < 0 || GetAsyncKeyState(VK_RBUTTON as i32) < 0,
            GetAsyncKeyState(VK_ESCAPE as i32) < 0,
        )
    }
}
/// Return focus on an explicit menu close only if the user's foreground
/// window is still ours and the previous HWND still belongs to the same PID.
#[derive(Clone, Copy)]
pub struct FocusTarget {
    hwnd: usize,
    pid: u32,
}
pub fn capture_focus(win: &WebviewWindow) -> Result<Option<FocusTarget>, String> {
    let own = win.hwnd().map_err(|e| e.to_string())?.0;
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() || hwnd == own {
        return Ok(None);
    }
    let mut pid = 0;
    Ok(
        (unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } != 0).then_some(FocusTarget {
            hwnd: hwnd as usize,
            pid,
        }),
    )
}
pub fn restore_focus(win: &WebviewWindow, previous: Option<FocusTarget>) -> Result<(), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if let Some(p) = previous {
        let own = win.hwnd().map_err(|e| e.to_string())?.0;
        let mut pid = 0;
        if unsafe { GetForegroundWindow() } == own
            && unsafe { GetWindowThreadProcessId(p.hwnd as HWND, &mut pid) } != 0
            && pid == p.pid
        {
            // Windows retains the final say on foreground activation.
            unsafe {
                SetForegroundWindow(p.hwnd as HWND);
            }
        }
    }
    Ok(())
}
// Scope the shell policy strictly to each shell's owner thread and HWND.
// Tao rebuilds extended styles on click-through changes. Catch the proposed
// style word, changing just these two bits without replacing Tao's input flags.
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, STYLESTRUCT,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_NCDESTROY,
            WM_STYLECHANGING, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
        },
    },
};
// The visible 40 ms worker observes these messages without enumerating displays
// on every tick. Hidden shells simply place from a fresh snapshot on Show.
use std::sync::atomic::{AtomicU64, Ordering};
static DISPLAY_EPOCH: AtomicU64 = AtomicU64::new(1);
pub fn display_epoch() -> u64 {
    DISPLAY_EPOCH.load(Ordering::Acquire)
}

const SUBCLASS: usize = 0x4e544348;
fn shell_bits(bits: u32) -> u32 {
    (bits | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW
}
unsafe extern "system" fn shell_guard(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _: usize,
) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_SETWORKAREA, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_SETTINGCHANGE,
    };
    if matches!(msg, WM_DISPLAYCHANGE | WM_DPICHANGED)
        || (msg == WM_SETTINGCHANGE && wp == SPI_SETWORKAREA as usize)
    {
        DISPLAY_EPOCH.fetch_add(1, Ordering::Release);
    }
    if msg == WM_NCDESTROY {
        unsafe {
            RemoveWindowSubclass(hwnd, Some(shell_guard), id);
        }
    }
    let result = unsafe { DefSubclassProc(hwnd, msg, wp, lp) };
    if msg == WM_STYLECHANGING && (wp as i32) == GWL_EXSTYLE && lp != 0 {
        // Windows supplies a writable STYLESTRUCT for this synchronous message.
        let change = unsafe { &mut *(lp as *mut STYLESTRUCT) };
        change.styleNew = shell_bits(change.styleNew);
    }
    result
}
fn install_shell_guard(hwnd: HWND) -> Result<(), String> {
    if unsafe { SetWindowSubclass(hwnd, Some(shell_guard), SUBCLASS, 0) } == 0 {
        return Err("install notch shell style guard failed".into());
    }
    Ok(())
}
pub fn ensure_shell_style(win: &WebviewWindow) -> Result<(), String> {
    let hwnd = win
        .hwnd()
        .map_err(|e| format!("get notch window for shell style: {e}"))?
        .0;
    unsafe {
        SetLastError(0);
        let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if old == 0 && GetLastError() != 0 {
            return Err(format!(
                "read notch extended style: {}",
                std::io::Error::last_os_error()
            ));
        }
        let wanted = shell_bits(old as u32);
        if wanted != old as u32 {
            SetLastError(0);
            if SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as _) == 0 && GetLastError() != 0 {
                return Err(format!(
                    "write notch extended style: {}",
                    std::io::Error::last_os_error()
                ));
            }
            if SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            ) == 0
            {
                return Err(format!(
                    "refresh notch frame: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
        let after = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if after & WS_EX_TOOLWINDOW == 0 || after & WS_EX_APPWINDOW != 0 {
            return Err("notch shell style did not stick".into());
        }
    }
    Ok(())
}
/// Consult the OS only when a shell starts a native travel/hide transition.
pub fn animation_enabled() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
    };
    let mut enabled: i32 = 1;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut enabled as *mut i32).cast(),
            0,
        )
    };
    enabled != 0
}

/// Move and resize the frameless shell in one native update. Two calls can paint
/// the old client at its new origin before WebView2 sees its new viewport.
pub fn place_atomic(
    w: &WebviewWindow,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let h = w.hwnd().map_err(|e| e.to_string())?.0;
    if unsafe {
        SetWindowPos(
            h,
            std::ptr::null_mut(),
            x,
            y,
            width as i32,
            height as i32,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    } == 0
    {
        Err(std::io::Error::last_os_error().to_string())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod shell_tests {
    use super::*;
    #[test]
    fn preserves_unrelated_bits() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        };
        let keep = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        assert_eq!(shell_bits(keep | WS_EX_APPWINDOW), keep | WS_EX_TOOLWINDOW);
        assert_eq!(shell_bits(0), WS_EX_TOOLWINDOW);
    }
}
