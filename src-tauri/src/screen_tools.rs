//! Step 24 Screen Tools Engine: Eyedropper (9x9 pixel loupe & recent swatches),
//! Pixel Ruler, and 2-Click Markup Snip.
//! Zero idle overhead: the `screen-tools` WebView is created lazily on demand and
//! destroyed cleanly on finish or Escape, guarded by a monotonic lifetime generation.
use crate::{
    clipboard::Content,
    preferences,
    settings::screen_tools_fields::{normalize_hex_color, push_recent_swatch},
    shelf::StageOutcome,
};
use base64::Engine as _;
use serde::Serialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

pub const MAX_SNIP_PNG_BYTES: usize = 16 * 1024 * 1024;
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

#[derive(Debug, Clone, Serialize)]
pub struct ScreenToolSession {
    pub generation: u64,
    pub mode: String,
    pub monitor_rect: [i32; 4],
    pub scale_factor: f64,
    pub width_px: u32,
    pub height_px: u32,
    pub image_data_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SnipSaveResult {
    pub path: String,
    pub staged: bool,
    pub message: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RulerMetrics {
    pub width: u32,
    pub height: u32,
    pub diagonal: f64,
}

#[derive(Default)]
struct Inner {
    generation: u64,
    active_session: Option<ScreenToolSession>,
}

#[derive(Default)]
pub struct ScreenToolsManager {
    inner: Mutex<Inner>,
    pub status: Mutex<String>,
}

#[allow(dead_code)]
pub fn rgb_to_hex(r: u8, g: u8, b: u8) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[allow(dead_code)]
pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> (u16, u8, u8) {
    let rf = f64::from(r) / 255.0;
    let gf = f64::from(g) / 255.0;
    let bf = f64::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let l = (max + min) * 0.5;
    let d = max - min;
    if d.abs() < 1e-9 {
        return (0, 0, (l * 100.0).round() as u8);
    }
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let mut h = if (max - rf).abs() < 1e-9 {
        (gf - bf) / d + if gf < bf { 6.0 } else { 0.0 }
    } else if (max - gf).abs() < 1e-9 {
        (bf - rf) / d + 2.0
    } else {
        (rf - gf) / d + 4.0
    };
    h *= 60.0;
    let h_deg = (h.round() as i32).rem_euclid(360) as u16;
    (h_deg, (s * 100.0).round() as u8, (l * 100.0).round() as u8)
}

#[allow(dead_code)]
pub fn compute_ruler_metrics(x1: f64, y1: f64, x2: f64, y2: f64) -> RulerMetrics {
    let dx = (x2 - x1).abs();
    let dy = (y2 - y1).abs();
    let width = dx.round().max(0.0) as u32;
    let height = dy.round().max(0.0) as u32;
    let diagonal = (dx * dx + dy * dy).sqrt();
    RulerMetrics {
        width,
        height,
        diagonal: (diagonal * 10.0).round() / 10.0,
    }
}

pub fn validate_png_bytes(bytes: &[u8]) -> Result<(), String> {
    if bytes.is_empty() {
        return Err("Empty PNG payload".into());
    }
    if bytes.len() > MAX_SNIP_PNG_BYTES {
        return Err("Snip PNG exceeds the 16 MiB safety cap".into());
    }
    if bytes.len() < PNG_MAGIC.len() || bytes[..PNG_MAGIC.len()] != PNG_MAGIC {
        return Err("Invalid PNG signature".into());
    }
    Ok(())
}

fn decode_snip_png(png_base64: &str) -> Result<Vec<u8>, String> {
    let trimmed = png_base64.trim();
    let raw_b64 = trimmed
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(trimmed);
    // Reject oversized base64 strings before allocating the decoded buffer.
    let max_b64_len = (MAX_SNIP_PNG_BYTES / 3 + 2) * 4;
    if raw_b64.is_empty() || raw_b64.len() > max_b64_len {
        return Err("Snip PNG exceeds the 16 MiB safety cap".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw_b64)
        .map_err(|e| format!("Invalid PNG base64 payload: {e}"))?;
    validate_png_bytes(&bytes)?;
    Ok(bytes)
}

/// Writes validated PNG bytes into `dir` using `create_new(true)` so existing files are never clobbered.
pub fn save_png_no_clobber(dir: &Path, bytes: &[u8], stem_prefix: &str) -> Result<PathBuf, String> {
    validate_png_bytes(bytes)?;
    fs::create_dir_all(dir).map_err(|e| format!("Create snips directory failed: {e}"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    for idx in 0..10_000u32 {
        let name = if idx == 0 {
            format!("{stem_prefix}-{stamp}.png")
        } else {
            format!("{stem_prefix}-{stamp}-{idx}.png")
        };
        let candidate = dir.join(name);
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut file) => {
                file.write_all(bytes)
                    .map_err(|e| format!("Write snip PNG failed: {e}"))?;
                file.sync_all()
                    .map_err(|e| format!("Sync snip PNG failed: {e}"))?;
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not create snip file: {e}")),
        }
    }
    Err("Could not allocate a unique snip filename".into())
}

fn emit_toast(app: &AppHandle, payload: serde_json::Value) {
    for label in ["notch", "settings"] {
        let _ = app.emit_to(label, "screen-tools:toast", &payload);
    }
}

pub fn close_overlay(app: &AppHandle) {
    if let Some(mgr) = app.try_state::<ScreenToolsManager>() {
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.generation = g.generation.wrapping_add(1);
        g.active_session = None;
    }
    if let Some(win) = app.get_webview_window("screen-tools") {
        let _ = win.destroy();
    }
}

pub fn stop(app: &AppHandle) {
    close_overlay(app);
}

pub fn open_tool(app: &AppHandle, mode: &str) -> Result<(), String> {
    if !matches!(mode, "eyedropper" | "ruler" | "snip" | "ocr" | "pin") {
        return Err("Unknown screen tool mode".into());
    }
    // Destroy any prior overlay and bump the lifetime generation guard.
    let gen = {
        let mgr = app.state::<ScreenToolsManager>();
        let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.generation = g.generation.wrapping_add(1);
        g.active_session = None;
        g.generation
    };
    if let Some(existing) = app.get_webview_window("screen-tools") {
        let _ = existing.destroy();
    }

    #[cfg(windows)]
    let result = (|| {
        let capture = crate::platform::windows::screen_tools::capture_cursor_monitor()?;
        #[cfg(not(windows))]
        return Err("Screen tools capture is only available on Windows".into());

        #[cfg(windows)]
        {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&capture.png_bytes);
            let session = ScreenToolSession {
                generation: gen,
                mode: mode.to_string(),
                monitor_rect: [
                    capture.x,
                    capture.y,
                    capture.width_px as i32,
                    capture.height_px as i32,
                ],
                scale_factor: capture.scale_factor,
                width_px: capture.width_px,
                height_px: capture.height_px,
                image_data_url: format!("data:image/png;base64,{b64}"),
            };

            // Check generation before spawning so rapid cancel/close never resurrects a stale window.
            {
                let mgr = app.state::<ScreenToolsManager>();
                let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                if g.generation != gen {
                    return Ok(());
                }
                g.active_session = Some(session.clone());
            }

            #[allow(unused_mut)]
            let mut builder = tauri::WebviewWindowBuilder::new(
                app,
                "screen-tools",
                tauri::WebviewUrl::App("screen-tools.html".into()),
            )
            .title("")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .focusable(true)
            .resizable(false)
            .shadow(false)
            .visible(false);
            #[cfg(windows)]
            {
                builder = builder.additional_browser_args(crate::studio::WEBVIEW2_LOW_MEM_ARGS);
            }
            let win = builder
                .build()
                .map_err(|e| format!("Create screen-tools overlay failed: {e}"))?;

            let still_current = {
                let mgr = app.state::<ScreenToolsManager>();
                let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.generation == gen
            };
            if !still_current {
                let _ = win.destroy();
                return Ok(());
            }

            crate::platform::windows::window::configure_overlay_window(&win)?;
            {
                let raw_hwnd = win.hwnd().map_err(|e| e.to_string())?;
                crate::platform::windows::screen_tools::position_overlay(
                    raw_hwnd.0 as usize,
                    capture.x,
                    capture.y,
                    capture.width_px as i32,
                    capture.height_px as i32,
                )?;
            }
            app.emit_to("screen-tools", "screen-tools:init", &session)
                .map_err(|e| e.to_string())
        }
    })();
    #[cfg(windows)]
    {
        if result.is_err() {
            crate::record_error("screen_open_failed");
            let mgr = app.state::<ScreenToolsManager>();
            let mut g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.generation == gen {
                g.active_session = None;
                let win = app.get_webview_window("screen-tools");
                drop(g);
                if let Some(w) = win {
                    let _ = w.destroy();
                }
            }
        }
        result
    }
}

#[tauri::command]
pub async fn screen_tools_open(
    app: AppHandle,
    window: WebviewWindow,
    mode: String,
) -> Result<(), String> {
    if !matches!(window.label(), "notch" | "dock" | "settings") {
        return Err("local shell or settings window required".into());
    }
    tauri::async_runtime::spawn_blocking(move || open_tool(&app, &mode))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn screen_tools_session(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<ScreenToolSession>, String> {
    if window.label() != "screen-tools" {
        return Err("screen-tools overlay window required".into());
    }
    let mgr = app.state::<ScreenToolsManager>();
    let g = mgr.inner.lock().unwrap_or_else(|e| e.into_inner());
    Ok(g.active_session.clone())
}

#[tauri::command]
pub fn screen_tools_close(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if !matches!(
        window.label(),
        "screen-tools" | "notch" | "dock" | "settings"
    ) {
        return Err("local shell or settings window required".into());
    }
    close_overlay(&app);
    Ok(())
}

#[tauri::command]
pub async fn screen_tools_commit_color(
    app: AppHandle,
    window: WebviewWindow,
    hex: String,
    formatted: String,
) -> Result<Vec<String>, String> {
    if !matches!(window.label(), "screen-tools" | "settings") {
        return Err("screen-tools or settings window required".into());
    }
    let clean_hex = normalize_hex_color(&hex).ok_or_else(|| "Invalid hex color".to_string())?;
    let copy_text = if formatted.trim().is_empty() {
        clean_hex.clone()
    } else {
        formatted.trim().chars().take(64).collect::<String>()
    };
    let from_overlay = window.label() == "screen-tools";

    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        crate::platform::windows::transfer::copy(&Content::Text(copy_text.clone()))?;
        #[cfg(not(windows))]
        let _ = Content::Text(copy_text.clone());

        let updated = preferences::change(
            &app,
            {
                let h = clean_hex.clone();
                move |s| {
                    let mut next = s.clone();
                    next.recent_color_swatches = push_recent_swatch(&s.recent_color_swatches, &h)?;
                    Ok(next)
                }
            },
            None,
        )?;
        if from_overlay {
            close_overlay(&app);
        }
        emit_toast(
            &app,
            serde_json::json!({
                "kind": "color",
                "hex": clean_hex,
                "text": copy_text,
            }),
        );
        Ok(updated.recent_color_swatches)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn screen_tools_commit_ruler(
    app: AppHandle,
    window: WebviewWindow,
    text: String,
) -> Result<(), String> {
    if window.label() != "screen-tools" {
        return Err("screen-tools overlay window required".into());
    }
    let clean = text.trim().chars().take(64).collect::<String>();
    if clean.is_empty() {
        return Err("Empty ruler measurement".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(windows)]
        crate::platform::windows::transfer::copy(&Content::Text(clean.clone()))?;
        #[cfg(not(windows))]
        let _ = Content::Text(clean.clone());

        close_overlay(&app);
        emit_toast(
            &app,
            serde_json::json!({
                "kind": "ruler",
                "text": clean,
            }),
        );
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn screen_tools_copy_snip(
    app: AppHandle,
    window: WebviewWindow,
    png_base64: String,
) -> Result<(), String> {
    if window.label() != "screen-tools" {
        return Err("screen-tools overlay window required".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode_snip_png(&png_base64)?;
        #[cfg(windows)]
        crate::platform::windows::transfer::copy_image_bytes(&bytes)?;
        #[cfg(not(windows))]
        let _ = bytes;

        close_overlay(&app);
        emit_toast(
            &app,
            serde_json::json!({
                "kind": "snip_copy",
                "text": "Markup snip copied to clipboard",
            }),
        );
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn screen_tools_save_snip(
    app: AppHandle,
    window: WebviewWindow,
    png_base64: String,
) -> Result<SnipSaveResult, String> {
    if window.label() != "screen-tools" {
        return Err("screen-tools overlay window required".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let bytes = decode_snip_png(&png_base64)?;
        let data_dir = app
            .path()
            .app_data_dir()
            .or_else(|_| app.path().app_config_dir())
            .map_err(|e| format!("App data directory unavailable: {e}"))?;
        let snips_dir = data_dir.join("snips");
        let saved_path = save_png_no_clobber(&snips_dir, &bytes, "snip")?;
        let outcome =
            crate::shelf::stage(&app, std::slice::from_ref(&saved_path), "snip", 0, false)?;
        let (staged, message) = match outcome {
            StageOutcome::Staged(_) => (true, "Saved & staged to File Shelf".to_string()),
            StageOutcome::Skipped(reason) => (false, format!("Saved to snips folder ({reason})")),
        };
        close_overlay(&app);
        emit_toast(
            &app,
            serde_json::json!({
                "kind": "snip_save",
                "text": message,
                "staged": staged,
            }),
        );
        Ok(SnipSaveResult {
            path: saved_path.display().to_string(),
            staged,
            message,
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn screen_hotkeys(app: AppHandle, window: WebviewWindow) -> Result<String, String> {
    preferences::settings_only(&window)?;
    Ok(app
        .state::<ScreenToolsManager>()
        .status
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone())
}

fn crop_reader(png: &[u8]) -> image::ImageReader<std::io::Cursor<&[u8]>> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(png), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(128 << 20);
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    reader.limits(limits);
    reader
}

pub fn copy_ocr(app: &AppHandle, png: &[u8]) {
    #[cfg(windows)]
    {
        use crate::platform::windows::{ocr, transfer};
        let result = (|| -> Result<String, String> {
            let image = crop_reader(png)
                .decode()
                .map_err(|e| e.to_string())?
                .into_rgba8();
            let (w, h) = image.dimensions();
            let mut text = ocr::recognize_rgba_text(image.into_raw(), w, h)?;
            if text.is_empty() {
                return Err("No readable text detected".into());
            }
            if crate::shelf::config(app).screen_ocr_fix_line_breaks {
                text = ocr::fix_line_breaks(&text);
            }
            let count = text.lines().map(|s| s.chars().count()).sum::<usize>();
            let lines = text.lines().filter(|s| !s.is_empty()).count();
            transfer::copy(&Content::Text(text))?;
            crate::usage_receipt::add(app, crate::usage_receipt::Metric::Ocr, 1);
            Ok(format!("Copied · {count} chars · {lines} lines"))
        })();
        emit_toast(
            app,
            serde_json::json!({"kind":"ocr","text":result.unwrap_or_else(|e|e)}),
        );
    }
}

#[tauri::command]
pub async fn screen_tools_crop(
    app: AppHandle,
    window: WebviewWindow,
    generation: u64,
    png_base64: String,
    x: u32,
    y: u32,
) -> Result<(), String> {
    if window.label() != "screen-tools" {
        return Err("Capture window required".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let png = decode_snip_png(&png_base64)?;
        let (w, h) = crop_reader(&png)
            .into_dimensions()
            .map_err(|e| e.to_string())?;
        let (ocr, rect) = {
            let manager = app.state::<ScreenToolsManager>();
            let guard = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
            let session = guard
                .active_session
                .as_ref()
                .filter(|s| s.generation == generation)
                .ok_or("Capture expired")?;
            if !matches!(session.mode.as_str(), "ocr" | "pin" | "snip")
                || w == 0
                || h == 0
                || x.saturating_add(w) > session.width_px
                || y.saturating_add(h) > session.height_px
            {
                return Err("Invalid selection".into());
            }
            let [left, top, mw, mh] = session.monitor_rect;
            // Keep even small captures and their hover controls on the source monitor.
            let width = (w as i32)
                .max((204.0 * session.scale_factor) as i32)
                .min(mw);
            let height = (h as i32).max((70.0 * session.scale_factor) as i32).min(mh);
            let rect = [
                left + (x as i32).min(mw - width),
                top + (y as i32).min(mh - height),
                width,
                height,
            ];
            (session.mode == "ocr", rect)
        };
        let pending = if ocr {
            Some(png)
        } else {
            crate::pin_overlay::open(&app, png, rect)?;
            None
        };
        let manager = app.state::<ScreenToolsManager>();
        let mut guard = manager.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.generation != generation {
            return Ok(());
        }
        guard.active_session = None;
        guard.generation = guard.generation.wrapping_add(1);
        drop(guard);
        window.destroy().map_err(|e| e.to_string())?;
        if let Some(png) = pending {
            copy_ocr(&app, &png);
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_conversion_hex_and_hsl() {
        assert_eq!(rgb_to_hex(255, 0, 128), "#FF0080");
        assert_eq!(rgb_to_hex(11, 13, 20), "#0B0D14");
        assert_eq!(rgb_to_hsl(255, 0, 0), (0, 100, 50));
        assert_eq!(rgb_to_hsl(0, 255, 0), (120, 100, 50));
        assert_eq!(rgb_to_hsl(0, 0, 255), (240, 100, 50));
        assert_eq!(rgb_to_hsl(128, 128, 128), (0, 0, 50));
    }

    #[test]
    fn ruler_geometry_computes_width_height_and_diagonal() {
        let m = compute_ruler_metrics(10.0, 20.0, 40.0, 60.0);
        assert_eq!(m.width, 30);
        assert_eq!(m.height, 40);
        assert!((m.diagonal - 50.0).abs() < 1e-6);

        let rev = compute_ruler_metrics(100.0, 80.0, 100.0, 80.0);
        assert_eq!(rev.width, 0);
        assert_eq!(rev.height, 0);
        assert_eq!(rev.diagonal, 0.0);
    }

    #[test]
    fn png_validation_checks_magic_bytes_cap_and_no_clobber_save() {
        assert!(validate_png_bytes(&[]).is_err());
        assert!(validate_png_bytes(b"not a png file").is_err());

        let mut valid_png = PNG_MAGIC.to_vec();
        valid_png.extend_from_slice(&[0u8; 32]);
        assert!(validate_png_bytes(&valid_png).is_ok());

        let mut oversized = PNG_MAGIC.to_vec();
        oversized.resize(MAX_SNIP_PNG_BYTES + 1, 0);
        assert!(validate_png_bytes(&oversized).is_err());

        let dir = tempfile::tempdir().unwrap();
        let first = save_png_no_clobber(dir.path(), &valid_png, "snip").unwrap();
        let second = save_png_no_clobber(dir.path(), &valid_png, "snip").unwrap();
        assert_ne!(first, second);
        assert!(first.exists() && second.exists());
        assert_eq!(fs::read(&first).unwrap(), valid_png);
        assert_eq!(fs::read(&second).unwrap(), valid_png);
    }
}
