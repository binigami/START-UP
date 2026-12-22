//! Lightweight Windows 11 PC notification mirror isolated under `platform/windows/`.
//! Uses `SetWinEventHook(EVENT_OBJECT_SHOW)` on a dedicated blocking `GetMessageW` thread
//! (0% CPU when idle, zero spin loops, zero MSIX package identity required) and reads
//! toast text via COM `IUIAutomation`.

use serde::Serialize;
use std::{
    collections::VecDeque,
    ffi::{c_void, OsString},
    os::windows::ffi::OsStringExt,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter};
use windows::core::BSTR;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    System::{
        Com::{
            CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
            COINIT_APARTMENTTHREADED,
        },
        Threading::{
            GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        WindowsAndMessaging::{
            DispatchMessageW, GetClassNameW, GetMessageW, GetWindowTextW,
            GetWindowThreadProcessId, PeekMessageW, EVENT_OBJECT_SHOW, MSG, OBJID_WINDOW,
            PM_NOREMOVE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
        },
    },
};

const DEDUP_WINDOW: Duration = Duration::from_secs(6);
const MAX_DEDUP_ENTRIES: usize = 48;
const UIA_TEXT_CONTROL_TYPE_ID: i32 = 50020;
const TREESCOPE_SUBTREE: i32 = 7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnifiedNotification {
    pub id: String,
    pub source: &'static str,
    pub app: String,
    pub title: String,
    pub text: String,
    pub timestamp: u64,
}

#[derive(Debug)]
struct DedupEntry {
    key: String,
    seen_at: Instant,
}

#[derive(Debug, Default)]
pub struct NotificationFilter {
    recent: VecDeque<DedupEntry>,
}

impl NotificationFilter {
    pub fn normalize_key(app: &str, title: &str, text: &str) -> String {
        let norm = |s: &str| {
            s.trim()
                .to_ascii_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        };
        format!("{}|{}|{}", norm(app), norm(title), norm(text))
    }

    pub fn is_own_app(app: &str, title: &str) -> bool {
        let a = app.trim().to_ascii_lowercase();
        let t = title.trim().to_ascii_lowercase();
        matches!(
            a.as_str(),
            "start up" | "start up notch" | "startup" | "startup notch"
        ) || t.starts_with("start up notch")
    }

    pub fn record_external(&mut self, app: &str, title: &str, text: &str, now: Instant) {
        self.prune(now);
        let key = Self::normalize_key(app, title, text);
        if !key.is_empty() {
            self.recent.push_back(DedupEntry { key, seen_at: now });
            while self.recent.len() > MAX_DEDUP_ENTRIES {
                self.recent.pop_front();
            }
        }
    }

    /// Returns `true` if this PC notification should be emitted (not own-app, non-empty, not duplicate).
    pub fn accept_pc(&mut self, app: &str, title: &str, text: &str, now: Instant) -> bool {
        if title.trim().is_empty() && text.trim().is_empty() {
            return false;
        }
        if Self::is_own_app(app, title) {
            return false;
        }
        self.prune(now);
        let key = Self::normalize_key(app, title, text);
        if self.recent.iter().any(|e| e.key == key) {
            return false;
        }
        self.recent.push_back(DedupEntry { key, seen_at: now });
        while self.recent.len() > MAX_DEDUP_ENTRIES {
            self.recent.pop_front();
        }
        true
    }

    fn prune(&mut self, now: Instant) {
        while let Some(front) = self.recent.front() {
            if now.saturating_duration_since(front.seen_at) >= DEDUP_WINDOW {
                self.recent.pop_front();
            } else {
                break;
            }
        }
    }
}

/// Parses ordered UIA Text lines from a Windows 11 toast into `(app, title, body)`.
pub fn parse_toast_texts(lines: &[String]) -> Option<(String, String, String)> {
    let cleaned: Vec<String> = lines
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| {
            !s.is_empty()
                && !s.eq_ignore_ascii_case("new notification")
                && !s.eq_ignore_ascii_case("dismiss")
                && !s.eq_ignore_ascii_case("close")
                && !s.eq_ignore_ascii_case("settings")
        })
        .collect();

    match cleaned.len() {
        0 => None,
        1 => Some(("Windows".into(), cleaned[0].clone(), String::new())),
        2 => Some((cleaned[0].clone(), cleaned[1].clone(), String::new())),
        _ => {
            let app = cleaned[0].clone();
            let title = cleaned[1].clone();
            let body = cleaned[2..].join(" · ");
            Some((app, title, body))
        }
    }
}

