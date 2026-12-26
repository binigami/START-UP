//! Native Explorer taskbar styling only. No replacement HWND, keyboard hook, or
//! work-area reclamation. A hidden top-level *message receiver* is used solely to
//! hear Explorer broadcasts; it has no visual surface or input behavior.
use crate::taskbar::{NativePreference, NativePreferences, StyleOptions};
use std::{
    cell::Cell,
    ffi::{c_void, OsStr},
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
    sync::{atomic::{AtomicBool, Ordering}, mpsc, Arc, Mutex, OnceLock},
    thread::{self, JoinHandle},
    time::Duration,
};
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{EnumDisplayDevicesW, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, DISPLAY_DEVICEW, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTOPRIMARY, MONITOR_DEFAULTTONEAREST, HMONITOR},
        System::{
            Registry::{RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD},
            Threading::{GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
        },
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            Shell::{SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA},
            WindowsAndMessaging::*,
        },
    },
};

const EXPLORER_ADV: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const SEARCH: &str = r"Software\Microsoft\Windows\CurrentVersion\Search";
const WCA_ACCENT_POLICY: u32 = 19;
const DEBOUNCE_MS: u32 = 160;
const TIMER_ID: usize = 1;
const REFRESH: u32 = WM_APP + 1;
const EVENT_FOREGROUND: u32 = 0x0003;
const EVENT_MINIMIZE_START: u32 = 0x0016;
const EVENT_MINIMIZE_END: u32 = 0x0017;
const EVENT_DESKTOP_SWITCH: u32 = 0x0020;
const EVENT_OBJECT_SHOW: u32 = 0x8002;
const EVENT_OBJECT_HIDE: u32 = 0x8003;
const EVENT_OBJECT_LOCATIONCHANGE: u32 = 0x800B;
const EVENT_OBJECT_CLOAKED: u32 = 0x8017;
const EVENT_OBJECT_UNCLOAKED: u32 = 0x8018;
const WINEVENT_SKIPOWNPROCESS: u32 = 2;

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
type SetWindowCompositionAttributeFn =
    unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;

#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}
#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(hwnd: HWND, attribute: u32, data: *mut c_void, size: u32) -> i32;
}
static SWCA: OnceLock<Option<SetWindowCompositionAttributeFn>> = OnceLock::new();

fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

fn composition() -> Option<SetWindowCompositionAttributeFn> {
    *SWCA.get_or_init(|| unsafe {
        let module = GetModuleHandleW(wide("user32.dll").as_ptr());
        if module.is_null() {
            return None;
        }
        let proc = GetProcAddress(module, c"SetWindowCompositionAttribute".as_ptr().cast());
        (!proc.is_null()).then(|| std::mem::transmute::<*mut c_void, SetWindowCompositionAttributeFn>(proc))
    })
}

fn class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}
fn is_taskbar(hwnd: HWND) -> bool {
    matches!(class_name(hwnd).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}
fn taskbars() -> Vec<HWND> {
    unsafe extern "system" fn collect(hwnd: HWND, context: LPARAM) -> BOOL {
        if is_taskbar(hwnd) {
            (*(context as *mut Vec<HWND>)).push(hwnd);
        }
        1
    }
    let mut bars = Vec::new();
    unsafe { EnumWindows(Some(collect), (&mut bars as *mut Vec<HWND>) as LPARAM) };
    bars
}
fn primary() -> Result<HWND, String> {
    let h = unsafe { FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) };
    if h.is_null() { Err("Windows Explorer taskbar unavailable.".into()) } else { Ok(h) }
}
fn appbar(hwnd: HWND, message: u32, state: u32) -> u32 {
    let mut data = APPBARDATA {
        cbSize: std::mem::size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        lParam: state as isize,
        ..Default::default()
    };
    unsafe { SHAppBarMessage(message, &mut data) as u32 }
}

fn apply_to_hwnd(hwnd: HWND, style: &str, abgr: u32) -> bool {
    // Always revalidate the HWND and its class immediately before changing it.
    if !is_taskbar(hwnd) {
        return false;
    }
    let Some(swca) = composition() else { return false };
    let (accent_state, accent_flags, gradient_color) = match style {
        "clear" => (2, 2, 0),
        "translucent" => (2, 2, abgr),
        "blur" => (3, 2, abgr),
        "acrylic" => (4, 2, if abgr >> 24 == 0 { abgr | 0x0100_0000 } else { abgr }),
        "opaque" => (1, 2, abgr | 0xFF00_0000),
        _ => (0, 0, 0),
    };
    let mut policy = AccentPolicy { accent_state, accent_flags, gradient_color, animation_id: 0 };
    let mut data = WindowCompositionAttribData {
        attrib: WCA_ACCENT_POLICY,
        pv_data: (&mut policy as *mut AccentPolicy).cast(),
        cb_data: std::mem::size_of::<AccentPolicy>(),
    };
    unsafe { swca(hwnd, &mut data) != 0 }
}

