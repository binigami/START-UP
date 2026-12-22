//! Declarative `.startskin` manifest schema and strict CSS token / path sanitizer.
use serde::{Deserialize, Serialize};

pub const SUPPORTED_SCHEMA: u32 = 1;
pub const ALLOWED_SURFACES: &[&str] = &[
    "notch",
    "dock",
    "settings",
    "wallpaper",
    "widgets",
    "taskbar",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinTokens {
    pub accent: String,
    pub accent_soft: String,
    pub surface_bg: String,
    pub surface_border: String,
    pub glow: String,
    #[serde(default = "default_radius_scale")]
    pub radius_scale: f64,
}

fn default_radius_scale() -> f64 {
    1.0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NotchSkinConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mascot_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mascot_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin_mascot: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DockSkinConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rim_accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin_emblem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SettingsSkinConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_tint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop_style: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WallpaperSkinConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_asset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin_preset: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct WidgetsSkinConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_scale: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TaskbarSkinConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tint_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rim_accent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawer_bg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawer_border: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommended_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinManifest {
    pub schema: u32,
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub category: String,
    pub description: String,
    pub surfaces: Vec<String>,
    pub tokens: SkinTokens,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notch: Option<NotchSkinConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dock: Option<DockSkinConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<SettingsSkinConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wallpaper: Option<WallpaperSkinConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub widgets: Option<WidgetsSkinConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taskbar: Option<TaskbarSkinConfig>,
}

pub fn validate_skin_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 48 {
        return Err("Skin id must be 1 to 48 characters.".into());
    }
    let valid = id.bytes().enumerate().all(|(i, b)| {
        if i == 0 {
            b.is_ascii_lowercase() || b.is_ascii_digit()
        } else {
            b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_'
        }
    });
    if !valid {
        return Err(format!(
            "Skin id '{id}' must use lowercase letters, digits, hyphens, or underscores."
        ));
    }
    if matches!(id, "con" | "prn" | "aux" | "nul") {
        return Err(format!("Skin id '{id}' is reserved."));
    }
    Ok(())
}

/// Strictly validates a CSS color token.
/// Allows ONLY `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `rgb(r, g, b)`, or `rgba(r, g, b, a)`.
/// Rejects any `url(...)`, `expression(...)`, `;`, `{`, `}`, `@import`, quotes, or newlines.
pub fn validate_color_token(field: &str, raw: &str) -> Result<String, String> {
    let val = raw.trim();
    if val.is_empty() || val.len() > 64 {
        return Err(format!("Token '{field}' has an invalid length."));
    }
    let lower = val.to_ascii_lowercase();
    for forbidden in [
        ";", "{", "}", "@", "url(", "expression(", "javascript:", "data:", "var(", "<", ">",
        "\"", "'", "\\", "\n", "\r",
    ] {
        if lower.contains(forbidden) {
            return Err(format!(
                "Token '{field}' contains forbidden CSS syntax ({forbidden})."
            ));
        }
    }

    if let Some(hex) = val.strip_prefix('#') {
        if matches!(hex.len(), 3 | 4 | 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(val.to_string());
        }
        return Err(format!(
            "Token '{field}' must be a valid hex color (#RGB, #RRGGBB, or #RRGGBBAA)."
        ));
    }

    if let Some(inner) = val
        .strip_prefix("rgba(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() != 4 {
            return Err(format!("Token '{field}' rgba() requires 4 numeric values."));
        }
        for c in &parts[..3] {
            let n: u16 = c
                .parse()
                .map_err(|_| format!("Token '{field}' has non-numeric RGB channel '{c}'."))?;
            if n > 255 {
                return Err(format!("Token '{field}' RGB channel {n} out of 0..=255."));
            }
        }
        let a: f64 = parts[3]
            .parse()
            .map_err(|_| format!("Token '{field}' has invalid alpha '{}'.", parts[3]))?;
        if !a.is_finite() || !(0.0..=1.0).contains(&a) {
            return Err(format!("Token '{field}' alpha must be between 0.0 and 1.0."));
        }
        return Ok(format!(
            "rgba({}, {}, {}, {})",
            parts[0], parts[1], parts[2], parts[3]
        ));
    }

    if let Some(inner) = val
        .strip_prefix("rgb(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() != 3 {
            return Err(format!("Token '{field}' rgb() requires 3 numeric values."));
        }
        for c in &parts {
            let n: u16 = c
                .parse()
                .map_err(|_| format!("Token '{field}' has non-numeric RGB channel '{c}'."))?;
            if n > 255 {
                return Err(format!("Token '{field}' RGB channel {n} out of 0..=255."));
            }
        }
        return Ok(format!("rgb({}, {}, {})", parts[0], parts[1], parts[2]));
    }

    Err(format!(
        "Token '{field}' must be a hex color or numeric rgb()/rgba()."
    ))
}

pub fn validate_radius_scale(v: f64) -> Result<f64, String> {
    if !v.is_finite() {
        return Err("Token 'radius_scale' must be a finite number.".into());
    }
    Ok(v.clamp(0.5, 2.0))
}

