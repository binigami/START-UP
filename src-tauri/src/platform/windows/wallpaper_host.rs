//! Windows 10/11 (including 24H2+ Raised Desktop) WorkerW wallpaper host,
//! safe teardown/repaint, and foreground/battery auto-pause probes.
//! All Win32 desktop-layer calls live strictly inside `platform/windows/`.
use std::ptr;
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::{
        InvalidateRect, RedrawWindow, ScreenToClient, RDW_ALLCHILDREN, RDW_INVALIDATE,
        RDW_UPDATENOW,
    },
    System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
    UI::WindowsAndMessaging::{
        EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetDesktopWindow,
        GetForegroundWindow, GetParent, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, SendMessageTimeoutW,
        SetParent, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE,
        HWND_BOTTOM, SMTO_NORMAL, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
        SW_SHOWNOACTIVATE, WS_CHILD, WS_EX_NOACTIVATE,
        WS_EX_TRANSPARENT, WS_POPUP,
    },
    },
};

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Resolved desktop host target for attaching the wallpaper HWND behind icons.
#[derive(Debug, Clone, Copy)]
struct HostTarget {
    parent: HWND,
    insert_after: HWND,
}

unsafe extern "system" fn find_classic_workerw_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let def_view_cls = wide_null("SHELLDLL_DefView");
    let def_view = FindWindowExW(hwnd, ptr::null_mut(), def_view_cls.as_ptr(), ptr::null());
    if !def_view.is_null() {
        let worker_cls = wide_null("WorkerW");
        let worker = FindWindowExW(ptr::null_mut(), hwnd, worker_cls.as_ptr(), ptr::null());
        if !worker.is_null() {
            let out = lparam as *mut HWND;
            if !out.is_null() {
                *out = worker;
            }
            return 0; // stop enumeration
        }
    }
    1
}

/// Dual-path Progman / WorkerW discovery supporting both:
/// 1. Windows 11 24H2+ Raised Desktop (where `SHELLDLL_DefView` and `WorkerW` are children of `Progman`)
/// 2. Windows 10 / 11 Classic (where a top-level `WorkerW` sibling sits right after the `WorkerW` hosting `SHELLDLL_DefView`)
fn resolve_desktop_host() -> Result<HostTarget, String> {
    unsafe {
        let progman_cls = wide_null("Progman");
        let progman = FindWindowW(progman_cls.as_ptr(), ptr::null());
        if progman.is_null() {
            return Err("Desktop Progman window not found.".into());
        }

        // Ask Explorer to spawn the desktop wallpaper WorkerW layer.
        let mut msg_result: usize = 0;
        let _ = SendMessageTimeoutW(
            progman,
            0x052C,
            0xD,
            0x1,
            SMTO_NORMAL,
            1000,
            &mut msg_result,
        );

        let def_view_cls = wide_null("SHELLDLL_DefView");
        let worker_cls = wide_null("WorkerW");

        // Path A: Windows 11 24H2+ Raised Desktop layout.
        // SHELLDLL_DefView is a direct child of Progman, and a child WorkerW sits behind it.
        let progman_def_view =
            FindWindowExW(progman, ptr::null_mut(), def_view_cls.as_ptr(), ptr::null());
        if !progman_def_view.is_null() {
            let child_worker =
                FindWindowExW(progman, ptr::null_mut(), worker_cls.as_ptr(), ptr::null());
            if !child_worker.is_null() {
                return Ok(HostTarget {
                    parent: child_worker,
                    insert_after: HWND_BOTTOM,
                });
            }
        }

        // Path B: Classic Windows 10 / 11 layout.
        // Top-level WorkerW sibling immediately after the WorkerW containing SHELLDLL_DefView.
        let mut classic_worker: HWND = ptr::null_mut();
        EnumWindows(
            Some(find_classic_workerw_cb),
            (&mut classic_worker as *mut HWND) as LPARAM,
        );
        if !classic_worker.is_null() {
            return Ok(HostTarget {
                parent: classic_worker,
                insert_after: HWND_BOTTOM,
            });
        }

        // Fallback: attach directly to Progman behind SHELLDLL_DefView.
        if !progman_def_view.is_null() {
            return Ok(HostTarget {
                parent: progman,
                insert_after: progman_def_view,
            });
        }

        Err("Unable to locate desktop WorkerW wallpaper host.".into())
    }
}

