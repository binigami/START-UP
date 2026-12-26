//! Leniently-deserialized Windows 11 Taskbar & Living-Glass Start Drawer settings,
//! opacity clamping, `#RRGGBB` tint validation, and pinned-app bounds.
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

pub const DEFAULT_TASKBAR_INTEGRATION: &str = "native_styled";

pub fn normalize_taskbar_integration(_raw: &str) -> String {
    DEFAULT_TASKBAR_INTEGRATION.into()
}

pub fn taskbar_integration<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let _ = Value::deserialize(d)?;
    Ok(normalize_taskbar_integration(""))
}

pub const DEFAULT_TASKBAR_MODE: &str = "floating";
pub const DEFAULT_TASKBAR_SHAPE: &str = "island";
pub const DEFAULT_TASKBAR_STYLE: &str = "acrylic";
pub const DEFAULT_TASKBAR_OPACITY: f32 = 0.55;
pub const DEFAULT_TASKBAR_TINT_HEX: &str = "#0d1016";
pub const DEFAULT_TASKBAR_MAXIMIZED_STYLE: &str = "opaque";
pub const DEFAULT_TASKBAR_ICON_STYLE: &str = "original";
pub const DEFAULT_TASKBAR_NOTIFICATION_ACTION: &str = "windows";
pub const MAX_START_DRAWER_PINNED: usize = 24;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinnedApp {
    pub name: String,
    pub target: String,
}

pub fn clamp_taskbar_opacity(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        DEFAULT_TASKBAR_OPACITY
    }
}

pub fn normalize_taskbar_mode(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "floating" | "island" => "floating".into(),
        "docked" => "docked".into(),
        _ => DEFAULT_TASKBAR_MODE.into(),
    }
}

pub fn normalize_taskbar_icon_style(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "original" => "original".into(),
        "monochrome" => "monochrome".into(),
        _ => DEFAULT_TASKBAR_ICON_STYLE.into(),
    }
}

pub fn normalize_taskbar_notification_action(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "windows" => "windows".into(),
        "notch" => "notch".into(),
        _ => DEFAULT_TASKBAR_NOTIFICATION_ACTION.into(),
    }
}

pub fn normalize_taskbar_shape(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "island" => "island".into(),
        "compact" => "compact".into(),
        "docked" => "docked".into(),
        _ => DEFAULT_TASKBAR_SHAPE.into(),
    }
}

pub fn normalize_taskbar_style(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "clear" => "clear".into(),
        "translucent" => "translucent".into(),
        "blur" => "blur".into(),
        "acrylic" => "acrylic".into(),
        "opaque" => "opaque".into(),
        "normal" => "normal".into(),
        _ => DEFAULT_TASKBAR_STYLE.into(),
    }
}

pub fn normalize_maximized_style(raw: &str) -> String {
    if raw == "auto_hide" {
        return raw.into();
    }
    match raw.trim().to_ascii_lowercase().as_str() {
        "acrylic" => "acrylic".into(),
        "opaque" => "opaque".into(),
        "blur" => "blur".into(),
        _ => DEFAULT_TASKBAR_MAXIMIZED_STYLE.into(),
    }
}

/// Validates and normalizes a `#RRGGBB` hex tint string, falling back to `#0d1016`.
pub fn normalize_hex_tint(raw: &str) -> String {
    let trimmed = raw.trim();
    if is_valid_hex_tint(trimmed) {
        return trimmed.to_ascii_lowercase();
    }
    DEFAULT_TASKBAR_TINT_HEX.into()
}

pub fn is_valid_hex_tint(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Strictly validates a Start Drawer app target path (local `.lnk` or `.exe`, no traversal/UNC/shell metachars).
pub fn is_safe_app_target(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() || t.len() > 512 {
        return false;
    }
    if t.chars().any(|c| c.is_control()) {
        return false;
    }
    // Syntax only. IPC additionally requires an exact system catalog match.
    if let Some(id) = t.strip_prefix(r"shell:AppsFolder\") {
        return !id.is_empty()
            && !id.contains("..")
            && id
                .chars()
                .all(|c| c.is_alphanumeric() || "._-!{} ".contains(c));
    }
    // Block shell metacharacters, URL schemes, UNC paths, and path traversal.
    for forbidden in [
        "..", "//", r"\\", "|", "&", ";", "`", "$", "<", ">", "\"", "\n", "\r",
    ] {
        if t.contains(forbidden) {
            return false;
        }
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("file:")
        || lower.starts_with("cmd")
        || lower.starts_with("powershell")
    {
        return false;
    }
    // Must begin with a Windows drive letter like `C:\` or `D:/`.
    let bytes = t.as_bytes();
    if bytes.len() < 7
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || (bytes[2] != b'\\' && bytes[2] != b'/')
    {
        return false;
    }
    lower.ends_with(".lnk") || lower.ends_with(".exe")
}

pub fn sanitize_pinned_apps(items: Vec<PinnedApp>) -> Vec<PinnedApp> {
    let mut out = Vec::with_capacity(items.len().min(MAX_START_DRAWER_PINNED));
    let mut seen = std::collections::HashSet::new();
    for item in items {
        if out.len() >= MAX_START_DRAWER_PINNED {
            break;
        }
        let name: String = item
            .name
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(64)
            .collect();
        let target = item.target.trim().to_string();
        if name.is_empty() || !is_safe_app_target(&target) {
            continue;
        }
        let key = target.to_ascii_lowercase();
        if seen.insert(key) {
            out.push(PinnedApp { name, target });
        }
    }
    out
}

pub fn bool_default_false<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)?.as_bool().unwrap_or(false))
}

