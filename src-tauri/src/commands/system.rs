//! System control commands — real Windows laptop controls:
//! volume (Core Audio COM), brightness (WMI + Invoke-CimMethod),
//! Wi-Fi / Bluetooth (WMI query + CIM method / PnP toggle),
//! battery (WMI Win32_Battery), power actions, screen lock,
//! screen off, and full-screen capture (GDI BitBlt -> BMP).
//!
//! Every command degrades to a clear error the UI can toast instead of
//! hanging (e.g. "needs administrator"), so the Control Center stays
//! smooth even when a control isn't available.

use crate::core::errors::{AppError, SystemError};
use crate::core::paths::DataPaths;
use serde::Serialize;
use std::collections::HashMap;
use tauri::AppHandle;

#[derive(Serialize, Clone, Debug)]
pub struct BatteryInfo {
    pub percent: u8,
    pub charging: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct SysState {
    pub battery: Option<BatteryInfo>,
    pub volume: u8,
    pub muted: bool,
    pub brightness: Option<u8>,
    pub brightness_supported: bool,
    pub wifi_on: Option<bool>,
    pub wifi_name: Option<String>,
    pub bt_on: Option<bool>,
}

/* ------------------------------------------------------------------ */
/* Volume / mute — Core Audio COM                                      */
/* ------------------------------------------------------------------ */

#[cfg(target_os = "windows")]
mod audio {
    use super::{AppError, SystemError};
    use windows::Win32::Foundation::BOOL;
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IMMDevice, IMMDeviceEnumerator,
    };
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
    };
    use windows::core::GUID;

    // CLSID_MMDeviceEnumerator {BCDE0395-E42B-11D8-921E-00A0C91BC6E6}
    const CLSID_MMDEVICEENUMERATOR: GUID = GUID::from_values(
        0xBCDE_0395,
        0xE42B,
        0x11D8,
        [0x92, 0x1E, 0x00, 0xA0, 0xC9, 0x1B, 0xC6, 0xE6],
    );

    fn endpoint() -> Result<IAudioEndpointVolume, SystemError> {
        unsafe {
            // COM apartment: ignore the error when the thread is already initialized.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(
                &CLSID_MMDEVICEENUMERATOR,
                None,
                CLSCTX_ALL,
            )
            .map_err(|e| SystemError::AudioEndpoint(e.to_string()))?;
            let device: IMMDevice = enumerator
                .GetDefaultAudioEndpoint(eRender, eConsole)
                .map_err(|e| SystemError::AudioEndpoint(e.to_string()))?;
            let vol: IAudioEndpointVolume = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| SystemError::AudioEndpoint(e.to_string()))?;
            Ok(vol)
        }
    }

    /// Read the default render endpoint's master volume (0..100) + mute.
    pub fn get_volume() -> Result<(u8, bool), AppError> {
        let vol = endpoint()?;
        unsafe {
            let level = vol
                .GetMasterVolumeLevelScalar()
                .map_err(|e| SystemError::AudioEndpoint(e.to_string()))?;
            let muted = vol
                .GetMute()
                .map_err(|e| SystemError::AudioEndpoint(e.to_string()))?;
            Ok(((level * 100.0).round() as u8, muted.as_bool()))
        }
    }

    /// Set the default render endpoint's master volume (0..100).
    pub fn set_volume(pct: u8) -> Result<(), AppError> {
        let vol = endpoint()?;
        unsafe {
            vol.SetMasterVolumeLevelScalar(pct as f32 / 100.0, std::ptr::null())
                .map_err(|e| SystemError::AudioEndpoint(e.to_string()))?;
        }
        Ok(())
    }

    /// Set master mute; returns the new state.
    pub fn set_mute(muted: bool) -> Result<bool, AppError> {
        let vol = endpoint()?;
        unsafe {
            vol.SetMute(BOOL(muted as i32), std::ptr::null())
                .map_err(|e| SystemError::AudioEndpoint(e.to_string()))?;
        }
        Ok(muted)
    }
}

