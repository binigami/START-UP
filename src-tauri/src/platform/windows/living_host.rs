//! Explorer integration for the opt-in glass desktop.
use super::{bluetooth, taskbar_host as shell, widgets_host};
use crate::taskbar::TaskbarRecoveryMarker;
use base64::Engine;
use serde_json::{json, Value};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    sync::{Mutex, OnceLock},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    NetworkManagement::WiFi::*,
    System::{Power::*, Shutdown::LockWorkStation, Threading::*},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn string(v: &[u16]) -> String {
    String::from_utf16_lossy(v.split(|x| *x == 0).next().unwrap_or_default())
}
pub fn snapshot() -> Result<TaskbarRecoveryMarker, String> {
    let h = shell::primary()?;
    if unsafe { IsWindowVisible(h) } == 0 {
        return Err("Explorer taskbar unavailable".into());
    }
    Ok(TaskbarRecoveryMarker {
        native_taskbar_hidden: true,
        saved_appbar_state: Some(shell::appbar(h, ABM_GETSTATE, 0)),
        display: shell::display_key(),
        saved_work_area: None,
    })
}
pub fn hide() -> Result<(), String> {
    if TRAY_OVERFLOW_ACTIVE.load(Ordering::Acquire) {
        return Ok(());
    }
    let h = shell::primary()?;
    let state = shell::appbar(h, ABM_GETSTATE, 0);
    if state & ABS_AUTOHIDE == 0 {
        shell::appbar(h, ABM_SETSTATE, state | ABS_AUTOHIDE);
    }
    if shell::appbar(h, ABM_GETSTATE, 0) & ABS_AUTOHIDE == 0 {
        return Err("Windows refused auto-hide".into());
    }
    for bar in shell::taskbars() {
        unsafe {
            if IsWindowVisible(bar) != 0 {
                ShowWindow(bar, SW_HIDE);
            }
        }
    }
    Ok(())
}
pub fn restore(m: &TaskbarRecoveryMarker) -> bool {
    cancel_tray_overflow();
    for _ in 0..6 {
        if shell::recover_legacy(m).is_ok() {
            std::thread::sleep(std::time::Duration::from_millis(40));
            if shell::verified(m) {
                return true;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(45));
    }
    false
}
fn disarmed(signal: Option<u8>, visible: bool) -> bool {
    signal == Some(b'V') && visible
}
#[test]
fn watchdog_needs_both_ack_and_visibility() {
    assert!(!disarmed(None, true));
    assert!(!disarmed(Some(b'V'), false));
    assert!(!disarmed(Some(0), true));
    assert!(disarmed(Some(b'V'), true));
}
pub fn watch(pid: u32, m: TaskbarRecoveryMarker) -> Result<(), String> {
    let signal = wait_for_parent(pid)?;
    if disarmed(signal, shell::verified(&m)) {
        return Ok(());
    }
    while !restore(&m) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Ok(())
}
fn wait_for_parent(pid: u32) -> Result<Option<u8>, String> {
    use std::io::{Read, Write};
    unsafe {
        let parent = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if parent.is_null() {
            return Err("Parent unavailable".into());
        }
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = [0];
            let _ = tx.send(std::io::stdin().read_exact(&mut b).ok().map(|_| b[0]));
        });
        std::io::stdout()
            .write_all(b"R")
            .and_then(|_| std::io::stdout().flush())
            .map_err(|e| e.to_string())?;
        let signal = loop {
            if let Ok(signal) = rx.try_recv() {
                break signal;
            }
            if WaitForSingleObject(parent, 35) != WAIT_TIMEOUT {
                break None;
            }
        };
        CloseHandle(parent);
        Ok(signal)
    }
}
#[test]
fn watchdog_pipe_round_trip() {
    use std::io::{Read, Write};
    const VAR: &str = "STARTUP_TEST_WATCH_PARENT";
    if let Ok(value) = std::env::var(VAR) {
        let signal = wait_for_parent(value.parse().unwrap()).unwrap();
        assert_eq!(
            signal,
            (std::env::var("STARTUP_TEST_WATCH_SIGNAL").unwrap() == "verified").then_some(b'V')
        );
        return;
    }
    // Run only this test in a child test binary. No Explorer mutations.
    for signal in [Some(b'V'), None] {
        let mut child = spawn_watchdog(|c| {
            c.args(["watchdog_pipe_round_trip", "--nocapture"])
                .env(VAR, std::process::id().to_string())
                .env(
                    "STARTUP_TEST_WATCH_SIGNAL",
                    if signal.is_some() {
                        "verified"
                    } else {
                        "closed"
                    },
                );
        })
        .unwrap();
        let mut stdout = child.stdout.take().unwrap();
        let mut b = [0];
        while stdout.read_exact(&mut b).is_ok() && b != *b"R" {}
        assert_eq!(&b, b"R");
        assert!(child.try_wait().unwrap().is_none());
        if let Some(byte) = signal {
            child.stdin.take().unwrap().write_all(&[byte]).unwrap();
        } else {
            drop(child.stdin.take());
        }
        assert!(child.wait().unwrap().success());
    }
}
pub fn spawn_watchdog(
    configure: impl FnOnce(&mut Command),
) -> std::io::Result<std::process::Child> {
    use std::process::Stdio;
    let mut c = Command::new(std::env::current_exe()?);
    configure(&mut c);
    c.stdin(Stdio::piped()).stdout(Stdio::piped());
    match c
        .creation_flags(CREATE_NO_WINDOW | CREATE_BREAKAWAY_FROM_JOB)
        .spawn()
    {
        // Some hosts forbid job breakaway. A separate process in that job
        // still sees individual parent termination through its process handle.
        Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
            c.creation_flags(CREATE_NO_WINDOW).spawn()
        }
        result => result,
    }
}
pub fn style(w: &tauri::WebviewWindow, menu: bool) {
    if let Ok(h) = w.hwnd() {
        unsafe {
            let h = h.0;
            let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
            SetWindowLongW(
                h,
                GWL_EXSTYLE,
                ((style | WS_EX_TOOLWINDOW | if menu { 0 } else { WS_EX_NOACTIVATE })
                    & !WS_EX_APPWINDOW) as i32,
            );
            let _ = super::window::configure_overlay_window(w);
            let no_round: u32 = 1; // DWMWCP_DONOTROUND
            let no_backdrop: u32 = 1; // DWMSBT_NONE
            let _ = DwmSetWindowAttribute(
                h,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                (&no_round as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                h,
                38, // DWMWA_SYSTEMBACKDROP_TYPE
                (&no_backdrop as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            shell::clear_composition(h);
        }
    }
}
pub fn status() -> Value {
    let g = widgets_host::sample_system_glance();
    let mut p = SYSTEM_POWER_STATUS::default();
    unsafe {
        GetSystemPowerStatus(&mut p);
    }
    json!({"cpu":g.cpu_pct,"ram":g.ram_pct,"gb":g.ram_used_mb,"battery":g.battery_pct,"charging":g.battery_charging,"ac":!g.on_battery,"remaining":(p.BatteryLifeTime!=u32::MAX).then_some(p.BatteryLifeTime)})
}
pub fn palette(force: bool) -> Option<String> {
    wallpaper(force).or_else(|| {
        let c = unsafe { GetSysColor(COLOR_BACKGROUND) };
        Some(format!(
            "#{:02x}{:02x}{:02x}",
            c & 255,
            (c >> 8) & 255,
            (c >> 16) & 255
        ))
    })
}
fn wallpaper(force: bool) -> Option<String> {
    let mut path = [0u16; 1024];
    if unsafe {
        SystemParametersInfoW(
            SPI_GETDESKWALLPAPER,
            path.len() as u32,
            path.as_mut_ptr().cast(),
            0,
        )
    } == 0
    {
        return None;
    }
    let path = PathBuf::from(string(&path));
    let meta = path.metadata().ok()?;
    if meta.len() > 64 * 1024 * 1024 {
        return None;
    }
    static CACHE: Mutex<Option<(PathBuf, std::time::SystemTime, String)>> = Mutex::new(None);
    let mut cache = CACHE.lock().ok()?;
    let time = meta.modified().ok()?;
    if let Some((p, t, c)) = &*cache {
        if !force && *p == path && *t == time {
            return Some(c.clone());
        }
    }
    let mut reader = image::ImageReader::open(&path)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let img = reader.decode().ok()?.thumbnail(32, 32).to_rgb8();
    let c = accent(img.pixels().map(|p| p.0));
    *cache = Some((path, time, c.clone()));
    Some(c)
}
fn accent(pixels: impl Iterator<Item = [u8; 3]>) -> String {
    let mut sums = [0f64; 3];
    let mut weight = 0.;
    for rgb in pixels {
        let d = f64::from(rgb.iter().max().unwrap() - rgb.iter().min().unwrap());
        let w = d * d;
        weight += w;
        for i in 0..3 {
            sums[i] += w * f64::from(rgb[i]);
        }
    }
    if weight < 1. {
        return "#a897ff".into();
    }
    let hi = sums.iter().copied().fold(0., f64::max);
    let lo = sums.iter().copied().fold(hi, f64::min);
    if hi - lo < weight * 8. {
        return "#a897ff".into();
    }
    let [r, g, b] = sums.map(|v| (133. + (v - lo) * 119. / (hi - lo)).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}
#[test]
fn wallpaper_colors() {
    assert_eq!(accent([[0, 0, 0]].into_iter()), "#a897ff");
    assert_eq!(accent([[0, 240, 120], [30, 30, 30]].into_iter()), "#85fcc1");
}
pub fn networks(target: &str) -> Result<Value, String> {
    unsafe {
        let mut handle = null_mut();
        let mut interfaces = null_mut();
        if WlanOpenHandle(2, null(), &mut 0, &mut handle) != 0 {
            return Err("WLAN service unavailable".into());
        }
        let mut rows = Vec::new();
        let mut result = None;
        if WlanEnumInterfaces(handle, null(), &mut interfaces) == 0 {
            for iface in std::slice::from_raw_parts(
                (*interfaces).InterfaceInfo.as_ptr(),
                (*interfaces).dwNumberOfItems as usize,
            ) {
                let guid = &iface.InterfaceGuid;
                let mut list = null_mut();
                if WlanGetAvailableNetworkList(handle, guid, 0, null(), &mut list) != 0 {
                    continue;
                }
                for n in std::slice::from_raw_parts(
                    (*list).Network.as_ptr(),
                    (*list).dwNumberOfItems as usize,
                ) {
                    let name = String::from_utf8_lossy(
                        &n.dot11Ssid.ucSSID[..(n.dot11Ssid.uSSIDLength as usize).min(32)],
                    );
                    if name.is_empty() {
                        continue;
                    }
                    let profile = string(&n.strProfileName);
                    let active = n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0;
                    let id = format!("{}:{}:{}", guid.data1, profile, active);
                    if target == id && result.is_none() {
                        if active {
                            result = Some(WlanDisconnect(handle, guid, null()))
                        } else if !profile.is_empty() {
                            let args = WLAN_CONNECTION_PARAMETERS {
                                wlanConnectionMode: wlan_connection_mode_profile,
                                strProfile: n.strProfileName.as_ptr(),
                                dot11BssType: n.dot11BssType,
                                ..Default::default()
                            };
                            result = Some(WlanConnect(handle, guid, &args, null()));
                        }
                    }
                    rows.push(json!({"name":name,"id":id,"active":active,"known":!profile.is_empty(),"secure":n.bSecurityEnabled!=0,"signal":n.wlanSignalQuality}));
                }
                WlanFreeMemory(list.cast());
            }
            WlanFreeMemory(interfaces.cast());
        }
        WlanCloseHandle(handle, null());
        if !target.is_empty() && result != Some(0) {
            return Err("Wi-Fi network unavailable or Windows denied access".into());
        }
        Ok(json!(rows))
    }
}
pub fn plans(target: &str) -> Result<Value, String> {
    unsafe {
        let mut active = null_mut();
        if PowerGetActiveScheme(null_mut(), &mut active) != 0 {
            return Err("Power plans unavailable".into());
        }
        let mut rows = Vec::new();
        let mut changed = target.is_empty();
        for index in 0..64 {
            let mut id: windows_sys::core::GUID = std::mem::zeroed();
            let mut len = 16;
            if PowerEnumerate(
                null_mut(),
                null(),
                null(),
                ACCESS_SCHEME,
                index,
                (&mut id as *mut windows_sys::core::GUID).cast(),
                &mut len,
            ) != 0
            {
                break;
            }
            let mut name = [0u16; 256];
            len = 512;
            if PowerReadFriendlyName(
                null_mut(),
                &id,
                null(),
                null(),
                name.as_mut_ptr().cast(),
                &mut len,
            ) != 0
            {
                continue;
            }
            let key = format!(
                "{:08x}-{:04x}-{:04x}-{:?}",
                id.data1, id.data2, id.data3, id.data4
            );
            if target == key {
                changed = PowerSetActiveScheme(null_mut(), &id) == 0;
            }
            rows.push(json!({"name":string(&name),"id":key,"active":id.data1==(*active).data1&&id.data4==(*active).data4}));
        }
        LocalFree(active.cast());
        if !changed {
            return Err("Windows refused this plan".into());
        }
        Ok(json!(rows))
    }
}
pub fn radios(toggle: &str) -> Result<Value, String> {
    use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
    let mut result = json!({"devices":bluetooth::enumerate_bonded_devices().into_iter().map(|b|json!({"name":b.name,"active":b.connected})).collect::<Vec<_>>()});
    let err = |e: windows::core::Error| e.to_string();
    for radio in Radio::GetRadiosAsync().map_err(err)?.join().map_err(err)? {
        let key = match radio.Kind().map_err(err)? {
            RadioKind::WiFi => "wifi",
            RadioKind::Bluetooth => "bluetooth",
            _ => continue,
        };
        let on = radio.State().map_err(err)? == RadioState::On;
        if toggle == key
            && (Radio::RequestAccessAsync()
                .map_err(err)?
                .join()
                .map_err(err)?
                != RadioAccessStatus::Allowed
                || radio
                    .SetStateAsync(if on { RadioState::Off } else { RadioState::On })
                    .map_err(err)?
                    .join()
                    .map_err(err)?
                    != RadioAccessStatus::Allowed)
        {
            return Err("Windows blocked radio control".into());
        }
        result[key] = json!(radio.State().map_err(err)? == RadioState::On);
    }
    Ok(result)
}

#[derive(Default, Clone)]
struct ShortcutInfo {
    target_exe: Option<String>,
    icon_path: Option<String>,
    icon_index: i32,
    aumid: Option<String>,
}

const GENERIC_HOSTS: &[&str] = &[
    "applicationframehost",
    "explorer",
    "rundll32",
    "svchost",
    "cmd",
    "powershell",
    "pwsh",
    "conhost",
    "wscript",
    "mshta",
    "javaw",
    "python",
    "pythonw",
    "dllhost",
];

fn normalize_path_key(path: &str) -> String {
    let trimmed = path.trim();
    let stripped = trimmed
        .strip_prefix(r"\\?\UNC\")
        .map(|s| format!(r"\\{s}"))
        .or_else(|| trimmed.strip_prefix(r"\\?\").map(|s| s.to_string()))
        .unwrap_or_else(|| trimmed.to_string());
    stripped.replace('/', r"\").to_ascii_lowercase()
}

fn normalized_stem(path: &str) -> Option<String> {
    let clean = path.trim().replace('/', r"\");
    if clean.is_empty() || clean.to_ascii_lowercase().starts_with("shell:") {
        return None;
    }
    let stem = Path::new(&clean)
        .file_stem()
        .and_then(|s| s.to_str())?
        .trim()
        .to_ascii_lowercase();
    if stem.is_empty() || GENERIC_HOSTS.contains(&stem.as_str()) {
        return None;
    }
    Some(stem)
}

#[link(name = "kernel32")]
extern "system" {
    fn GetApplicationUserModelId(
        hprocess: HANDLE,
        application_user_model_id_length: *mut u32,
        application_user_model_id: *mut u16,
    ) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn SHGetImageList(
        i_image_list: i32,
        riid: *const windows_sys::core::GUID,
        ppv_obj: *mut *mut std::ffi::c_void,
    ) -> i32;
}

const IID_IIMAGELIST: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0x46EB5926,
    data2: 0x582E,
    data3: 0x4017,
    data4: [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50],
};

fn process_aumid(pid: u32) -> Option<String> {
    unsafe {
        let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if proc.is_null() {
            return None;
        }
        let mut len = 0u32;
        let rc = GetApplicationUserModelId(proc, &mut len, null_mut());
        if rc != 122 || len == 0 || len > 512 {
            // 122 = ERROR_INSUFFICIENT_BUFFER
            CloseHandle(proc);
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        let ok = GetApplicationUserModelId(proc, &mut len, buf.as_mut_ptr()) == 0;
        CloseHandle(proc);
        if !ok {
            return None;
        }
        let s = string(&buf).trim().to_string();
        (!s.is_empty()).then_some(s)
    }
}

fn expand_env_path(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(end) = after.find('%') {
            let name = &after[..end];
            if let Some(val) = std::env::var_os(name) {
                out.push_str(&val.to_string_lossy());
            } else {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
            rest = &after[end + 1..];
        } else {
            out.push('%');
            rest = after;
            break;
        }
    }
    out.push_str(rest);
    out
}

fn resolve_shortcut(path: &str) -> ShortcutInfo {
    use std::ffi::c_void;
    use windows_sys::core::GUID;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CLSCTX_INPROC_SERVER, STGM_READ,
    };

    if !path.to_ascii_lowercase().ends_with(".lnk") {
        return ShortcutInfo {
            aumid: path
                .strip_prefix(r"shell:AppsFolder\")
                .or_else(|| path.strip_prefix(r"shell:appsfolder\"))
                .map(|s| s.to_string()),
            ..Default::default()
        };
    }

    const CLSID_SHELLLINK: GUID = GUID {
        data1: 0x00021401,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_ISHELLLINKW: GUID = GUID {
        data1: 0x000214F9,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPERSISTFILE: GUID = GUID {
        data1: 0x0000010B,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IPROPERTYSTORE: GUID = GUID {
        data1: 0x886D8EEB,
        data2: 0x8CF2,
        data3: 0x4446,
        data4: [0x8D, 0x02, 0xCD, 0xBA, 0x1D, 0xBD, 0xCF, 0x99],
    };
    // PKEY_AppUserModel_ID = {9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3}, 5
    let pkey_aumid = windows::Win32::Foundation::PROPERTYKEY {
        fmtid: windows_core::GUID::from_values(
            0x9F4C2855,
            0x9F79,
            0x4B39,
            [0xA8, 0xD0, 0xE1, 0xD4, 0x2D, 0xE1, 0xD5, 0xF3],
        ),
        pid: 5,
    };

    type QiFn = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
    type RelFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type LoadFn = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32;
    type GetPathFn = unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> i32;
    type GetIconLocFn = unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut i32) -> i32;

    let mut info = ShortcutInfo::default();
    unsafe {
        let mut sl: *mut c_void = null_mut();
        if CoCreateInstance(
            &CLSID_SHELLLINK,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ISHELLLINKW,
            &mut sl,
        ) < 0
            || sl.is_null()
        {
            return info;
        }
        let vtbl = *(sl as *const *const usize);
        let qi: QiFn = std::mem::transmute(*vtbl.add(0));
        let release: RelFn = std::mem::transmute(*vtbl.add(2));
        let get_path: GetPathFn = std::mem::transmute(*vtbl.add(3));
        let get_icon_loc: GetIconLocFn = std::mem::transmute(*vtbl.add(16));

        let mut pf: *mut c_void = null_mut();
        if qi(sl, &IID_IPERSISTFILE, &mut pf) >= 0 && !pf.is_null() {
            let pf_vtbl = *(pf as *const *const usize);
            let pf_rel: RelFn = std::mem::transmute(*pf_vtbl.add(2));
            let pf_load: LoadFn = std::mem::transmute(*pf_vtbl.add(5));
            let wpath = wide(path);
            if pf_load(pf, wpath.as_ptr(), STGM_READ) >= 0 {
                let mut target_buf = [0u16; 1024];
                if get_path(sl, target_buf.as_mut_ptr(), 1024, null_mut(), 0) >= 0 {
                    let t = expand_env_path(&string(&target_buf)).trim().to_string();
                    if !t.is_empty() {
                        info.target_exe = Some(t);
                    }
                }
                let mut icon_buf = [0u16; 1024];
                let mut icon_idx = 0i32;
                if get_icon_loc(sl, icon_buf.as_mut_ptr(), 1024, &mut icon_idx) >= 0 {
                    let ic = expand_env_path(&string(&icon_buf)).trim().to_string();
                    if !ic.is_empty() {
                        info.icon_path = Some(ic);
                        info.icon_index = icon_idx;
                    }
                }
                let mut ps_raw: *mut c_void = null_mut();
                if qi(sl, &IID_IPROPERTYSTORE, &mut ps_raw) >= 0 && !ps_raw.is_null() {
                    use windows_core::Interface;
                    let ps = windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore::from_raw(
                        ps_raw,
                    );
                    if let Ok(pv) = ps.GetValue(&pkey_aumid) {
                        let s = pv.to_string();
                        if !s.trim().is_empty() {
                            info.aumid = Some(s.trim().to_string());
                        }
                    }
                }
            }
            pf_rel(pf);
        }
        release(sl);
    }
    info
}

fn hicon_to_data_url(hicon: HICON) -> Option<String> {
    if hicon.is_null() {
        return None;
    }
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let mut bmp = BITMAPINFO::default();
        bmp.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmp.bmiHeader.biWidth = 32;
        bmp.bmiHeader.biHeight = -32;
        bmp.bmiHeader.biPlanes = 1;
        bmp.bmiHeader.biBitCount = 32;
        let mut ptr = null_mut();
        let bitmap = CreateDIBSection(dc, &bmp, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        let mut pixels = vec![];
        if !bitmap.is_null() && !ptr.is_null() {
            std::ptr::write_bytes(ptr.cast::<u8>(), 0, 4096);
            let old = SelectObject(dc, bitmap);
            DrawIconEx(dc, 0, 0, hicon, 32, 32, 0, null_mut(), DI_NORMAL);
            GdiFlush();
            pixels = std::slice::from_raw_parts(ptr.cast::<u8>(), 4096).to_vec();
            SelectObject(dc, old);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        DestroyIcon(hicon);
        if pixels.len() != 4096 {
            return None;
        }
        for p in pixels.as_chunks_mut::<4>().0 {
            p.swap(0, 2)
        }
        let img = image::RgbaImage::from_raw(32, 32, pixels)?;
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).ok()?;
        Some(format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(buf.into_inner())
        ))
    }
}

fn extract_icon_no_overlay(path: &str, sc: &ShortcutInfo) -> Option<HICON> {
    unsafe {
        if let Some(ip) = sc.icon_path.as_deref() {
            if Path::new(ip).is_file() {
                let mut large: HICON = null_mut();
                let wp = wide(ip);
                if ExtractIconExW(wp.as_ptr(), sc.icon_index, &mut large, null_mut(), 1) > 0
                    && !large.is_null()
                {
                    return Some(large);
                }
            }
        }
        let extract_path = sc
            .target_exe
            .as_deref()
            .filter(|p| Path::new(p).is_file())
            .unwrap_or(path);
        let name = wide(extract_path);
        let mut pidl = null_mut();
        if extract_path.starts_with("shell:")
            && SHParseDisplayName(name.as_ptr(), null_mut(), &mut pidl, 0, null_mut()) < 0
        {
            return None;
        }
        let mut info = SHFILEINFOW::default();
        let pidl_flag = if pidl.is_null() { 0 } else { SHGFI_PIDL };
        let sys_res = SHGetFileInfoW(
            if pidl.is_null() {
                name.as_ptr()
            } else {
                pidl.cast()
            },
            0,
            &mut info,
            std::mem::size_of_val(&info) as u32,
            SHGFI_SYSICONINDEX | SHGFI_LARGEICON | pidl_flag,
        );
        if sys_res != 0 {
            let mut iml: *mut std::ffi::c_void = null_mut();
            if SHGetImageList(0, &IID_IIMAGELIST, &mut iml) >= 0 && !iml.is_null() {
                let vtbl = *(iml as *const *const usize);
                type RelFn = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;
                type GetIconFn =
                    unsafe extern "system" fn(*mut std::ffi::c_void, i32, u32, *mut HICON) -> i32;
                let release: RelFn = std::mem::transmute(*vtbl.add(2));
                let get_icon: GetIconFn = std::mem::transmute(*vtbl.add(10));
                let mut hicon: HICON = null_mut();
                let ok = get_icon(iml, info.iIcon, 1 /* ILD_TRANSPARENT */, &mut hicon) >= 0
                    && !hicon.is_null();
                release(iml);
                if ok {
                    if !pidl.is_null() {
                        windows_sys::Win32::System::Com::CoTaskMemFree(pidl.cast());
                    }
                    return Some(hicon);
                }
            }
        }
        let mut info2 = SHFILEINFOW::default();
        let result = SHGetFileInfoW(
            if pidl.is_null() {
                name.as_ptr()
            } else {
                pidl.cast()
            },
            0,
            &mut info2,
            std::mem::size_of_val(&info2) as u32,
            SHGFI_ICON | SHGFI_LARGEICON | pidl_flag,
        );
        if !pidl.is_null() {
            windows_sys::Win32::System::Com::CoTaskMemFree(pidl.cast());
        }
        (result != 0 && !info2.hIcon.is_null()).then_some(info2.hIcon)
    }
}

fn icon_with_info(path: &str, sc: &ShortcutInfo) -> Option<String> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<String, String>>> = OnceLock::new();
    let cache_key = sc
        .icon_path
        .as_deref()
        .map(|p| format!("{p}#{}", sc.icon_index))
        .or_else(|| sc.target_exe.clone())
        .unwrap_or_else(|| path.to_string());
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    if let Some(c) = cache.get(&cache_key) {
        return Some(c.clone());
    }
    let hicon = extract_icon_no_overlay(path, sc)?;
    let data = hicon_to_data_url(hicon)?;
    if cache.len() > 512 {
        cache.clear()
    }
    cache.insert(cache_key, data.clone());
    Some(data)
}

fn icon(path: &str) -> Option<String> {
    let sc = resolve_shortcut(path);
    icon_with_info(path, &sc)
}

pub fn enrich_pins(pins: &[crate::settings::taskbar_fields::PinnedApp]) -> Vec<Value> {
    pins.iter()
        .map(|p| {
            let sc = resolve_shortcut(&p.target);
            let resolved = sc
                .target_exe
                .as_deref()
                .map(normalize_path_key)
                .filter(|s| !s.is_empty());
            let stem = sc
                .target_exe
                .as_deref()
                .and_then(normalized_stem)
                .or_else(|| normalized_stem(&p.target));
            json!({
                "name": p.name,
                "target": p.target,
                "resolvedTarget": resolved,
                "aumid": sc.aumid,
                "stem": stem,
                "icon": icon_with_info(&p.target, &sc),
            })
        })
        .collect()
}

pub fn apps() -> Vec<Value> {
    fn walk(dir: &Path, rows: &mut Vec<Value>, depth: u8) {
        if depth == 0 {
            return;
        }
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = e.path();
            let target = path.to_string_lossy();
            if rows.len() >= 600 {
                return;
            }
            if e.file_type().is_ok_and(|f| f.is_dir()) {
                walk(&path, rows, depth - 1)
            } else if target.to_lowercase().ends_with(".lnk")
                && crate::settings::taskbar_fields::is_safe_app_target(&target)
            {
                let sc = resolve_shortcut(&target);
                let resolved = sc
                    .target_exe
                    .as_deref()
                    .map(normalize_path_key)
                    .filter(|s| !s.is_empty());
                let stem = sc
                    .target_exe
                    .as_deref()
                    .and_then(normalized_stem)
                    .or_else(|| normalized_stem(&target));
                rows.push(json!({
                    "target": target,
                    "resolvedTarget": resolved,
                    "aumid": sc.aumid,
                    "stem": stem,
                    "name": path.file_stem().unwrap_or_default().to_string_lossy(),
                    "icon": icon_with_info(&target, &sc),
                }));
            }
        }
    }
    let mut rows = vec![];
    for key in ["PROGRAMDATA", "APPDATA"] {
        if let Some(path) = std::env::var_os(key) {
            walk(
                &PathBuf::from(path).join(r"Microsoft\Windows\Start Menu\Programs"),
                &mut rows,
                6,
            );
        }
    }
    // Packaged applications generally have no .lnk in the Start Menu folders.
    if let Ok(raw) = script(
        r#"[Console]::OutputEncoding=[Text.Encoding]::UTF8; @(Get-StartApps | Where-Object AppID -Like '*!*' | Select-Object -First 200 Name,AppID) | ConvertTo-Json -Compress"#,
    ) {
        if let Ok(items) = serde_json::from_str::<Vec<Value>>(&raw) {
            for item in items {
                let (Some(id), Some(name)) = (item["AppID"].as_str(), item["Name"].as_str()) else {
                    continue;
                };
                let target = format!(r"shell:AppsFolder\{id}");
                if crate::settings::taskbar_fields::is_safe_app_target(&target) {
                    rows.push(json!({
                        "target": target,
                        "resolvedTarget": Value::Null,
                        "aumid": id,
                        "stem": Value::Null,
                        "name": name,
                        "icon": icon(&target),
                    }));
                }
            }
        }
    }
    rows.sort_by_cached_key(|r| r["name"].to_string().to_lowercase());
    rows
}

unsafe extern "system" fn find_core_window(child: HWND, lp: LPARAM) -> i32 {
    let mut buf = [0u16; 64];
    let len = GetClassNameW(child, buf.as_mut_ptr(), 64);
    if len > 0 && string(&buf[..len as usize]) == "Windows.UI.Core.CoreWindow" {
        let mut cpid = 0u32;
        GetWindowThreadProcessId(child, &mut cpid);
        if cpid != 0 {
            *(lp as *mut u32) = cpid;
            return 0;
        }
    }
    1
}

pub fn windows() -> Vec<Value> {
    unsafe extern "system" fn collect(h: HWND, p: LPARAM) -> i32 {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if pid == std::process::id()
                || IsWindowVisible(h) == 0
                || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
                || shell::cloaked(h)
                || !GetWindow(h, GW_OWNER).is_null()
            {
                return 1;
            }
            let mut name = [0; 256];
            if GetWindowTextW(h, name.as_mut_ptr(), 256) == 0 {
                return 1;
            }
            let query_exe = |target_pid: u32| -> String {
                let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, target_pid);
                let mut path = [0u16; 1024];
                if !process.is_null() {
                    let mut sz = 1024u32;
                    QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut sz);
                    CloseHandle(process);
                }
                string(&path)
            };
            let mut path = query_exe(pid);
            let mut effective_pid = pid;
            if normalized_stem(&path).is_none()
                && path.to_ascii_lowercase().ends_with("applicationframehost.exe")
            {
                let mut child_pid = 0u32;
                EnumChildWindows(h, Some(find_core_window), &mut child_pid as *mut _ as isize);
                if child_pid != 0 && child_pid != pid {
                    let child_path = query_exe(child_pid);
                    if !child_path.is_empty() {
                        path = child_path;
                        effective_pid = child_pid;
                    }
                }
            }
            let aumid = process_aumid(effective_pid);
            let match_key = (!path.is_empty()).then(|| normalize_path_key(&path));
            let stem = normalized_stem(&path);
            let app = Path::new(&path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            let rows = &mut *(p as *mut Vec<Value>);
            rows.push(json!({
                "id": format!("{}-{pid}", h as usize),
                "name": string(&name),
                "app": app,
                "target": path,
                "matchKey": match_key,
                "aumid": aumid,
                "stem": stem,
                "icon": icon(&path),
                "active": GetForegroundWindow() == h,
            }));
            (rows.len() < 100) as i32
        }
    }
    let mut rows = vec![];
    unsafe {
        EnumWindows(Some(collect), &mut rows as *mut _ as isize);
    }
    rows
}
pub fn activate(id: &str, close: bool, toggle: bool) -> Result<(), String> {
    if !windows().iter().any(|w| w["id"] == id) {
        return Err("Window is no longer available".into());
    }
    let h = id
        .split('-')
        .next()
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or("Invalid window")? as HWND;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if id != format!("{}-{pid}", h as usize) {
            return Err("Window changed".into());
        }
        if toggle && !close && GetForegroundWindow() == h {
            ShowWindowAsync(h, SW_MINIMIZE);
        } else if close {
            if PostMessageW(h, WM_CLOSE, 0, 0) == 0 {
                return Err("Close declined".into());
            }
        } else {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            if SetForegroundWindow(h) == 0 {
                return Err("Windows prevented focus".into());
            }
        }
    }
    Ok(())
}
pub fn launch(path: &str) -> Result<(), String> {
    if unsafe {
        ShellExecuteW(
            null_mut(),
            null(),
            wide(path).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as usize
        <= 32
    {
        Err("Windows could not open this item".into())
    } else {
        Ok(())
    }
}
fn keys(combo: &[u16]) {
    let mut input = Vec::new();
    for (down, k) in combo
        .iter()
        .map(|k| (true, k))
        .chain(combo.iter().rev().map(|k| (false, k)))
    {
        input.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: *k,
                    dwFlags: if down { 0 } else { KEYEVENTF_KEYUP },
                    ..Default::default()
                },
            },
        });
    }
    unsafe {
        SendInput(
            input.len() as u32,
            input.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
}
pub fn paste(target: usize) -> Result<(), String> {
    if target == 0 || super::transfer::foreground_id() != target {
        return Err("Copied. Switch back to your app to paste.".into());
    }
    keys(&[VK_CONTROL, VK_V]);
    Ok(())
}
fn script(s: &str) -> Result<String, String> {
    let out = Command::new(system_file(r"WindowsPowerShell\v1.0\powershell.exe"))
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-NoProfile", "-NonInteractive", "-Command", s])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err("Windows could not apply this control".into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}
pub fn brightness(w: &tauri::WebviewWindow, v: Option<u64>) -> Result<Value, String> {
    let h = w.hwnd().map_err(|e| e.to_string())?.0;
    if let Some(n) = ddc(h, v) {
        return Ok(json!(n));
    }
    // A failed external display probe must never change another monitor's panel.
    let monitor = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0
        || info.dwFlags & MONITORINFOF_PRIMARY == 0
    {
        return Ok(Value::Null);
    }
    if let Some(n) = v.filter(|n| *n <= 100) {
        script(&format!("Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=[uint32]1; Brightness=[byte]{n}}}"))?;
    }
    Ok(json!(script("(Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness -ErrorAction SilentlyContinue | Select-Object -First 1).CurrentBrightness").ok().and_then(|s|s.parse::<u8>().ok())))
}
pub fn action_with_replace(key: &str, replace_active: bool) -> Result<(), String> {
    match key {
        "wifi-settings" => launch("ms-settings:network-wifi"),
        "pair" => launch("ms-settings:bluetooth"),
        "access" => launch("ms-settings:easeofaccess"),
        "night" => launch("ms-settings:nightlight"),
        "explorer" => launch("explorer.exe"),
        "cast" => {
            keys(&[VK_LWIN, VK_K]);
            Ok(())
        }
        "tray" => tray_overflow(replace_active),
        "lock" => {
            if unsafe { LockWorkStation() } == 0 {
                return Err("Cannot lock".into());
            }
            Ok(())
        }
        "sleep" => {
            if !unsafe { SetSuspendState(false, false, false) } {
                return Err("Sleep unavailable".into());
            }
            Ok(())
        }
        "restart" | "shutdown" => Command::new(system_file("shutdown.exe"))
            .creation_flags(CREATE_NO_WINDOW)
            .args([if key == "restart" { "/r" } else { "/s" }, "/t", "0"])
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string()),
        "dark" => launch("ms-settings:colors"),
        "sound" => launch("ms-settings:sound"),
        _ => Err("Unknown system action".into()),
    }
}

use std::sync::atomic::{AtomicBool, Ordering};
static SOLO: AtomicBool = AtomicBool::new(false);
static WIN_DOWN: AtomicBool = AtomicBool::new(false);
static SWITCH: AtomicBool = AtomicBool::new(false);
static SHOWING: AtomicBool = AtomicBool::new(false);
pub fn shortcuts(app: tauri::AppHandle) {
    use tauri::Manager;
    unsafe extern "system" fn hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
        unsafe {
            if code >= 0 && SOLO.load(Ordering::Relaxed) {
                let k = &*(l as *const KBDLLHOOKSTRUCT);
                if k.flags & LLKHF_INJECTED == 0 {
                    let win = [VK_LWIN, VK_RWIN].contains(&(k.vkCode as u16));
                    if !win {
                        WIN_DOWN.store(false, Ordering::Relaxed)
                    } else if k.flags & LLKHF_UP == 0 {
                        if GetAsyncKeyState(k.vkCode as i32) < 0 {
                            return CallNextHookEx(null_mut(), code, w, l);
                        }
                        WIN_DOWN.store(
                            [VK_CONTROL, VK_SHIFT, VK_MENU]
                                .iter()
                                .all(|v| GetAsyncKeyState((*v).into()) >= 0),
                            Ordering::Relaxed,
                        );
                    } else if WIN_DOWN.swap(false, Ordering::Relaxed) {
                        // Mask only an isolated release. Physical chord events always pass through.
                        keys(&[0xe8]);
                        PostThreadMessageW(GetCurrentThreadId(), WM_APP + 23, 0, 0);
                    }
                }
            }
            if code >= 0 && SWITCH.load(Ordering::Relaxed) {
                let k = &*(l as *const KBDLLHOOKSTRUCT);
                if k.vkCode == VK_TAB as u32
                    && k.flags & LLKHF_ALTDOWN != 0
                    && GetAsyncKeyState(VK_CONTROL.into()) >= 0
                    && w as u32 == WM_SYSKEYDOWN
                {
                    SHOWING.store(true, Ordering::Relaxed);
                    PostThreadMessageW(
                        GetCurrentThreadId(),
                        WM_APP + 21,
                        (GetAsyncKeyState(VK_SHIFT.into()) < 0) as usize,
                        0,
                    );
                    return 1;
                }
                if [VK_MENU, VK_LMENU, VK_RMENU].contains(&(k.vkCode as u16))
                    && k.flags & LLKHF_UP != 0
                    && SHOWING.swap(false, Ordering::Relaxed)
                {
                    PostThreadMessageW(GetCurrentThreadId(), WM_APP + 22, 0, 0);
                }
            }
            CallNextHookEx(null_mut(), code, w, l)
        }
    }
    std::thread::spawn(move || unsafe {
        let mut msg = MSG::default();
        let mut installed = [false; 2];
        let mut hook_id: HHOOK = null_mut();
        loop {
            let cfg = crate::shelf::config(&app).living;
            let enabled = cfg.enabled && app.get_webview_window("living-menu").is_some();
            if crate::taskbar::exiting() {
                break;
            }
            for (i, (active, key)) in [(cfg.start, VK_SPACE), (cfg.clipboard, VK_V)]
                .into_iter()
                .enumerate()
            {
                let id = 71 + i as i32;
                if enabled && active && !installed[i] {
                    installed[i] = RegisterHotKey(
                        null_mut(),
                        id,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        key.into(),
                    ) != 0;
                } else if !(enabled && active) && installed[i] {
                    UnregisterHotKey(null_mut(), id);
                    installed[i] = false;
                }
            }
            let solo = enabled && cfg.start && cfg.solo;
            SOLO.store(solo, Ordering::Relaxed);
            if !solo {
                WIN_DOWN.store(false, Ordering::Relaxed)
            }
            SWITCH.store(
                enabled && cfg.switcher && !crate::safe_mode::active(),
                Ordering::Relaxed,
            );
            if (solo || enabled && cfg.switcher) && hook_id.is_null() {
                hook_id = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), null_mut(), 0);
            }
            if !solo && (!enabled || !cfg.switcher) && !hook_id.is_null() {
                UnhookWindowsHookEx(hook_id);
                hook_id = null_mut();
            }
            MsgWaitForMultipleObjects(0, null(), 0, if enabled { 500 } else { 1200 }, QS_ALLINPUT);
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                let route = match msg.message {
                    n if n == WM_APP + 23 => "start",
                    WM_HOTKEY if msg.wParam == 71 => "start",
                    WM_HOTKEY => "clipboard",
                    n if n == WM_APP + 21 => {
                        if msg.wParam == 1 {
                            "previous"
                        } else {
                            "next"
                        }
                    }
                    n if n == WM_APP + 22 => "commit",
                    _ => {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                        continue;
                    }
                };
                crate::living::shortcut(&app, route);
            }
        }
    });
}

#[repr(C, packed(1))]
struct ThumbProperties {
    flags: u32,
    dest: RECT,
    source: RECT,
    opacity: u8,
    visible: i32,
    client_only: i32,
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: HWND,
        attribute: u32,
        data: *const std::ffi::c_void,
        size: u32,
    ) -> i32;
    fn DwmRegisterThumbnail(dest: HWND, source: HWND, thumb: *mut isize) -> i32;
    fn DwmQueryThumbnailSourceSize(thumb: isize, size: *mut SIZE) -> i32;
    fn DwmUpdateThumbnailProperties(thumb: isize, props: *const ThumbProperties) -> i32;
    fn DwmUnregisterThumbnail(thumb: isize) -> i32;
}
static THUMBS: Mutex<Vec<isize>> = Mutex::new(Vec::new());
pub fn clear_thumbs() {
    for id in THUMBS.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
        unsafe {
            DwmUnregisterThumbnail(id);
        }
    }
}
pub fn thumbs(w: &tauri::WebviewWindow, items: &Value) -> Result<(), String> {
    let hwnd = w.hwnd().map_err(|e| e.to_string())?.0;
    let dpi = w.scale_factor().map_err(|e| e.to_string())?;
    let Some(items) = items.as_array() else {
        return Ok(());
    };
    let mut handles = THUMBS.lock().unwrap_or_else(|e| e.into_inner());
    for id in handles.drain(..) {
        unsafe {
            DwmUnregisterThumbnail(id);
        }
    }
    if crate::safe_mode::active() || unsafe { GetForegroundWindow() } != hwnd {
        return Ok(());
    }
    let mut client = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut client);
    }
    for item in items.iter().take(8) {
        let Some((h, p)) = item["id"].as_str().and_then(|id| id.split_once('-')) else {
            continue;
        };
        let (Ok(h), Ok(p)) = (h.parse::<usize>(), p.parse::<u32>()) else {
            continue;
        };
        let src = h as HWND;
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(src, &mut pid);
            if pid != p
                || pid == std::process::id()
                || IsWindowVisible(src) == 0
                || shell::cloaked(src)
                || GetWindowLongW(src, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0
            {
                continue;
            }
            let mut thumb = 0;
            if DwmRegisterThumbnail(hwnd, src, &mut thumb) < 0 {
                continue;
            }
            let mut size = SIZE::default();
            if DwmQueryThumbnailSourceSize(thumb, &mut size) < 0 || size.cx <= 0 || size.cy <= 0 {
                DwmUnregisterThumbnail(thumb);
                continue;
            }
            let scale = (dpi * 160. / size.cx as f64).min(dpi * 92. / size.cy as f64);
            let cx = (item["x"].as_f64().unwrap_or_default() * dpi).clamp(0., client.right as f64)
                as i32;
            let cy = (item["y"].as_f64().unwrap_or_default() * dpi).clamp(0., client.bottom as f64)
                as i32;
            let dx = (scale * size.cx as f64 / 2.) as i32;
            let dy = (scale * size.cy as f64 / 2.) as i32;
            let dest = RECT {
                left: cx - dx,
                top: cy - dy,
                right: cx + dx,
                bottom: cy + dy,
            };
            if dest.left < 0
                || dest.right > client.right
                || dest.bottom > client.bottom
                || DwmUpdateThumbnailProperties(
                    thumb,
                    &ThumbProperties {
                        flags: 9,
                        dest,
                        source: RECT::default(),
                        opacity: 255,
                        visible: 1,
                        client_only: 0,
                    },
                ) < 0
            {
                DwmUnregisterThumbnail(thumb);
            } else {
                handles.push(thumb);
            }
        }
    }
    Ok(())
}

