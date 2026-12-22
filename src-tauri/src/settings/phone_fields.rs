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