static FILTER: OnceLock<Mutex<NotificationFilter>> = OnceLock::new();
static ACTIVE_APP: OnceLock<Mutex<Option<AppHandle>>> = OnceLock::new();
static PC_NOTIF_SEQ: AtomicU64 = AtomicU64::new(1);
static PC_NOTIF_GEN: AtomicU64 = AtomicU64::new(0);

/// Bumps the listener generation so any in-flight `pc-notif-inspect` worker aborts before
/// emitting stale toasts after PC notification mirroring is disabled.
pub fn bump_generation() {
    PC_NOTIF_GEN.fetch_add(1, Ordering::AcqRel);
}

fn filter_lock() -> &'static Mutex<NotificationFilter> {
    FILTER.get_or_init(|| Mutex::new(NotificationFilter::default()))
}

fn app_slot() -> &'static Mutex<Option<AppHandle>> {
    ACTIVE_APP.get_or_init(|| Mutex::new(None))
}

/// Called by Phone Bridge when a phone notification arrives so Windows Link / mirror toasts
/// carrying the same content won't double-fire as PC notifications.
pub fn record_phone_notification(app: &str, title: &str, text: &str) {
    if let Ok(mut f) = filter_lock().lock() {
        f.record_external(app, title, text, Instant::now());
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    OsString::from_wide(&buf[..len as usize])
        .to_string_lossy()
        .into_owned()
}

fn window_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if len <= 0 {
        return String::new();
    }
    OsString::from_wide(&buf[..len as usize])
        .to_string_lossy()
        .into_owned()
}

fn is_shell_experience_host(hwnd: HWND) -> bool {
    unsafe {
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return false;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut buf = [0u16; 260];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut size) != 0;
        CloseHandle(h);
        if !ok || size == 0 {
            return false;
        }
        let path = OsString::from_wide(&buf[..size as usize])
            .to_string_lossy()
            .to_ascii_lowercase();
        path.ends_with("\\shellexperiencehost.exe")
    }
}

// Minimal raw COM vtable calls for UIAutomation (zero external crates).
#[repr(C)]
struct ComObject {
    vtable: *const *const c_void,
}

unsafe fn com_release(obj: *mut ComObject) {
    if !obj.is_null() {
        let release: unsafe extern "system" fn(*mut ComObject) -> u32 =
            std::mem::transmute(*(*obj).vtable.add(2));
        release(obj);
    }
}

