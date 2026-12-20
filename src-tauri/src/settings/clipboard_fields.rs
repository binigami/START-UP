use serde::{Deserialize, Deserializer};
use serde_json::Value;
pub fn clipboard_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}
pub fn clipboard_capture_images<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
pub fn clipboard_capture_files<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
pub fn clipboard_max_items<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_u64().filter(|n| (20..=250).contains(n)).unwrap_or(100) as u16)
}
pub fn clipboard_filter_sensitive<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
pub fn clipboard_deduplicate<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
