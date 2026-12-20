use serde::{Deserialize, Deserializer};
use serde_json::Value;
pub fn yes<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(true))
}
pub fn progress_style<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .filter(|s| matches!(*s, "wave" | "solid" | "segmented" | "glow" | "bars"))
        .unwrap_or("wave")
        .into())
}
pub fn dock_ring_thickness<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_u64().filter(|n| (2..=10).contains(n)).unwrap_or(4) as u8)
}
pub fn dock_center_mode<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .filter(|s| matches!(*s, "art_and_time" | "art_only" | "time_and_title"))
        .unwrap_or("art_and_time")
        .into())
}
pub fn timestamp_format<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .filter(|s| matches!(*s, "elapsed_total" | "elapsed_remaining"))
        .unwrap_or("elapsed_total")
        .into())
}
pub fn excluded_apps<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.len() <= 256)
        .take(32)
        .map(String::from)
        .collect())
}
pub fn volume_step<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_u64().filter(|n| (2..=15).contains(n)).unwrap_or(5) as u8)
}
pub fn hotkey<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .filter(|s| {
            let mut parts = s.split('+');
            let key = parts.next_back().unwrap_or_default();
            s.len() <= 40
                && s.contains('+')
                && key.len() == 1
                && key.as_bytes()[0].is_ascii_alphanumeric()
                && parts.all(|p| {
                    matches!(
                        p.to_ascii_lowercase().as_str(),
                        "ctrl" | "alt" | "win" | "shift"
                    )
                })
        })
        .unwrap_or("Alt+M")
        .into())
}
pub fn media_surface_finish<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .filter(|s| matches!(*s, "adaptive" | "liquid" | "frosted"))
        .unwrap_or("adaptive")
        .into())
}
#[test]
fn damaged_fields() {
    use super::Settings;
    let default = serde_json::to_value(Settings::default()).unwrap();
    for k in default
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| k.starts_with("media_"))
    {
        let s: Settings =
            serde_json::from_value(serde_json::json!({(k):{},"bar_enabled":false})).unwrap();
        assert!(!s.bar_enabled);
        assert_eq!(serde_json::to_value(s).unwrap()[k], default[k]);
    }
    let old: Settings = serde_json::from_str("{}").unwrap();
    assert!(old.media_enabled);
}
