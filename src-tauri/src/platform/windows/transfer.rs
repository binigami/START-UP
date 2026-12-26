use crate::clipboard::{Capture, Content};
use std::{
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows::{
    core::{implement, BOOL, HRESULT, HSTRING},
    Win32::{
        System::{Com::IDataObject, Ole::*, SystemServices::MODIFIERKEYS_FLAGS},
        UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName},
    },
};
use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{DataExchange::*, Memory::*},
    UI::{Shell::DragQueryFileW, WindowsAndMessaging::*},
};
#[implement(IDropSource)]
struct Source;
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            HRESULT(0x40101)
        } else if keys.0 & 1 == 0 {
            HRESULT(0x40100)
        } else {
            HRESULT(0)
        }
    }
    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        HRESULT(0x40102)
    }
}
pub fn drag(path: &Path) -> Result<(), String> {
    crate::conversion::pickers::local_path(path)?;
    let meta = std::fs::symlink_metadata(path).map_err(crate::shelf::error)?;
    if !meta.is_file() || crate::platform::storage::linked(&meta) {
        return Err("Only regular local files can be dragged.".into());
    }
    let canonical = std::fs::canonicalize(path).map_err(crate::shelf::error)?;
    let display_path = match canonical.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(stripped) => PathBuf::from(stripped),
        None => canonical,
    };
    crate::conversion::pickers::local_path(&display_path)?;
    std::thread::Builder::new()
        .name("ole-drag".into())
        .spawn(move || unsafe {
            OleInitialize(None)?;
            let result = (|| {
                // Shell file data objects supply CF_HDROP and the preferred shell formats.
                let item: IShellItem =
                    SHCreateItemFromParsingName(&HSTRING::from(display_path.as_os_str()), None)?;
                let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
                let source: IDropSource = Source.into();
                let mut effect = DROPEFFECT_NONE;
                DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect).ok()
            })();
            OleUninitialize();
            result
        })
        .map_err(crate::shelf::error)?
        .join()
        .map_err(|_| "Drag operation panicked".to_string())?
        .map_err(crate::shelf::error)
}
fn format(name: &str) -> u32 {
    let s = HSTRING::from(name);
    unsafe { RegisterClipboardFormatW(s.as_ptr()) }
}
fn hidden() -> windows_sys::Win32::Foundation::HWND {
    unsafe {
        CreateWindowExW(
            0,
            windows_sys::w!("STATIC"),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        )
    }
}
fn open(hwnd: windows_sys::Win32::Foundation::HWND) -> bool {
    for _ in 0..6 {
        if unsafe { OpenClipboard(hwnd) } != 0 {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(8))
    }
    false
}
fn bytes(kind: u32, max: usize) -> Option<Vec<u8>> {
    unsafe {
        let handle = GetClipboardData(kind);
        if handle.is_null() {
            return None;
        }
        let n = GlobalSize(handle);
        if n == 0 || n > max {
            return None;
        }
        let p = GlobalLock(handle);
        if p.is_null() {
            return None;
        }
        let b = std::slice::from_raw_parts(p.cast::<u8>(), n).to_vec();
        GlobalUnlock(handle);
        Some(b)
    }
}
fn bitmap(dib: &[u8]) -> Option<Vec<u8>> {
    let word = |i| Some(u32::from_le_bytes(dib.get(i..i + 4)?.try_into().ok()?));
    let header = word(0)?;
    if !matches!(header, 40 | 52 | 56 | 108 | 124) {
        return None;
    }
    let bits = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?);
    let colors = match word(32)? {
        0 if bits <= 8 => 1 << bits,
        n => n,
    };
    let offset = 14
        + header
        + if header == 40 && word(16)? == 3 {
            12
        } else {
            0
        };
    let offset = offset.checked_add(colors.checked_mul(4)?)?;
    if offset as usize >= dib.len() + 14 {
        return None;
    }
    let mut b = b"BM".to_vec();
    b.extend(((dib.len() + 14) as u32).to_le_bytes());
    b.extend([0; 4]);
    b.extend(offset.to_le_bytes());
    b.extend(dib);
    Some(b)
}
fn read(cfg: &crate::settings::Settings) -> Option<Capture> {
    let available = |k| unsafe { IsClipboardFormatAvailable(k) != 0 };
    if available(format("ExcludeClipboardContentFromMonitorProcessing"))
        || ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"]
            .iter()
            .any(|s| bytes(format(s), 32).is_some_and(|b| b.starts_with(&[0; 4])))
    {
        return None;
    }
    if cfg.clipboard_capture_images {
        if let Some(png) = bytes(format("PNG"), 48 << 20) {
            return Some(Capture::Image(png, image::ImageFormat::Png));
        }
        if let Some(bmp) = bytes(8, 48 << 20)
            .or_else(|| bytes(17, 48 << 20))
            .and_then(|dib| bitmap(&dib))
        {
            return Some(Capture::Image(bmp, image::ImageFormat::Bmp));
        }
    }
    if available(15) {
        if !cfg.clipboard_capture_files && !(cfg.clipboard_capture_images && snipping_owner()) {
            return None;
        }
        unsafe {
            let h = GetClipboardData(15);
            if h.is_null() {
                return None;
            }
            let n = DragQueryFileW(h, u32::MAX, null_mut(), 0);
            if !(1..=100).contains(&n) {
                return None;
            }
            let mut paths = vec![];
            for i in 0..n {
                let len = DragQueryFileW(h, i, null_mut(), 0);
                if len == 0 || len > 32767 {
                    return None;
                }
                let mut path = vec![0; len as usize + 1];
                if DragQueryFileW(h, i, path.as_mut_ptr(), len + 1) != len {
                    return None;
                }
                paths.push(PathBuf::from(std::ffi::OsString::from_wide(
                    &path[..len as usize],
                )))
            }
            return Some(Capture::Files(paths));
        }
    }
    let b = bytes(13, 524290)?;
    let words = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|x| u16::from_le_bytes([x[0], x[1]]))
        .take_while(|n| *n != 0)
        .collect::<Vec<_>>();
    Some(Capture::Text(String::from_utf16_lossy(&words)))
}

