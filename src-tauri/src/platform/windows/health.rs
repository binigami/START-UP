//! One-shot Win32 observations. These functions neither open network connections nor own timers.
use crate::platform::power_tier::{tree_pids, Footprint, ProcessRow, Sample, Signals};
use std::{mem::size_of, ptr::null_mut};
use tauri::WebviewWindow;

pub const WEBVIEW2_LOW_MEM_ARGS: &str = "--disable-gpu-shader-disk-cache --js-flags=--max-old-space-size=64 --disable-features=SkiaGraphite,msWebOOUI,msPdfOOUI,Translate,OptimizationHints --disable-background-networking --process-per-site --renderer-process-limit=1 --num-raster-threads=1 --force-gpu-mem-available-mb=64";
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    NetworkManagement::{
        IpHelper::{FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, MIB_IF_TABLE2},
        Ndis::IfOperStatusUp,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
            TH32CS_SNAPPROCESS,
        },
        Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
        ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
        },
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
        Threading::{GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
    UI::WindowsAndMessaging::{
        GetClassNameW, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowRect,
        GetWindowThreadProcessId,
    },
};
fn ticks(t: FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
}
fn cpu() -> Option<(u64, u64)> {
    let (mut i, mut k, mut u) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    let ok = unsafe { GetSystemTimes(&mut i, &mut k, &mut u) };
    (ok != 0).then(|| (ticks(i), ticks(k).saturating_add(ticks(u))))
}
fn full_screen() -> bool {
    unsafe {
        let w = GetForegroundWindow();
        let mut p = 0;
        if w.is_null()
            || w == GetShellWindow()
            || w == GetDesktopWindow()
            || GetWindowThreadProcessId(w, &mut p) == 0
            || p == std::process::id()
        {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(w, class.as_mut_ptr(), 64);
        if len > 0
            && matches!(
                String::from_utf16_lossy(&class[..len as usize]).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            )
        {
            return false;
        }
        let mut r = RECT::default();
        let mut m = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let h = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
        GetWindowRect(w, &mut r) != 0
            && !h.is_null()
            && GetMonitorInfoW(h, &mut m) != 0
            && r.left <= m.rcMonitor.left
            && r.top <= m.rcMonitor.top
            && r.right >= m.rcMonitor.right
            && r.bottom >= m.rcMonitor.bottom
    }
}
fn net() -> Option<Vec<(u64, u64, u64)>> {
    let mut table: *mut MIB_IF_TABLE2 = null_mut();
    if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
        return None;
    }
    struct Table(*mut MIB_IF_TABLE2);
    impl Drop for Table {
        fn drop(&mut self) {
            unsafe { FreeMibTable(self.0.cast()) };
        }
    }
    let owner = Table(table);
    // Table is a flexible-array member with NumEntries entries allocated by Windows.
    let rows = unsafe {
        std::slice::from_raw_parts((*owner.0).Table.as_ptr(), (*owner.0).NumEntries as usize)
    };
    let out = rows
        .iter()
        .filter(|r| {
            r.OperStatus == IfOperStatusUp
                && r.Type != IF_TYPE_SOFTWARE_LOOPBACK
                && r.InterfaceAndOperStatusFlags._bitfield & 1 != 0
        })
        .map(|r| (unsafe { r.InterfaceLuid.Value }, r.InOctets, r.OutOctets))
        .collect();
    Some(out)
}
pub(in crate::platform) fn read(with_net: bool) -> Sample {
    let mut m = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let ram =
        (unsafe { GlobalMemoryStatusEx(&mut m) } != 0).then_some((m.ullAvailPhys, m.ullTotalPhys));
    let mut p = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut p) } != 0;
    let on_ac = if ok {
        match p.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    } else {
        None
    };
    Sample {
        signals: Signals {
            on_ac,
            saver: ok && p.SystemStatusFlag == 1,
            ram,
            fullscreen: full_screen(),
            cpu: cpu(),
        },
        net: with_net.then(net).flatten(),
    }
}
struct Owned(HANDLE);
impl Owned {
    fn new(h: HANDLE) -> Option<Self> {
        (!h.is_null() && h != INVALID_HANDLE_VALUE).then_some(Self(h))
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}
fn private_ws(pid: u32) -> Option<u64> {
    let h = Owned::new(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    // EX2 is supported on updated Windows 11/10. Never substitute private commit
    // or shared-inclusive working set and call it private RAM on an older build.
    let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    let mut c = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: size,
        PrivateWorkingSetSize: usize::MAX,
        ..Default::default()
    };
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            h.0,
            (&mut c as *mut PROCESS_MEMORY_COUNTERS_EX2).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        )
    };
    (ok != 0 && c.cb == size && c.PrivateWorkingSetSize != usize::MAX)
        .then_some(c.PrivateWorkingSetSize as u64)
}
pub(in crate::platform) fn footprint() -> Footprint {
    let Some(h) = Owned::new(unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Footprint::default();
    };
    let mut e = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    if unsafe { Process32FirstW(h.0, &mut e) } == 0 {
        return Footprint::default();
    }
    let mut rows = vec![];
    loop {
        let end = e
            .szExeFile
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(e.szExeFile.len());
        rows.push(ProcessRow {
            pid: e.th32ProcessID,
            parent: e.th32ParentProcessID,
            webview: String::from_utf16_lossy(&e.szExeFile[..end])
                .eq_ignore_ascii_case("msedgewebview2.exe"),
        });
        if unsafe { Process32NextW(h.0, &mut e) } == 0 {
            break;
        }
    }
    let me = std::process::id();
    let mut f = Footprint {
        webview: Some(0),
        other: Some(0),
        ..Default::default()
    };
    for (pid, webview) in tree_pids(me, &rows) {
        let size = private_ws(pid);
        f.processes += 1;
        f.measured += usize::from(size.is_some());
        if pid == me {
            f.host = size;
        } else {
            let sum = if webview {
                &mut f.webview
            } else {
                &mut f.other
            };
            *sum = sum.zip(size).and_then(|(a, b)| a.checked_add(b));
        }
    }
    f
}
pub fn memory_target(win: &WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;
    // Optional interface on newer WebView2 runtimes. No forced trimming, and
    // memory targets are only hints; there is no per-window RAM guarantee.
    let _ = win.with_webview(move |w| unsafe {
        if let Ok(core) = w.controller().CoreWebView2() {
            if let Ok(v) = core.cast::<ICoreWebView2_19>() {
                let _ = v.SetMemoryUsageTargetLevel(if low {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                });
            }
        }
    });
}