#[repr(C, packed(1))]
struct PhysicalMonitor {
    handle: HANDLE,
    description: [u16; 128],
}
#[link(name = "Dxva2")]
extern "system" {
    fn GetNumberOfPhysicalMonitorsFromHMONITOR(h: HMONITOR, count: *mut u32) -> i32;
    fn GetPhysicalMonitorsFromHMONITOR(h: HMONITOR, count: u32, rows: *mut PhysicalMonitor) -> i32;
    fn GetMonitorBrightness(h: HANDLE, lo: *mut u32, current: *mut u32, hi: *mut u32) -> i32;
    fn SetMonitorBrightness(h: HANDLE, value: u32) -> i32;
    fn DestroyPhysicalMonitor(h: HANDLE) -> i32;
}
// Never guess which display to modify when a driver exposes a cloned group.
fn ddc(hwnd: HWND, value: Option<u64>) -> Option<u32> {
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut count = 0;
        if GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count) == 0 || count != 1 {
            return None;
        }
        let mut row: PhysicalMonitor = std::mem::zeroed();
        if GetPhysicalMonitorsFromHMONITOR(monitor, 1, &mut row) == 0 {
            return None;
        }
        let (mut lo, mut now, mut hi) = (0, 0, 0);
        let mut level = None;
        if GetMonitorBrightness(row.handle, &mut lo, &mut now, &mut hi) != 0 && hi > lo {
            if let Some(pct) = value.filter(|v| *v <= 100) {
                let target = lo + ((hi - lo) as u64 * pct / 100) as u32;
                if SetMonitorBrightness(row.handle, target) != 0 {
                    now = target
                }
            }
            level =
                Some(((now.saturating_sub(lo) as u64 * 100 / (hi - lo) as u64).min(100)) as u32);
        }
        DestroyPhysicalMonitor(row.handle);
        level
    }
}