fn snipping_owner() -> bool {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
    };
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetClipboardOwner(), &mut pid);
        if pid == 0 { return false; }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() { return false; }
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 { return false; }
        let exe = String::from_utf16_lossy(&path[..len as usize]);
        matches!(exe.rsplit('\\').next().unwrap_or("").to_ascii_lowercase().as_str(), "snippingtool.exe" | "screenclippinghost.exe")
    }
}

pub fn read_text() -> Option<String> {
    let _serial = PASTE.try_lock().ok()?;
    unsafe {
        let hwnd = hidden();
        if hwnd.is_null() {
            return None;
        }
        let mut out = None;
        if open(hwnd) {
            if let Some(b) = bytes(13, 262_144) {
                let words = b
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|x| u16::from_le_bytes([x[0], x[1]]))
                    .take_while(|n| *n != 0)
                    .collect::<Vec<_>>();
                let text = String::from_utf16_lossy(&words);
                if !text.trim().is_empty() {
                    out = Some(text);
                }
            }
            CloseClipboard();
        }
        DestroyWindow(hwnd);
        out
    }
}
pub fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}
// Explicit PC copies can sync, but shouldn't reinsert a local history row.
static LOCAL_COPY: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static OWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
// Queue only single-image FileDrops until the 500 ms format burst has
// settled; a normal image file copy is still captured as a File entry.
struct DeferredDrop {
    capture: Capture,
    key: String,
    at: u32,
}
pub fn listen(app: tauri::AppHandle, ready: std::sync::mpsc::Sender<u32>) {
    let mut bursts = crate::clipboard::BurstDedup::default();
    let mut pending = std::collections::VecDeque::<DeferredDrop>::new();
    let mut timer = 0;
    unsafe {
        let hwnd = hidden();
        if hwnd.is_null() { return; }
        if AddClipboardFormatListener(hwnd) == 0 {
            DestroyWindow(hwnd);
            return;
        }
        let _ = ready.send(windows_sys::Win32::System::Threading::GetCurrentThreadId());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_CLIPBOARDUPDATE {
                let mut cfg = crate::shelf::config(&app);
                let serial = PASTE.lock().unwrap_or_else(|e| e.into_inner());
                let unified = cfg.phone_bridge_enabled && cfg.phone_auto_clipboard;
                if !(cfg.clipboard_enabled || unified) || !open(hwnd) { continue; }
                let lock = ClipboardLock;
                if OWN.load(std::sync::atomic::Ordering::Acquire) == sequence() { continue; }
                cfg.clipboard_capture_images |= unified;
                let value = read(&cfg);
                let snip = matches!(&value, Some(Capture::Files(_))) && snipping_owner();
                let seq = sequence();
                drop(lock);
                drop(serial);
                if let Some(v) = value {
                    let Some(v) = bursts.admit(v, msg.time, snip) else { continue; };
                    if unified { crate::phone_bridge::sync_pc(&app, &v, seq) }
                    if cfg.clipboard_enabled && LOCAL_COPY.load(std::sync::atomic::Ordering::Acquire) != seq {
                        if let Some(key) = crate::clipboard::BurstDedup::file_image_key(&v) {
                            if !bursts.seen_near(&key, msg.time) {
                                if pending.len() == 8 {
                                    if let Some(old) = pending.pop_front() {
                                        if !bursts.seen_near(&old.key, old.at) {
                                            crate::clipboard::capture(&app, old.capture);
                                        }
                                    }
                                }
                                pending.push_back(DeferredDrop { capture: v, key, at: msg.time });
                                if timer == 0 { timer = SetTimer(hwnd, 1, 500, None); }
                                // A timer registration failure must not lose a normal file copy.
                                if timer == 0 {
                                    while let Some(old) = pending.pop_front() {
                                        if !bursts.seen_near(&old.key, old.at) {
                                            crate::clipboard::capture(&app, old.capture);
                                        }
                                    }
                                }
                            }
                        } else {
                            crate::clipboard::capture(&app, v);
                        }
                    }
                }
            } else if msg.message == WM_TIMER && msg.wParam == timer && timer != 0 {
                // Use current tick (not delayed processing time of a format event).
                let now = windows_sys::Win32::System::SystemInformation::GetTickCount();
                while pending.front().is_some_and(|entry| now.wrapping_sub(entry.at) >= 500) {
                    if let Some(old) = pending.pop_front() {
                        if !bursts.seen_near(&old.key, old.at) {
                            crate::clipboard::capture(&app, old.capture);
                        }
                    }
                }
                if pending.is_empty() {
                    KillTimer(hwnd, timer);
                    timer = 0;
                }
            } else {
                DispatchMessageW(&msg);
            }
        }
        if timer != 0 { KillTimer(hwnd, timer); }
        RemoveClipboardFormatListener(hwnd);
        DestroyWindow(hwnd);
    }
}
// All HGLOBALs are allocated and locked before EmptyClipboard. Ownership transfers
// only after SetClipboardData succeeds; failed/unattempted allocations are freed.
struct PreparedFormats(Vec<(u32, windows_sys::Win32::Foundation::HGLOBAL)>);
impl PreparedFormats {
    fn new(formats: &[(u32, Vec<u8>)]) -> Result<Self, String> {
        let mut prepared = Self(Vec::with_capacity(formats.len()));
        for (kind, data) in formats {
            if *kind == 0 || data.is_empty() {
                return Err("Invalid clipboard format".into());
            }
            unsafe {
                let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, data.len());
                if h.is_null() {
                    return Err("Clipboard allocation failed".into());
                }
                prepared.0.push((*kind, h));
                let dst = GlobalLock(h);
                if dst.is_null() {
                    return Err("Clipboard allocation lock failed".into());
                }
                std::ptr::copy_nonoverlapping(data.as_ptr(), dst.cast(), data.len());
                GlobalUnlock(h);
            }
        }
        Ok(prepared)
    }
    fn publish(&mut self) -> Result<(), String> {
        let mut failed = false;
        for (kind, handle) in &mut self.0 {
            if unsafe { SetClipboardData(*kind, *handle) }.is_null() {
                failed = true;
            } else {
                *handle = null_mut(); // Windows owns the allocation.
            }
        }
        if failed { Err("Windows rejected a clipboard format".into()) } else { Ok(()) }
    }
}
impl Drop for PreparedFormats {
    fn drop(&mut self) {
        for (_, h) in &self.0 {
            if !h.is_null() {
                unsafe { GlobalFree(*h) };
            }
        }
    }
}
fn publish_with_rollback(
    replacement: &mut PreparedFormats,
    saved: &mut PreparedFormats,
) -> Result<(), String> {
    crate::clipboard::replace_prepared(
        || if unsafe { EmptyClipboard() } == 0 { Err("Windows clipboard is busy".into()) } else { Ok(()) },
        || replacement.publish(),
        || restore_formats(saved),
    )
}
pub fn copy(content: &Content) -> Result<(), String> {
    let mut formats = vec![];
    match content {
        Content::Text(s) => formats.push((
            13,
            s.encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )),
        Content::Files(paths) => {
            let mut bytes = vec![0u8; 20];
            bytes[0] = 20;
            bytes[16] = 1;
            for p in paths {
                bytes.extend(
                    p.as_os_str()
                        .encode_wide()
                        .chain([0])
                        .flat_map(u16::to_le_bytes),
                )
            }
            bytes.extend([0, 0]);
            formats.push((15, bytes))
        }
        Content::Image(file) => {
            let bytes = std::fs::read(file.path()).map_err(crate::shelf::error)?;
            return copy_image_bytes(&bytes);
        }
    }
    write_formats(&formats)
}

