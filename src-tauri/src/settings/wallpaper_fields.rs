//! Leniently-deserialized Live Wallpaper settings and local media path validation.
use serde::{Deserialize, Deserializer};
use serde_json::Value;

pub const MAX_WALLPAPER_PATH_LEN: usize = 4096;
pub const MAX_WALLPAPER_DIM: f32 = 0.6;

pub fn wallpaper_media_ext(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "mp4" => Some("mp4"),
        "webm" => Some("webm"),
        "gif" => Some("gif"),
        "webp" => Some("webp"),
        "png" => Some("png"),
        "jpg" => Some("jpg"),
        "jpeg" => Some("jpeg"),
        _ => None,
    }
}

pub fn is_wallpaper_video_ext(ext: &str) -> bool {
    matches!(ext, "mp4" | "webm")
}

/// Validates a local filesystem path for custom wallpaper media.
/// Rejects URLs, UNC/network paths, relative paths, traversal (`..`), control chars,
/// alternate data streams (`:`), and unsupported file extensions.
pub fn valid_wallpaper_path(s: &str) -> bool {
    let b = s.as_bytes();
    if s.len() > MAX_WALLPAPER_PATH_LEN
        || s.chars().any(char::is_control)
        || wallpaper_media_ext(s).is_none()
    {
        return false;
    }
    let drive =
        b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'/' | b'\\');
    let unix = s.starts_with('/') && !s.starts_with("//");
    if !drive && !unix {
        return false;
    }
    let rest = if drive { &s[3..] } else { &s[1..] };
    !rest.is_empty()
        && rest.split(['/', '\\']).all(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && !p.contains([':', '*', '?', '"', '<', '>', '|'])
                && !p.ends_with([' ', '.'])
        })
}

pub fn clamp_wallpaper_dim(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, MAX_WALLPAPER_DIM)
    } else {
        0.0
    }
}

pub fn bool_default_false<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)?.as_bool().unwrap_or(false))
}

pub fn bool_default_true<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(d)?.as_bool().unwrap_or(true))
}

pub fn wallpaper_mode<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    let s = v.as_str().unwrap_or("skin").trim().to_ascii_lowercase();
    Ok(match s.as_str() {
        "custom" => "custom".into(),
        _ => "skin".into(),
    })
}

pub fn wallpaper_custom_path<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(v.as_str()
        .map(str::trim)
        .filter(|s| valid_wallpaper_path(s))
        .map(str::to_owned))
}

pub fn wallpaper_fit<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    let s = v.as_str().unwrap_or("cover").trim().to_ascii_lowercase();
    Ok(match s.as_str() {
        "contain" => "contain".into(),
        "fill" => "fill".into(),
        _ => "cover".into(),
    })
}

pub fn wallpaper_dim<'de, D: Deserializer<'de>>(d: D) -> Result<f32, D::Error> {
    let v = Value::deserialize(d)?;
    let raw = v.as_f64().unwrap_or(0.0) as f32;
    Ok(clamp_wallpaper_dim(raw))
}

pub fn wallpaper_monitor<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let v = Value::deserialize(d)?;
    let s = v.as_str().unwrap_or("primary").trim();
    if s.is_empty() || s.len() > 256 || s.chars().any(char::is_control) {
        Ok("primary".into())
    } else {
        Ok(s.to_owned())
    }
}