// WebView2 requires controller invisibility for TrySuspend. Only a fully
// covered wallpaper can relinquish its visible frame without a desktop gap.
pub fn hide_covered_wallpaper(win: &WebviewWindow) {
    let _ = win.with_webview(|w| unsafe {
        let _ = w.controller().SetIsVisible(false);
    });
}

/// Requests WebView2 to suspend a hidden/occluded renderer via `ICoreWebView2_3::TrySuspend`,
/// Best effort only. A visible controller can refuse suspension.
pub fn suspend_webview(win: &WebviewWindow) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::TrySuspendCompletedHandler;
    use windows_core::Interface;
    let _ = win.with_webview(move |w| unsafe {
        if let Ok(core) = w.controller().CoreWebView2() {
            if let Ok(v) = core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(|_hr, _ok| Ok(())));
                let _ = v.TrySuspend(&handler);
            }
        }
    });
}

/// Resumes a previously suspended WebView2 renderer via `ICoreWebView2_3::Resume`.
pub fn resume_webview(win: &WebviewWindow) {
    let restore_visibility = win.label() == "wallpaper";
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use windows_core::Interface;
    let _ = win.with_webview(move |w| unsafe {
        if let Ok(core) = w.controller().CoreWebView2() {
            if let Ok(v) = core.cast::<ICoreWebView2_3>() {
                let _ = v.Resume();
            }
        }
        if restore_visibility {
            let _ = w.controller().SetIsVisible(true);
        }
    });
}

