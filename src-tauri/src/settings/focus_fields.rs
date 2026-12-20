use serde::{Deserialize, Deserializer};
use serde_json::Value;

pub fn focus_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}

pub fn focus_chime_enabled<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