#[cfg(not(target_os = "windows"))]
mod audio {
    use super::AppError;
    pub fn get_volume() -> Result<(u8, bool), AppError> { Ok((0, false)) }
    pub fn set_volume(_pct: u8) -> Result<(), AppError> { Ok(()) }
    pub fn set_mute(_m: bool) -> Result<bool, AppError> { Ok(false) }
}

/* ------------------------------------------------------------------ */
/* WMI (wmi crate 0.13: WMIConnection + raw_query with Variants)      */
/* ------------------------------------------------------------------ */

fn wmi_conn() -> Result<wmi::WMIConnection, wmi::WMIError> {
    wmi::WMIConnection::new(wmi::COMLibrary::new()?)
}

/// Run a WQL query and return the rows as property-name -> Variant maps.
fn wmi_rows(query: &str) -> Option<Vec<HashMap<String, wmi::Variant>>> {
    let con = wmi_conn().ok()?;
    con.raw_query::<HashMap<String, wmi::Variant>>(query).ok()
}

fn v_num(v: Option<&wmi::Variant>) -> Option<u32> {
    match v {
        Some(wmi::Variant::UI1(x)) => Some(*x as u32),
        Some(wmi::Variant::UI2(x)) => Some(*x as u32),
        Some(wmi::Variant::UI4(x)) => Some(*x),
        Some(wmi::Variant::UI8(x)) => Some(*x as u32),
        Some(wmi::Variant::I1(x)) => Some(*x as u32),
        Some(wmi::Variant::I2(x)) => Some(*x as u32),
        Some(wmi::Variant::I4(x)) => Some(*x as u32),
        Some(wmi::Variant::I8(x)) => Some(*x as u32),
        _ => None,
    }
}

fn wmi_battery() -> Option<BatteryInfo> {
    let rows = wmi_rows("SELECT * FROM Win32_Battery")?;
    let row = rows.first()?;
    let percent = v_num(row.get("EstimatedChargeRemaining")).unwrap_or(0);
    let status = v_num(row.get("BatteryStatus")).unwrap_or(0);
    Some(BatteryInfo {
        percent: percent.min(100) as u8,
        // BatteryStatus: 1 = discharging, 2 = AC power, 4 = full, 128 = discharging on battery
        charging: status & 0b0011 == 0b0011,
    })
}

fn wmi_brightness_value() -> Option<u8> {
    let rows = wmi_rows("SELECT Brightness FROM Win32_ScreenBrightness")?;
    let row = rows.first()?;
    v_num(row.get("Brightness")).map(|v| v.min(100) as u8)
}

fn run_powershell(script: &str) -> Result<std::process::Output, SystemError> {
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()
        .map_err(|e| SystemError::PowerAction(e.to_string()))
}

fn wmi_set_brightness(pct: u8) -> Result<(), AppError> {
    let script = format!(
        "try {{ $r = Invoke-CimMethod -Namespace 'root/cimv2' -ClassName 'Win32_ScreenBrightness' -MethodName 'SetBrightness' -Arguments @{{ Brightness={pct}; Flags=1 }}; if ($r.ReturnValue -eq 0) {{ exit 0 }} else {{ exit 1 }} }} catch {{ exit 1 }}"
    );
    let out = run_powershell(&script).map_err(AppError::from)?;
    if out.status.success() {
        Ok(())
    } else {
        Err(SystemError::Brightness(
            "Win32_ScreenBrightness not supported by this display".into(),
        )
        .into())
    }
}

fn wmi_wifi_state() -> (Option<bool>, Option<String>) {
    let Some(rows) = wmi_rows(
        "SELECT * FROM Win32_NetworkAdapter WHERE InterfaceType = 7 AND Name NOT LIKE '%Virtual%' AND Name NOT LIKE '%Tunnel%'",
    ) else {
        return (None, None);
    };
    if rows.is_empty() {
        return (None, None);
    }
    let mut on = false;
    let mut name: Option<String> = None;
    for row in &rows {
        if let Some(wmi::Variant::Bool(b)) = row.get("NetEnabled") {
            on = on || *b;
        }
        if name.is_none() {
            if let Some(wmi::Variant::String(s)) = row.get("NetConnectionID") {
                if !s.is_empty() {
                    name = Some(s.clone());
                }
            }
        }
    }
    (Some(on), name)
}