/// Attach a message-only observer to the existing top-level Notch HWND. A
/// battery or power-source change wakes visible views once, never a timer.
pub fn watch(app: &tauri::AppHandle) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use tauri::{Emitter, Manager};
    use windows_sys::Win32::{
        Foundation::HWND,
        System::Power::{RegisterPowerSettingNotification, UnregisterPowerSettingNotification},
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                PostMessageW, DEVICE_NOTIFY_WINDOW_HANDLE, EVENT_SYSTEM_FOREGROUND,
                PBT_APMPOWERSTATUSCHANGE, PBT_POWERSETTINGCHANGE, WINEVENT_OUTOFCONTEXT, WM_APP,
                WM_NCDESTROY, WM_POWERBROADCAST,
            },
        },
    };
    // These SDK well-known power-setting GUIDs are constants, not user input.
    const PERCENT: windows_sys::core::GUID=windows_sys::core::GUID::from_u128(0xa7ad8041_b45a_4cae_87a3_eecbb468a9e1);
    const AC: windows_sys::core::GUID =
        windows_sys::core::GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548);
    const SAVER: windows_sys::core::GUID =
        windows_sys::core::GUID::from_u128(0xe00958c0_c213_4ace_ac77_fecced2eeea5);
    // Only foreground-change notifications, out of context: no DLL is loaded
    // into another process. Wake the views only when fullscreen actually changes.
    static SINK: AtomicIsize = AtomicIsize::new(0);
    static LAST_FULLSCREEN: AtomicBool = AtomicBool::new(false);
    const FOREGROUND_CHANGED: u32 = WM_APP + 0x24d;
    unsafe extern "system" fn foreground(
        _: HWINEVENTHOOK,
        _: u32,
        target: HWND,
        _: i32,
        _: i32,
        _: u32,
        _: u32,
    ) {
        let w = SINK.load(Ordering::Acquire) as HWND;
        if w.is_null() {
            return;
        }
        if super::power_tools_host::tracked(target) {
            unsafe { PostMessageW(w, FOREGROUND_CHANGED, 1, 0) };
        }
        let full = full_screen();
        if LAST_FULLSCREEN.swap(full, Ordering::AcqRel) != full {
            unsafe { PostMessageW(w, FOREGROUND_CHANGED, 0, 0) };
        }
    }
    struct Watch {
        foreground: HWINEVENTHOOK,
        app: tauri::AppHandle,
        tickets: [isize; 3],
    }
    impl Drop for Watch {
        fn drop(&mut self) {
            SINK.store(0, Ordering::Release);
            if !self.foreground.is_null() {
                unsafe { UnhookWinEvent(self.foreground) };
            }
            for h in self.tickets {
                if h != 0 {
                    unsafe { UnregisterPowerSettingNotification(h) };
                }
            }
        }
    }
    unsafe extern "system" fn observer(
        w: HWND,
        msg: u32,
        wp: usize,
        lp: isize,
        id: usize,
        data: usize,
    ) -> isize {
        if msg == WM_NCDESTROY {
            unsafe {
                RemoveWindowSubclass(w, Some(observer), id);
                drop(Box::from_raw(data as *mut Watch));
            }
        } else if msg == FOREGROUND_CHANGED
            || msg == WM_POWERBROADCAST
                && matches!(wp,x if x==PBT_APMPOWERSTATUSCHANGE as usize || x==PBT_POWERSETTINGCHANGE as usize)
        {
            let watch = unsafe { &*(data as *const Watch) };
            if msg == WM_POWERBROADCAST {
                super::power_tools_host::battery(&watch.app)
            } else if wp == 1 {
                super::power_tools_host::raise(&watch.app)
            }
            let _ = watch.app.emit("performance:changed", ());
        }
        unsafe { DefSubclassProc(w, msg, wp, lp) }
    }
    let w = app
        .get_webview_window("notch")
        .ok_or("Notch unavailable")?
        .hwnd()
        .map_err(|e| e.to_string())?
        .0;
    LAST_FULLSCREEN.store(full_screen(), Ordering::Release);
    SINK.store(w as isize, Ordering::Release);
    let state = Box::new(Watch {
        foreground: unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                std::ptr::null_mut(),
                Some(foreground),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        },
        app: app.clone(),
        tickets: [&AC, &SAVER,&PERCENT].map(|g| unsafe {
            RegisterPowerSettingNotification(w, g, DEVICE_NOTIFY_WINDOW_HANDLE)
        }),
    });
    let p = Box::into_raw(state);
    if unsafe { SetWindowSubclass(w, Some(observer), 0x53545057, p as usize) } == 0 {
        drop(unsafe { Box::from_raw(p) });
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn shared_browser_budget() {
    let cfg: serde_json::Value =
        serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    for win in cfg["app"]["windows"].as_array().unwrap() {
        assert_eq!(win["additionalBrowserArgs"], WEBVIEW2_LOW_MEM_ARGS);
        assert!(win["dataDirectory"].is_null());
        assert!(!win["incognito"].as_bool().unwrap_or(false));
        assert!(!win["browserExtensionsEnabled"].as_bool().unwrap_or(false));
        assert_eq!(win["visible"], false);
    }
    assert!(WEBVIEW2_LOW_MEM_ARGS.contains("--disable-features=SkiaGraphite,"));
    for flag in "--js-flags=--max-old-space-size=64 --process-per-site --renderer-process-limit=1 --num-raster-threads=1 --force-gpu-mem-available-mb=64".split_whitespace() {
        assert!(WEBVIEW2_LOW_MEM_ARGS.split_whitespace().any(|arg| arg == flag));
    }
}

// Keep the kernel handle for the process lifetime, including shutdown recovery.
pub fn first_instance() -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS},
        System::Threading::CreateMutexW,
    };
    let name: Vec<u16> = r"Local\StartUpNotch_SingleInstance_v1"
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if h.is_null() {
            return false;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return false;
        }
        true
    }
}
pub fn build_number() -> Option<u32> {
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(
            info: *mut windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW,
        ) -> i32;
    }
    let mut v = windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW::default();
    v.dwOSVersionInfoSize = std::mem::size_of_val(&v) as u32;
    (unsafe { RtlGetVersion(&mut v) } == 0).then_some(v.dwBuildNumber)
}