pub fn bool_default_true<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)?.as_bool().unwrap_or(true))
}

pub fn taskbar_mode<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .map(normalize_taskbar_mode)
        .unwrap_or_else(|| DEFAULT_TASKBAR_MODE.into()))
}

pub fn taskbar_icon_style<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .map(normalize_taskbar_icon_style)
        .unwrap_or_else(|| DEFAULT_TASKBAR_ICON_STYLE.into()))
}

pub fn taskbar_notification_action<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .map(normalize_taskbar_notification_action)
        .unwrap_or_else(|| DEFAULT_TASKBAR_NOTIFICATION_ACTION.into()))
}

pub fn taskbar_shape<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .map(normalize_taskbar_shape)
        .unwrap_or_else(|| DEFAULT_TASKBAR_SHAPE.into()))
}

pub fn taskbar_style<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .map(normalize_taskbar_style)
        .unwrap_or_else(|| DEFAULT_TASKBAR_STYLE.into()))
}

pub fn taskbar_maximized_style<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .map(normalize_maximized_style)
        .unwrap_or_else(|| DEFAULT_TASKBAR_MAXIMIZED_STYLE.into()))
}

pub fn taskbar_opacity<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let v = Value::deserialize(d)?;
    let raw = v
        .as_f64()
        .map(|f| f as f32)
        .unwrap_or(DEFAULT_TASKBAR_OPACITY);
    Ok(clamp_taskbar_opacity(raw))
}

pub fn taskbar_tint_hex<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .map(normalize_hex_tint)
        .unwrap_or_else(|| DEFAULT_TASKBAR_TINT_HEX.into()))
}

pub fn start_drawer_pinned<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<PinnedApp>, D::Error> {
    let v = Value::deserialize(d)?;
    let Ok(parsed) = serde_json::from_value::<Vec<PinnedApp>>(v) else {
        return Ok(Vec::new());
    };
    Ok(sanitize_pinned_apps(parsed))
}

#[cfg(test)]
mod native_integration_tests {
    use super::*;
    #[test]
    fn legacy_and_malformed_integration_are_native_only() {
        for raw in [
            "native_styled",
            "island_experimental",
            "floating",
            "broken",
            "",
        ] {
            assert_eq!(normalize_taskbar_integration(raw), "native_styled");
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    SplitWidgets,
    Island,
    Docked,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Living {
    pub enabled: bool,
    pub replace: bool,
    pub layout: Layout,
    pub switcher: bool,
    pub quiet: bool,
    pub manual: bool,
    pub seconds: bool,
    pub density: String,
    pub margin: i32,
    pub rim: bool,
    pub telemetry: bool,
    pub cpu: bool,
    pub ram: bool,
    pub media: bool,
    pub hour24: bool,
    pub date: bool,
    pub bounce: bool,
    pub tray: bool,
    pub start: bool,
    pub solo: bool,
    pub timer: bool,
    pub clipboard: bool,
    pub thumbnails: bool,
}

impl Default for Living {
    fn default() -> Self {
        Self {
            enabled: false,
            replace: false,
            layout: Layout::default(),
            switcher: false,
            quiet: false,
            manual: false,
            seconds: false,
            density: "standard".into(),
            margin: 9,
            rim: true,
            telemetry: true,
            cpu: true,
            ram: true,
            media: true,
            hour24: false,
            date: true,
            bounce: true,
            tray: true,
            start: true,
            solo: false,
            timer: true,
            clipboard: true,
            thumbnails: true,
        }
    }
}
impl Living {
    pub fn height(&self) -> f64 {
        match self.density.as_str() {
            "compact" => 44.,
            "comfortable" => 60.,
            _ => 52.,
        }
    }
    pub fn lift(&self) -> f64 {
        if self.layout == Layout::Docked {
            0.
        } else {
            self.margin as f64
        }
    }
    pub fn normalize(&mut self) {
        if !matches!(
            self.density.as_str(),
            "compact" | "standard" | "comfortable"
        ) {
            self.density = "standard".into()
        }
        self.margin = self.margin.clamp(4, 20);
        if !self.enabled {
            self.replace = false
        }
    }
}
