use crate::settings::Settings;
use std::{
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::Mutex,
    thread::{self, JoinHandle},
};
use tauri::{AppHandle, Emitter, Manager};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{Threading::*, IO::*},
    UI::WindowsAndMessaging::*,
};
#[derive(Default)]
struct Tasks {
    listener: Option<(u32, JoinHandle<()>)>,
    watch: Option<(PathBuf, usize, JoinHandle<()>)>,
    phone_hotkeys: Option<(u32, JoinHandle<()>)>,
    pc_notifications: Option<(u32, JoinHandle<()>)>,
    shortcuts: [bool; 3],
    screen_tools_hotkeys: Option<(u32, JoinHandle<()>)>,
}
#[derive(Default)]
pub struct Watchers(Mutex<Tasks>);
impl Tasks {
    fn stop_watch(&mut self) {
        if let Some((_, event, join)) = self.watch.take() {
            unsafe {
                SetEvent(event as HANDLE);
            }
            let _ = join.join();
            unsafe {
                CloseHandle(event as HANDLE);
            }
        }
    }
    fn stop_clipboard(&mut self) {
        if let Some((tid, join)) = self.listener.take() {
            unsafe {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
            let _ = join.join();
        }
    }
    fn stop_phone_hotkeys(&mut self) {
        if let Some((tid, join)) = self.phone_hotkeys.take() {
            unsafe {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
            let _ = join.join();
        }
    }
    fn stop_pc_notifications(&mut self) {
        super::pc_notifications::bump_generation();
        if let Some((tid, join)) = self.pc_notifications.take() {
            unsafe {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
            let _ = join.join();
        }
    }
    fn stop_screen_tools_hotkeys(&mut self) {
        if let Some((tid, join)) = self.screen_tools_hotkeys.take() {
            unsafe {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
            let _ = join.join();
        }
    }
}
impl Drop for Tasks {
    fn drop(&mut self) {
        self.stop_watch();
        self.stop_clipboard();
        self.stop_phone_hotkeys();
        self.stop_pc_notifications();
        self.stop_screen_tools_hotkeys();
    }
}
pub fn sync_phone_hotkeys(app: &AppHandle, s: &Settings) {
    let Some(state) = app.try_state::<Watchers>() else {
        return;
    };
    let active = s.phone_bridge_enabled
        && s.phone_clipboard_hotkeys_enabled
        && crate::phone_bridge::paired(app);
    let Ok(mut t) = state.0.lock() else { return };
    if !active {
        t.stop_phone_hotkeys();
    } else if t.phone_hotkeys.is_none() {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = app.clone();
        let j = thread::spawn(move || super::phone_hotkeys::listen(handle, tx));
        match rx.recv() {
            Ok(Ok(tid)) => t.phone_hotkeys = Some((tid, j)),
            _ => {
                let _ = j.join();
            }
        }
    }
}

pub fn configure(app: &AppHandle, s: &Settings) {
    sync_phone_hotkeys(app, s);
    let state = app.state::<Watchers>();
    let Ok(mut t) = state.0.lock() else { return };
    if !s.clipboard_enabled {
        crate::clipboard::clear_session(app);
    }
    if !(s.clipboard_enabled || s.phone_bridge_enabled && s.phone_auto_clipboard) {
        t.stop_clipboard();
    } else if t.listener.is_none() {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = app.clone();
        let j = thread::spawn(move || super::transfer::listen(handle, tx));
        if let Ok(tid) = rx.recv() {
            t.listener = Some((tid, j))
        }
    }
    if !s.pc_notifications_enabled {
        t.stop_pc_notifications();
    } else if t.pc_notifications.is_none() {
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = app.clone();
        let j = thread::spawn(move || super::pc_notifications::listen(handle, tx));
        match rx.recv() {
            Ok(Ok(tid)) => t.pc_notifications = Some((tid, j)),
            _ => {
                let _ = j.join();
            }
        }
    }
    let enabled = [
        s.screen_tools_hotkeys_enabled,
        s.screen_ocr_hotkey_enabled,
        s.screen_pin_hotkey_enabled,
    ];
    if t.shortcuts != enabled {
        t.stop_screen_tools_hotkeys();
        t.shortcuts = enabled;
        let mut status = String::new();
        if enabled.contains(&true) {
            let (tx, rx) = std::sync::mpsc::channel();
            let handle = app.clone();
            let j = thread::spawn(move || super::screen_tools::listen_hotkeys(handle, enabled, tx));
            let (tid, report) = rx
                .recv()
                .unwrap_or_else(|_| (0, "Shortcut listener unavailable".into()));
            status = report;
            if tid != 0 {
                t.screen_tools_hotkeys = Some((tid, j));
            } else {
                let _ = j.join();
            }
        }
        *app.state::<crate::screen_tools::ScreenToolsManager>()
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = status;
        let _ = app.emit_to("settings", "screen-hotkeys:changed", ());
    }
    let dir = if !s.shelf_enabled || !s.shelf_watch_downloads {
        None
    } else if s.shelf_downloads_path.is_empty() {
        app.path().download_dir().ok()
    } else {
        Some(PathBuf::from(&s.shelf_downloads_path))
    };
    if t.watch
        .as_ref()
        .is_some_and(|(p, _, j)| Some(p) == dir.as_ref() && !j.is_finished())
    {
        return;
    }
    t.stop_watch();
    if let Some(dir) = dir {
        let event = unsafe { CreateEventW(null(), 1, 0, null()) } as usize;
        if event == 0 {
            return;
        }
        let handle = app.clone();
        let folder = dir.clone();
        let join = thread::spawn(move || watch(&handle, &folder, event as HANDLE));
        t.watch = Some((dir, event, join));
    }
}
pub fn stop(app: &AppHandle) {
    if let Some(w) = app.try_state::<Watchers>() {
        if let Ok(mut t) = w.0.lock() {
            t.stop_watch();
            t.stop_clipboard();
            t.stop_phone_hotkeys();
            t.stop_pc_notifications();
            t.stop_screen_tools_hotkeys();
        }
    }
}
fn watch(app: &AppHandle, path: &Path, stop: HANDLE) {
    if crate::conversion::pickers::local_path(path).is_err() {
        return;
    }
    let wide = path
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    unsafe {
        let dir = CreateFileW(
            wide.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            null_mut(),
        );
        if dir == INVALID_HANDLE_VALUE {
            return;
        }
        let event = CreateEventW(null(), 1, 0, null());
        if event.is_null() {
            CloseHandle(dir);
            return;
        }
        let mut buf = [0u32; 8192];
        let mut pending = std::collections::HashSet::new();
        loop {
            let mut op = OVERLAPPED {
                hEvent: event,
                ..Default::default()
            };
            ResetEvent(event);
            if ReadDirectoryChangesW(
                dir,
                buf.as_mut_ptr().cast(),
                32768,
                0,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE,
                null_mut(),
                &mut op,
                None,
            ) == 0
            {
                break;
            }
            let mut size = 0;
            loop {
                let wait = WaitForMultipleObjects(
                    2,
                    [stop, event].as_ptr(),
                    0,
                    if pending.is_empty() { INFINITE } else { 700 },
                );
                if wait == WAIT_TIMEOUT {
                    for p in pending.drain() {
                        let _ = crate::shelf::land(app, &[p], "download", 0);
                    }
                    continue;
                }
                if wait != WAIT_OBJECT_0 + 1 {
                    CancelIoEx(dir, &op);
                    GetOverlappedResult(dir, &op, &mut size, 1);
                    CloseHandle(event);
                    CloseHandle(dir);
                    return;
                }
                break;
            }
            if GetOverlappedResult(dir, &op, &mut size, 0) == 0 {
                break;
            }
            let mut i = 0;
            while i + 12 <= size as usize {
                let next = buf[i / 4] as usize;
                let action = buf[i / 4 + 1];
                let len = buf[i / 4 + 2] as usize;
                if i + 12 + len > size as usize {
                    break;
                }
                let words =
                    std::slice::from_raw_parts(buf.as_ptr().add(i / 4 + 3).cast::<u16>(), len / 2);
                let p = path.join(std::ffi::OsString::from_wide(words));
                if matches!(action, FILE_ACTION_ADDED | FILE_ACTION_RENAMED_NEW_NAME)
                    && crate::shelf::finished(&p)
                {
                    pending.insert(p);
                }
                if next == 0 {
                    break;
                }
                i += next;
            }
        }
        CloseHandle(event);
        CloseHandle(dir);
    }
}
