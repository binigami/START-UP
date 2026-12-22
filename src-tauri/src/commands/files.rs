//! Shelf (held files / pinned text) commands.
//!
//! Mirrors Backup/backend/modules/shelf_memory.py: file items hold a
//! published path in `text`; text items hold the text itself. Opening a
//! file launches the default app; opening a text item copies it to the
//! clipboard.

use crate::core::database::Database;
use crate::core::errors::AppError;
use crate::core::paths::DataPaths;
use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize)]
pub struct ShelfOpenResult {
    pub ok: bool,
    pub msg: String,
}

#[tauri::command]
pub fn shelf_open(app: AppHandle, id: String) -> Result<ShelfOpenResult, AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    let item = db
        .get_shelf_item(&id)?
        .ok_or_else(|| AppError::Anyhow(anyhow::anyhow!("shelf item not found: {id}")))?;

    #[cfg(target_os = "windows")]
    if item.kind == "file" {
        let target = item.text.clone();
        if !std::path::Path::new(&target).exists() {
            return Ok(ShelfOpenResult { ok: false, msg: format!("file no longer exists: {target}") });
        }
        let verb = if std::path::Path::new(&target).is_dir() { "explore" } else { "open" };
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::HSTRING;
        unsafe {
            ShellExecuteW(
                None,
                &HSTRING::from(verb),
                &HSTRING::from(&target),
                None,
                None,
                SW_SHOWNORMAL,
            );
        }
        return Ok(ShelfOpenResult { ok: true, msg: "opened".into() });
    }

    // Text item → copy to clipboard.
    let msg = if item.kind == "text" {
        crate::commands::clipboard::write_clipboard_text(&item.text)?;
        "copied to clipboard".to_string()
    } else {
        "no action for this item".to_string()
    };
    Ok(ShelfOpenResult { ok: true, msg })
}

#[tauri::command]
pub fn shelf_remove(app: AppHandle, id: String) -> Result<(), AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    db.remove_shelf_item(&id)
}

#[tauri::command]
pub fn shelf_clear(app: AppHandle) -> Result<Vec<String>, AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    db.clear_shelf()
}
