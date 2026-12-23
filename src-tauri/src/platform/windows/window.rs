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
    guard_on_owner_thread(win)?;
    ensure_shell_style(win)?;
    set_webview_transparent_bg(win);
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
// Tao rebuilds styles and extended styles on click-through/focus changes and
// always writes WS_CAPTION | WS_SYSMENU + WS_EX_WINDOWEDGE. Combining WS_CAPTION
// with WS_EX_LAYERED causes DWM to fall back to a classic Win32 frame + opaque
// black client area. Catch both GWL_STYLE and GWL_EXSTYLE synchronously.
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError},
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE, GWL_STYLE,
            STYLESTRUCT, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            WM_NCDESTROY, WM_STYLECHANGING, WS_BORDER, WS_CAPTION, WS_CHILD, WS_DLGFRAME,
            WS_EX_APPWINDOW, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_EX_TOOLWINDOW,
            WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
        },
    },
};

#[repr(C)]
struct Margins {
    cx_left_width: i32,
    cx_right_width: i32,
    cy_top_height: i32,
    cy_bottom_height: i32,
}

#[link(name = "dwmapi")]
extern "system" {
    fn DwmExtendFrameIntoClientArea(hwnd: HWND, p_mar_inset: *const Margins) -> i32;
}

// The visible 40 ms worker observes these messages without enumerating displays
// on every tick. Hidden shells simply place from a fresh snapshot on Show.
use std::sync::atomic::{AtomicU64, Ordering};
static DISPLAY_EPOCH: AtomicU64 = AtomicU64::new(1);
pub fn display_epoch() -> u64 {
    DISPLAY_EPOCH.load(Ordering::Acquire)
}

const SUBCLASS: usize = 0x4e544348;

const OVERLAY_FRAME_BITS: u32 = WS_CAPTION
    | WS_THICKFRAME
    | WS_BORDER
    | WS_DLGFRAME
    | WS_SYSMENU
    | WS_MINIMIZEBOX
    | WS_MAXIMIZEBOX;

const OVERLAY_EX_STRIP_BITS: u32 =
    WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME;

/// Strips every Win32 titlebar/border/caption bit and enforces `WS_POPUP`.
pub fn sanitize_overlay_style(style: u32) -> u32 {
    (style & !OVERLAY_FRAME_BITS) | WS_POPUP
}

/// Strips every Win32 titlebar/border/caption bit for child desktop layers (`WS_CHILD`).
pub fn sanitize_child_overlay_style(style: u32) -> u32 {
    (style & !(OVERLAY_FRAME_BITS | WS_POPUP)) | WS_CHILD
}

/// Enforces `WS_EX_TOOLWINDOW` and strips taskbar/frame-edge bits while preserving
/// caller flags such as `WS_EX_LAYERED`, `WS_EX_TRANSPARENT`, `WS_EX_TOPMOST`, `WS_EX_NOACTIVATE`.
pub fn sanitize_overlay_exstyle(bits: u32) -> u32 {
    (bits | WS_EX_TOOLWINDOW) & !OVERLAY_EX_STRIP_BITS
}

fn shell_bits(bits: u32) -> u32 {
    sanitize_overlay_exstyle(bits)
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
    match msg {
        0x0083 | 0x0085 => return 0, // WM_NCCALCSIZE, WM_NCPAINT
        0x0086 => return 1,          // WM_NCACTIVATE
        _ => {}
    }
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
    if msg == WM_STYLECHANGING && lp != 0 {
        let change = unsafe { &mut *(lp as *mut STYLESTRUCT) };
        if (wp as i32) == GWL_EXSTYLE {
            change.styleNew = sanitize_overlay_exstyle(change.styleNew);
        } else if (wp as i32) == GWL_STYLE {
            change.styleNew = if change.styleNew & WS_CHILD != 0 {
                sanitize_child_overlay_style(change.styleNew)
            } else {
                sanitize_overlay_style(change.styleNew)
            };
        }
    }
    result
}
// SetWindowSubclass must run on the HWND owner, including for worker-built WebViews.
fn guard_on_owner_thread(win: &WebviewWindow) -> Result<(), String> {
    let overlay = win.clone();
    win.run_on_main_thread(move || {
        let Ok(raw) = overlay.hwnd() else { return };
        let hwnd = raw.0;
        if let Err(err) = install_shell_guard(hwnd) {
            eprintln!("{}: {err}", overlay.label());
            return;
        }
        apply_borderless_transparent_hwnd(hwnd);
        unsafe {
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }).map_err(|e| e.to_string())
}

fn install_shell_guard(hwnd: HWND) -> Result<(), String> {
    if unsafe { SetWindowSubclass(hwnd, Some(shell_guard), SUBCLASS, 0) } == 0 {
        return Err("install notch shell style guard failed".into());
    }
    Ok(())
}

/// Extends DWM composition across the entire client area (`MARGINS { -1, -1, -1, -1 }`).
pub fn extend_dwm_frame_sheet(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let margins = Margins {
        cx_left_width: -1,
        cx_right_width: -1,
        cy_top_height: -1,
        cy_bottom_height: -1,
    };
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
    }
}