pub fn validate_asset_path(field: &str, raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 128 {
        return Err(format!("Asset path '{field}' is empty or too long."));
    }
    if trimmed.contains('\\') || trimmed.contains("..") || trimmed.starts_with('/') || trimmed.contains(':') {
        return Err(format!("Asset path '{field}' contains unsafe path characters."));
    }
    let Some(rest) = trimmed.strip_prefix("assets/") else {
        return Err(format!("Asset path '{field}' must live under assets/."));
    };
    if rest.is_empty() || rest.contains('/') || rest.starts_with('.') {
        return Err(format!(
            "Asset path '{field}' must be a single file directly inside assets/."
        ));
    }
    let ext = rest
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(
        ext.as_str(),
        "png" | "webp" | "jpg" | "jpeg" | "gif" | "mp4" | "webm" | "json"
    ) {
        return Err(format!(
            "Asset '{trimmed}' has unsupported extension '.{ext}' (allowed: png, webp, jpg, jpeg, gif, mp4, webm, json)."
        ));
    }
    Ok(trimmed.to_string())
}

fn validate_text(field: &str, value: &str, max_len: usize) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > max_len {
        return Err(format!(
            "Manifest field '{field}' must be 1 to {max_len} characters."
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(format!("Manifest field '{field}' contains control characters."));
    }
    Ok(trimmed.to_string())
}

fn validate_short_ident(field: &str, value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.len() > 40
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(format!("Manifest field '{field}' must be a safe identifier."));
    }
    Ok(trimmed.to_string())
}