fn wmi_set_wifi(on: bool) -> Result<(), AppError> {
    let (found, _name) = wmi_wifi_state();
    if found == Some(on) {
        return Ok(());
    }
    let method = if on { "Enable" } else { "Disable" };
    let cond = if on { "-not $_.NetEnabled" } else { "$_.NetEnabled" };
    let script = format!(
        "try {{ Get-CimInstance Win32_NetworkAdapter -Filter 'InterfaceType=7' | Where-Object {{ {cond} }} | ForEach-Object {{ Invoke-CimMethod -InputObject $_ -MethodName '{method}' }}; exit 0 }} catch {{ exit 1 }}"
    );
    let out = run_powershell(&script).map_err(AppError::from)?;
    if out.status.success() {
        Ok(())
    } else {
        Err(SystemError::WiFi(
            "could not toggle Wi-Fi — try running Start Up Notch as administrator".into(),
        )
        .into())
    }
}

fn wmi_bt_state() -> Option<bool> {
    let rows = wmi_rows("SELECT * FROM Win32_PnPEntity WHERE DeviceCharacteristics & 16 = 16")?;
    if rows.is_empty() {
        return None;
    }
    Some(rows.iter().any(|row| {
        matches!(
            row.get("Status"),
            Some(wmi::Variant::String(s)) if s.eq_ignore_ascii_case("OK")
        )
    }))
}

fn wmi_set_bt(on: bool) -> Result<(), AppError> {
    let rows = wmi_rows("SELECT * FROM Win32_PnPEntity WHERE DeviceCharacteristics & 16 = 16")
        .ok_or_else(|| AppError::from(SystemError::Bluetooth("WMI unavailable".into())))?;
    // Prefer the radio itself (its Name contains "Bluetooth"); fall back to the first entry.
    let target = rows
        .iter()
        .find(|row| {
            matches!(
                row.get("Name"),
                Some(wmi::Variant::String(n)) if n.to_lowercase().contains("bluetooth")
            )
        })
        .or(rows.first())
        .ok_or_else(|| AppError::from(SystemError::Bluetooth("no Bluetooth device found".into())))?;
    let instance = match target.get("PresentInstance") {
        Some(wmi::Variant::String(s)) => s.clone(),
        _ => return Err(AppError::from(SystemError::Bluetooth(
            "no Bluetooth PnP instance found".into(),
        ))),
    };
    let verb = if on { "-Enable" } else { "-Disable" };
    let script = format!(
        "try {{ Set-PnpDevice -PresentInstance '{instance}' {verb} -Confirm:$false; exit 0 }} catch {{ exit 1 }}"
    );
    let out = run_powershell(&script).map_err(AppError::from)?;
    if out.status.success() {
        Ok(())
    } else {
        Err(SystemError::Bluetooth(
            "could not toggle Bluetooth — try running Start Up Notch as administrator".into(),
        )
        .into())
    }
}

/* ------------------------------------------------------------------ */
/* Power / lock / screen-off                                           */
/* ------------------------------------------------------------------ */

#[cfg(target_os = "windows")]
mod power_win {
    use super::{AppError, SystemError};
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::Power::SetSuspendState;
    use windows::Win32::System::Shutdown::{
        ExitWindowsEx, EWX_LOGOFF, EWX_REBOOT, EWX_SHUTDOWN, SHTDN_REASON_UNKNOWN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageTimeoutW, SMTO_ABORTIFHUNG, HWND_BROADCAST, SC_MONITORPOWER, WM_SYSCOMMAND,
    };

