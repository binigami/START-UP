//! Windows GDI monitor capture, topmost tool-window positioning, and opt-in global hotkeys
//! for Step 24 Desktop Power Tools (Eyedropper, Pixel Ruler, Markup Snip).
//! Every HDC, HBITMAP, and HGDIOBJ is managed by an RAII guard.
use image::ImageEncoder;
use std::ptr::null_mut;
use tauri::AppHandle;
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC,
        GetMonitorInfoW, MonitorFromPoint, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, SRCCOPY,
    },
    System::Threading::GetCurrentThreadId,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
        },
        WindowsAndMessaging::{
            DispatchMessageW, GetCursorPos, GetMessageW, GetWindowLongPtrW, PeekMessageW,
            SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, TranslateMessage, GWL_EXSTYLE,
            HWND_TOPMOST, MSG, PM_NOREMOVE, SWP_FRAMECHANGED, SWP_SHOWWINDOW, WM_HOTKEY,
            WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
        },
    },
};

const HOTKEY_EYEDROPPER: i32 = 0x52B1;
const HOTKEY_SNIP: i32 = 0x52B2;
const HOTKEY_RULER: i32 = 0x52B3;
const VK_C_KEY: u32 = 0x43;
const VK_R_KEY: u32 = 0x52;
const VK_S_KEY: u32 = 0x53;

pub struct MonitorCapture {
    pub x: i32,
    pub y: i32,
    pub width_px: u32,
    pub height_px: u32,
    pub scale_factor: f64,
    pub png_bytes: Vec<u8>,
}

struct ScreenDc(HDC);
impl Drop for ScreenDc {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ReleaseDC(null_mut(), self.0);
            }
        }
    }
}

struct MemDc(HDC);
impl Drop for MemDc {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteDC(self.0);
            }
        }
    }
}

struct GdiBitmap(HBITMAP);
impl Drop for GdiBitmap {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeleteObject(self.0 as HGDIOBJ);
            }
        }
    }
}

struct SelectedObject {
    dc: HDC,
    previous: HGDIOBJ,
}
impl Drop for SelectedObject {
    fn drop(&mut self) {
        if !self.dc.is_null() && !self.previous.is_null() {
            unsafe {
                SelectObject(self.dc, self.previous);
            }
        }
    }
}

/// Captures the physical desktop rectangle of the monitor under the current cursor into an
/// in-memory PNG without touching disk.
pub fn capture_cursor_monitor() -> Result<MonitorCapture, String> {
    unsafe {
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        if hmon.is_null() {
            return Err("Could not locate monitor under cursor".into());
        }
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info) == 0 {
            return Err("Could not query monitor bounds".into());
        }
        let rc = info.rcMonitor;
        let width_px = (rc.right - rc.left).max(1) as u32;
        let height_px = (rc.bottom - rc.top).max(1) as u32;

        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        let scale_factor = if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0
            && dpi_x >= 48
        {
            (f64::from(dpi_x) / 96.0).clamp(0.5, 4.0)
        } else {
            1.0
        };

        let screen_dc = ScreenDc(GetDC(null_mut()));
        if screen_dc.0.is_null() {
            return Err("GetDC(0) failed".into());
        }
        let mem_dc = MemDc(CreateCompatibleDC(screen_dc.0));
        if mem_dc.0.is_null() {
            return Err("CreateCompatibleDC failed".into());
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width_px as i32,
                biHeight: -(height_px as i32), // Top-down DIB so rows match canvas Y order
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits: *mut std::ffi::c_void = null_mut();
        let dib = GdiBitmap(CreateDIBSection(
            mem_dc.0,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            null_mut(),
            0,
        ));
        if dib.0.is_null() || bits.is_null() {
            return Err("CreateDIBSection failed".into());
        }

        {
            let prev = SelectObject(mem_dc.0, dib.0 as HGDIOBJ);
            if prev.is_null() {
                return Err("SelectObject failed".into());
            }
            let _selected = SelectedObject {
                dc: mem_dc.0,
                previous: prev,
            };
            if BitBlt(
                mem_dc.0,
                0,
                0,
                width_px as i32,
                height_px as i32,
                screen_dc.0,
                rc.left,
                rc.top,
                SRCCOPY | CAPTUREBLT,
            ) == 0
            {
                return Err("BitBlt screen capture failed".into());
            }
            GdiFlush();
        } // `_selected` drops here, deselecting `dib` from `mem_dc` before reading or deleting.

        let byte_len = (width_px as usize)
            .checked_mul(height_px as usize)
            .and_then(|px| px.checked_mul(4))
            .ok_or_else(|| "Capture dimensions overflowed".to_string())?;
        let src = std::slice::from_raw_parts(bits.cast::<u8>(), byte_len);
        let mut rgba = vec![0u8; byte_len];
        for (dst_px, src_px) in rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(src.as_chunks::<4>().0.iter())
        {
            dst_px[0] = src_px[2]; // R
            dst_px[1] = src_px[1]; // G
            dst_px[2] = src_px[0]; // B
            dst_px[3] = 255; // Opaque desktop pixel
        }

        let mut png_bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(&rgba, width_px, height_px, image::ExtendedColorType::Rgba8)
            .map_err(|e| format!("PNG encode failed: {e}"))?;

        Ok(MonitorCapture {
            x: rc.left,
            y: rc.top,
            width_px,
            height_px,
            scale_factor,
            png_bytes,
        })
    }
}

