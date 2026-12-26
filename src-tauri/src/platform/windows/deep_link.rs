//! Per-user protocol registration and a single-instance mailbox carrying only
//! three fixed route identifiers. No listener socket, raw URI, or command line.
use crate::platform::deep_link::{self, EngineRoute};
use std::{
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0},
    System::{
        Registry::{
            RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW, HKEY,
            HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
        },
        Threading::{
            CreateEventW, OpenEventW, SetEvent, WaitForMultipleObjects, EVENT_MODIFY_STATE, INFINITE,
        },
    },
    UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST},
};

const ROOT: &str = r"Software\Classes\jugaados";
const OPEN: &str = r"Software\Classes\jugaados\shell\open\command";
const ROUTES: [EngineRoute; 3] = [
    EngineRoute::Engines,
    EngineRoute::Ffmpeg,
    EngineRoute::LibreOffice,
];

fn name(route: EngineRoute) -> &'static str {
    match route {
        EngineRoute::Engines => r"Local\StartUpNotch_EngineRoute_v1_All",
        EngineRoute::Ffmpeg => r"Local\StartUpNotch_EngineRoute_v1_Ffmpeg",
        EngineRoute::LibreOffice => r"Local\StartUpNotch_EngineRoute_v1_LibreOffice",
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

fn set_str(path: &str, value: Option<&str>, data: &str) -> Result<(), String> {
    let path = wide(path);
    let value = value.map(wide);
    let data = wide(data);
    let mut key = null_mut();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER, path.as_ptr(), 0, null(), REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE, null(), &mut key, null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!("Cannot open JugaadOS protocol registry key ({status})."));
    }
    let key = Key(key);
    let status = unsafe {
        RegSetValueExW(
            key.0, value.as_ref().map_or(null(), |v| v.as_ptr()), 0, REG_SZ,
            data.as_ptr().cast(), (data.len() * 2) as u32,
        )
    };
    if status != ERROR_SUCCESS {
        return Err(format!("Cannot write JugaadOS protocol registry value ({status})."));
    }
    // Read back exact REG_SZ bytes (including its NUL) without environment expansion.
    let mut actual = vec![0u16; data.len() + 1];
    let mut size = (actual.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER, path.as_ptr(), value.as_ref().map_or(null(), |v| v.as_ptr()),
            RRF_RT_REG_SZ, null_mut(), actual.as_mut_ptr().cast(), &mut size,
        )
    };
    if status != ERROR_SUCCESS || size as usize != data.len() * 2 || actual[..data.len()] != data {
        return Err("JugaadOS protocol registry value could not be verified.".into());
    }
    Ok(())
}

/// Refresh after moves/updates and portable launches. No elevation required.
pub(crate) fn register() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let command = exe.to_str().and_then(deep_link::command)
        .ok_or("Unsupported executable path for JugaadOS protocol registration.")?;
    // Publish the command before advertising the URL scheme.
    set_str(OPEN, None, &command)?;
    set_str(ROOT, None, "URL:JugaadOS")?;
    set_str(ROOT, Some("URL Protocol"), "")?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
    Ok(())
}

// A kernel HANDLE is process-wide, not thread-affine. Store its opaque value
// as usize so ownership can pass to a wait thread without sharing raw pointers.
struct Event(usize);
impl Event {
    fn own(h: HANDLE) -> Result<Self, String> {
        if h.is_null() {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(Self(h as usize))
        }
    }
    fn handle(&self) -> HANDLE {
        self.0 as HANDLE
    }
}
impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle()) };
    }
}

/// The secondary process waits only during the narrow gap between obtaining
/// the primary's existing mutex and creating its mailbox. Once set, an
/// auto-reset event stays pending until the primary's waiter consumes it.
pub(crate) fn forward(route: EngineRoute) {
    let name = wide(name(route));
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        if let Ok(event) = Event::own(unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) }) {
            if unsafe { SetEvent(event.handle()) } != 0 {
                return;
            }
        }
        if Instant::now() >= deadline {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// Open the mailbox immediately after acquiring the existing single-instance
/// mutex, BEFORE building the Tauri app. Default kernel DACL + Local session
/// namespace; a signal can only request navigation, never an install.
pub(crate) struct Mailbox {
    stop: Event,
    routes: [Event; 3],
}
impl Mailbox {
    pub(crate) fn new() -> Result<Self, String> {
        let event = |r| Event::own(unsafe { CreateEventW(null(), 0, 0, wide(name(r)).as_ptr()) });
        Ok(Self {
            stop: Event::own(unsafe { CreateEventW(null(), 1, 0, null()) })?,
            routes: [event(ROUTES[0])?, event(ROUTES[1])?, event(ROUTES[2])?],
        })
    }

    pub(crate) fn start(self, app: &AppHandle) -> Result<(), String> {
        let shared = Arc::new(self);
        let waiter = shared.clone();
        let a = app.clone();
        let thread = thread::Builder::new().name("engine-deep-links".into()).spawn(move || {
            let handles = [
                waiter.stop.handle(), waiter.routes[0].handle(),
                waiter.routes[1].handle(), waiter.routes[2].handle(),
            ];
            loop {
                let result = unsafe { WaitForMultipleObjects(4, handles.as_ptr(), 0, INFINITE) };
                if result == WAIT_OBJECT_0 {
                    break;
                }
                let Some(route) = result.checked_sub(WAIT_OBJECT_0 + 1)
                    .and_then(|i| ROUTES.get(i as usize)).copied()
                else {
                    eprintln!("[engines] Deep link wait failed.");
                    break;
                };
                navigate(&a, route);
            }
        }).map_err(|e| e.to_string())?;
        app.manage(Listener { mailbox: shared, worker: Mutex::new(Some(thread)) });
        Ok(())
    }
}

pub(crate) fn navigate(app: &AppHandle, route: EngineRoute) {
    // A browser cannot pop open the Settings UI over a screen-shared desktop.
    if crate::safe_mode::active() {
        return;
    }
    if let Err(e) = crate::studio::show_engines(app, route.studio()) {
        eprintln!("[engines] Cannot open Settings: {e}");
    }
}

pub(crate) struct Listener {
    mailbox: Arc<Mailbox>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Listener {
    pub(crate) fn stop(&self) {
        unsafe { SetEvent(self.mailbox.stop.handle()) };
        if let Some(thread) = self.worker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = thread.join();
        }
    }
}