    pub fn screen_off() -> Result<(), AppError> {
        unsafe {
            SendMessageTimeoutW(
                HWND_BROADCAST,
                WM_SYSCOMMAND,
                WPARAM(u64::from(SC_MONITORPOWER) as usize),
                LPARAM(0x2000),
                SMTO_ABORTIFHUNG,
                500,
                None,
            );
        }
        Ok(())
    }

    pub fn sleep() -> Result<(), AppError> {
        use windows::Win32::Foundation::BOOLEAN;
        unsafe {
            let ok = SetSuspendState(BOOLEAN(1), BOOLEAN(0), BOOLEAN(0));
            if !ok.as_bool() {
                return Err(SystemError::PowerAction("SetSuspendState failed".into()).into());
            }
        }
        Ok(())
    }

    pub fn shutdown_or_reboot_or_signout(action: &str) -> Result<(), AppError> {
        let flags = match action {
            "restart" => EWX_REBOOT,
            "shutdown" => EWX_SHUTDOWN,
            _ => EWX_LOGOFF,
        };
        unsafe {
            ExitWindowsEx(flags, SHTDN_REASON_UNKNOWN)
                .map_err(|e| AppError::from(SystemError::PowerAction(e.to_string())))?;
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn power(action: &str) -> Result<(), AppError> {
    match action {
        "lock" => {
            std::process::Command::new("rundll32")
                .arg("user32.dll,LockWorkStation")
                .spawn()
                .map_err(|e| AppError::from(SystemError::PowerAction(e.to_string())))?;
            Ok(())
        }
        "screenoff" => power_win::screen_off(),
        "sleep" => power_win::sleep(),
        "restart" | "shutdown" | "signout" => power_win::shutdown_or_reboot_or_signout(action),
        _ => Err(SystemError::PowerAction(format!("unknown action {action}")).into()),
    }
}

#[cfg(not(target_os = "windows"))]
fn power(_action: &str) -> Result<(), AppError> {
    Err(SystemError::PowerAction("not supported on this OS".into()).into())
}

/* ------------------------------------------------------------------ */
/* Screen capture — GDI BitBlt to BMP                                  */
/* ------------------------------------------------------------------ */

fn capture_screen(app: &AppHandle) -> Result<String, AppError> {
    let paths = DataPaths::new(app)?;
    let dir = paths.shots_dir();
    std::fs::create_dir_all(dir)?;

    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let path = dir.join(format!("capture-{ts}.bmp"));

    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
            GetDC, GetDIBits, ReleaseDC, SelectObject, DIB_RGB_COLORS, BITMAPINFO,
            BITMAPINFOHEADER, SRCCOPY,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
        };

        let (w, h) = unsafe {
            (
                GetSystemMetrics(SM_CXSCREEN) as u32,
                GetSystemMetrics(SM_CYSCREEN) as u32,
            )
        };
        if w == 0 || h == 0 {
            return Err(SystemError::PowerAction("cannot read screen size".into()).into());
        }

        let buf: Vec<u8> = unsafe {
            let hdc_screen = GetDC(None);
            let hdc_mem = CreateCompatibleDC(hdc_screen);
            let hbm = CreateCompatibleBitmap(hdc_screen, w as i32, h as i32);
            let old = SelectObject(hdc_mem, hbm);

            BitBlt(
                hdc_mem,
                0,
                0,
                w as i32,
                h as i32,
                hdc_screen,
                0,
                0,
                SRCCOPY,
            )
            .map_err(|e| AppError::from(SystemError::PowerAction(e.to_string())))?;

            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            };
            let mut buf = vec![0u8; (w * h * 4) as usize];
            let copied = GetDIBits(
                hdc_mem,
                hbm,
                0,
                h as u32,
                Some(buf.as_mut_ptr() as *mut std::ffi::c_void),
                &mut info,
                DIB_RGB_COLORS,
            );
            SelectObject(hdc_mem, old);
            DeleteObject(hbm);
            DeleteDC(hdc_mem);
            ReleaseDC(None, hdc_screen);
            if copied == 0 {
                return Err(SystemError::PowerAction("GetDIBits failed".into()).into());
            }
            buf
        };

        write_bmp(&path, w, h, &buf)?;
    }
    #[cfg(not(target_os = "windows"))]
    {
        return Err(SystemError::PowerAction("capture not supported".into()).into());
    }