/// Cleans only the composition accent, not native shell preferences.
pub fn restore_backdrop() -> Result<(), String> {
    let bars = taskbars();
    if bars.is_empty() { return Err("Windows taskbar not available.".into()); }
    let mut ok = true;
    for h in bars { ok &= apply_to_hwnd(h, "normal", 0); }
    if ok { Ok(()) } else { Err("Windows rejected taskbar backdrop restoration.".into()) }
}

fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    (unsafe { DwmGetWindowAttribute(hwnd, 14, (&mut value as *mut u32).cast(), 4) } >= 0) && value != 0
}
fn process_is_start(hwnd: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 { return false; }
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() { return false; }
    let mut name = vec![0u16; 32768];
    let mut len = name.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut len) != 0 };
    unsafe { CloseHandle(process) };
    ok && String::from_utf16_lossy(&name[..len as usize])
        .rsplit(['\\', '/']).next()
        .is_some_and(|s| s.eq_ignore_ascii_case("StartMenuExperienceHost.exe"))
}

#[derive(Default)]
struct DesktopState { maximized: Vec<HMONITOR>, start_open: bool }

fn inspect_desktop() -> DesktopState {
    unsafe extern "system" fn collect(hwnd: HWND, context: LPARAM) -> BOOL {
        let result = &mut *(context as *mut DesktopState);
        if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 || cloaked(hwnd) { return 1; }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == std::process::id() || pid == 0 { return 1; }
        let class = class_name(hwnd);
        if matches!(class.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW" | "NotifyIconOverflowWindow") { return 1; }
        if !result.start_open && matches!(class.as_str(), "Windows.UI.Core.CoreWindow" | "Windows.UI.Composition.DesktopWindowContentBridge" | "XamlExplorerHostIslandWindow") {
            let mut rect = RECT::default();
            if GetWindowRect(hwnd, &mut rect) != 0 && rect.right.saturating_sub(rect.left) > 100
                && rect.bottom.saturating_sub(rect.top) > 100 && process_is_start(hwnd) {
                result.start_open = true;
            }
        }
        if IsZoomed(hwnd) != 0 {
            let m = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if !m.is_null() && !result.maximized.contains(&m) { result.maximized.push(m); }
        }
        1
    }
    let mut state = DesktopState::default();
    unsafe { EnumWindows(Some(collect), (&mut state as *mut DesktopState) as LPARAM) };
    let foreground = unsafe { GetForegroundWindow() };
    if !foreground.is_null() && !state.start_open && !cloaked(foreground) && process_is_start(foreground) {
        state.start_open = true;
    }
    state
}

/// No style/handle cache: Explorer may replace its accent without changing
/// HWNDs or our settings. Every debounced shell-reset event forces a new call.
fn apply_native_style(options: &StyleOptions) -> Result<(), String> {
    let desktop = inspect_desktop();
    let bars = taskbars();
    if bars.is_empty() { return Err("Waiting for Explorer taskbars.".into()); }
    let failed = crate::taskbar::apply_on_reset(options, desktop.start_open, bars.into_iter().map(|bar| {
        let monitor = unsafe { MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST) };
        (bar, desktop.maximized.contains(&monitor))
    }), apply_to_hwnd);
    if failed == 0 { Ok(()) } else { Err(format!("Explorer rejected backdrop on {failed} taskbar(s).")) }
}

