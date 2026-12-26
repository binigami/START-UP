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
/// A single Win+Shift+S operation can publish PNG, CF_DIB and CF_HDROP at
/// different sequence numbers. Compare normalized RGB pixels + dimensions,
/// not container bytes or a clipboard sequence number.
#[cfg(any(windows, test))]
fn pixel_digest(image: &DynamicImage) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(image.width().to_le_bytes());
    digest.update(image.height().to_le_bytes());
    use image::GenericImageView;
    let mut row = Vec::with_capacity(image.width() as usize * 3);
    for y in 0..image.height() {
        row.clear();
        for x in 0..image.width() {
            row.extend_from_slice(&image.get_pixel(x, y).0[..3]);
        }
        digest.update(&row);
    }
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(digest.finalize())
}

#[cfg(any(windows, test))]
#[derive(Default)]
pub(crate) struct BurstDedup {
    // Win32 messages carry the event time rather than when the potentially slow
    // PNG decode finished; wrapping subtraction handles the GetTickCount wrap.
    last: std::collections::VecDeque<(String, u32)>,
}
#[cfg(any(windows, test))]
impl BurstDedup {
    fn near(a: u32, b: u32) -> bool {
        a.wrapping_sub(b) <= 500 || b.wrapping_sub(a) <= 500
    }
    pub(crate) fn seen_near(&self, key: &str, at: u32) -> bool {
        self.last.iter().any(|(seen, ts)| seen == key && Self::near(*ts, at))
    }
    pub(crate) fn file_image_key(value: &Capture) -> Option<String> {
        if let Capture::Files(files) = value {
            if files.len() == 1 {
                let (_, _, img) = screenshot_file(&files[0])?;
                return Some(format!("image:{}", pixel_digest(&img)));
            }
        }
        None
    }
    pub(crate) fn admit(&mut self, value: Capture, now: u32, snipping_owner: bool) -> Option<Capture> {
        let mut value = value;
        // A file-only format from the actual Snipping Tool is also a screenshot.
        // Other image FileDrops retain file semantics unless another format from
        // the same burst matches their pixels (listener defers these for 500ms).
        if snipping_owner {
            if let Capture::Files(files) = &value {
                if files.len() == 1 {
                    if let Some((data, fmt, _)) = screenshot_file(&files[0]) {
                        value = Capture::Image(data, fmt);
                    }
                }
            }
        }
        let key = match &value {
            Capture::Image(data, fmt) => format!("image:{}", pixel_digest(&decode(data, *fmt)?)),
            Capture::Text(text) => format!("text:{}", hash(text.replace("\r\n", "\n").as_bytes())),
            Capture::Files(files) => format!("files:{}", hash(&serde_json::to_vec(files).ok()?)),
        };
        if self.seen_near(&key, now) { return None; }
        self.last.push_back((key, now));
        if self.last.len() > 64 { self.last.pop_front(); }
        Some(value)
    }
}