pub enum PastePayload {
    Text(String),
    Image(std::sync::Arc<Vec<u8>>, Option<std::sync::Arc<Vec<u8>>>),
}

fn image_formats_from_bytes(raw: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, String> {
    let fmt = image::guess_format(raw).map_err(crate::shelf::error)?;
    let img = crate::clipboard::decode(raw, fmt).ok_or("Clipboard image invalid or too large")?;
    let dib = to_dib(img);
    let mut formats = vec![(8, dib)];
    if raw.starts_with(b"\x89PNG") {
        formats.push((format("PNG"), raw.to_vec()));
    }
    Ok(formats)
}

pub(crate) fn to_dib(img: image::DynamicImage) -> Vec<u8> {
    let mut pixels = img.into_rgba8();
    let (w, h) = pixels.dimensions();
    image::imageops::flip_vertical_in_place(&mut pixels);
    for p in pixels.pixels_mut() {
        p.0.swap(0, 2);
    }
    let mut dib = vec![0; 40];
    dib[0..4].copy_from_slice(&40u32.to_le_bytes());
    dib[4..8].copy_from_slice(&w.to_le_bytes());
    dib[8..12].copy_from_slice(&h.to_le_bytes());
    dib[12] = 1;
    dib[14] = 32;
    dib[20..24].copy_from_slice(&(w * h * 4).to_le_bytes());
    dib.extend_from_slice(pixels.as_raw());
    dib
}

#[test]
fn png_to_bottom_up_dib() {
    let mut b = std::io::Cursor::new(vec![]);
    image::RgbImage::from_raw(1, 2, vec![1, 2, 3, 4, 5, 6])
        .unwrap()
        .write_to(&mut b, image::ImageFormat::Png)
        .unwrap();
    let formats = image_formats_from_bytes(b.get_ref()).unwrap();
    let d = &formats[0].1;
    assert_eq!(
        &d[..16],
        &[40, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0]
    );
    assert_eq!(&d[40..], &[6, 5, 4, 255, 3, 2, 1, 255]);
}

fn privacy_formats(formats: &mut Formats) {
    formats.push((format("ExcludeClipboardContentFromMonitorProcessing"), 1u32.to_le_bytes().to_vec()));
    for name in ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
        formats.push((format(name), 0u32.to_le_bytes().to_vec()));
    }
}
pub fn mirror(data: &[u8], dib: Option<&[u8]>, expected: Option<u32>, sensitive: bool) -> Result<u32, String> {
    let mut formats = if let Some(pixels) = dib {
        let mut f = vec![(8, pixels.to_vec())];
        if data.starts_with(b"\x89PNG") {
            f.push((format("PNG"), data.to_vec()));
        }
        f
    } else {
        vec![(13, std::str::from_utf8(data)
            .map_err(crate::shelf::error)?
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>())]
    };
    if sensitive { privacy_formats(&mut formats); }
    write_transaction(&formats, expected, true)
}

