//! Leniently-deserialized Desktop Widgets settings, bounds clamping,
//! 16 KiB scratchpad cap, and pinned snippets validation.
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const MIN_WIDGET_OPACITY: f32 = 0.5;
pub const MAX_WIDGET_OPACITY: f32 = 1.0;
pub const DEFAULT_WIDGET_OPACITY: f32 = 0.92;
pub const DEFAULT_WIDGET_SNAP_GRID: u16 = 12;
pub const MIN_WIDGET_SNAP_GRID: u16 = 4;
pub const MAX_WIDGET_SNAP_GRID: u16 = 48;
pub const MAX_SCRATCHPAD_BYTES: usize = 16 * 1024;
pub const MAX_PINNED_SNIPPETS: usize = 24;
pub const MAX_SNIPPET_LABEL_CHARS: usize = 64;
pub const MAX_SNIPPET_VALUE_CHARS: usize = 1024;
pub const MIN_WIDGET_W: i32 = 180;
pub const MAX_WIDGET_W: i32 = 640;
pub const MIN_WIDGET_H: i32 = 100;
pub const MAX_WIDGET_H: i32 = 560;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetPlacement {
    pub id: String,
    pub kind: String,
    pub enabled: bool,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedSnippet {
    pub id: String,
    pub label: String,
    pub value: String,
}

pub fn default_widget_items() -> Vec<WidgetPlacement> {
    vec![
        WidgetPlacement {
            id: "clock".into(),
            kind: "clock".into(),
            enabled: true,
            x: 36,
            y: 48,
            w: 288,
            h: 156,
        },
        WidgetPlacement {
            id: "system".into(),
            kind: "system".into(),
            enabled: true,
            x: 36,
            y: 216,
            w: 288,
            h: 156,
        },
        WidgetPlacement {
            id: "media".into(),
            kind: "media".into(),
            enabled: true,
            x: 36,
            y: 384,
            w: 288,
            h: 144,
        },
        WidgetPlacement {
            id: "scratchpad".into(),
            kind: "scratchpad".into(),
            enabled: true,
            x: 336,
            y: 48,
            w: 312,
            h: 240,
        },
        WidgetPlacement {
            id: "focus".into(),
            kind: "focus".into(),
            enabled: true,
            x: 336,
            y: 300,
            w: 312,
            h: 168,
        },
    ]
}

pub fn default_pinned_snippets() -> Vec<PinnedSnippet> {
    vec![]
}

pub fn clamp_widget_opacity(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(MIN_WIDGET_OPACITY, MAX_WIDGET_OPACITY)
    } else {
        DEFAULT_WIDGET_OPACITY
    }
}

pub fn clamp_snap_grid(v: u16) -> u16 {
    v.clamp(MIN_WIDGET_SNAP_GRID, MAX_WIDGET_SNAP_GRID)
}

/// Clamps a widget's `(x, y, w, h)` to stay within `[0..max_w, 0..max_h]`.
pub fn clamp_placement(mut item: WidgetPlacement, max_w: i32, max_h: i32) -> WidgetPlacement {
    let bound_w = max_w.max(MIN_WIDGET_W);
    let bound_h = max_h.max(MIN_WIDGET_H);
    item.w = item.w.clamp(MIN_WIDGET_W, MAX_WIDGET_W.min(bound_w));
    item.h = item.h.clamp(MIN_WIDGET_H, MAX_WIDGET_H.min(bound_h));
    item.x = item.x.clamp(0, (bound_w - item.w).max(0));
    item.y = item.y.clamp(0, (bound_h - item.h).max(0));
    item
}

pub fn validate_note(text: &str) -> Result<(), String> {
    if text.len() > MAX_SCRATCHPAD_BYTES {
        Err("Over 16 KiB limit — not saved".into())
    } else {
        Ok(())
    }
}
/// Truncates UTF-8 text cleanly at a character boundary so its byte length is `<= MAX_SCRATCHPAD_BYTES`.
pub fn clamp_scratchpad_text(raw: &str) -> String {
    if raw.len() <= MAX_SCRATCHPAD_BYTES {
        return raw.to_string();
    }
    let mut end = MAX_SCRATCHPAD_BYTES;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    raw[..end].to_string()
}