fn system_file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
        .join("System32")
        .join(name)
}
pub struct Apartment(bool);
pub fn apartment() -> Apartment {
    use windows_sys::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    Apartment(unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) } >= 0)
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { windows_sys::Win32::System::Com::CoUninitialize() }
        }
    }
}
struct TrayOverflowState {
    tray: usize,
    prev_ex: u32,
    prev_layered: Option<(u32, u8, u32)>,
    added_layered: bool,
    added_transparent: bool,
    rehide: bool,
}

static TRAY_OVERFLOW: Mutex<Option<TrayOverflowState>> = Mutex::new(None);
static TRAY_OVERFLOW_ACTIVE: AtomicBool = AtomicBool::new(false);

fn apply_tray_restore(st: TrayOverflowState, rehide: bool) {
    unsafe {
        let tray = st.tray as HWND;
        if IsWindow(tray) == 0 {
            return;
        }
        let mut ex = GetWindowLongW(tray, GWL_EXSTYLE) as u32;
        if st.added_transparent {
            ex &= !WS_EX_TRANSPARENT;
        }
        if st.added_layered {
            ex &= !WS_EX_LAYERED;
        }
        if !st.added_layered && !st.added_transparent {
            ex = st.prev_ex;
        }
        SetWindowLongW(tray, GWL_EXSTYLE, ex as i32);
        if let Some((key, alpha, flags)) = st.prev_layered {
            SetLayeredWindowAttributes(tray, key, alpha, flags);
        } else if !st.added_layered && ex & WS_EX_LAYERED != 0 {
            SetLayeredWindowAttributes(tray, 0, 255, LWA_ALPHA);
        }
        if rehide {
            ShowWindow(tray, SW_HIDE);
        }
    }
}

