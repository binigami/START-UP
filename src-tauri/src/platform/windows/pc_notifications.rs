//! Lightweight Windows 11 PC notification mirror isolated under `platform/windows/`.
//! Uses `SetWinEventHook(EVENT_OBJECT_SHOW)` on a dedicated blocking `GetMessageW` thread
//! (0% CPU when idle, zero spin loops, zero MSIX package identity required) and reads
//! toast text via COM `IUIAutomation`.

use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    System::{
        Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED},
        Threading::{
            GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
            PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
    UI::{
        Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
        WindowsAndMessaging::{
            DispatchMessageW, GetClassNameW, GetMessageW, GetWindowTextW, GetWindowThreadProcessId,
            PeekMessageW, EVENT_OBJECT_SHOW, MSG, OBJID_WINDOW, PM_NOREMOVE, WINEVENT_OUTOFCONTEXT,
            WINEVENT_SKIPOWNPROCESS,
        },
    },
};

const DEDUP_WINDOW: Duration = Duration::from_secs(6);
const MAX_DEDUP_ENTRIES: usize = 48;
pub fn open_privacy() -> Result<(), String> {
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:privacy-notifications")
        .spawn()
        .map(|_| ())
        .map_err(|err| err.to_string())
}

pub const MAX_PC_NOTIFICATIONS: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnifiedNotification {
    pub id: String,
    pub source: String,
    pub app: String,
    pub title: String,
    pub text: String,
    pub timestamp: u64,
    #[serde(default)]
    pub timestamp_ms: u64,
}

/// Bounded newest-first in-memory ring buffer of captured Windows PC notifications.
#[derive(Debug, Default)]
pub struct PcNotificationBuffer {
    items: VecDeque<UnifiedNotification>,
}

impl PcNotificationBuffer {
    pub fn push(&mut self, item: UnifiedNotification) {
        self.items.retain(|existing| existing.id != item.id);
        self.items.push_front(item);
        while self.items.len() > MAX_PC_NOTIFICATIONS {
            self.items.pop_back();
        }
    }

    pub fn list(&self) -> Vec<UnifiedNotification> {
        self.items.iter().cloned().collect()
    }

    pub fn dismiss(&mut self, id: &str) {
        self.items.retain(|item| item.id != id);
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }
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
static PC_BUFFER: OnceLock<Mutex<PcNotificationBuffer>> = OnceLock::new();
static ACTIVE_APP: OnceLock<Mutex<Option<AppHandle>>> = OnceLock::new();
static PC_NOTIF_SEQ: AtomicU64 = AtomicU64::new(1);
static PC_NOTIF_GEN: AtomicU64 = AtomicU64::new(0);

fn buffer_lock() -> &'static Mutex<PcNotificationBuffer> {
    PC_BUFFER.get_or_init(|| Mutex::new(PcNotificationBuffer::default()))
}

pub fn recent_pc_notifications() -> Vec<UnifiedNotification> {
    buffer_lock()
        .lock()
        .map(|b| b.list())
        .unwrap_or_default()
}

pub fn pc_notification_count() -> usize {
    buffer_lock()
        .lock()
        .map(|b| b.len())
        .unwrap_or(0)
}

pub fn dismiss_pc_notification(id: &str) {
    if let Ok(mut b) = buffer_lock().lock() {
        b.dismiss(id);
    }
}

pub fn clear_pc_notifications() {
    if let Ok(mut b) = buffer_lock().lock() {
        b.clear();
    }
}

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

fn unix_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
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

// Generated COM bindings validate HRESULTs and null outputs and release each
// interface (and BSTR) on all early returns. cast performs QueryInterface.
fn extract_toast_texts_uia(hwnd: HWND) -> Vec<String> {
    use windows::core::{IUnknown, Interface};
    use windows::Win32::{
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::Accessibility::{
            CUIAutomation, IUIAutomation, TreeScope_Subtree, UIA_TextControlTypeId,
        },
    };
    if hwnd.is_null() {
        return Vec::new();
    }
    let read = || -> windows::core::Result<Vec<String>> {
        unsafe {
            let unknown: IUnknown = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let uia: IUIAutomation = unknown.cast()?;
            let root = uia.ElementFromHandle(windows::Win32::Foundation::HWND(hwnd))?;
            let condition = uia.CreateTrueCondition()?;
            let array = root.FindAll(TreeScope_Subtree, &condition)?;
            let mut lines = Vec::new();
            for i in 0..array.Length()?.clamp(0, 128) {
                let Ok(item) = array.GetElement(i) else {
                    continue;
                };
                if item.CurrentControlType().ok() != Some(UIA_TextControlTypeId) {
                    continue;
                }
                if let Ok(name) = item.CurrentName() {
                    let value = name.to_string();
                    if !value.trim().is_empty() {
                        lines.push(value);
                    }
                }
            }
            Ok(lines)
        }
    };
    read().unwrap_or_default()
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
                source: "pc".into(),
                app: app_name.chars().take(64).collect(),
                title: notif_title.chars().take(160).collect(),
                text: notif_text.chars().take(400).collect(),
                timestamp: unix_now(),
                timestamp_ms: unix_now_ms(),
            };
            if let Ok(mut buf) = buffer_lock().lock() {
                buf.push(payload.clone());
            }
            let living = crate::shelf::config(&app).living;
            if !(crate::safe_mode::active() || living.enabled && living.quiet) {
                let _ = app.emit_to("notch", "notch:notification", &payload);
            }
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
            let _ = ready.send(Err(
                "Could not register Windows notification event hook.".into()
            ));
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

    #[test]
    fn pc_notification_buffer_is_bounded_newest_first_and_supports_dismiss_clear() {
        let mut buf = PcNotificationBuffer::default();
        for i in 1..=(MAX_PC_NOTIFICATIONS + 5) {
            buf.push(UnifiedNotification {
                id: format!("pc-{i}"),
                source: "pc".into(),
                app: "Slack".into(),
                title: format!("Msg {i}"),
                text: "Body".into(),
                timestamp: i as u64,
                timestamp_ms: (i as u64) * 1000,
            });
        }
        assert_eq!(buf.len(), MAX_PC_NOTIFICATIONS);
        let list = buf.list();
        assert_eq!(list[0].id, format!("pc-{}", MAX_PC_NOTIFICATIONS + 5));
        assert_eq!(list.last().unwrap().id, "pc-6");

        buf.dismiss(&format!("pc-{}", MAX_PC_NOTIFICATIONS + 5));
        assert_eq!(buf.len(), MAX_PC_NOTIFICATIONS - 1);
        buf.clear();
        assert_eq!(buf.len(), 0);
    }
}
