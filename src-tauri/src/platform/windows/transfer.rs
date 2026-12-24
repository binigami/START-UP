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
    if available(15) {
        if !cfg.clipboard_capture_files {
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
    if cfg.clipboard_capture_images {
        if let Some(png) = bytes(format("PNG"), 48 << 20) {
            return Some(Capture::Image(png, image::ImageFormat::Png));
        }
        if let Some(dib) = bytes(8, 48 << 20).or_else(|| bytes(17, 48 << 20)) {
            return Some(Capture::Image(bitmap(&dib)?, image::ImageFormat::Bmp));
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
pub fn listen(app: tauri::AppHandle, ready: std::sync::mpsc::Sender<u32>) {
    unsafe {
        let hwnd = hidden();
        if hwnd.is_null() {
            return;
        }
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
                if !(cfg.clipboard_enabled || unified) || !open(hwnd) {
                    continue;
                }
                let lock = ClipboardLock;
                if OWN.load(std::sync::atomic::Ordering::Acquire) == sequence() {
                    continue;
                }
                cfg.clipboard_capture_images |= unified;
                let value = read(&cfg);
                let seq = sequence();
                drop(lock);
                drop(serial);
                if let Some(v) = value {
                    if unified {
                        crate::phone_bridge::sync_pc(&app, &v, seq)
                    }
                    if cfg.clipboard_enabled
                        && LOCAL_COPY.load(std::sync::atomic::Ordering::Acquire) != seq
                    {
                        crate::clipboard::capture(&app, v)
                    }
                }
            } else {
                DispatchMessageW(&msg);
            }
        }
        RemoveClipboardFormatListener(hwnd);
        DestroyWindow(hwnd);
    }
}
fn put(kind: u32, data: &[u8]) -> bool {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, data.len());
        if h.is_null() {
            return false;
        }
        let dst = GlobalLock(h);
        if !dst.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), dst.cast(), data.len());
            GlobalUnlock(h);
            if !SetClipboardData(kind, h).is_null() {
                return true;
            }
        }
        GlobalFree(h);
        false
    }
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
    let img = image::load_from_memory(raw).map_err(crate::shelf::error)?;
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

pub fn mirror(data: &[u8], dib: Option<&[u8]>, expected: Option<u32>) -> Result<u32, String> {
    let text;
    let (kind, bytes) = if let Some(pixels) = dib {
        (8, pixels)
    } else {
        text = std::str::from_utf8(data)
            .map_err(crate::shelf::error)?
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        (13, text.as_slice())
    };
    let _serial = PASTE.lock().map_err(|_| PROTECTED)?;
    let hwnd = PasteWindow(hidden());
    if hwnd.0.is_null() || !open(hwnd.0) {
        return Err(PROTECTED.into());
    }
    let _lock = ClipboardLock;
    if expected.is_some_and(|s| s != sequence()) {
        return Err("Newer PC copy".into());
    }
    if unsafe { EmptyClipboard() } == 0 || !put(kind, bytes) {
        return Err("Clipboard write failed".into());
    }
    let seq = sequence();
    OWN.store(seq, std::sync::atomic::Ordering::Release);
    Ok(seq)
}