// Each hook is out of context, bound to this thread, and invokes the callback
// only while its message pump runs. The callback never touches Tauri state.
thread_local! {
    static RECEIVER: Cell<HWND> = const { Cell::new(null_mut()) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static PENDING: Cell<bool> = const { Cell::new(false) };
}
fn schedule(hwnd: HWND) {
    if hwnd.is_null() || PENDING.with(Cell::get) { return; }
    if unsafe { SetTimer(hwnd, TIMER_ID, DEBOUNCE_MS, None) } != 0 {
        PENDING.with(|v| v.set(true));
    }
}
unsafe extern "system" fn on_window_message(hwnd: HWND, message: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if matches!(message, WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOMPOSITIONCHANGED)
        || message == TASKBAR_CREATED.with(Cell::get) && message != 0 {
        schedule(hwnd);
        return 0;
    }
    DefWindowProcW(hwnd, message, wp, lp)
}
unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    match event {
        EVENT_FOREGROUND | EVENT_MINIMIZE_START | EVENT_MINIMIZE_END | EVENT_DESKTOP_SWITCH => {}
        EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_LOCATIONCHANGE | EVENT_OBJECT_CLOAKED | EVENT_OBJECT_UNCLOAKED => {
            // Child/accessibility object location events can be extremely noisy.
            // Do not react to our own accent writes on native taskbar HWNDs.
            if hwnd.is_null() || object != 0 || child != 0 || GetAncestor(hwnd, GA_ROOT) != hwnd { return; }
            if event == EVENT_OBJECT_LOCATIONCHANGE && (IsWindowVisible(hwnd) == 0 || is_taskbar(hwnd)) { return; }
        }
        _ => return,
    }
    RECEIVER.with(|v| schedule(v.get()));
}

