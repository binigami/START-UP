//! Only the native Settings picker can import a video. Playback never opens a
//! path supplied by JS or from the user's original path in the JSON file.
use crate::{
    preferences,
    settings::{Settings, Store},
};
use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

const MAX_SIZE: u64 = 512 * 1024 * 1024;
const MAX_PATH: usize = 4096;
static BUSY: AtomicBool = AtomicBool::new(false);
static SEQ: AtomicU64 = AtomicU64::new(0);

fn extension(s: &str) -> Option<&'static str> {
    match s.rsplit('.').next()?.to_ascii_lowercase().as_str() {
        "mp4" => Some("mp4"),
        "webm" => Some("webm"),
        _ => None,
    }
}

pub(crate) fn valid_origin(s: &str) -> bool {
    let b = s.as_bytes();
    if s.len() > MAX_PATH || s.chars().any(char::is_control) || extension(s).is_none() {
        return false;
    }
    // Use platform-independent syntax so legacy/migration tests are portable.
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
pub(crate) fn valid_key(key: &str) -> bool {
    let Some((stem, ext)) = key.rsplit_once('.') else {
        return false;
    };
    let Some(hex) = stem.strip_prefix("clip-") else {
        return false;
    };
    matches!(ext, "mp4" | "webm")
        && hex.len() == 32
        && hex
            .bytes()
            .all(|x| x.is_ascii_digit() || (b'a'..=b'f').contains(&x))
}
fn app_dir(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("live-video"))
}
fn linked(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0 // FILE_ATTRIBUTE_REPARSE_POINT, including junctions
    }
    #[cfg(not(windows))]
    {
        m.file_type().is_symlink()
    }
}
fn safe_dir(dir: &Path, create: bool) -> Result<(), String> {
    if create {
        fs::create_dir_all(dir).map_err(|e| format!("Create local video directory: {e}"))?;
    }
    let meta = fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
    if !meta.is_dir() || linked(&meta) {
        return Err("Invalid local video cache directory.".into());
    }
    Ok(())
}
fn valid_snapshot(dir: &Path, key: &str) -> Option<PathBuf> {
    if !valid_key(key) || safe_dir(dir, false).is_err() {
        return None;
    }
    let p = dir.join(key);
    let m = fs::symlink_metadata(&p).ok()?;
    (m.is_file() && !linked(&m) && (1..=MAX_SIZE).contains(&m.len())).then_some(p)
}
fn granted(app: &AppHandle, dir: &Path, key: &str) -> Result<Option<PathBuf>, String> {
    let Some(p) = valid_snapshot(dir, key) else {
        return Ok(None);
    };
    app.asset_protocol_scope()
        .allow_file(&p)
        .map_err(|e| format!("Allow selected video: {e}"))?;
    Ok(Some(p))
}
pub(crate) fn on_start(app: &AppHandle, s: &Settings) {
    let Ok(dir) = app_dir(app) else { return };
    if safe_dir(&dir, false).is_err() {
        return;
    }
    if let Some(key) = &s.live_video_cache_key {
        if let Err(e) = granted(app, &dir, key) {
            eprintln!("[video] {e}");
        }
    }
    // Sweep abandoned imports or files a previous WebView held open. Wait a
    // day before deleting unknown-old entries so another live import is safe.
    if let Ok(entries) = fs::read_dir(&dir) {
        for ent in entries.flatten() {
            let name = ent.file_name();
            let name = name.to_string_lossy();
            if !valid_key(&name) || s.live_video_cache_key.as_deref() == Some(name.as_ref()) {
                continue;
            }
            let p = ent.path();
            if fs::symlink_metadata(&p).is_ok_and(|m| {
                m.is_file()
                    && !linked(&m)
                    && m.modified()
                        .ok()
                        .and_then(|t| t.elapsed().ok())
                        .is_some_and(|age| age >= Duration::from_secs(86_400))
            }) {
                if let Err(e) = fs::remove_file(p) {
                    eprintln!("[video] remove stale snapshot: {e}");
                }
            }
        }
    }
}
pub(crate) fn after_commit(app: &AppHandle, previous: Option<&str>, next: &Settings) {
    if previous == next.live_video_cache_key.as_deref() {
        return;
    }
    let Ok(dir) = app_dir(app) else { return };
    if let Some(key) = &next.live_video_cache_key {
        if let Err(e) = granted(app, &dir, key) {
            eprintln!("[video] {e}");
        }
    }
    if let Err(e) = app.emit("live-video:changed", ()) {
        eprintln!("[video] notify selection: {e}");
    }
    if let Some(old) = previous.filter(|k| valid_key(k)) {
        if safe_dir(&dir, false).is_ok() {
            let p = dir.join(old);
            if let Err(e) = app.asset_protocol_scope().forbid_file(&p) {
                eprintln!("[video] retire old grant: {e}");
            }
            if let Err(e) = fs::remove_file(p) {
                if e.kind() != io::ErrorKind::NotFound {
                    eprintln!("[video] old copy still in use; cleanup deferred: {e}");
                }
            }
        }
    }
}
#[derive(Serialize)]
pub(crate) struct Source {
    path: PathBuf,
    revision: String,
}
#[tauri::command]
pub(crate) fn live_video_source(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<Source>, String> {
    if !matches!(window.label(), "notch" | "dock" | "settings") {
        return Err("Local window required.".into());
    }
    let s = app.state::<Store>();
    let key = s
        .current
        .lock()
        .map_err(|_| "Settings unavailable.")?
        .live_video_cache_key
        .clone();
    let Some(key) = key else { return Ok(None) };
    Ok(granted(&app, &app_dir(&app)?, &key)?.map(|path| Source {
        path,
        revision: key,
    }))
}
fn container_ok(ext: &str, header: &[u8]) -> bool {
    match ext {
        // Ordinary ISO BMFF headers: size, ftyp, major brand, minor version.
        "mp4" => {
            header.len() >= 16 && header[4..8] == *b"ftyp" && {
                let n = u32::from_be_bytes(header[0..4].try_into().unwrap());
                n == 1 || n >= 16
            }
        }
        "webm" => {
            header.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
                && header.windows(4).any(|w| w.eq_ignore_ascii_case(b"webm"))
        }
        _ => false,
    }
}
fn cache_copy(dir: &Path, src: &Path, ext: &str) -> Result<String, String> {
    let mut input = File::open(src).map_err(|e| format!("Open local video: {e}"))?;
    let m = input.metadata().map_err(|e| e.to_string())?;
    if !m.is_file() || !(1..=MAX_SIZE).contains(&m.len()) {
        return Err("Choose a non-empty local video of 512 MiB or less.".into());
    }
    let mut bytes = vec![0u8; m.len().min(4096) as usize];
    input.read_exact(&mut bytes).map_err(|e| e.to_string())?;
    if !container_ok(ext, &bytes) {
        return Err("This file is not a supported MP4 or WebM container.".into());
    }
    input.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
    safe_dir(dir, true)?;
    let (key, path, mut out) = loop {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
            ^ (u128::from(std::process::id()) << 80)
            ^ u128::from(SEQ.fetch_add(1, Ordering::Relaxed));
        let key = format!("clip-{n:032x}.{ext}");
        let path = dir.join(&key);
        match OpenOptions::new().create_new(true).write(true).open(&path) {
            Ok(f) => break (key, path, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Create local video copy: {e}")),
        }
    };
    let result = (|| -> Result<(), String> {
        let n = io::copy(&mut input.take(MAX_SIZE + 1), &mut out)
            .map_err(|e| format!("Import local video: {e}"))?;
        if n != m.len() || n > MAX_SIZE {
            return Err("File size changed during import. Try again.".into());
        }
        out.flush()
            .and_then(|_| out.sync_all())
            .map_err(|e| e.to_string())?;
        Ok(())
    })();
    drop(out);
    if let Err(e) = result {
        let _ = fs::remove_file(path);
        return Err(e);
    }
    Ok(key)
}
#[cfg(windows)]
fn select_file(window: &WebviewWindow) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    let filter: Vec<u16> = "Video files (*.mp4;*.webm)\0*.mp4;*.webm\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Choose a local wallpaper video\0".encode_utf16().collect();
    let mut result = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW::default();
    dialog.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = hwnd;
    dialog.lpstrFilter = filter.as_ptr();
    dialog.nFilterIndex = 1;
    dialog.lpstrFile = result.as_mut_ptr();
    dialog.nMaxFile = result.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.Flags = OFN_EXPLORER
        | OFN_FILEMUSTEXIST
        | OFN_PATHMUSTEXIST
        | OFN_NOCHANGEDIR
        | OFN_DONTADDTORECENT;
    // All pointers stay alive during this synchronous, owned Win32 dialog.
    if unsafe { GetOpenFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        return if code == 0 {
            Ok(None)
        } else {
            Err(format!("Open file picker: Windows error {code:#x}"))
        };
    }
    let n = result
        .iter()
        .position(|&x| x == 0)
        .ok_or("Invalid picker response.")?;
    Ok(Some(std::ffi::OsString::from_wide(&result[..n]).into()))
}
#[cfg(not(windows))]
fn select_file(_: &WebviewWindow) -> Result<Option<PathBuf>, String> {
    Err("The native video picker is available on Windows.".into())
}
#[cfg(windows)]
fn local_drive(d: &str) -> Result<(), String> {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

    if !valid_origin(d) || d.as_bytes().get(1) != Some(&b':') {
        return Err("Network or device paths are not supported.".into());
    }
    let root = [d.as_bytes()[0] as u16, b':' as u16, b'\\' as u16, 0];
    // Fixed, removable, optical and RAM drive. Excludes mapped network drives.
    if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 5 | 6) {
        return Err("Choose a video on a local drive.".into());
    }
    Ok(())
}
fn canonical_local(src: &Path) -> Result<(PathBuf, String), String> {
    let text = src.to_str().ok_or("Unsupported filename encoding.")?;
    if !valid_origin(text) {
        return Err("Choose a local MP4 or WebM on a local drive.".into());
    }
    #[cfg(windows)]
    local_drive(text)?; // never resolve a mapped network drive
    let actual = src
        .canonicalize()
        .map_err(|e| format!("Resolve selected file: {e}"))?;
    let display = actual.to_str().ok_or("Unsupported filename encoding.")?;
    #[cfg(windows)]
    let display = {
        let d = display.strip_prefix(r"\\?\").unwrap_or(display);
        local_drive(d)?;
        d
    };
    if !valid_origin(display) {
        return Err("Choose a regular local .mp4 or .webm file.".into());
    }
    Ok((actual.clone(), display.to_owned()))
}

struct BusyGuard;
impl BusyGuard {
    fn enter() -> Result<Self, String> {
        BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| "A video selection is already in progress.".into())
    }
}
impl Drop for BusyGuard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}
#[tauri::command]
pub(crate) async fn pick_live_video(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<Settings>, String> {
    preferences::settings_only(&window)?;
    let _busy = BusyGuard::enter()?;
    // Show the owner-modal picker on the UI thread. Large copies run only on
    // the blocking I/O pool, never inside the window event loop.
    let path = preferences::on_main(&app, move |_| select_file(&window))?;
    let Some(path) = path else { return Ok(None) };
    let dir = app_dir(&app)?;
    let d = dir.clone();
    let (origin, key) = tauri::async_runtime::spawn_blocking(move || {
        let (actual, origin) = canonical_local(&path)?;
        let key = cache_copy(&d, &actual, extension(&origin).ok_or("Unsupported video")?)?;
        Ok::<_, String>((origin, key))
    })
    .await
    .map_err(|e| e.to_string())??;
    let next_key = key.clone();
    let result = preferences::change(
        &app,
        move |s| {
            let mut n = s.clone();
            n.live_video_path = Some(origin);
            n.live_video_cache_key = Some(next_key);
            Ok(n)
        },
        None,
    );
    if result.is_err() {
        // Desktop refresh can fail *after* a successful save. Delete a staged
        // snapshot only when it was never made the current persisted selection.
        let store = app.state::<Store>();
        let active = store.current.lock().map_err(|_| "Settings unavailable.")?;
        if active.live_video_cache_key.as_deref() != Some(&key) {
            let _ = fs::remove_file(dir.join(&key));
        }
    }
    result.map(Some)
}
#[tauri::command]
pub(crate) fn clear_live_video(app: AppHandle, window: WebviewWindow) -> Result<Settings, String> {
    preferences::settings_only(&window)?;
    let _busy = BusyGuard::enter()?;
    preferences::change(
        &app,
        |s| {
            let mut n = s.clone();
            n.live_video_path = None;
            n.live_video_cache_key = None;
            Ok(n)
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn step8_json_and_new_enum_values_round_trip() {
        let legacy = Settings::default();
        let mut old = serde_json::to_value(&legacy).unwrap();
        for k in ["live_video_path", "live_video_cache_key"] {
            old.as_object_mut().unwrap().remove(k);
        }
        assert_eq!(serde_json::from_value::<Settings>(old).unwrap(), legacy);
        for skin in ["omnitrix", "pokeball"] {
            for theme in ["custom_skin", "live_video"] {
                let s=legacy.patch(json!({"dock_skin":skin,"glass_theme":theme,"dock_glass_theme":theme,"resting_scale_pct":500})).unwrap();
                assert_eq!(s.resting_scale_pct, 130);
                let repr = serde_json::to_value(s).unwrap();
                assert_eq!(repr["dock_skin"], skin);
                assert_eq!(repr["glass_theme"], theme);
                assert_eq!(repr["dock_glass_theme"], theme);
            }
        }
        assert!(legacy.patch(json!({"dock_skin":"not_a_skin"})).is_err());
    }
    #[test]
    fn optional_path_is_bounded_local_typed_and_cannot_be_set_via_json_patch() {
        let s = Settings::default();
        for v in [
            json!(r"C:\Local Videos\sunset.MP4"),
            json!("D:/media/star.webm"),
        ] {
            let data = json!({"live_video_path":v,"accent_color":"violet"});
            let got = serde_json::from_value::<Settings>(data)
                .unwrap()
                .normalize();
            assert_eq!(got.live_video_path.as_deref(), v.as_str());
            assert!(s.patch(json!({"live_video_path":v})).is_err());
        }
        for v in [
            json!(null),
            json!(29),
            json!(["file"]),
            json!("https://example.org/a.mp4"),
            json!(r"\\server\file.webm"),
            json!("D:/a/../b.mp4"),
            json!("C:/ok.txt:secret.mp4"),
            json!("a.mp4"),
            json!("D:/a.mov"),
            json!(format!("C:/{}.mp4", "a".repeat(MAX_PATH))),
            json!("D:/a\u{0000}.mp4"),
        ] {
            let data =
                json!({"live_video_path":v,"live_video_cache_key":"../../a","dock_orb_size_px":67});
            let got = serde_json::from_value::<Settings>(data)
                .unwrap()
                .normalize();
            assert!(got.live_video_path.is_none() && got.live_video_cache_key.is_none());
            assert_eq!(got.dock_orb_size_px, 67);
        }
        assert!(s
            .patch(json!({"live_video_cache_key":"clip-00000000000000000000000000000000.mp4"}))
            .is_err());
    }
    #[test]
    fn import_creates_separate_bounded_snapshot_and_rejects_mismatched_container() {
        let root = std::env::temp_dir().join(format!(
            "s81-media-test-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&root).unwrap();
        let src = root.join("test.mp4");
        let cache = root.join("cache");
        let bytes = b"\0\0\0\x18ftypisom\0\0\0\0isommp42";
        fs::write(&src, bytes).unwrap();
        let a = cache_copy(&cache, &src, "mp4").unwrap();
        let b = cache_copy(&cache, &src, "mp4").unwrap();
        assert_ne!(a, b);
        assert_eq!(
            fs::read(valid_snapshot(&cache, &a).unwrap()).unwrap(),
            bytes
        );
        for k in [
            "../outside.mp4",
            "C:/secret.mp4",
            "clip-1.mp4",
            "clip-00000000000000000000000000000000.html",
        ] {
            assert!(valid_snapshot(&cache, k).is_none());
        }
        assert!(cache_copy(&cache, &src, "webm").is_err());
        fs::write(&src, b"not actually video").unwrap();
        assert!(cache_copy(&cache, &src, "mp4").is_err());
        assert_eq!(fs::read(cache.join(a)).unwrap(), bytes); // old selection survived
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 2);
        assert!(container_ok(
            "webm",
            b"\x1a\x45\xdf\xa3\x93\x42\x82\x84webm"
        ));
        assert!(!container_ok("webm", b"\x1a\x45\xdf\xa3matroska"));
        fs::remove_dir_all(root).unwrap();
    }
}
