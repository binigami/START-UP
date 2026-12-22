//! Clipboard history commands + a background watcher that records
//! whatever text the user copies anywhere on the system (same role as
//! Backup/backend/modules/clipboard_history.py + core/clipboard.py).

use crate::core::database::{Database, HistoryItem};
use crate::core::errors::AppError;
use crate::core::paths::DataPaths;
use crate::core::settings::get_settings;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::AppHandle;
use uuid::Uuid;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/* ------------------------------------------------------------------ */
/* Native clipboard access                                             */
/* ------------------------------------------------------------------ */

#[cfg(target_os = "windows")]
pub fn read_clipboard_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;

    unsafe {
        IsClipboardFormatAvailable(CF_UNICODETEXT).ok()?;
        OpenClipboard(None).ok()?;
        let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
        let hglobal = HGLOBAL(handle.0);
        let size = GlobalSize(hglobal);
        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            CloseClipboard().ok();
            return None;
        }
        let chars = (size / 2).min(8000);
        let slice: Vec<u16> = std::slice::from_raw_parts(ptr as *const u16, chars).to_vec();
        GlobalUnlock(hglobal).ok();
        CloseClipboard().ok();
        Some(String::from_utf16_lossy(&slice))
    }
}

#[cfg(target_os = "windows")]
pub fn write_clipboard_text(text: &str) -> Result<(), AppError> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    const CF_UNICODETEXT: u32 = 13;

    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();

    unsafe {
        OpenClipboard(None).map_err(|e| AppError::Anyhow(anyhow::anyhow!("cannot open clipboard: {e}")))?;
        EmptyClipboard().map_err(|e| AppError::Anyhow(anyhow::anyhow!("cannot empty clipboard: {e}")))?;

        let bytes = utf16.len() * 2;
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes)
            .map_err(|e| AppError::Anyhow(anyhow::anyhow!("clipboard alloc failed: {e}")))?;
        let ptr = GlobalLock(h);
        if ptr.is_null() {
            CloseClipboard().ok();
            return Err(AppError::Anyhow(anyhow::anyhow!("clipboard lock failed")));
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr as *mut u16, utf16.len());
        GlobalUnlock(h);

        // After a successful SetClipboardData, Windows owns the memory — do not free it.
        SetClipboardData(CF_UNICODETEXT, HANDLE(h.0))
            .map_err(|e| AppError::Anyhow(anyhow::anyhow!("cannot set clipboard: {e}")))?;
        CloseClipboard().ok();
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn read_clipboard_text() -> Option<String> {
    None
}

#[cfg(not(target_os = "windows"))]
fn write_clipboard_text(_text: &str) -> Result<(), AppError> {
    Err(AppError::Anyhow(anyhow::anyhow!("clipboard not supported")))
}

/* ------------------------------------------------------------------ */
/* Tauri commands                                                      */
/* ------------------------------------------------------------------ */

#[tauri::command]
pub fn clip_list(app: AppHandle, limit: Option<u32>) -> Result<Vec<HistoryItem>, AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    let limit = limit.map(|l| l.clamp(1, 200) as usize).unwrap_or(50);
    db.list_history(limit)
}

#[tauri::command]
pub fn clip_copy(app: AppHandle, id: String) -> Result<(), AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    let item = db
        .get_history_item(&id)?
        .ok_or_else(|| AppError::Anyhow(anyhow::anyhow!("clipboard item not found: {id}")))?;
    write_clipboard_text(&item.text)?;
    Ok(())
}

#[tauri::command]
pub fn clip_clear(app: AppHandle) -> Result<(), AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    db.clear_history()
}

/* ------------------------------------------------------------------ */
/* Background watcher — record copied text into the history tree       */
/* ------------------------------------------------------------------ */

pub fn start_clipboard_watch(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut last: Option<String> = read_clipboard_text();
        loop {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let cur = match read_clipboard_text() {
                Some(t) if !t.trim().is_empty() => t,
                _ => continue,
            };
            if last.as_deref() == Some(cur.as_str()) {
                continue;
            }
            last = Some(cur.clone());

            let Ok(paths) = DataPaths::new(&app) else { continue };
            let Ok(db) = Database::new(&paths) else { continue };

            let limit = get_settings()
                .read()
                .unwrap()
                .clipboard_limit
                .max(1) as usize;

            let text: String = cur.chars().take(2000).collect();
            let item = HistoryItem {
                id: Uuid::new_v4().to_string(),
                kind: "text".into(),
                text,
                source: "clipboard".into(),
                created_at: now_secs(),
                pinned: false,
            };
            if db.add_history_item(&item).is_err() {
                continue;
            }

            // Keep at most `limit` unpinned items.
            let all = db.list_history(limit + 50).unwrap_or_default();
            if all.len() > limit {
                let keep: std::collections::HashSet<&str> =
                    all.iter().take(limit).map(|i| i.id.as_str()).collect();
                for old in all.iter().skip(limit) {
                    if !old.pinned && !keep.contains(old.id.as_str()) {
                        let _ = db.remove_history_item(&old.id);
                    }
                }
            }
        }
    });
}