fn write_formats(formats: &[(u32, Vec<u8>)]) -> Result<(), String> {
    write_transaction(formats, None, false).map(|_| ())
}

fn write_transaction(formats: &[(u32, Vec<u8>)], expected: Option<u32>, suppress: bool) -> Result<u32, String> {
    let mut replacement = PreparedFormats::new(formats)?;
    let _serial = PASTE.try_lock().map_err(|_| PROTECTED)?;
    let hwnd = PasteWindow(hidden());
    if hwnd.0.is_null() || !open(hwnd.0) {
        return Err(PROTECTED.into());
    }
    let _lock = ClipboardLock;
    if expected.is_some_and(|s| s != sequence()) {
        return Err("Newer PC copy".into());
    }
    let mut saved = PreparedFormats::new(&snapshot_clipboard()?)?;
    publish_with_rollback(&mut replacement, &mut saved)?;
    let seq = sequence();
    if suppress {
        OWN.store(seq, std::sync::atomic::Ordering::Release);
    } else {
        LOCAL_COPY.store(seq, std::sync::atomic::Ordering::Release);
    }
    Ok(seq)
}

pub fn copy_image_bytes(raw: &[u8]) -> Result<(), String> {
    let formats = image_formats_from_bytes(raw)?;
    write_formats(&formats)
}