struct Hooks(Vec<HWINEVENTHOOK>);
impl Drop for Hooks {
    fn drop(&mut self) {
        for hook in self.0.drain(..) { unsafe { UnhookWinEvent(hook) }; }
    }
}
pub struct Watcher {
    tid: u32,
    options: Arc<Mutex<StyleOptions>>,
    error: Arc<Mutex<Option<String>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl Watcher {
    pub fn start(options: StyleOptions) -> Result<Self, String> {
        let options = Arc::new(Mutex::new(options));
        let worker_options = options.clone();
        let error = Arc::new(Mutex::new(None));
        let worker_error = error.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let (tx, rx) = mpsc::sync_channel(0);
        let thread = thread::Builder::new().name("native-taskbar-events".into()).spawn(move || {
            // A normal invisible top-level window, not HWND_MESSAGE: broadcast
            // TaskbarCreated / WM_DISPLAYCHANGE do not reach message-only windows.
            let class = wide("StartUpNativeTaskbarEventReceiver");
            let instance = unsafe { GetModuleHandleW(null()) };
            let wc = WNDCLASSW { lpfnWndProc: Some(on_window_message), hInstance: instance, lpszClassName: class.as_ptr(), ..Default::default() };
            if unsafe { RegisterClassW(&wc) } == 0 {
                let _ = tx.send(Err("Cannot register native taskbar event receiver.".into()));
                return;
            }
            let hwnd = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), class.as_ptr(), WS_POPUP,
                0, 0, 0, 0, null_mut(), null_mut(), instance, null()) };
            if hwnd.is_null() {
                unsafe { UnregisterClassW(class.as_ptr(), instance) };
                let _ = tx.send(Err("Cannot create native taskbar event receiver.".into()));
                return;
            }
            RECEIVER.with(|v| v.set(hwnd));
            TASKBAR_CREATED.with(|v| v.set(unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) }));
            let mut hooks = Hooks(Vec::new());
            for event in [EVENT_FOREGROUND, EVENT_MINIMIZE_START, EVENT_MINIMIZE_END, EVENT_DESKTOP_SWITCH,
                EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED] {
                let flags = if event == EVENT_FOREGROUND { 0 } else { WINEVENT_SKIPOWNPROCESS };
                let hook = unsafe { SetWinEventHook(event, event, null_mut(), Some(on_event), 0, 0, flags) };
                if !hook.is_null() { hooks.0.push(hook); }
            }
            let initialized = hooks.0.len() == 9 && TASKBAR_CREATED.with(Cell::get) != 0;
            if !initialized {
                let _ = tx.send(Err("Some native taskbar reset events could not be registered.".into()));
            } else if tx.send(Ok(unsafe { GetCurrentThreadId() })).is_ok() {
                schedule(hwnd);
                let mut message = MSG::default();
                loop {
                    let received = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
                    if received <= 0 || worker_stop.load(Ordering::Acquire) { break; }
                    if message.message == REFRESH && message.hwnd.is_null() {
                        schedule(hwnd);
                    } else if message.message == WM_TIMER && message.hwnd == hwnd && message.wParam == TIMER_ID {
                        unsafe { KillTimer(hwnd, TIMER_ID) };
                        PENDING.with(|v| v.set(false));
                        let current = worker_options.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        let next_error = apply_native_style(&current).err();
                        let mut previous = worker_error.lock().unwrap_or_else(|e| e.into_inner());
                        if *previous != next_error {
                            if let Some(err) = &next_error { eprintln!("[taskbar] {err}"); }
                            *previous = next_error;
                        }
                    } else {
                        unsafe { TranslateMessage(&message); DispatchMessageW(&message); }
                    }
                }
            }
            drop(hooks);
            unsafe { KillTimer(hwnd, TIMER_ID); DestroyWindow(hwnd); UnregisterClassW(class.as_ptr(), instance); }
        }).map_err(|e| e.to_string())?;
        let tid = match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(Ok(tid)) => tid,
            Ok(Err(e)) => { let _ = thread.join(); return Err(e); }
            // Dropping the receiver makes a late startup exit instead of leaving
            // an orphan: the worker checks successful tx.send before pumping.
            Err(e) => return Err(format!("Native taskbar event receiver startup: {e}")),
        };
        Ok(Self { tid, options, error, stop, thread: Some(thread) })
    }
    pub fn update(&mut self, options: StyleOptions) -> Result<(), String> {
        *self.options.lock().unwrap_or_else(|e| e.into_inner()) = options;
        if unsafe { PostThreadMessageW(self.tid, REFRESH, 0, 0) } == 0 {
            Err("Native taskbar event worker is no longer available.".into())
        } else { Ok(()) }
    }
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}
impl Watcher {
    fn stop_and_restore(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            unsafe { PostThreadMessageW(self.tid, WM_QUIT, 0, 0) };
            let _ = thread.join();
            // Worker fully stopped, so its last refresh cannot race restore.
            restore_backdrop()
        } else {
            Ok(())
        }
    }
    pub fn shutdown(mut self) -> Result<(), String> {
        self.stop_and_restore()
    }
}
impl Drop for Watcher {
    fn drop(&mut self) {
        if let Err(err) = self.stop_and_restore() { eprintln!("[taskbar] {err}"); }
    }
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) { unsafe { RegCloseKey(self.0) }; }
}
fn registry_location(key: NativePreference) -> (&'static str, &'static str) {
    use NativePreference::*;
    match key {
        Alignment => (EXPLORER_ADV, "TaskbarAl"),
        Search => (SEARCH, "SearchboxTaskbarMode"),
        TaskView => (EXPLORER_ADV, "ShowTaskViewButton"),
        Widgets => (EXPLORER_ADV, "TaskbarDa"),
        StartLayout => (EXPLORER_ADV, "Start_Layout"),
        Recent => (EXPLORER_ADV, "Start_TrackDocs"),
        Recommendations => (EXPLORER_ADV, "Start_IrisRecommendations"),
        AutoHide => unreachable!("AppBar API, not registry"),
    }
}
fn open_key(subkey: &str, access: u32) -> Result<Key, u32> {
    let mut key = null_mut();
    let code = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(subkey).as_ptr(), 0, access, &mut key) };
    if code == ERROR_SUCCESS && !key.is_null() { Ok(Key(key)) } else { Err(code) }
}
fn read(key: NativePreference) -> Result<Option<u32>, String> {
    if key == NativePreference::AutoHide { return Ok(Some(u32::from(appbar(primary()?, ABM_GETSTATE, 0) & ABS_AUTOHIDE != 0))); }
    let (subkey, name) = registry_location(key);
    let handle = match open_key(subkey, KEY_QUERY_VALUE) {
        Ok(key) => key,
        Err(ERROR_FILE_NOT_FOUND) => return Ok(None),
        Err(code) => return Err(format!("Read {name}: registry error {code}.")),
    };
    let mut kind = 0;
    let mut value = 0u32;
    let mut size = 4;
    let code = unsafe { RegQueryValueExW(handle.0, wide(name).as_ptr(), null_mut(), &mut kind, (&mut value as *mut u32).cast(), &mut size) };
    if code == ERROR_FILE_NOT_FOUND { return Ok(None); }
    if code != ERROR_SUCCESS || size != 4 || kind != REG_DWORD || !key.valid(value) {
        return Err(format!("Read {name}: unsupported registry type/value or error {code}."));
    }
    Ok(Some(value))
}
pub fn read_native_preferences() -> NativePreferences {
    let mut prefs = NativePreferences::default();
    for key in NativePreference::ALL {
        match read(key) {
            Ok(value) => prefs.put(key, value),
            Err(error) => prefs.warnings.push(error),
        }
    }
    prefs
}
pub fn set_native_preference(key: NativePreference, value: u32) -> Result<(), String> {
    if !key.valid(value) { return Err("Invalid native preference value.".into()); }
    if key == NativePreference::AutoHide {
        let hwnd = primary()?;
        let old = appbar(hwnd, ABM_GETSTATE, 0);
        let new = (old & !ABS_AUTOHIDE) | if value == 0 { 0 } else { ABS_AUTOHIDE };
        appbar(hwnd, ABM_SETSTATE, new);
        if appbar(hwnd, ABM_GETSTATE, 0) & ABS_AUTOHIDE != new & ABS_AUTOHIDE {
            return Err("Windows did not apply taskbar auto-hide.".into());
        }
        return Ok(());
    }
    let (subkey, name) = registry_location(key);
    let handle = open_key(subkey, KEY_SET_VALUE).map_err(|e| format!("Open {name}: registry error {e}."))?;
    let code = unsafe { RegSetValueExW(handle.0, wide(name).as_ptr(), 0, REG_DWORD, (&value as *const u32).cast(), 4) };
    if code != ERROR_SUCCESS { return Err(format!("Write {name}: registry error {code}.")); }
    if read(key)? != Some(value) { return Err(format!("Windows did not persist {name}.")); }
    let section = wide("TraySettings");
    let mut result = 0;
    // The write has already succeeded even if Explorer is busy. Surface the
    // refresh failure honestly; the persisted preference may take effect later.
    if unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, section.as_ptr() as LPARAM, SMTO_ABORTIFHUNG, 100, &mut result) } == 0 {
        return Err(format!("{name} was saved, but Windows did not confirm refresh. It may apply after reopening Start or Explorer."));
    }
    Ok(())
}