fn sanitize_snippet_id(raw: &str, idx: usize) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(36)
        .collect();
    if cleaned.is_empty() {
        format!("snip-{}", idx + 1)
    } else {
        cleaned
    }
}

pub fn sanitize_pinned_snippets(items: Vec<PinnedSnippet>) -> Vec<PinnedSnippet> {
    let mut out = Vec::with_capacity(items.len().min(MAX_PINNED_SNIPPETS));
    let mut seen = std::collections::HashSet::new();
    for (idx, item) in items.into_iter().enumerate() {
        if out.len() >= MAX_PINNED_SNIPPETS {
            break;
        }
        let label: String = item
            .label
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_SNIPPET_LABEL_CHARS)
            .collect();
        let value: String = item
            .value
            .chars()
            .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
            .take(MAX_SNIPPET_VALUE_CHARS)
            .collect();
        if label.is_empty() || value.trim().is_empty() {
            continue;
        }
        let mut id = sanitize_snippet_id(&item.id, idx);
        if !seen.insert(id.clone()) {
            id = format!("snip-{}-{}", idx + 1, out.len() + 1);
            seen.insert(id.clone());
        }
        out.push(PinnedSnippet { id, label, value });
    }
    out
}

/// Ensures all 5 built-in widgets are present, unique, and clamped to reasonable canvas bounds.
pub fn normalize_widget_items(items: Vec<WidgetPlacement>) -> Vec<WidgetPlacement> {
    let defaults = default_widget_items();
    let mut out = Vec::with_capacity(defaults.len());
    for def in defaults {
        if let Some(found) = items
            .iter()
            .find(|it| it.id == def.id || it.kind == def.kind)
        {
            let merged = WidgetPlacement {
                id: def.id.clone(),
                kind: def.kind.clone(),
                enabled: found.enabled,
                x: found.x,
                y: found.y,
                w: found.w,
                h: found.h,
            };
            out.push(clamp_placement(merged, 7680, 4320));
        } else {
            out.push(def);
        }
    }
    out
}

pub fn bool_default_false<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)?.as_bool().unwrap_or(false))
}

pub fn widgets_snap_grid<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let v = Value::deserialize(d)?;
    let raw = v
        .as_u64()
        .or_else(|| v.as_i64().map(|i| i.max(0) as u64))
        .unwrap_or(u64::from(DEFAULT_WIDGET_SNAP_GRID));
    Ok(clamp_snap_grid(raw.min(u64::from(u16::MAX)) as u16))
}

pub fn widgets_opacity<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let v = Value::deserialize(d)?;
    let raw = v
        .as_f64()
        .map(|f| f as f32)
        .unwrap_or(DEFAULT_WIDGET_OPACITY);
    Ok(clamp_widget_opacity(raw))
}

pub fn widgets_monitor<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    let s = v.as_str().unwrap_or("primary").trim();
    if s.is_empty() || s.len() > 256 || s.chars().any(char::is_control) {
        Ok("primary".into())
    } else {
        Ok(s.to_owned())
    }
}

pub fn widgets_items<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<WidgetPlacement>, D::Error> {
    let v = Value::deserialize(d)?;
    let Ok(parsed) = serde_json::from_value::<Vec<WidgetPlacement>>(v) else {
        return Ok(default_widget_items());
    };
    Ok(normalize_widget_items(parsed))
}

pub fn scratchpad_text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    let raw = v.as_str().unwrap_or("");
    Ok(clamp_scratchpad_text(raw))
}

pub fn pinned_snippets<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<PinnedSnippet>, D::Error> {
    let v = Value::deserialize(d)?;
    let Ok(parsed) = serde_json::from_value::<Vec<PinnedSnippet>>(v) else {
        return Ok(default_pinned_snippets());
    };
    Ok(sanitize_pinned_snippets(parsed))
}