/// Ensures WebView2's `DefaultBackgroundColor` is fully transparent (`RGBA(0, 0, 0, 0)`).
pub fn set_webview_transparent_bg(win: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller2, COREWEBVIEW2_COLOR,
    };
    use windows_core::Interface;
    let _ = win.with_webview(|w| unsafe {
        if let Ok(ctrl2) = w.controller().cast::<ICoreWebView2Controller2>() {
            let _ = ctrl2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 0,
                R: 0,
                G: 0,
                B: 0,
            });
        }
    });
}

/// Sanitizes an overlay HWND's Win32 styles (`WS_POPUP`, zero caption/border bits,
/// `WS_EX_TOOLWINDOW`, zero `WS_EX_APPWINDOW`/`WS_EX_WINDOWEDGE`), installs the
/// `WM_STYLECHANGING` guard, and extends the DWM transparent sheet across the full client area.
pub fn apply_borderless_transparent_hwnd(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    unsafe {
        let old_style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let want_style = if old_style & WS_CHILD != 0 {
            sanitize_child_overlay_style(old_style)
        } else {
            sanitize_overlay_style(old_style)
        };
        let style_changed = want_style != old_style;
        if style_changed {
            SetWindowLongPtrW(hwnd, GWL_STYLE, want_style as isize);
        }
        let old_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let want_ex = sanitize_overlay_exstyle(old_ex);
        let ex_changed = want_ex != old_ex;
        if ex_changed {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, want_ex as isize);
        }
        extend_dwm_frame_sheet(hwnd);
        if style_changed || ex_changed {
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// Applies full borderless + transparent DWM + WebView2 alpha-0 configuration to any
/// dynamic overlay `WebviewWindow` (`dock`, `taskbar-island`, `start-drawer`, `widgets`, `screen-tools`).
pub fn configure_overlay_window(win: &WebviewWindow) -> Result<(), String> {
    let hwnd = win.hwnd().map_err(|e| e.to_string())?.0;
    if hwnd.is_null() {
        return Err("null overlay HWND".into());
    }
    guard_on_owner_thread(win)?;
    set_webview_transparent_bg(win);
    Ok(())
}

pub fn ensure_shell_style(win: &WebviewWindow) -> Result<(), String> {
    let hwnd = win
        .hwnd()
        .map_err(|e| format!("get notch window for shell style: {e}"))?
        .0;
    unsafe {
        SetLastError(0);
        let old_style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let want_style = if old_style & WS_CHILD != 0 {
            sanitize_child_overlay_style(old_style)
        } else {
            sanitize_overlay_style(old_style)
        };
        let mut frame_dirty = false;
        if want_style != old_style {
            SetLastError(0);
            if SetWindowLongPtrW(hwnd, GWL_STYLE, want_style as _) == 0 && GetLastError() != 0 {
                return Err(format!(
                    "write notch window style: {}",
                    std::io::Error::last_os_error()
                ));
            }
            frame_dirty = true;
        }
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
            frame_dirty = true;
        }
        extend_dwm_frame_sheet(hwnd);
        if frame_dirty
            && SetWindowPos(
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
        assert_eq!(
            shell_bits(keep | WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE),
            keep | WS_EX_TOOLWINDOW
        );
        assert_eq!(shell_bits(0), WS_EX_TOOLWINDOW);
    }

    #[test]
    fn overlay_style_sanitization_strips_caption_frame_and_sets_popup() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            WS_CLIPSIBLINGS, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };
        let dirty = WS_OVERLAPPEDWINDOW
            | WS_CAPTION
            | WS_THICKFRAME
            | WS_BORDER
            | WS_DLGFRAME
            | WS_SYSMENU
            | WS_MINIMIZEBOX
            | WS_MAXIMIZEBOX
            | WS_CLIPSIBLINGS
            | WS_VISIBLE;
        let clean = sanitize_overlay_style(dirty);
        assert_eq!(clean & WS_CAPTION, 0);
        assert_eq!(clean & WS_THICKFRAME, 0);
        assert_eq!(clean & WS_BORDER, 0);
        assert_eq!(clean & WS_DLGFRAME, 0);
        assert_eq!(clean & WS_SYSMENU, 0);
        assert_eq!(clean & WS_MINIMIZEBOX, 0);
        assert_eq!(clean & WS_MAXIMIZEBOX, 0);
        assert_ne!(clean & WS_POPUP, 0);
        assert_ne!(clean & WS_CLIPSIBLINGS, 0);
        assert_ne!(clean & WS_VISIBLE, 0);

        let child = sanitize_child_overlay_style(dirty | WS_POPUP);
        assert_eq!(child & WS_CAPTION, 0);
        assert_eq!(child & WS_POPUP, 0);
        assert_ne!(child & WS_CHILD, 0);
    }
}