/// Legacy recovery only: the saved rectangle is accepted solely on an exact
/// physical monitor identity match. No ordinary styling path changes work area.
pub fn display_key() -> Option<String> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of_val(&mi) as u32;
        if GetMonitorInfoW(monitor, &mut mi.monitorInfo) == 0 { return None; }
        let mut dev = DISPLAY_DEVICEW::default();
        dev.cb = std::mem::size_of_val(&dev) as u32;
        if EnumDisplayDevicesW(mi.szDevice.as_ptr(), 0, &mut dev, 1) == 0 { return None; }
        let r = mi.monitorInfo.rcMonitor;
        Some(format!("{}:{:?}", String::from_utf16_lossy(&dev.DeviceID).trim_end_matches(char::from(0)),
            [r.left, r.top, r.right, r.bottom]))
    }
}

pub fn recover_legacy(marker: &crate::taskbar::TaskbarRecoveryMarker) -> Result<(), String> {
    let hwnd = primary()?;
    if marker.native_taskbar_hidden {
        // Show restored primary only; secondary bars could legitimately be in
        // auto-hide. Old releases changed layered alpha during overflow.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let mut alpha = 255u8;
            let mut flags = 0u32;
            let mut color = 0u32;
            if ex & WS_EX_LAYERED != 0 &&
                GetLayeredWindowAttributes(hwnd, &mut color, &mut alpha, &mut flags) != 0 &&
                flags & LWA_ALPHA != 0 && alpha == 0 {
                return Err("Legacy taskbar has zero alpha; restart Windows Explorer to restore it safely.".into());
            }
            ShowWindow(hwnd, SW_SHOWNA);
            if IsWindowVisible(hwnd) == 0 { return Err("Legacy taskbar still hidden.".into()); }
        }
    }
    if let Some(state) = marker.saved_appbar_state {
        let target = state & ABS_AUTOHIDE;
        let current = appbar(hwnd, ABM_GETSTATE, 0);
        appbar(hwnd, ABM_SETSTATE, (current & !ABS_AUTOHIDE) | target);
        if appbar(hwnd, ABM_GETSTATE, 0) & ABS_AUTOHIDE != target {
            return Err("Legacy taskbar auto-hide recovery not confirmed.".into());
        }
    }
    if let Some([left, top, right, bottom]) = marker.saved_work_area {
        if marker.display.is_some() && marker.display == display_key() {
            let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
            let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
            if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 { return Err("Legacy display unavailable.".into()); }
            let r = info.rcMonitor;
            if left < r.left || top < r.top || right > r.right || bottom > r.bottom || left >= right || top >= bottom {
                return Err("Legacy work-area rectangle invalid; recovery marker retained.".into());
            }
            let mut saved = RECT { left, top, right, bottom };
            // Sole permitted SPI_SETWORKAREA mutation: undo an older build's
            // persisted reclamation, never reclaim or alter a current layout.
            if unsafe { SystemParametersInfoW(SPI_SETWORKAREA, 0, (&mut saved as *mut RECT).cast(), SPIF_SENDCHANGE) } == 0 {
                return Err("Windows rejected legacy work-area restoration.".into());
            }
        } else {
            return Err("Original display no longer matches; restart Explorer and inspect recovery marker.".into());
        }
    }
    restore_backdrop()
}