    Ok(path.to_string_lossy().to_string())
}

fn write_bmp(path: &std::path::Path, width: u32, height: u32, pixels_bgra: &[u8]) -> Result<(), AppError> {
    let row_pad = (4 - (width * 4) % 4) % 4;
    let row_bytes = width * 4 + row_pad;
    let pixel_bytes = row_bytes * height;
    let total = 14u32 + 40 + pixel_bytes;

    let mut out: Vec<u8> = Vec::with_capacity(total as usize + 4);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(width as i32).to_le_bytes());
    out.extend_from_slice(&(-(height as i32)).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&pixel_bytes.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for y in 0..height {
        let start = (y * width * 4) as usize;
        out.extend_from_slice(&pixels_bgra[start..start + (width * 4) as usize]);
        for _ in 0..row_pad {
            out.push(0);
        }
    }
    std::fs::write(path, &out)?;
    Ok(())
}

/* ------------------------------------------------------------------ */
/* Tauri commands                                                      */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn sys_state(_app: AppHandle) -> SysState {
    let (volume, muted) = audio::get_volume().unwrap_or((0, false));
    let brightness = wmi_brightness_value();
    let (wifi_on, wifi_name) = wmi_wifi_state();
    let bt_on = wmi_bt_state();
    SysState {
        battery: wmi_battery(),
        volume,
        muted,
        brightness,
        brightness_supported: brightness.is_some(),
        wifi_on,
        wifi_name,
        bt_on,
    }
}

#[tauri::command]
pub fn sys_volume_set(pct: u32) -> Result<(), AppError> {
    audio::set_volume(pct.clamp(0, 100) as u8)?;
    Ok(())
}

#[tauri::command]
pub fn sys_mute_set(on: bool) -> Result<bool, AppError> {
    let muted = audio::set_mute(on)?;
    Ok(muted)
}

#[tauri::command]
pub fn sys_brightness_set(pct: u32) -> Result<(), AppError> {
    wmi_set_brightness(pct.clamp(0, 100) as u8)
}

#[tauri::command]
pub fn sys_wifi_set(on: bool) -> Result<(), AppError> {
    wmi_set_wifi(on)
}

#[tauri::command]
pub fn sys_bt_set(on: bool) -> Result<(), AppError> {
    wmi_set_bt(on)
}

#[tauri::command]
pub fn power_action(action: String) -> Result<(), AppError> {
    power(&action)
}

#[derive(Serialize)]
pub struct SysCaptureResult {
    pub path: String,
}

#[tauri::command]
pub fn sys_capture(app: AppHandle) -> Result<SysCaptureResult, AppError> {
    let path = capture_screen(&app)?;
    // Open in the default viewer so the user sees the result.
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::HSTRING;
        let _ = unsafe {
            ShellExecuteW(
                None,
                &HSTRING::from("open"),
                &HSTRING::from(&path),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
    }
    Ok(SysCaptureResult { path })
}

/* ------------------------------------------------------------------ */
/* Settings window                                                     */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn settings_open(app: AppHandle) -> Result<(), AppError> {
    use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
    if let Some(win) = app.get_webview_window("settings") {
        let _ = win.set_focus();
        let _ = win.show();
        return Ok(());
    }
    let win = WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("settings.html".into()))
        .title("Start Up Notch — Settings")
        .inner_size(720.0, 600.0)
        .decorations(true)
        .resizable(true)
        .center()
        .build()?;
    let _ = win.set_focus();
    Ok(())
}

#[tauri::command]
pub fn settings_close(app: AppHandle) -> Result<(), AppError> {
    use tauri::Manager;
    if let Some(win) = app.get_webview_window("settings") {
        win.close()?;
    }
    Ok(())
}
