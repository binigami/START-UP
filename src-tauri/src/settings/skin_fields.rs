//! Per-surface mix-and-match skin slot assignments with lenient deserialization.
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const DEFAULT_SKIN_ID: &str = "default";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkinSlots {
    pub notch: String,
    pub dock: String,
    pub settings: String,
    pub wallpaper: String,
    pub widgets: String,
    pub taskbar: String,
}

impl Default for SkinSlots {
    fn default() -> Self {
        Self {
            notch: DEFAULT_SKIN_ID.into(),
            dock: DEFAULT_SKIN_ID.into(),
            settings: DEFAULT_SKIN_ID.into(),
            wallpaper: DEFAULT_SKIN_ID.into(),
            widgets: DEFAULT_SKIN_ID.into(),
            taskbar: DEFAULT_SKIN_ID.into(),
        }
    }
}

impl SkinSlots {
    pub fn get(&self, surface: &str) -> Option<&str> {
        match surface {
            "notch" => Some(&self.notch),
            "dock" => Some(&self.dock),
            "settings" => Some(&self.settings),
            "wallpaper" => Some(&self.wallpaper),
            "widgets" => Some(&self.widgets),
            "taskbar" => Some(&self.taskbar),
            _ => None,
        }
    }

    pub fn set(&mut self, surface: &str, skin_id: String) -> bool {
        let id = sanitize_slot_id(&skin_id);
        match surface {
            "notch" => self.notch = id,
            "dock" => self.dock = id,
            "settings" => self.settings = id,
            "wallpaper" => self.wallpaper = id,
            "widgets" => self.widgets = id,
            "taskbar" => self.taskbar = id,
            _ => return false,
        }
        true
    }

    pub fn clear_deleted(&mut self, deleted_id: &str) {
        for slot in [
            &mut self.notch,
            &mut self.dock,
            &mut self.settings,
            &mut self.wallpaper,
            &mut self.widgets,
            &mut self.taskbar,
        ] {
            if slot == deleted_id {
                *slot = DEFAULT_SKIN_ID.into();
            }
        }
    }
}

pub fn sanitize_slot_id(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 48 {
        return DEFAULT_SKIN_ID.into();
    }
    let valid = trimmed
        .bytes()
        .enumerate()
        .all(|(i, b)| {
            if i == 0 {
                b.is_ascii_lowercase() || b.is_ascii_digit()
            } else {
                b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_'
            }
        });
    if valid {
        trimmed.to_string()
    } else {
        DEFAULT_SKIN_ID.into()
    }
}

fn read_slot(obj: &serde_json::Map<String, Value>, key: &str) -> String {
    obj.get(key)
        .and_then(|v| v.as_str())
        .map(sanitize_slot_id)
        .unwrap_or_else(|| DEFAULT_SKIN_ID.into())
}

pub fn skin_slots<'de, D: Deserializer<'de>>(d: D) -> Result<SkinSlots, D::Error> {
    let v = Value::deserialize(d)?;
    let Some(obj) = v.as_object() else {
        return Ok(SkinSlots::default());
    };
    Ok(SkinSlots {
        notch: read_slot(obj, "notch"),
        dock: read_slot(obj, "dock"),
        settings: read_slot(obj, "settings"),
        wallpaper: read_slot(obj, "wallpaper"),
        widgets: read_slot(obj, "widgets"),
        taskbar: read_slot(obj, "taskbar"),
    })
}