#[cfg(any(windows, test))]
fn screenshot_file(path: &std::path::Path) -> Option<(Vec<u8>, ImageFormat, DynamicImage)> {
    use std::io::Read;
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    let fmt = match ext.as_str() {
        "png" => ImageFormat::Png,
        "bmp" => ImageFormat::Bmp,
        "jpeg" | "jpg" => ImageFormat::Jpeg,
        _ => return None,
    };
    crate::conversion::pickers::local_path(path).ok()?;
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || crate::platform::storage::linked(&meta) || meta.len() > 48 << 20 {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take((48 << 20) + 1).read_to_end(&mut bytes).ok()?;
    let img = decode(&bytes, fmt)?;
    Some((bytes, fmt, img))
}
#[cfg(any(windows, test))]
pub(crate) fn replace_prepared(
    empty: impl FnOnce() -> Result<(), String>,
    publish: impl FnOnce() -> Result<(), String>,
    restore: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    empty()?;
    if let Err(error) = publish() {
        restore()?;
        return Err(error);
    }
    Ok(())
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
#[cfg(windows)]
struct DragFile {
    _file: tempfile::NamedTempFile,
    added: std::time::Instant,
    bytes: u64,
}
#[derive(Default)]
pub struct Vault(
    Mutex<Vec<Entry>>,
    #[cfg(windows)] Mutex<std::collections::VecDeque<DragFile>>,
    #[cfg(windows)] Mutex<()>,
);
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
        #[cfg(windows)]
        v.1.lock().unwrap_or_else(|e| e.into_inner()).clear();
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
    if !matches!(window.label(), "notch" | "dock" | "settings" | "living-menu") {
        return Err("local shell or settings window required".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if crate::safe_mode::active() {
            return if action == "list" {
                Ok(serde_json::json!([]))
            } else {
                Err("Clipboard is hidden in Screen-Share Safe Mode".into())
            };
        }
        let cfg = config(&app);
        if !cfg.clipboard_enabled {
            return Err("Clipboard capture is off".into());
        }
        let vault = app.state::<Vault>();
        let mut rows = vault.0.lock().unwrap_or_else(|e| e.into_inner());
        trim(&mut rows, cfg.clipboard_max_items.into());
        match action.as_str() {
            "list" => {
                if crate::safe_mode::active() {
                    return Ok(serde_json::json!([]));
                }
                return serde_json::to_value(&*rows).map_err(error);
            }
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
/// Start a Windows OLE file drag using a private, identified PNG copy.
#[tauri::command]
pub async fn clipboard_start_drag(app: AppHandle, window: WebviewWindow, id: String) -> Result<(), String> {
    if !matches!(window.label(), "notch" | "dock" | "settings") || crate::safe_mode::active() {
        return Err("Clipboard drag unavailable".into());
    }
    #[cfg(windows)]
    {
        tauri::async_runtime::spawn_blocking(move || {
            use crate::platform::windows::transfer;
            let cfg = config(&app);
            let vault = app.state::<Vault>();
            let _serial = vault.2.try_lock().map_err(|_| "A screenshot drag is already active")?;
            let mut temporary = tempfile::Builder::new().prefix("startup-clipboard-").suffix(".png").tempfile().map_err(error)?;
            if id.starts_with("pclip-") {
                if !cfg.phone_bridge_enabled { return Err("Phone Bridge is off".into()); }
                let bytes = crate::phone_bridge::clipboard_image_for_drag(&app, &id)?;
                let fmt = image::guess_format(&bytes).map_err(error)?;
                if !matches!(fmt, ImageFormat::Png | ImageFormat::Jpeg) { return Err("Invalid screenshot".into()); }
                let img = decode(&bytes, fmt).ok_or("Invalid screenshot")?;
                img.write_to(temporary.as_file_mut(), ImageFormat::Png).map_err(error)?;
            } else {
                if !cfg.clipboard_enabled { return Err("Clipboard capture is off".into()); }
                let rows = vault.0.lock().unwrap_or_else(|e| e.into_inner());
                let Content::Image(file) = &rows.iter().find(|row| row.id == id).ok_or("Clipboard entry unavailable")?.content else {
                    return Err("Screenshot required".into());
                };
                let mut source = std::fs::File::open(file.path()).map_err(error)?;
                std::io::copy(&mut source, temporary.as_file_mut()).map_err(error)?;
            }
            temporary.as_file_mut().flush().map_err(error)?;
            let bytes = temporary.as_file().metadata().map_err(error)?.len();
            if bytes > 32 << 20 { return Err("Screenshot exceeds drag size limit".into()); }
            // Hold the file through DoDragDrop, then keep an expiring, bounded session
            // cache for targets that read asynchronously after accepting the drop.
            if crate::safe_mode::active() { return Err("Safe Mode is active".into()); }
            transfer::drag(temporary.path())?;
            let mut cache = vault.1.lock().unwrap_or_else(|e| e.into_inner());
            let now = std::time::Instant::now();
            cache.retain(|entry| now.saturating_duration_since(entry.added) < std::time::Duration::from_secs(300));
            cache.push_back(DragFile { _file: temporary, added: now, bytes });
            while cache.len() > 8 || cache.iter().map(|entry| entry.bytes).sum::<u64>() > 64 << 20 {
                cache.pop_front();
            }
            Ok(())
        }).await.map_err(error)?
    }
    #[cfg(not(windows))]
    {
        let _ = (app, id);
        Err("Clipboard drag requires Windows".into())
    }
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
    fn failed_replacement_rolls_back_only_after_empty() {
        use std::cell::RefCell;
        let clipboard = RefCell::new(vec!["original"]);
        let result = replace_prepared(
            || { clipboard.borrow_mut().clear(); Ok(()) },
            || { clipboard.borrow_mut().push("partially written"); Err("rejected format".into()) },
            || { *clipboard.borrow_mut() = vec!["original"]; Ok(()) },
        );
        assert!(result.is_err());
        assert_eq!(*clipboard.borrow(), vec!["original"]);
        let result = replace_prepared(
            || Err("locked".into()),
            || panic!("cannot publish without empty"),
            || panic!("cannot restore if untouched"),
        );
        assert!(result.is_err());
        assert_eq!(*clipboard.borrow(), vec!["original"]);
    }
    #[test]
    fn snipping_burst_uses_pixels_not_container() {
        let mut bursts = BurstDedup::default();
        let rgb = image::RgbImage::from_pixel(3, 2, image::Rgb([10, 20, 30]));
        let mut png = std::io::Cursor::new(Vec::new());
        rgb.write_to(&mut png, ImageFormat::Png).unwrap();
        let mut bmp = std::io::Cursor::new(Vec::new());
        rgb.write_to(&mut bmp, ImageFormat::Bmp).unwrap();
        let now = 1000;
        assert!(bursts.admit(Capture::Image(png.get_ref().clone(), ImageFormat::Png), now, true).is_some());
        assert!(bursts.admit(Capture::Image(bmp.into_inner(), ImageFormat::Bmp), now + 100, true).is_none());
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("snip.png");
        std::fs::write(&path, png.get_ref()).unwrap();
        assert!(bursts.admit(Capture::Files(vec![path.clone()]), now + 200, true).is_none());
        assert!(bursts.admit(Capture::Image(png.get_ref().clone(), ImageFormat::Png), now + 510, true).is_some());
        // Unknown clipboard owner: an image-file event may arrive *before* PNG.
        let mut other = BurstDedup::default();
        let file = other.admit(Capture::Files(vec![path]), 2000, false).unwrap();
        let key = BurstDedup::file_image_key(&file).unwrap();
        assert!(!other.seen_near(&key, 2000));
        assert!(other.admit(Capture::Image(png.into_inner(), ImageFormat::Png), 2300, false).is_some());
        assert!(other.seen_near(&key, 2000)); // deferred FileDrop is suppressed
        assert!(!other.seen_near(&key, 2900));
        assert!(BurstDedup::near(u32::MAX - 100, 100));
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