/// Applies non-interactive desktop-layer extended styles (`WS_EX_TOOLWINDOW |
/// WS_EX_NOACTIVATE | WS_EX_TRANSPARENT`, removing `WS_EX_APPWINDOW`), attaches
/// `hwnd` behind desktop icons, and sizes it to the target monitor's physical bounds.
pub fn attach_to_desktop(
    hwnd: usize,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    if hwnd == 0 {
        return Err("Invalid wallpaper HWND.".into());
    }
    let target = resolve_desktop_host()?;
    let h = hwnd as HWND;

    unsafe {
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        let child_style = crate::platform::windows::window::sanitize_child_overlay_style(style);
        SetWindowLongPtrW(h, GWL_STYLE, child_style as isize);

        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let next_ex = crate::platform::windows::window::sanitize_overlay_exstyle(
            ex | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
        );
        SetWindowLongPtrW(h, GWL_EXSTYLE, next_ex as isize);

        let _ = SetParent(h, target.parent);
        if GetParent(h) != target.parent {
            ShowWindow(h, SW_HIDE);
            let _ = SetParent(h, ptr::null_mut());
            let popup_style = (child_style & !WS_CHILD) | WS_POPUP;
            SetWindowLongPtrW(h, GWL_STYLE, popup_style as isize);
            return Err("Could not attach live wallpaper window to desktop layer.".into());
        }

        // Convert physical screen coordinates into the parent WorkerW/Progman client space
        // so multi-monitor negative offsets position accurately.
        let mut pt = POINT { x, y };
        let _ = ScreenToClient(target.parent, &mut pt);

        let pos_ok = SetWindowPos(
            h,
            target.insert_after,
            pt.x,
            pt.y,
            width as i32,
            height as i32,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        ) != 0;
        if !pos_ok {
            ShowWindow(h, SW_HIDE);
            let _ = SetParent(h, ptr::null_mut());
            let popup_style = (child_style & !WS_CHILD) | WS_POPUP;
            SetWindowLongPtrW(h, GWL_STYLE, popup_style as isize);
            return Err("Could not position live wallpaper window on desktop layer.".into());
        }
        ShowWindow(h, SW_SHOWNOACTIVATE);
    }

    Ok(())
}

/// Safely detaches the wallpaper HWND from WorkerW/Progman, hides it, restores `WS_POPUP`,
/// and forces a clean desktop repaint so no frozen frame or black rectangle lingers.
pub fn detach_and_repaint(hwnd: usize) {
    unsafe {
        if hwnd != 0 {
            let h = hwnd as HWND;
            ShowWindow(h, SW_HIDE);
            let _ = SetParent(h, ptr::null_mut());
            let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
            let popup_style = (style & !WS_CHILD) | WS_POPUP;
            SetWindowLongPtrW(h, GWL_STYLE, popup_style as isize);
        }
        repaint_desktop();
    }
}

/// Triggers a clean repaint of Progman, WorkerW, and the desktop surface.
pub fn repaint_desktop() {
    unsafe {
        let progman_cls = wide_null("Progman");
        let progman = FindWindowW(progman_cls.as_ptr(), ptr::null());
        if !progman.is_null() {
            InvalidateRect(progman, ptr::null(), 1);
            RedrawWindow(
                progman,
                ptr::null(),
                ptr::null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            );
            let worker_cls = wide_null("WorkerW");
            let child_worker =
                FindWindowExW(progman, ptr::null_mut(), worker_cls.as_ptr(), ptr::null());
            if !child_worker.is_null() {
                InvalidateRect(child_worker, ptr::null(), 1);
                RedrawWindow(
                    child_worker,
                    ptr::null(),
                    ptr::null_mut(),
                    RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
                );
            }
        }
        let mut classic_worker: HWND = ptr::null_mut();
        EnumWindows(
            Some(find_classic_workerw_cb),
            (&mut classic_worker as *mut HWND) as LPARAM,
        );
        if !classic_worker.is_null() {
            InvalidateRect(classic_worker, ptr::null(), 1);
            RedrawWindow(
                classic_worker,
                ptr::null(),
                ptr::null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW,
            );
        }
        let desktop = GetDesktopWindow();
        if !desktop.is_null() {
            InvalidateRect(desktop, ptr::null(), 1);
        }
    }
}

