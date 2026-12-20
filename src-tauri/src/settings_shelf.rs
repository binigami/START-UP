use serde::{Deserialize, Deserializer};
use serde_json::Value;
pub fn shelf_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
pub fn shelf_watch_downloads<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
pub fn shelf_downloads_path<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .filter(|s| {
            s.len() <= 1024
                && !s.contains('\0')
                && (s.is_empty() || std::path::Path::new(s).is_absolute())
        })
        .unwrap_or_default()
        .into())
}
pub fn shelf_auto_open_on_output<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
pub fn shelf_auto_close_ms<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_u64()
        .filter(|n| (1500..=6000).contains(n))
        .unwrap_or(2500) as u16)
}
pub fn shelf_max_items<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_u64().filter(|n| (20..=250).contains(n)).unwrap_or(100) as u16)
}
pub fn shelf_show_thumbnails<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