const PROTECTED: &str =
    "PC clipboard holds protected/large content \u{2014} copy from Phone Vault instead";
const SNAP_LIMIT: usize = 128 * 1024 * 1024;
type Formats = Vec<(u32, Vec<u8>)>;
struct PasteWindow(windows_sys::Win32::Foundation::HWND);
impl Drop for PasteWindow {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
        }
    }
}
struct ClipboardLock;
impl Drop for ClipboardLock {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

fn preservable(kind: u32) -> bool {
    // HGLOBAL formats only. Never serialize GDI handles or owner-display objects.
    matches!(
        kind,
        1 | 4 | 5 | 6 | 7 | 8 | 10 | 11 | 12 | 13 | 15 | 16 | 17 | 0xc000..=0xffff
    )
}
fn snapshot_clipboard() -> Result<Formats, String> {
    use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
    let mut saved = Vec::new();
    let mut kind = 0;
    let mut left = SNAP_LIMIT;
    loop {
        unsafe {
            SetLastError(0);
            kind = EnumClipboardFormats(kind);
        }
        if kind == 0 {
            if unsafe { GetLastError() } != 0 {
                return Err(PROTECTED.into());
            }
            return Ok(saved);
        }
        // Windows synthesizes CF_BITMAP for DIB sources, including PNG screenshots.
        if kind == 2
            && unsafe { IsClipboardFormatAvailable(8) != 0 || IsClipboardFormatAvailable(17) != 0 }
        {
            continue;
        }
        if !preservable(kind) {
            return Err(PROTECTED.into());
        }
        let data = bytes(kind, left).ok_or(PROTECTED)?;
        left -= data.len();
        saved.push((kind, data));
    }
}
fn restore_formats(saved: &mut PreparedFormats) -> Result<(), String> {
    if unsafe { EmptyClipboard() } == 0 {
        return Err("Could not restore PC clipboard".into());
    }
    let result = saved.publish();
    OWN.store(sequence(), std::sync::atomic::Ordering::Release);
    result.map_err(|_| "Could not restore all PC clipboard formats".into())
}
fn still_ours(before: u32, now: u32) -> bool {
    before != 0 && before == now
}
#[test]
fn clipboard_sequence_and_handle_refusal() {
    assert!(still_ours(4, 4));
    assert!(!still_ours(4, 5));
    assert!(!still_ours(0, 0));
    assert!(!preservable(2) && !preservable(14) && !preservable(0x80));
    assert!(preservable(13) && preservable(15) && preservable(0xc001));
}
static PASTE: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub fn selection_text(target: usize) -> Result<String, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let _serial = PASTE.try_lock().map_err(|_| "Clipboard busy")?;
    let hwnd = PasteWindow(hidden());
    let foreground = unsafe { GetForegroundWindow() };
    if target == 0 || target != foreground as usize { return Err("Active window changed".into()); }
    if hwnd.0.is_null() || !open(hwnd.0) {
        return Err(PROTECTED.into());
    }
    let lock = ClipboardLock;
    let saved = snapshot_clipboard()?;
    let mut restoration = PreparedFormats::new(&saved)?;
    let before = unsafe { GetClipboardSequenceNumber() };
    drop(lock);
    if !still_ours(before, unsafe { GetClipboardSequenceNumber() }) {
        return Err("Clipboard changed".into());
    }
    if foreground.is_null() || foreground != unsafe { GetForegroundWindow() } {
        return Err("Active window changed".into());
    }
    send_ctrl_key(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_C, target, before)?;
    let start = std::time::Instant::now();
    while start.elapsed() < std::time::Duration::from_millis(150) {
        let current = unsafe { GetClipboardSequenceNumber() };
        if current != before && unsafe { OpenClipboard(hwnd.0) } != 0 {
            let _lock = ClipboardLock;
            unsafe {
                let mut pid = 0;
                let mut owner = 0;
                GetWindowThreadProcessId(foreground, &mut pid);
                GetWindowThreadProcessId(GetClipboardOwner(), &mut owner);
                if pid == 0 || owner != pid || !still_ours(current, GetClipboardSequenceNumber()) {
                    return Err("Clipboard changed".into());
                }
            }
            let has_text = unsafe { IsClipboardFormatAvailable(13) } != 0;
            let selected = bytes(13, 524290);
            restore_formats(&mut restoration)?;
            if has_text && selected.is_none() {
                return Err("Selection too large or unavailable".into());
            }
            if let Some(data) = selected {
                let text = decode_selection(&data);
                if !text.trim().is_empty() {
                    return Ok(text);
                }
            }
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    // Use the original snapshot so an unrelated clipboard update cannot be sent.
    let previous = saved
        .iter()
        .find(|(kind, _)| *kind == 13)
        .ok_or("No text to send")?;
    let text = decode_selection(&previous.1);
    if text.trim().is_empty() {
        return Err("No text to send".into());
    }
    Ok(text)
}
fn decode_selection(data: &[u8]) -> String {
    let words = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| u16::from_le_bytes(*p))
        .take_while(|n| *n != 0)
        .collect::<Vec<_>>();
    String::from_utf16_lossy(&words)
}
fn wait_for_modifier_release(target: usize) -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN};
    // Global shortcut modifiers belong to the user. Don't emit synthetic key-up
    // events for physically held keys or accidentally turn Ctrl+V into Ctrl+Shift+V.
    let until = std::time::Instant::now() + std::time::Duration::from_millis(400);
    loop {
        if target == 0 || target != foreground_id() {
            return Err("Active window changed".into());
        }
        let held = unsafe {
            [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].iter()
                .any(|vk| GetAsyncKeyState(i32::from(*vk)) < 0)
        };
        if !held { break; }
        if std::time::Instant::now() >= until {
            return Err("Release the shortcut keys and try again".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
    Ok(())
}
fn send_ctrl_key(key: u16, target: usize, expected_seq: u32) -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL,
    };

    let make_key = |vk: u16, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };

    wait_for_modifier_release(target)?;
    let inputs = [make_key(VK_CONTROL, false), make_key(key, false),
                  make_key(key, true), make_key(VK_CONTROL, true)];
    unsafe {
        if target != foreground_id() || !still_ours(expected_seq, sequence()) {
            return Err("Clipboard or active window changed".into());
        }
        if SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        ) != inputs.len() as u32
        {
            return Err("Windows blocked the keyboard shortcut".into());
        }
        Ok(())
    }
}

