//! Lenient deserializers and validators for Step 24 Screen Tools settings.
use serde::{Deserialize, Deserializer};

pub fn opacity<'de, D: Deserializer<'de>>(d: D) -> Result<u8, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    Ok(crate::pin_overlay::opacity(value.as_i64().unwrap_or(100)))
}

pub const MAX_RECENT_COLOR_SWATCHES: usize = 12;

pub fn bool_default_false<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}

/// Validates and normalizes a `#RRGGBB` hex color string to uppercase `#RRGGBB`.
pub fn normalize_hex_color(raw: &str) -> Option<String> {
    let s = raw.trim();
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(format!("#{}", hex.to_ascii_uppercase()))
}

/// Filters invalid hex strings, deduplicates preserving newest-first order, and caps at 12.
pub fn sanitize_recent_swatches(items: Vec<String>) -> Vec<String> {
    let mut out = Vec::with_capacity(items.len().min(MAX_RECENT_COLOR_SWATCHES));
    for item in items {
        if let Some(norm) = normalize_hex_color(&item) {
            if !out.iter().any(|existing| existing == &norm) {
                out.push(norm);
                if out.len() >= MAX_RECENT_COLOR_SWATCHES {
                    break;
                }
            }
        }
    }
    out
}

/// Inserts a validated `#RRGGBB` swatch at the front of the recent list, deduplicated & capped at 12.
pub fn push_recent_swatch(existing: &[String], hex: &str) -> Result<Vec<String>, String> {
    let norm = normalize_hex_color(hex).ok_or_else(|| "Invalid hex color swatch".to_string())?;
    let mut next = Vec::with_capacity(MAX_RECENT_COLOR_SWATCHES);
    next.push(norm.clone());
    for item in existing {
        if let Some(clean) = normalize_hex_color(item) {
            if clean != norm && !next.iter().any(|x| x == &clean) {
                next.push(clean);
                if next.len() >= MAX_RECENT_COLOR_SWATCHES {
                    break;
                }
            }
        }
    }
    Ok(next)
}

pub fn recent_color_swatches<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    let Some(arr) = v.as_array() else {
        return Ok(Vec::new());
    };
    let strings = arr
        .iter()
        .filter_map(|item| item.as_str().map(str::to_owned))
        .collect();
    Ok(sanitize_recent_swatches(strings))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_swatches_deduplicate_cap_and_reject_invalid() {
        assert_eq!(normalize_hex_color(" #a1b2c3 "), Some("#A1B2C3".into()));
        assert_eq!(normalize_hex_color("#fff"), None);
        assert_eq!(normalize_hex_color("123456"), None);
        assert_eq!(normalize_hex_color("#GGGGGG"), None);

        let cleaned = sanitize_recent_swatches(vec![
            "#112233".into(),
            "bad".into(),
            "#112233".into(),
            "#aabbcc".into(),
        ]);
        assert_eq!(cleaned, vec!["#112233", "#AABBCC"]);

        let mut list = Vec::new();
        for i in 0..16u8 {
            list = push_recent_swatch(&list, &format!("#{i:02x}{i:02x}{i:02x}")).unwrap();
        }
        assert_eq!(list.len(), MAX_RECENT_COLOR_SWATCHES);
        assert_eq!(list[0], "#0F0F0F");
        assert_eq!(list[11], "#040404");

        // Re-pushing an existing swatch moves it to the front without duplicates.
        let promoted = push_recent_swatch(&list, "#040404").unwrap();
        assert_eq!(promoted.len(), MAX_RECENT_COLOR_SWATCHES);
        assert_eq!(promoted[0], "#040404");
        assert_eq!(promoted.iter().filter(|x| x.as_str() == "#040404").count(), 1);
        assert!(push_recent_swatch(&list, "not-a-hex").is_err());
    }
}
