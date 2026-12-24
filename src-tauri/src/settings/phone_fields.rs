use serde::{Deserialize, Deserializer};
use serde_json::Value;

pub fn phone_bridge_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}

pub fn phone_clipboard_hotkeys_enabled<'de,D:Deserializer<'de>>(d:D)->Result<bool,D::Error>{
    phone_bridge_enabled(d)
}

pub fn phone_auto_clipboard<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}

pub fn phone_notifications_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}

pub fn pc_notifications_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}

pub fn phone_call_autopause<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}

pub fn phone_auto_open_links<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}

pub fn phone_save_to_folder_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}

pub fn phone_save_folder_path<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    let Some(raw) = v.as_str() else {
        return Ok(String::new());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 || trimmed.chars().any(char::is_control) {
        return Ok(String::new());
    }
    Ok(trimmed.to_string())
}

/// Validates that `raw` points to an existing local, non-reparse directory suitable for
/// saving received phone files.
pub fn validate_phone_save_folder(raw: &str) -> Result<std::path::PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("No dedicated phone save folder is configured.".into());
    }
    if trimmed.len() > 1024 || trimmed.chars().any(char::is_control) {
        return Err("Dedicated phone save folder path is invalid.".into());
    }
    let path = std::path::PathBuf::from(trimmed);
    crate::conversion::pickers::local_path(&path)?;
    let meta = std::fs::symlink_metadata(&path)
        .map_err(|_| "Dedicated phone save folder does not exist or is unavailable.".to_string())?;
    if !meta.is_dir() || crate::platform::storage::linked(&meta) {
        return Err("Dedicated phone save folder must be an existing local non-symlink folder.".into());
    }
    Ok(path)
}
