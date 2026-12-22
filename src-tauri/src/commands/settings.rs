//! Settings commands - ported from Demo-UI/settings.js + Backup/backend/core/settings_store.py

use crate::core::settings::{Settings, get_settings};
use crate::core::database::Database;
use crate::core::paths::DataPaths;
use crate::core::errors::AppError;
use crate::core::event_bus::{emit_event, AppEvent};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use tauri::AppHandle;

#[derive(Deserialize)]
pub struct SettingsPatchRequest {
    pub settings: Option<HashMap<String, Value>>,
    pub pomo: Option<HashMap<String, Value>>,
    pub water: Option<HashMap<String, Value>>,
}

#[derive(Serialize)]
pub struct SettingsResponse {
    pub settings: Settings,
    pub version: u32,
}

#[derive(Serialize)]
pub struct SettingsExportResponse {
    pub content: String,
    pub filename: String,
}

#[tauri::command]
pub async fn settings_get(_app: AppHandle) -> Result<SettingsResponse, AppError> {
    let settings = get_settings();
    let guard = settings.read().unwrap();
    Ok(SettingsResponse {
        settings: guard.clone(),
        version: guard.version,
    })
}

#[tauri::command]
pub async fn settings_patch(
    app: AppHandle,
    request: SettingsPatchRequest,
) -> Result<SettingsResponse, AppError> {
    let settings = get_settings();
    let settings_events = request.settings.clone().unwrap_or_default();

    {
        let mut guard = settings.write().unwrap();

        if let Some(patches) = request.settings {
            guard.patch(patches)?;
        }
        if let Some(patches) = request.pomo {
            for (key, value) in patches {
                let path = format!("pomo.{}", key);
                guard.set(&path, value)?;
            }
        }
        if let Some(patches) = request.water {
            for (key, value) in patches {
                let path = format!("water.{}", key);
                guard.set(&path, value)?;
            }
        }
    }

    for (key, value) in settings_events {
        emit_event(AppEvent::SettingsChanged { key, value });
    }

    let guard = settings.read().unwrap();
    Ok(SettingsResponse {
        settings: guard.clone(),
        version: guard.version,
    })
}

#[tauri::command]
pub async fn settings_reset(app: AppHandle) -> Result<SettingsResponse, AppError> {
    let settings = get_settings();

    {
        let mut guard = settings.write().unwrap();
        guard.reset();
    }

    let guard = settings.read().unwrap();
    Ok(SettingsResponse {
        settings: guard.clone(),
        version: guard.version,
    })
}

#[tauri::command]
pub async fn settings_export(app: AppHandle) -> Result<SettingsExportResponse, AppError> {
    let settings = get_settings();
    let guard = settings.read().unwrap();
    let content = guard.export()?;

    Ok(SettingsExportResponse {
        content,
        filename: "startup-settings.toml".to_string(),
    })
}

#[tauri::command]
pub async fn settings_import(app: AppHandle, content: String) -> Result<SettingsResponse, AppError> {
    let settings = get_settings();

    {
        let mut guard = settings.write().unwrap();
        guard.import(&content)?;
    }

    let guard = settings.read().unwrap();
    Ok(SettingsResponse {
        settings: guard.clone(),
        version: guard.version,
    })
}

#[tauri::command]
pub async fn settings_check_update(app: AppHandle) -> Result<Value, AppError> {
    // TODO: Implement update check
    Ok(serde_json::json!({
        "status": "latest",
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

#[tauri::command]
pub async fn settings_apply_update(app: AppHandle) -> Result<Value, AppError> {
    // TODO: Implement update apply
    Ok(serde_json::json!({
        "status": "not_supported",
    }))
}

#[tauri::command]
pub async fn settings_open_data_folder(app: AppHandle) -> Result<(), AppError> {
    let paths = DataPaths::new(&app)?;
    let data_dir = paths.data_dir();
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(data_dir)
            .spawn()?;
    }
    Ok(())
}

#[tauri::command]
pub async fn settings_open_log_folder(app: AppHandle) -> Result<(), AppError> {
    let paths = DataPaths::new(&app)?;
    let log_dir = paths.log_dir();
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(log_dir)
            .spawn()?;
    }
    Ok(())
}

#[tauri::command]
pub async fn settings_restart_app(app: AppHandle) -> Result<(), AppError> {
    app.restart()
}

#[tauri::command]
pub async fn settings_autostart(app: AppHandle, enable: bool) -> Result<bool, AppError> {
    let paths = DataPaths::new(&app)?;
    let settings = get_settings();

    let exe_path = std::env::current_exe()?;

    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let run_key = hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_WRITE)?;

        let app_name = "StartUpNotch";

        if enable {
            run_key.set_value(app_name, &exe_path.to_string_lossy().to_string())?;
        } else {
            let _ = run_key.delete_value(app_name);
        }
    }

    {
        let mut guard = settings.write().unwrap();
        guard.launch_at_startup = enable;
    }

    Ok(enable)
}

#[tauri::command]
pub async fn settings_check_autostart(app: AppHandle) -> Result<bool, AppError> {
    #[cfg(target_os = "windows")]
    {
        use winreg::enums::*;
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let run_key = hkcu.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Run", KEY_READ)?;

        let app_name = "StartUpNotch";
        Ok(run_key.get_value::<String, _>(app_name).is_ok())
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(false)
    }
}

#[tauri::command]
pub async fn shelf_list(app: AppHandle) -> Result<Vec<crate::core::database::ShelfItem>, AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    db.list_shelf()
}

#[tauri::command]
pub async fn todo_list(app: AppHandle) -> Result<Vec<crate::core::database::TodoItem>, AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    db.list_todos()
}

#[tauri::command]
pub async fn todo_add(app: AppHandle, text: String, due_date: Option<String>, due_time: Option<String>) -> Result<crate::core::database::TodoItem, AppError> {
    use uuid::Uuid;
    use std::time::{SystemTime, UNIX_EPOCH};

    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    let item = crate::core::database::TodoItem {
        id: Uuid::new_v4().to_string(),
        text,
        done: false,
        due_date,
        due_time,
        created_at: SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as u64,
        notified: false,
    };
    db.add_todo(&item)?;
    emit_event(AppEvent::TodoAdded {
        item: crate::core::event_bus::TodoItem {
            id: item.id.clone(),
            text: item.text.clone(),
            done: item.done,
            due_date: item.due_date.clone(),
            due_time: item.due_time.clone(),
            created_at: item.created_at,
            notified: item.notified,
        },
    });
    Ok(item)
}

#[tauri::command]
pub async fn todo_toggle(app: AppHandle, id: String, done: bool) -> Result<(), AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    let items = db.list_todos()?;
    for item in items {
        if item.id == id {
            let mut updated = item;
            updated.done = done;
            db.add_todo(&updated)?;
            emit_event(AppEvent::TodoToggled { id, done });
            break;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn todo_remove(app: AppHandle, id: String) -> Result<(), AppError> {
    let paths = DataPaths::new(&app)?;
    let db = Database::new(&paths)?;
    db.remove_todo(&id)?;
    emit_event(AppEvent::TodoRemoved { id });
    Ok(())
}

pub fn register_settings_commands(app: &mut tauri::App) {
    // Commands are registered via #[tauri::command] macro
}