pub fn cancel_tray_overflow() {
    TRAY_OVERFLOW_ACTIVE.store(false, Ordering::Release);
    if let Some(st) = TRAY_OVERFLOW.lock().unwrap_or_else(|e| e.into_inner()).take() {
        apply_tray_restore(st, false);
    }
}

fn overflow_window_visible() -> bool {
    unsafe {
        for cls in [
            "TopLevelWindowForOverflowXamlIsland",
            "NotifyIconOverflowWindow",
        ] {
            let h = FindWindowW(wide(cls).as_ptr(), null());
            if !h.is_null() && IsWindowVisible(h) != 0 {
                return true;
            }
        }
        false
    }
}

fn try_invoke_or_toggle(
    item: &windows::Win32::UI::Accessibility::IUIAutomationElement,
) -> bool {
    use windows::Win32::UI::Accessibility::{
        IUIAutomationInvokePattern, IUIAutomationTogglePattern, UIA_InvokePatternId,
        UIA_TogglePatternId,
    };
    unsafe {
        if let Ok(invoke) = item.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
        {
            if invoke.Invoke().is_ok() {
                return true;
            }
        }
        if let Ok(toggle) = item.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
        {
            if toggle.Toggle().is_ok() {
                return true;
            }
        }
    }
    false
}