fn extract_toast_texts_uia(hwnd: HWND) -> Vec<String> {
    // CLSID_CUIAutomation = {FF48DBA4-60EF-4201-AA87-54103EEF594E}
    const CLSID_CUIAUTOMATION: windows_sys::core::GUID = windows_sys::core::GUID {
        data1: 0xFF48DBA4,
        data2: 0x60EF,
        data3: 0x4201,
        data4: [0xAA, 0x87, 0x54, 0x10, 0x3E, 0xEF, 0x59, 0x4E],
    };
    // IID_IUIAutomation = {30CBE57D-D9D0-452A-AB13-7AC5AC4825EE}
    const IID_IUIAUTOMATION: windows_sys::core::GUID = windows_sys::core::GUID {
        data1: 0x30CBE57D,
        data2: 0xD9D0,
        data3: 0x452A,
        data4: [0xAB, 0x13, 0x7A, 0xC5, 0xAC, 0x48, 0x25, 0xEE],
    };

    let mut out = Vec::new();
    unsafe {
        let mut uia: *mut ComObject = null_mut();
        let hr = CoCreateInstance(
            &CLSID_CUIAUTOMATION,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IUIAUTOMATION,
            (&mut uia as *mut *mut ComObject).cast(),
        );
        if hr < 0 || uia.is_null() {
            return out;
        }

        // IUIAutomation::ElementFromHandle (vtable index 6)
        let elem_from_hwnd: unsafe extern "system" fn(
            *mut ComObject,
            HWND,
            *mut *mut ComObject,
        ) -> i32 = std::mem::transmute(*(*uia).vtable.add(6));
        let mut root: *mut ComObject = null_mut();
        if elem_from_hwnd(uia, hwnd, &mut root) >= 0 && !root.is_null() {
            // IUIAutomation::CreateTrueCondition (vtable index 21)
            let create_true: unsafe extern "system" fn(
                *mut ComObject,
                *mut *mut ComObject,
            ) -> i32 = std::mem::transmute(*(*uia).vtable.add(21));
            let mut cond: *mut ComObject = null_mut();
            if create_true(uia, &mut cond) >= 0 && !cond.is_null() {
                // IUIAutomationElement::FindAll (vtable index 6)
                let find_all: unsafe extern "system" fn(
                    *mut ComObject,
                    i32,
                    *mut ComObject,
                    *mut *mut ComObject,
                ) -> i32 = std::mem::transmute(*(*root).vtable.add(6));
                let mut arr: *mut ComObject = null_mut();
                if find_all(root, TREESCOPE_SUBTREE, cond, &mut arr) >= 0 && !arr.is_null() {
                    // IUIAutomationElementArray::get_Length (vtable index 3)
                    let get_len: unsafe extern "system" fn(*mut ComObject, *mut i32) -> i32 =
                        std::mem::transmute(*(*arr).vtable.add(3));
                    // IUIAutomationElementArray::GetElement (vtable index 4)
                    let get_elem: unsafe extern "system" fn(
                        *mut ComObject,
                        i32,
                        *mut *mut ComObject,
                    ) -> i32 = std::mem::transmute(*(*arr).vtable.add(4));
                    let mut len: i32 = 0;
                    if get_len(arr, &mut len) >= 0 {
                        let limit = len.clamp(0, 32);
                        for i in 0..limit {
                            let mut item: *mut ComObject = null_mut();
                            if get_elem(arr, i, &mut item) >= 0 && !item.is_null() {
                                // get_CurrentControlType (vtable index 21)
                                let get_ct: unsafe extern "system" fn(
                                    *mut ComObject,
                                    *mut i32,
                                ) -> i32 = std::mem::transmute(*(*item).vtable.add(21));
                                let mut ct: i32 = 0;
                                if get_ct(item, &mut ct) >= 0 && ct == UIA_TEXT_CONTROL_TYPE_ID {
                                    // get_CurrentName (vtable index 23)
                                    let get_name: unsafe extern "system" fn(
                                        *mut ComObject,
                                        *mut *const u16,
                                    ) -> i32 = std::mem::transmute(*(*item).vtable.add(23));
                                    let mut raw_bstr: *const u16 = null();
                                    if get_name(item, &mut raw_bstr) >= 0 && !raw_bstr.is_null() {
                                        let bstr = BSTR::from_raw(raw_bstr);
                                        let s = bstr.to_string();
                                        if !s.trim().is_empty() {
                                            out.push(s);
                                        }
                                    }
                                }
                                com_release(item);
                            }
                        }
                    }
                    com_release(arr);
                }
                com_release(cond);
            }
            com_release(root);
        }
        com_release(uia);
    }
    out
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_OBJECT_SHOW || id_object != OBJID_WINDOW || hwnd.is_null() {
        return;
    }
    let class = window_class(hwnd);
    if class != "Windows.UI.Core.CoreWindow" {
        return;
    }
    let title = window_text(hwnd);
    if !title.eq_ignore_ascii_case("New notification") && !is_shell_experience_host(hwnd) {
        return;
    }

    let app = {
        let Ok(guard) = app_slot().lock() else {
            return;
        };
        let Some(handle) = guard.as_ref() else {
            return;
        };
        handle.clone()
    };

    if !crate::shelf::config(&app).pc_notifications_enabled {
        return;
    }

    let gen_id = PC_NOTIF_GEN.load(Ordering::Acquire);
    let hwnd_val = hwnd as usize;
    let _ = std::thread::Builder::new()
        .name("pc-notif-inspect".into())
        .spawn(move || {
            // Brief settle for XAML toast text tree to populate.
            std::thread::sleep(Duration::from_millis(65));
            if PC_NOTIF_GEN.load(Ordering::Acquire) != gen_id
                || !crate::shelf::config(&app).pc_notifications_enabled
            {
                return;
            }
            let lines = unsafe {
                let hr = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
                let res = extract_toast_texts_uia(hwnd_val as HWND);
                if hr >= 0 {
                    CoUninitialize();
                }
                res
            };
            if PC_NOTIF_GEN.load(Ordering::Acquire) != gen_id
                || !crate::shelf::config(&app).pc_notifications_enabled
            {
                return;
            }
            let Some((app_name, notif_title, notif_text)) = parse_toast_texts(&lines) else {
                return;
            };
            let accepted = filter_lock()
                .lock()
                .map(|mut f| f.accept_pc(&app_name, &notif_title, &notif_text, Instant::now()))
                .unwrap_or(false);
            if !accepted {
                return;
            }
            let seq = PC_NOTIF_SEQ.fetch_add(1, Ordering::Relaxed);
            let payload = UnifiedNotification {
                id: format!("pc-{seq}"),
                source: "pc",
                app: app_name.chars().take(64).collect(),
                title: notif_title.chars().take(160).collect(),
                text: notif_text.chars().take(400).collect(),
                timestamp: unix_now(),
            };
            let _ = app.emit("notch:notification", &payload);
        });
}