pub fn parse_and_validate(bytes: &[u8], allow_builtin_fields: bool) -> Result<SkinManifest, String> {
    let mut m: SkinManifest =
        serde_json::from_slice(bytes).map_err(|e| format!("Invalid manifest.json: {e}"))?;
    if m.schema != SUPPORTED_SCHEMA {
        return Err(format!(
            "Unsupported .startskin schema version {} (expected {SUPPORTED_SCHEMA}).",
            m.schema
        ));
    }
    validate_skin_id(&m.id)?;
    m.name = validate_text("name", &m.name, 64)?;
    m.author = validate_text("author", &m.author, 64)?;
    m.version = validate_text("version", &m.version, 24)?;
    m.category = validate_text("category", &m.category, 32)?;
    m.description = validate_text("description", &m.description, 240)?;

    if m.surfaces.is_empty() || m.surfaces.len() > ALLOWED_SURFACES.len() {
        return Err("Manifest must declare at least one supported surface.".into());
    }
    let mut normalized_surfaces = Vec::with_capacity(m.surfaces.len());
    for s in &m.surfaces {
        let lower = s.trim().to_ascii_lowercase();
        if !ALLOWED_SURFACES.contains(&lower.as_str()) {
            return Err(format!("Unknown skin surface '{s}'."));
        }
        if !normalized_surfaces.contains(&lower) {
            normalized_surfaces.push(lower);
        }
    }
    m.surfaces = normalized_surfaces;

    m.tokens.accent = validate_color_token("tokens.accent", &m.tokens.accent)?;
    m.tokens.accent_soft = validate_color_token("tokens.accent_soft", &m.tokens.accent_soft)?;
    m.tokens.surface_bg = validate_color_token("tokens.surface_bg", &m.tokens.surface_bg)?;
    m.tokens.surface_border =
        validate_color_token("tokens.surface_border", &m.tokens.surface_border)?;
    m.tokens.glow = validate_color_token("tokens.glow", &m.tokens.glow)?;
    m.tokens.radius_scale = validate_radius_scale(m.tokens.radius_scale)?;

    if let Some(notch) = &mut m.notch {
        if let Some(asset) = &notch.mascot_asset {
            notch.mascot_asset = Some(validate_asset_path("notch.mascot_asset", asset)?);
        }
        if let Some(kind) = &notch.mascot_kind {
            let k = kind.trim().to_ascii_lowercase();
            if !matches!(k.as_str(), "lottie" | "image") {
                return Err("notch.mascot_kind must be 'lottie' or 'image'.".into());
            }
            notch.mascot_kind = Some(k);
        }
        if let Some(asset) = &notch.backdrop_asset {
            notch.backdrop_asset = Some(validate_asset_path("notch.backdrop_asset", asset)?);
        }
        if let Some(label) = &notch.label {
            notch.label = Some(validate_text("notch.label", label, 40)?);
        }
        if !allow_builtin_fields {
            notch.builtin_mascot = None;
        }
    }

    if let Some(dock) = &mut m.dock {
        if let Some(style) = &dock.wheel_style {
            dock.wheel_style = Some(validate_short_ident("dock.wheel_style", style)?);
        }
        if let Some(accent) = &dock.rim_accent {
            dock.rim_accent = Some(validate_color_token("dock.rim_accent", accent)?);
        }
        if let Some(asset) = &dock.center_asset {
            dock.center_asset = Some(validate_asset_path("dock.center_asset", asset)?);
        }
        if let Some(asset) = &dock.backdrop_asset {
            dock.backdrop_asset = Some(validate_asset_path("dock.backdrop_asset", asset)?);
        }
        if !allow_builtin_fields {
            dock.builtin_emblem = None;
        }
    }

    if let Some(settings) = &mut m.settings {
        if let Some(asset) = &settings.backdrop_asset {
            settings.backdrop_asset = Some(validate_asset_path("settings.backdrop_asset", asset)?);
        }
        if let Some(tint) = &settings.card_tint {
            settings.card_tint = Some(validate_color_token("settings.card_tint", tint)?);
        }
        if let Some(style) = &settings.backdrop_style {
            settings.backdrop_style = Some(validate_short_ident("settings.backdrop_style", style)?);
        }
    }

    if let Some(wp) = &mut m.wallpaper {
        if let Some(asset) = &wp.media_asset {
            wp.media_asset = Some(validate_asset_path("wallpaper.media_asset", asset)?);
        }
        if let Some(kind) = &wp.media_kind {
            let k = kind.trim().to_ascii_lowercase();
            if !matches!(k.as_str(), "video" | "image" | "css") {
                return Err("wallpaper.media_kind must be 'video', 'image', or 'css'.".into());
            }
            wp.media_kind = Some(k);
        }
        if let Some(fit) = &wp.fit {
            let f = fit.trim().to_ascii_lowercase();
            if !matches!(f.as_str(), "cover" | "contain" | "fill") {
                return Err("wallpaper.fit must be 'cover', 'contain', or 'fill'.".into());
            }
            wp.fit = Some(f);
        }
        if let Some(label) = &wp.label {
            wp.label = Some(validate_text("wallpaper.label", label, 48)?);
        }
        if !allow_builtin_fields {
            wp.builtin_preset = None;
        }
    }

    if let Some(wg) = &mut m.widgets {
        if let Some(bg) = &wg.card_bg {
            wg.card_bg = Some(validate_color_token("widgets.card_bg", bg)?);
        }
        if let Some(border) = &wg.card_border {
            wg.card_border = Some(validate_color_token("widgets.card_border", border)?);
        }
        if let Some(accent) = &wg.accent {
            wg.accent = Some(validate_color_token("widgets.accent", accent)?);
        }
        if let Some(glow) = &wg.glow {
            wg.glow = Some(validate_color_token("widgets.glow", glow)?);
        }
        if let Some(style) = &wg.clock_style {
            wg.clock_style = Some(validate_short_ident("widgets.clock_style", style)?);
        }
        if let Some(rs) = wg.radius_scale {
            wg.radius_scale = Some(validate_radius_scale(rs)?);
        }
    }

    if let Some(tb) = &mut m.taskbar {
        if let Some(hex) = &tb.tint_hex {
            let checked = validate_color_token("taskbar.tint_hex", hex)?;
            let stripped = checked.strip_prefix('#').unwrap_or("");
            if stripped.len() != 6 || !stripped.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err("Token 'taskbar.tint_hex' must be a #RRGGBB hex color.".into());
            }
            tb.tint_hex = Some(checked.to_ascii_lowercase());
        }
        if let Some(rim) = &tb.rim_accent {
            tb.rim_accent = Some(validate_color_token("taskbar.rim_accent", rim)?);
        }
        if let Some(glow) = &tb.glow {
            tb.glow = Some(validate_color_token("taskbar.glow", glow)?);
        }
        if let Some(bg) = &tb.drawer_bg {
            tb.drawer_bg = Some(validate_color_token("taskbar.drawer_bg", bg)?);
        }
        if let Some(border) = &tb.drawer_border {
            tb.drawer_border = Some(validate_color_token("taskbar.drawer_border", border)?);
        }
        if let Some(style) = &tb.recommended_style {
            let s = style.trim().to_ascii_lowercase();
            if !matches!(s.as_str(), "clear" | "blur" | "acrylic" | "opaque" | "normal") {
                return Err(
                    "taskbar.recommended_style must be 'clear', 'blur', 'acrylic', 'opaque', or 'normal'."
                        .into(),
                );
            }
            tb.recommended_style = Some(s);
        }
        if let Some(op) = tb.opacity {
            if !op.is_finite() {
                return Err("Token 'taskbar.opacity' must be a finite number.".into());
            }
            tb.opacity = Some(op.clamp(0.0, 1.0));
        }
    }

    Ok(m)
}

impl SkinManifest {
    pub fn referenced_assets(&self) -> Vec<&str> {
        let mut out = Vec::new();
        let candidates = [
            self.notch.as_ref().and_then(|n| n.mascot_asset.as_deref()),
            self.notch.as_ref().and_then(|n| n.backdrop_asset.as_deref()),
            self.dock.as_ref().and_then(|d| d.center_asset.as_deref()),
            self.dock.as_ref().and_then(|d| d.backdrop_asset.as_deref()),
            self.settings.as_ref().and_then(|s| s.backdrop_asset.as_deref()),
            self.wallpaper.as_ref().and_then(|w| w.media_asset.as_deref()),
        ];
        for asset in candidates.into_iter().flatten() {
            if !out.contains(&asset) {
                out.push(asset);
            }
        }
        out
    }
}