/// Returns `true` if the system is currently running on battery power (`ACLineStatus == 0`).
pub fn is_on_battery() -> bool {
    unsafe {
        let mut status = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut status) != 0 {
            status.ACLineStatus == 0
        } else {
            false
        }
    }
}

/// Checks whether the current foreground window is fullscreen or maximized
/// covering the target monitor `[x, y, width, height]`.
/// Ignores desktop shell windows (`Progman`, `WorkerW`, `Shell_TrayWnd`, etc.)
/// and our own process windows (Notch, Dock, Settings, Wallpaper).
pub fn wallpaper_occlusion(rect: [i32; 4]) -> (bool, bool) {
    let (full, maximized, covered) = foreground_occlusion(rect);
    (full, maximized || covered)
}

fn covers_work_area([x,y,w,h]: [i32;4], [l,t,r,b]: [i32;4]) -> bool {
    let width = x.saturating_add(w).min(r).saturating_sub(x.max(l)).max(0);
    let height = y.saturating_add(h).min(b).saturating_sub(y.max(t)).max(0);
    w > 0 && h > 0 && i128::from(width)*i128::from(height)*100 >= i128::from(w)*i128::from(h)*65
}

pub fn foreground_occlusion(monitor_rect: [i32;4]) -> (bool, bool, bool) {
    let [mx, my, mw, mh] = monitor_rect;
    if mw <= 0 || mh <= 0 {
        return (false, false, false);
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 {
            return (false, false, false);
        }

        let mut pid = 0u32;
        if GetWindowThreadProcessId(fg, &mut pid) == 0 || pid == std::process::id() {
            return (false, false, false);
        }

        let mut cls_buf = [0u16; 64];
        let len = GetClassNameW(fg, cls_buf.as_mut_ptr(), cls_buf.len() as i32);
        if len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..len as usize]);
            if matches!(
                cls.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "NotifyIconOverflowWindow"
            ) {
                return (false, false, false);
            }
        }

        let mut r = RECT::default();
        if GetWindowRect(fg, &mut r) == 0 {
            return (false, false, false);
        }

        let m_right = mx.saturating_add(mw);
        let m_bottom = my.saturating_add(mh);

        // Compute intersection area with the target monitor.
        let ix1 = r.left.max(mx);
        let iy1 = r.top.max(my);
        let ix2 = r.right.min(m_right);
        let iy2 = r.bottom.min(m_bottom);
        if ix2 <= ix1 || iy2 <= iy1 {
            return (false, false, false);
        }

        let covers_full = r.left <= mx + 2
            && r.top <= my + 2
            && r.right >= m_right - 2
            && r.bottom >= m_bottom - 2;
        let zoomed = IsZoomed(fg) != 0;

        if covers_full && !zoomed {
            (true, false, false)
        } else if zoomed {
            let overlap = i64::from(ix2 - ix1) * i64::from(iy2 - iy1);
            let mon_area = i64::from(mw) * i64::from(mh);
            (false, overlap * 2 >= mon_area, false)
        } else {
            let work = super::widgets_host::monitor_work_area(mx + mw/2, my + mh/2);
            (false, false, covers_work_area(work, [r.left,r.top,r.right,r.bottom]))
        }
    }
}

#[test]
fn coverage_clips_to_target_work_area() {
    let work = [-1000, 40, 1000, 800];
    assert!(covers_work_area(work, [-1100,0,-350,840]));
    assert!(!covers_work_area(work, [-1100,0,-351,840]));
    assert!(!covers_work_area(work, [0,0,1000,840]));
}