fn write_formats(formats: &[(u32, Vec<u8>)]) -> Result<(), String> {
    unsafe {
        let hwnd = hidden();
        if hwnd.is_null() {
            return Err("Clipboard window unavailable".into());
        }
        let mut ok = false;
        if open(hwnd) {
            if EmptyClipboard() != 0 {
                ok = formats.iter().all(|(k, b)| put(*k, b));
            }
            LOCAL_COPY.store(
                GetClipboardSequenceNumber(),
                std::sync::atomic::Ordering::Release,
            );
            CloseClipboard();
        }
        DestroyWindow(hwnd);
        if ok {
            Ok(())
        } else {
            Err("Windows clipboard is busy".into())
        }
    }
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
fn restore_formats(saved: &Formats) -> Result<(), String> {
    if unsafe { EmptyClipboard() } == 0 {
        return Err("Could not restore PC clipboard".into());
    }
    let mut ok = true;
    for (k, data) in saved {
        ok &= put(*k, data);
    }
    OWN.store(
        unsafe { GetClipboardSequenceNumber() },
        std::sync::atomic::Ordering::Release,
    );
    if ok {
        Ok(())
    } else {
        Err("Could not restore all PC clipboard formats".into())
    }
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
pub fn selection_text() -> Result<String, String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let _serial = PASTE.try_lock().map_err(|_| "Clipboard busy")?;
    let hwnd = PasteWindow(hidden());
    let foreground = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() || !open(hwnd.0) {
        return Err(PROTECTED.into());
    }
    let lock = ClipboardLock;
    let saved = snapshot_clipboard()?;
    let before = unsafe { GetClipboardSequenceNumber() };
    drop(lock);
    if !still_ours(before, unsafe { GetClipboardSequenceNumber() }) {
        return Err("Clipboard changed".into());
    }
    if foreground.is_null() || foreground != unsafe { GetForegroundWindow() } {
        return Err("Active window changed".into());
    }
    send_ctrl_key(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_C)?;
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
            restore_formats(&saved)?;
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
pub(super) fn send_ctrl_v() -> Result<(), String> {
    send_ctrl_key(windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_V)
}
fn send_ctrl_key(key: u16) -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        VK_CONTROL, VK_LMENU, VK_LSHIFT, VK_MENU, VK_RMENU, VK_RSHIFT, VK_SHIFT,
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

    let mut inputs = Vec::with_capacity(10);
    unsafe {
        // Release modifier keys from the global shortcut before issuing plain copy or paste.
        for vk in [VK_LSHIFT, VK_RSHIFT, VK_SHIFT, VK_LMENU, VK_RMENU, VK_MENU] {
            if GetAsyncKeyState(i32::from(vk)) < 0 {
                inputs.push(make_key(vk, true));
            }
        }
        let ctrl_held = GetAsyncKeyState(i32::from(VK_CONTROL)) < 0;
        if !ctrl_held {
            inputs.push(make_key(VK_CONTROL, false));
        }
        inputs.push(make_key(key, false));
        inputs.push(make_key(key, true));
        if !ctrl_held {
            inputs.push(make_key(VK_CONTROL, true));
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
pub fn paste_restore_safe(payload: PastePayload) -> Result<(), String> {
    let formats = match payload {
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

    let _serial = PASTE.lock().map_err(|_| PROTECTED)?;
    let hwnd = PasteWindow(hidden());
    if hwnd.0.is_null() || !open(hwnd.0) {
        return Err(PROTECTED.into());
    }
    let lock = ClipboardLock;
    let saved = snapshot_clipboard()?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err(PROTECTED.into());
    }
    let marker = format("ExcludeClipboardContentFromMonitorProcessing");
    if marker == 0
        || !put(marker, &1u32.to_le_bytes())
        || !formats.iter().all(|(k, data)| put(*k, data))
    {
        restore_formats(&saved)?;
        return Err("Temporary clipboard write failed".into());
    }
    let ours = unsafe { GetClipboardSequenceNumber() };
    OWN.store(ours, std::sync::atomic::Ordering::Release);
    drop(lock);
    let mut cleanup = Restore {
        hwnd: &hwnd,
        saved: Some(saved),
    };
    let injected = if still_ours(ours, unsafe { GetClipboardSequenceNumber() }) {
        send_ctrl_v()
    } else {
        Err("Clipboard changed before paste".into())
    };
    std::thread::sleep(std::time::Duration::from_millis(150));
    cleanup.finish()?;
    injected
}

// Delayed rendering may advance the sequence without changing ownership.
// Never replace a concurrent external copy. Retain the snapshot through contention.
struct Restore<'a> {
    hwnd: &'a PasteWindow,
    saved: Option<Formats>,
}
impl Restore<'_> {
    fn finish(&mut self) -> Result<(), String> {
        let Some(saved) = self.saved.take() else {
            return Ok(());
        };
        while unsafe { GetClipboardOwner() } == self.hwnd.0 {
            if !open(self.hwnd.0) {
                continue;
            }
            let _lock = ClipboardLock;
            if unsafe { GetClipboardOwner() } == self.hwnd.0 {
                return restore_formats(&saved);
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