/// Temporarily writes `payload` to the Windows clipboard (with self-suppression marker so our
/// Windows Clipboard Vault ignores it), sends `Ctrl+V` into the active window, waits ~120ms,
/// and restores the user's original Windows clipboard so normal `Ctrl+V` remains untouched.
pub fn foreground_id() -> usize {
    unsafe { GetForegroundWindow() as usize }
}
pub fn paste_restore_safe(payload: PastePayload, target: usize) -> Result<(), String> {
    wait_for_modifier_release(target)?;
    let mut formats = match payload {
        PastePayload::Text(s) => vec![(
            13,
            s.encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>(),
        )],
        PastePayload::Image(_, Some(dib)) => vec![(8, (*dib).clone())],
        PastePayload::Image(raw, None) => image_formats_from_bytes(&raw)?,
    };

    privacy_formats(&mut formats); // temporary content must never enter History or Cloud.
    let mut replacement = PreparedFormats::new(&formats)?;
    let _serial = PASTE.try_lock().map_err(|_| PROTECTED)?;
    let hwnd = PasteWindow(hidden());
    if hwnd.0.is_null() || !open(hwnd.0) {
        return Err(PROTECTED.into());
    }
    let lock = ClipboardLock;
    let mut saved = PreparedFormats::new(&snapshot_clipboard()?)?;
    if target != foreground_id() {
        return Err("Active window changed".into());
    }
    publish_with_rollback(&mut replacement, &mut saved)?;
    let ours = unsafe { GetClipboardSequenceNumber() };
    OWN.store(ours, std::sync::atomic::Ordering::Release);
    drop(lock);
    let mut cleanup = Restore {
        hwnd: &hwnd,
        saved: Some(saved),
    };
    let injected = if still_ours(ours, sequence()) && target == foreground_id() {
        send_ctrl_key(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_V, target, ours)
    } else {
        Err("Clipboard or active window changed before paste".into())
    };
    std::thread::sleep(std::time::Duration::from_millis(150));
    cleanup.finish()?;
    injected
}

