use crate::{power_tools::*, settings::Store};
use std::{ptr::null_mut, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::{
    Foundation::*,
    System::{Power::*, Threading::GetCurrentThreadId},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
const UPDATE: u32 = WM_APP + 30;
const CAPS: u32 = UPDATE + 1;
struct Worker(u32, Mutex<Option<std::thread::JoinHandle<()>>>);
pub fn start(app: &AppHandle) {
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = app.clone();
    if let Ok(thread) = std::thread::Builder::new()
        .name("power-tools".into())
        .spawn(move || unsafe {
            PeekMessageW(&mut MSG::default(), null_mut(), 0, 0, PM_NOREMOVE);
            let id = GetCurrentThreadId();
            let _ = tx.send(id);
            let _guard = Reset;
            let com = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            )
            .is_ok();
            dispatch(handle);
            if com {
                windows::Win32::System::Com::CoUninitialize()
            }
        })
    {
        if let Ok(id) = rx.recv() {
            app.manage(Worker(id, Mutex::new(Some(thread))));
            let previous = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                unsafe {
                    PostThreadMessageW(id, WM_QUIT, 0, 0);
                }
                previous(info)
            }));
            let _ = request(app, false);
        }
    }
}
pub fn request(app: &AppHandle, mic: bool) -> Result<(), String> {
    if let Some(w) = app.try_state::<Worker>() {
        if unsafe { PostThreadMessageW(w.0, UPDATE, mic as usize, 0) } != 0 {
            return Ok(());
        }
    }
    Err("Power Utilities unavailable".into())
}
pub fn stop(app: &AppHandle) {
    if let Some(w) = app.try_state::<Worker>() {
        if let Some(thread) = w.1.lock().unwrap_or_else(|e| e.into_inner()).take() {
            unsafe {
                PostThreadMessageW(w.0, WM_QUIT, 0, 0);
            }
            let _ = thread.join();
        }
    }
}
struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}
mod capture {
    use super::UPDATE;
    use windows::{
        core::{implement, Result, GUID, PCWSTR},
        Win32::{
            Foundation::PROPERTYKEY,
            Media::Audio::{Endpoints::*, *},
            System::Com::*,
        },
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
    #[implement(IAudioEndpointVolumeCallback)]
    struct Level(u32);
    impl IAudioEndpointVolumeCallback_Impl for Level_Impl {
        fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
            unsafe {
                PostThreadMessageW(self.0, UPDATE + 2, 0, 0);
            }
            Ok(())
        }
    }
    #[implement(IMMNotificationClient)]
    struct Devices(u32);
    impl IMMNotificationClient_Impl for Devices_Impl {
        fn OnDefaultDeviceChanged(&self, flow: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
            if flow == eCapture {
                unsafe {
                    PostThreadMessageW(self.0, UPDATE, 0, 0);
                }
            }
            Ok(())
        }
        fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
            Ok(())
        }
        fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
            Ok(())
        }
    }
    pub struct Mic {
        devices: IMMDeviceEnumerator,
        notice: IMMNotificationClient,
        level: IAudioEndpointVolumeCallback,
        endpoint: Option<IAudioEndpointVolume>,
    }
    impl Mic {
        pub unsafe fn new(id: u32) -> Result<Self> {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let notice = Devices(id).into();
            let _ = devices.RegisterEndpointNotificationCallback(&notice);
            Ok(Self {
                devices,
                notice,
                level: Level(id).into(),
                endpoint: None,
            })
        }
        pub unsafe fn refresh(&mut self, toggle: bool) -> Result<bool> {
            if let Some(old) = self.endpoint.take() {
                let _ = old.UnregisterControlChangeNotify(&self.level);
            }
            let ep = self
                .devices
                .GetDefaultAudioEndpoint(eCapture, eCommunications)
                .or_else(|_| self.devices.GetDefaultAudioEndpoint(eCapture, eConsole))?
                .Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)?;
            if toggle {
                ep.SetMute(!ep.GetMute()?.as_bool(), &GUID::zeroed())?
            }
            let _ = ep.RegisterControlChangeNotify(&self.level);
            self.endpoint = Some(ep);
            self.read()
        }
        pub unsafe fn read(&self) -> Result<bool> {
            self.endpoint
                .as_ref()
                .ok_or_else(windows::core::Error::empty)?
                .GetMute()
                .map(|b| b.as_bool())
        }
    }
    impl Drop for Mic {
        fn drop(&mut self) {
            unsafe {
                if let Some(ep) = &self.endpoint {
                    let _ = ep.UnregisterControlChangeNotify(&self.level);
                }
                let _ = self
                    .devices
                    .UnregisterEndpointNotificationCallback(&self.notice);
            }
        }
    }
}
static PINS: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());
pub fn tracked(h: HWND) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    PINS.lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&(h as usize, pid))
}
pub fn raise(app: &AppHandle) {
    for (name, win) in app.webview_windows() {
        if overlay(&name) {
            if let Ok(h) = win.hwnd() {
                unsafe {
                    if IsWindowVisible(h.0) != 0 {
                        SetWindowPos(
                            h.0,
                            HWND_TOPMOST,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                        );
                    }
                }
            }
        }
    }
}
pub fn battery(app: &AppHandle) {
    static STATUS: Mutex<Battery> = Mutex::new(Battery {
        low: false,
        high: false,
    });
    let mut p = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut p) } != 0
        && p.BatteryFlag & 128 == 0
        && p.ACLineStatus <= 1
    {
        if let Some(text) = STATUS.lock().unwrap_or_else(|e| e.into_inner()).observe(
            p.BatteryLifePercent,
            p.ACLineStatus == 1,
            &crate::shelf::config(app),
        ) {
            let _ = app.emit_to("notch", "power-tools:battery", text);
        }
    }
}
fn pin(app: &AppHandle) -> String {
    unsafe {
        let h = GetForegroundWindow();
        let mut pid = 0;
        let mut buf = [0u16; 128];
        let len = GetClassNameW(h, buf.as_mut_ptr(), 128) as usize;
        if len == 0
            || GetWindowThreadProcessId(h, &mut pid) == 0
            || pid == std::process::id()
            || matches!(
                String::from_utf16_lossy(&buf[..len]).as_str(),
                "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Progman" | "WorkerW"
            )
        {
            return "Choose an app window".into();
        }
        let top = || GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
        let remove = top();
        if SetWindowPos(
            h,
            if remove { HWND_NOTOPMOST } else { HWND_TOPMOST },
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        ) == 0
            || top() == remove
        {
            return "Windows blocked pinning".into();
        }
        let mut list = PINS.lock().unwrap_or_else(|e| e.into_inner());
        list.retain(|(id, _)| *id != h as usize && IsWindow(*id as HWND) != 0);
        if !remove {
            list.push((h as usize, pid))
        }
        drop(list);
        if !remove {
            raise(app)
        }
        // Use the executable rather than exposing a document title in the HUD.
        use windows_sys::Win32::System::Threading::{
            OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
        };
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        let mut name = String::from("Window");
        if !process.is_null() {
            let mut path = [0u16; 1024];
            let mut len = path.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
            CloseHandle(process);
            if ok != 0 {
                let path = String::from_utf16_lossy(&path[..len as usize]);
                if path.to_ascii_lowercase().ends_with(".exe") {
                    name = super::audio_mixer::friendly_app_name(&path);
                }
            }
        }
        format!(
            "{} · {}",
            if remove {
                "Unpinned"
            } else {
                "Pinned Always on Top"
            },
            name
        )
    }
}
fn paste() -> Result<(), String> {
    let target = super::transfer::foreground_id();
    let before = super::transfer::sequence();
    let text = super::transfer::read_text().ok_or("No clipboard text")?;
    let plain = text
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n");
    if before != super::transfer::sequence() { return Err("Clipboard changed".into()); }
    super::transfer::paste_restore_safe(super::transfer::PastePayload::Text(plain), target)
}
unsafe extern "system" fn caps_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0
        && matches!(w as u32, WM_KEYUP | WM_SYSKEYUP)
        && (*(l as *const KBDLLHOOKSTRUCT)).vkCode == u32::from(VK_CAPITAL)
    {
        PostThreadMessageW(GetCurrentThreadId(), CAPS, 0, 0);
    }
    CallNextHookEx(null_mut(), code, w, l)
}
fn toast(app: &AppHandle, text: &str) {
    let _ = app.emit_to("notch", "power-tools:hud", text);
}
unsafe fn dispatch(app: AppHandle) {
    let mut mic = capture::Mic::new(GetCurrentThreadId()).ok();
    let mut msg = MSG::default();
    let mut hook: HHOOK = null_mut();
    let mut caps = GetKeyState(VK_CAPITAL.into()) & 1 != 0;
    let mut registered = [false; 4];
    let mut timer_id = 0;
    let mut until = 0;
    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        if msg.message == UPDATE + 2 {
            let muted = mic.as_ref().and_then(|m| m.read().ok());
            let _ = app.emit("power-tools:mic-state", muted);
            continue;
        }
        match msg.message {
            CAPS if !hook.is_null() => {
                caps = !caps;
                toast(
                    &app,
                    if caps {
                        "CAPS LOCK ON"
                    } else {
                        "CAPS LOCK OFF"
                    },
                );
                continue;
            }
            WM_HOTKEY if msg.wParam == 2 => {
                toast(&app, &pin(&app));
                continue;
            }
            WM_HOTKEY if msg.wParam == 4 => {
                let handle = app.clone();
                let target = super::transfer::foreground_id();
                tauri::async_runtime::spawn_blocking(move || {
                    let result = crate::phone_bridge::push_selection(&handle, target);
                    toast(&handle, result.err().as_deref().unwrap_or("Sent to Phone"));
                });
                continue;
            }
            WM_HOTKEY if msg.wParam == 3 => {
                if let Err(e) = paste() {
                    toast(&app, &e)
                }
                continue;
            }
            WM_TIMER if msg.wParam == timer_id => {
                KillTimer(null_mut(), timer_id);
                timer_id = 0;
                until = 0;
                SetThreadExecutionState(ES_CONTINUOUS);
            }
            WM_HOTKEY | UPDATE => {}
            _ => {
                DispatchMessageW(&msg);
                continue;
            }
        }
        let toggle = msg.message != WM_TIMER && msg.wParam == 1;
        let s = app
            .state::<Store>()
            .current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let mut status = ["Off"; 4];
        for (i, (enabled, mods, key)) in [
            (s.mic_hotkey, MOD_CONTROL | MOD_ALT, VK_M),
            (s.pin_hotkey, MOD_CONTROL | MOD_ALT, VK_T),
            (
                s.plain_paste_hotkey,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT,
                VK_V,
            ),
            (
                s.push_selection_hotkey && s.phone_bridge_enabled,
                MOD_CONTROL | MOD_SHIFT,
                VK_C,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let id = i as i32 + 1;
            if !enabled && registered[i] {
                UnregisterHotKey(null_mut(), id);
                registered[i] = false
            }
            if enabled && !registered[i] {
                registered[i] = RegisterHotKey(null_mut(), id, mods | MOD_NOREPEAT, key.into()) != 0
            }
            status[i] = registration(enabled, registered[i]);
        }
        if s.caps_hud && hook.is_null() {
            caps = GetKeyState(VK_CAPITAL.into()) & 1 != 0;
            hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(caps_hook), null_mut(), 0);
        }
        if !s.caps_hud && !hook.is_null() {
            UnhookWindowsHookEx(hook);
            hook = null_mut();
        }
        let mode = timer(s.awake_until, now());
        if until != s.awake_until || mode == Awake::Off {
            if timer_id != 0 {
                KillTimer(null_mut(), timer_id);
                timer_id = 0
            }
            SetThreadExecutionState(ES_CONTINUOUS);
            until = 0;
            if mode != Awake::Off {
                if let Awake::Timed(ms) = mode {
                    timer_id = SetTimer(null_mut(), 0, ms, None)
                }
                if (mode == Awake::Always || timer_id != 0)
                    && SetThreadExecutionState(
                        ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED,
                    ) != 0
                {
                    until = s.awake_until
                } else {
                    toast(&app, "Keep Awake unavailable")
                }
            }
        }
        if mic.is_none() {
            mic = capture::Mic::new(GetCurrentThreadId()).ok();
        }
        let muted = mic.as_mut().and_then(|m| m.refresh(toggle).ok());
        if toggle {
            toast(
                &app,
                match muted {
                    Some(true) => "Mic Muted",
                    Some(false) => "Mic Live",
                    None => "Microphone unavailable",
                },
            )
        }
        let _ = app.emit("power-tools:mic-state", muted);
        let _ = app.emit(
            "power-tools:state",
            serde_json::json!({"awake":until,"shortcuts":status,"caps":!hook.is_null()}),
        );
    }
    if !hook.is_null() {
        UnhookWindowsHookEx(hook);
    }
    for i in 1..=4 {
        UnregisterHotKey(null_mut(), i);
    }
}