pub fn listen(app: AppHandle, ready: std::sync::mpsc::Sender<Result<u32, String>>) {
    bump_generation();
    if let Ok(mut slot) = app_slot().lock() {
        *slot = Some(app);
    }
    unsafe {
        let mut msg = MSG::default();
        // Materialize Win32 message queue before exposing `tid` so WM_QUIT never races startup.
        let _ = PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        let tid = GetCurrentThreadId();
        let hook = SetWinEventHook(
            EVENT_OBJECT_SHOW,
            EVENT_OBJECT_SHOW,
            null_mut(),
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if hook.is_null() {
            if let Ok(mut slot) = app_slot().lock() {
                *slot = None;
            }
            let _ = ready.send(Err("Could not register Windows notification event hook.".into()));
            return;
        }
        let _ = ready.send(Ok(tid));
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
        UnhookWinEvent(hook);
    }
    bump_generation();
    if let Ok(mut slot) = app_slot().lock() {
        *slot = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_rejects_duplicates_and_own_app_and_phone_echo() {
        let mut filter = NotificationFilter::default();
        let t0 = Instant::now();

        // Own app notifications are always filtered out.
        assert!(!filter.accept_pc("Start Up Notch", "Saved", "Done", t0));
        assert!(!filter.accept_pc("Start Up", "Ready", "Body", t0));

        // Blank notifications are rejected.
        assert!(!filter.accept_pc("Mail", "   ", "", t0));

        // First real PC notification is accepted; immediate duplicate is rejected.
        assert!(filter.accept_pc("Slack", "Alex", "Shipped v2", t0));
        assert!(!filter.accept_pc("slack ", "Alex", "Shipped  v2", t0 + Duration::from_secs(2)));

        // After dedup window expires, same notification can be accepted again.
        assert!(filter.accept_pc("Slack", "Alex", "Shipped v2", t0 + Duration::from_secs(7)));

        // Phone notification recorded externally deduplicates PC mirror toast.
        let t1 = t0 + Duration::from_secs(10);
        filter.record_external("WhatsApp", "Maya", "On my way", t1);
        assert!(!filter.accept_pc("WhatsApp", "Maya", "On my way", t1 + Duration::from_secs(1)));
    }

    #[test]
    fn parse_toast_texts_extracts_app_title_body_and_strips_chrome() {
        let lines = vec![
            "New notification".into(),
            "Microsoft Teams".into(),
            "Design Review".into(),
            "Starts in 5 minutes".into(),
            "Dismiss".into(),
        ];
        let parsed = parse_toast_texts(&lines).expect("parsed");
        assert_eq!(parsed.0, "Microsoft Teams");
        assert_eq!(parsed.1, "Design Review");
        assert_eq!(parsed.2, "Starts in 5 minutes");

        let only_chrome = vec!["New notification".into(), "Dismiss".into(), " ".into()];
        assert!(parse_toast_texts(&only_chrome).is_none());
    }
}