// Delayed rendering may advance the sequence without changing ownership.
// Never replace a concurrent external copy. Retain the snapshot through contention.
struct Restore<'a> {
    hwnd: &'a PasteWindow,
    saved: Option<PreparedFormats>,
}
impl Restore<'_> {
    fn finish(&mut self) -> Result<(), String> {
        let Some(mut saved) = self.saved.take() else {
            return Ok(());
        };
        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(750);
        while unsafe { GetClipboardOwner() } == self.hwnd.0 {
            if std::time::Instant::now() >= deadline {
                return Err("Clipboard restore timed out; PC clipboard was held by another app".into());
            }
            if unsafe { OpenClipboard(self.hwnd.0) } == 0 {
                std::thread::sleep(std::time::Duration::from_millis(8).min(deadline.saturating_duration_since(std::time::Instant::now())));
                continue;
            }
            let _lock = ClipboardLock;
            if unsafe { GetClipboardOwner() } == self.hwnd.0 {
                return restore_formats(&mut saved);
            }
        }
        Ok(())
    }
}
impl Drop for Restore<'_> {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

#[test]
fn dib() {
    assert!(bitmap(&[0; 12]).is_none());
    let mut b = std::io::Cursor::new(vec![]);
    image::RgbImage::new(10, 20)
        .write_to(&mut b, image::ImageFormat::Bmp)
        .unwrap();
    let result = bitmap(&b.get_ref()[14..]).unwrap();
    assert_eq!(image::load_from_memory(&result).unwrap().height(), 20)
}