fn tray_overflow(replace_active: bool) -> Result<(), String> {
    use windows::Win32::{
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Subtree},
    };
    let tray = shell::primary()?;
    let was_hidden = unsafe { IsWindowVisible(tray) == 0 };
    if was_hidden && !TRAY_OVERFLOW_ACTIVE.load(Ordering::Acquire) {
        unsafe {
            let prev_ex = GetWindowLongW(tray, GWL_EXSTYLE) as u32;
            let added_layered = prev_ex & WS_EX_LAYERED == 0;
            let added_transparent = prev_ex & WS_EX_TRANSPARENT == 0;
            let prev_layered = if !added_layered {
                let (mut key, mut alpha, mut flags) = (0u32, 255u8, 0u32);
                (GetLayeredWindowAttributes(tray, &mut key, &mut alpha, &mut flags) != 0)
                    .then_some((key, alpha, flags))
            } else {
                None
            };
            *TRAY_OVERFLOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(TrayOverflowState {
                tray: tray as usize,
                prev_ex,
                prev_layered,
                added_layered,
                added_transparent,
                rehide: replace_active,
            });
            TRAY_OVERFLOW_ACTIVE.store(true, Ordering::Release);
            SetWindowLongW(
                tray,
                GWL_EXSTYLE,
                (prev_ex | WS_EX_LAYERED | WS_EX_TRANSPARENT) as i32,
            );
            SetLayeredWindowAttributes(tray, 0, 0, LWA_ALPHA);
            ShowWindow(tray, SW_SHOWNOACTIVATE);
        }
        std::thread::sleep(std::time::Duration::from_millis(90));
    }

    let invoke = || -> windows::core::Result<bool> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let root = uia.ElementFromHandle(windows::Win32::Foundation::HWND(tray))?;
            let elements = root.FindAll(TreeScope_Subtree, &uia.CreateTrueCondition()?)?;
            let count = elements.Length()?.min(512);
            let mut chevron_fallback = None;
            for i in 0..count {
                let item = elements.GetElement(i)?;
                let cls = item.CurrentClassName()?.to_string();
                let auto_id = item.CurrentAutomationId().map(|s| s.to_string()).unwrap_or_default();
                let name = item
                    .CurrentName()
                    .map(|s| s.to_string().to_ascii_lowercase())
                    .unwrap_or_default();
                if cls == "SystemTray.NormalButton" {
                    let is_overflow = auto_id == "SystemTrayIcon"
                        || name.contains("hidden")
                        || name.contains("overflow")
                        || name.contains("chevron");
                    if is_overflow && try_invoke_or_toggle(&item) {
                        return Ok(true);
                    }
                } else if cls == "SystemTray.ChevronIcon" {
                    chevron_fallback = Some(item);
                }
            }
            if let Some(chevron) = chevron_fallback {
                if try_invoke_or_toggle(&chevron) {
                    return Ok(true);
                }
                if let Ok(walker) = uia.ControlViewWalker() {
                    let mut cur = chevron;
                    for _ in 0..4 {
                        let Ok(parent) = walker.GetParentElement(&cur) else {
                            break;
                        };
                        if try_invoke_or_toggle(&parent) {
                            return Ok(true);
                        }
                        cur = parent;
                    }
                }
            }
            Ok(false)
        }
    };

    let mut opened = invoke().unwrap_or(false);
    if !opened {
        unsafe {
            let notify = FindWindowExW(tray, null_mut(), wide("TrayNotifyWnd").as_ptr(), null());
            if !notify.is_null() {
                let btn = FindWindowExW(notify, null_mut(), wide("Button").as_ptr(), null());
                if !btn.is_null() {
                    opened = PostMessageW(btn, BM_CLICK, 0, 0) != 0;
                }
            }
        }
    }
    if !opened {
        keys(&[VK_LWIN, VK_B]);
    }

    if was_hidden {
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            while started.elapsed() < std::time::Duration::from_millis(1500) {
                if crate::taskbar::exiting() || !TRAY_OVERFLOW_ACTIVE.load(Ordering::Acquire) {
                    return;
                }
                if overflow_window_visible() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            let max_wait = std::time::Instant::now() + std::time::Duration::from_secs(60);
            while overflow_window_visible()
                && !crate::taskbar::exiting()
                && TRAY_OVERFLOW_ACTIVE.load(Ordering::Acquire)
                && std::time::Instant::now() < max_wait
            {
                std::thread::sleep(std::time::Duration::from_millis(120));
            }
            if !TRAY_OVERFLOW_ACTIVE.swap(false, Ordering::AcqRel) {
                return;
            }
            if let Some(st) = TRAY_OVERFLOW.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let rehide = st.rehide && !crate::taskbar::exiting();
                apply_tray_restore(st, rehide);
            }
        });
    }
    Ok(())
}