pub fn position_pin(win: &tauri::WebviewWindow, [x, y, w, h]: [i32; 4]) -> Result<(), String> {
    let hwnd = win.hwnd().map_err(|e| e.to_string())?;
    position_overlay(hwnd.0 as usize, x, y, w, h)
}

/// Positions the `screen-tools` overlay HWND at 1:1 physical pixels over the captured monitor
/// with `WS_EX_TOOLWINDOW` and topmost z-order (never calling `SetWindowRgn`).
pub fn position_overlay(hwnd_raw: usize, x: i32, y: i32, w: i32, h: i32) -> Result<(), String> {
    let hwnd = hwnd_raw as HWND;
    if hwnd.is_null() {
        return Err("Invalid overlay HWND".into());
    }
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next_ex = (ex | WS_EX_TOOLWINDOW as isize) & !(WS_EX_APPWINDOW as isize);
        if next_ex != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
        }
        if SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        ) == 0
        {
            return Err("Could not position screen-tools overlay".into());
        }
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

/// Block on the thread queue until a shortcut or shutdown message arrives.
pub fn listen_hotkeys(
    app: AppHandle,
    enabled: [bool; 3],
    ready: std::sync::mpsc::Sender<(u32, String)>,
) {
    unsafe {
        let mut msg = MSG::default();
        PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        let mods = MOD_CONTROL | MOD_SHIFT;
        let mut registered = Vec::new();
        let mut status = Vec::new();
        for (on, id, modifier, key, mode, label) in [
            (
                enabled[0],
                HOTKEY_EYEDROPPER,
                mods,
                VK_C_KEY,
                "eyedropper",
                "Ctrl+Shift+C",
            ),
            (
                enabled[0],
                HOTKEY_SNIP,
                mods,
                VK_S_KEY,
                "snip",
                "Ctrl+Shift+S",
            ),
            (
                enabled[0],
                HOTKEY_RULER,
                mods,
                VK_R_KEY,
                "ruler",
                "Ctrl+Shift+R",
            ),
            (enabled[1], 0x52B4, MOD_ALT, 0x4F, "ocr", "Alt+O"),
            (enabled[2], 0x52B5, MOD_ALT, 0x50, "pin", "Alt+P"),
        ] {
            if !on {
                continue;
            }
            if RegisterHotKey(null_mut(), id, modifier | MOD_NOREPEAT, key) != 0 {
                registered.push((id, mode));
                status.push(format!("{label} active"));
            } else {
                status.push(format!(
                    "{label} unavailable ({})",
                    std::io::Error::last_os_error()
                ));
            }
        }
        let tid = if registered.is_empty() {
            0
        } else {
            GetCurrentThreadId()
        };
        if ready.send((tid, status.join(" · "))).is_ok() && tid != 0 {
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    if let Some(&(_, mode)) =
                        registered.iter().find(|(id, _)| *id == msg.wParam as i32)
                    {
                        let handle = app.clone();
                        let _ = std::thread::Builder::new()
                            .name("screen-tools-hotkey".into())
                            .spawn(move || {
                                let _ = crate::screen_tools::open_tool(&handle, mode);
                            });
                    }
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        for (id, _) in registered {
            UnregisterHotKey(null_mut(), id);
        }
    }
}
