//! Strict on live edits; the disk loader recovers each malformed field independently.
use serde::{de::Error, Deserialize, Deserializer};

macro_rules! one_of {
    ($name:ident, $($value:literal)|+) => {
        pub(super) fn $name<'de,D:Deserializer<'de>>(d:D)->Result<String,D::Error>{
            let value=String::deserialize(d)?;
            if matches!(value.as_str(), $($value)|+) {Ok(value)} else {Err(D::Error::custom("unsupported conversion preference"))}
        }
    };
}
one_of!(
    compression_mode,
    "safe_recommended" | "lossless_first" | "custom_target"
);
one_of!(conversion_quality_preset, "compact" | "balanced" | "high");
one_of!(chrome_intensity, "minimal" | "crisp" | "off");
one_of!(wheel_close_animation, "smooth_reverse" | "quick_fade");
one_of!(wheel_edge_behavior, "glide" | "instant");
pub(super) fn conversion_jpg_matte<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let s = String::deserialize(d)?;
    if matches!(s.as_str(), "white" | "black")
        || (s.len() == 7
            && s.starts_with('#')
            && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit))
    {
        Ok(s.to_ascii_lowercase())
    } else {
        Err(D::Error::custom("expected white, black, or #RRGGBB"))
    }
}
pub(super) fn path_string<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let s = String::deserialize(d)?;
    if s.len() > 32767 || s.chars().any(char::is_control) {
        Err(D::Error::custom("invalid conversion path"))
    } else {
        Ok(s)
    }
}
pub(super) use path_string as conversion_ffmpeg_path;
pub(super) use path_string as conversion_soffice_path;
pub(super) use path_string as conversion_output_dir;

one_of!(performance_tier, "auto" | "modern" | "standard" | "legacy");
one_of!(telemetry_detail, "compact" | "detailed");
pub(super) use path_string as engines_dir;
pub(super) fn shell_preset<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    let p = Option::<String>::deserialize(d)?;
    if p.as_deref()
        .is_none_or(|x| matches!(x, "clr" | "pil" | "spl" | "shf" | "prm"))
    {
        Ok(p)
    } else {
        Err(D::Error::custom("unknown shell style"))
    }
}
pub(super) fn crossfade_ms<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
    let ms = u16::deserialize(d)?;
    if matches!(ms, 0 | 300 | 500 | 1000) {
        Ok(ms)
    } else {
        Err(D::Error::custom("unsupported crossfade duration"))
    }
}