pub fn maximized(previous: bool) -> bool {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == std::process::id() {
            return previous;
        }
        !h.is_null() && IsZoomed(h) != 0
    }
}
pub fn reveal(bottom: i32, top: i32) -> bool {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) != 0 && p.y >= top && p.y < bottom }
}
pub fn finish(w: &tauri::WebviewWindow, _style: &str, _tint: &str, _opacity: f32) {
    if let Ok(h) = w.hwnd() {
        let h = h.0;
        let no_round: u32 = 1; // DWMWCP_DONOTROUND
        let no_backdrop: u32 = 1; // DWMSBT_NONE
        unsafe {
            let _ = DwmSetWindowAttribute(
                h,
                33, // DWMWA_WINDOW_CORNER_PREFERENCE
                (&no_round as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                h,
                38, // DWMWA_SYSTEMBACKDROP_TYPE
                (&no_backdrop as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
        shell::clear_composition(h);
    }
}

#[test]
fn app_matching_normalizes_paths_and_stems() {
    assert_eq!(
        normalize_path_key(r"\\?\C:/Program Files/Microsoft/Edge/msedge.exe"),
        r"c:\program files\microsoft\edge\msedge.exe"
    );
    assert_eq!(
        normalized_stem(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"),
        Some("msedge".into())
    );
    assert_eq!(
        normalized_stem(r"C:\Windows\System32\ApplicationFrameHost.exe"),
        None
    );
    assert_eq!(normalized_stem(r"shell:AppsFolder\Foo.Bar!App"), None);
}
