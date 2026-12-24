//! Session-scoped clipboard. Never broadcast content or send paths in events.
use crate::shelf::{config, error};
use image::{DynamicImage, ImageFormat};
use serde::Serialize;
use std::{io::Write, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
pub fn hash(bytes: &[u8]) -> String {
    use base64::Engine;
    use sha2::{Digest, Sha256};
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(bytes))
}
pub fn thumbnail(img: &DynamicImage) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut b = vec![];
    if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut b, 80)
        .encode_image(&img.thumbnail(128, 128).to_rgb8())
        .is_err()
    {
        return String::new();
    }
    format!("data:image/jpeg;base64,{}", STANDARD.encode(b))
}
pub enum Capture {
    Text(String),
    Files(Vec<PathBuf>),
    Image(Vec<u8>, ImageFormat),
}
pub enum Content {
    Text(String),
    Files(Vec<PathBuf>),
    Image(tempfile::NamedTempFile),
}
#[derive(Serialize)]
struct Entry {
    id: String,
    kind: &'static str,
    name: String,
    pinned: bool,
    thumb: Option<String>,
    #[serde(skip)]
    digest: String,
    #[serde(skip)]
    content: Content,
}
#[derive(Default)]
pub struct Vault(Mutex<Vec<Entry>>);
fn sensitive(t: &str) -> bool {
    let s = t.trim().to_ascii_lowercase();
    [
        "-----begin private key",
        "private key-----",
        "bearer ",
        "password=",
        "api_key=",
        "access_token=",
        "x-api-key:",
        "sk-",
        "ghp_",
        "github_pat_",
        "akia",
        "xoxb-",
        "eyj",
    ]
    .iter()
    .any(|v| s.contains(v) && s.len() >= 16)
        || (s.len() >= 32
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_+/=".contains(c))
            && s.contains(|c: char| c.is_ascii_digit()))
}
pub(crate) fn decode(bytes: &[u8], fmt: ImageFormat) -> Option<DynamicImage> {
    if bytes.len() > 48 << 20 {
        return None;
    }
    let mut r = image::ImageReader::with_format(std::io::Cursor::new(bytes), fmt);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(96 << 20);
    r.limits(limits);
    r.decode().ok()
}
fn entry(value: Capture, cfg: &crate::settings::Settings) -> Option<Entry> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let (kind, name, thumb, digest, content) = match value {
        Capture::Text(t)
            if !t.trim().is_empty()
                && t.len() <= 262144
                && !(cfg.clipboard_filter_sensitive && sensitive(&t)) =>
        {
            let lower = t.trim().to_ascii_lowercase();
            let k = if lower.starts_with("https://") || lower.starts_with("http://") {
                "link"
            } else {
                "text"
            };
            (
                k,
                t.chars().take(512).collect(),
                None,
                hash(t.as_bytes()),
                Content::Text(t),
            )
        }
        Capture::Files(files)
            if cfg.clipboard_capture_files && !files.is_empty() && files.len() <= 100 =>
        {
            let name = files
                .iter()
                .filter_map(|p| p.file_name())
                .map(|x| x.to_string_lossy())
                .collect::<Vec<_>>()
                .join(", ");
            (
                "file",
                name,
                None,
                hash(&serde_json::to_vec(&files).ok()?),
                Content::Files(files),
            )
        }
        Capture::Image(b, fmt) if cfg.clipboard_capture_images => {
            let img = decode(&b, fmt)?;
            let mut data = std::io::Cursor::new(vec![]);
            img.write_to(&mut data, ImageFormat::Png).ok()?;
            if data.get_ref().len() > 16 << 20 {
                return None;
            }
            let dir = std::env::temp_dir();
            std::fs::create_dir_all(&dir).ok()?;
            let mut file = tempfile::Builder::new()
                .prefix("clipboard-")
                .suffix(".png")
                .tempfile_in(dir)
                .ok()?;
            file.write_all(data.get_ref()).ok()?;
            (
                "image",
                format!("Screenshot · {} × {}", img.width(), img.height()),
                Some(thumbnail(&img)),
                hash(data.get_ref()),
                Content::Image(file),
            )
        }
        _ => return None,
    };
    Some(Entry {
        id: NEXT.fetch_add(1, Ordering::Relaxed).to_string(),
        kind,
        name,
        thumb,
        digest,
        content,
        pinned: false,
    })
}
fn trim(rows: &mut Vec<Entry>, max: usize) {
    while rows.len() > max {
        if let Some(i) = rows.iter().rposition(|x| !x.pinned) {
            rows.remove(i);
        } else {
            break;
        }
    }
}
fn add(rows: &mut Vec<Entry>, mut e: Entry, cfg: &crate::settings::Settings) {
    if cfg.clipboard_deduplicate {
        if let Some(i) = rows
            .iter()
            .position(|x| x.kind == e.kind && x.digest == e.digest)
        {
            let old = rows.remove(i);
            e.pinned = old.pinned;
            e.id = old.id
        }
    }
    rows.insert(0, e);
    trim(rows, cfg.clipboard_max_items.into())
}
pub fn clear_session(app: &AppHandle) {
    if let Some(v) = app.try_state::<Vault>() {
        v.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}
pub fn capture(app: &AppHandle, c: Capture) {
    let cfg = config(app);
    if !cfg.clipboard_enabled {
        return;
    }
    if let Some(e) = entry(c, &cfg) {
        let vault = app.state::<Vault>();
        let mut rows = vault.0.lock().unwrap_or_else(|e| e.into_inner());
        add(&mut rows, e, &cfg);
        drop(rows);
        let _ = app.emit("clipboard:changed", ());
    }
}
pub fn file_action(action: &str, files: &[PathBuf]) -> Result<(), String> {
    #[cfg(windows)]
    {
        use crate::platform::windows::{dialog, transfer};
        let first = files.first().ok_or("No file available")?;
        match action {
            "reveal" => dialog::reveal(first),
            "drag" => transfer::drag(first),
            _ => transfer::copy(&Content::Files(files.to_vec())),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (action, files);
        Err("Windows clipboard unavailable".into())
    }
}
#[tauri::command]
pub async fn clipboard_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    id: String,
) -> Result<serde_json::Value, String> {
    if !matches!(window.label(), "notch" | "dock" | "settings") {
        return Err("local shell or settings window required".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let cfg = config(&app);
        if !cfg.clipboard_enabled {
            return Err("Clipboard capture is off".into());
        }
        let vault = app.state::<Vault>();
        let mut rows = vault.0.lock().unwrap_or_else(|e| e.into_inner());
        trim(&mut rows, cfg.clipboard_max_items.into());
        match action.as_str() {
            "list" => return serde_json::to_value(&*rows).map_err(error),
            "clear" => rows.retain(|e| e.pinned),
            "clear_all" => rows.clear(),
            _ => {
                let i = rows
                    .iter()
                    .position(|x| x.id == id)
                    .ok_or("Clipboard entry unavailable")?;
                match action.as_str() {
                    "open_on_phone" | "dial" | "whatsapp" => {
                        let Content::Text(text) = &rows[i].content else {
                            return Err("Text required".into());
                        };
                        let text = text.clone();
                        drop(rows);
                        crate::phone_bridge::send_action(&app, &action, "", &text)?;
                        return Ok(serde_json::Value::Null);
                    }
                    "pin" => rows[i].pinned = !rows[i].pinned,
                    "remove" => {
                        rows.remove(i);
                    }
                    #[cfg(windows)]
                    "clean" => {
                        let Content::Text(text) = &rows[i].content else {
                            return Err("Link required".into());
                        };
                        let link = crate::link_cleaner::clean(text).ok_or("Invalid HTTP link")?;
                        let removed = crate::link_cleaner::removed(text, &link);
                        crate::platform::windows::transfer::copy(&Content::Text(link))?;
                        if removed > 0 {
                            crate::usage_receipt::add(
                                &app,
                                crate::usage_receipt::Metric::Stripped,
                                removed as u64,
                            )
                        }
                        return Ok(removed.into());
                    }
                    #[cfg(windows)]
                    "copy" => {
                        crate::platform::windows::transfer::copy(&rows[i].content)?;
                        return Ok(serde_json::Value::Null);
                    }
                    _ => return Err("Unsupported clipboard action".into()),
                }
            }
        }
        drop(rows);
        let _ = app.emit("clipboard:changed", ());
        Ok(serde_json::Value::Null)
    })
    .await
    .map_err(error)?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history() {
        let cfg = crate::settings::Settings {
            clipboard_max_items: 20,
            ..Default::default()
        };
        let mut rows = vec![];
        for _ in 0..2 {
            add(
                &mut rows,
                entry(Capture::Text("https://example.org".into()), &cfg).unwrap(),
                &cfg,
            )
        }
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, "link");
        rows[0].pinned = true;
        for i in 0..30 {
            add(
                &mut rows,
                entry(Capture::Text(format!("row {i}")), &cfg).unwrap(),
                &cfg,
            )
        }
        assert_eq!(rows.len(), 20);
        assert!(rows[19].pinned);
        assert!(entry(Capture::Text("Bearer verylongprivatevalue".into()), &cfg).is_none());
        assert!(entry(Capture::Text("X".repeat(262145)), &cfg).is_none());
        let d = tempfile::tempdir().unwrap();
        let _shelf = crate::shelf::Shelf::load(d.path());
        assert_eq!(
            entry(Capture::Files(vec![d.path().join("a")]), &cfg)
                .unwrap()
                .kind,
            "file"
        );
        assert!(!d.path().join("shelf.json").exists())
    }
    #[test]
    fn screenshots() {
        let mut b = std::io::Cursor::new(vec![]);
        image::RgbaImage::new(24, 15)
            .write_to(&mut b, ImageFormat::Png)
            .unwrap();
        let e = entry(
            Capture::Image(b.into_inner(), ImageFormat::Png),
            &Default::default(),
        )
        .unwrap();
        assert!(e.thumb.unwrap().starts_with("data:image/jpeg;"));
        assert_eq!(e.kind, "image");
        assert!(decode(&[1, 2], ImageFormat::Png).is_none())
    }
}
