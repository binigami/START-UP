//! Owned native pickers and Explorer operations. Call pickers on the main thread.
use crate::platform::dialog::Kind;
use std::path::{Path, PathBuf};
use tauri::WebviewWindow;
pub(crate) fn pick(w: &WebviewWindow, k: Kind) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::{Controls::Dialogs::*, Shell::*},
    };
    let hwnd = w.hwnd().map_err(|e| e.to_string())?.0;
    let mut buffer = vec![0u16; 32768];
    if matches!(k, Kind::Output | Kind::PhoneSaveFolder) {
        let title_str = if matches!(k, Kind::PhoneSaveFolder) {
            "Choose a local folder for received phone files\0"
        } else {
            "Choose a local conversion output folder\0"
        };
        let title: Vec<u16> = title_str.encode_utf16().collect();
        let mut display = vec![0u16; 260];
        let browse = BROWSEINFOW {
            hwndOwner: hwnd,
            pszDisplayName: display.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..Default::default()
        };
        let pidl = unsafe { SHBrowseForFolderW(&browse) };
        if pidl.is_null() {
            return Ok(None);
        }
        let ok =
            unsafe { SHGetPathFromIDListEx(pidl, buffer.as_mut_ptr(), buffer.len() as u32, 0) };
        unsafe { CoTaskMemFree(pidl.cast()) };
        if ok == 0 {
            return Err("Cannot resolve selected folder.".into());
        }
    } else {
        let filter: Vec<u16> = if matches!(k, Kind::Ffmpeg) {
            "FFmpeg (ffmpeg.exe)\0ffmpeg.exe\0\0"
        } else {
            "LibreOffice (soffice.exe)\0soffice.exe\0\0"
        }
        .encode_utf16()
        .collect();
        let mut dlg = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: hwnd,
            lpstrFilter: filter.as_ptr(),
            nFilterIndex: 1,
            lpstrFile: buffer.as_mut_ptr(),
            nMaxFile: buffer.len() as u32,
            Flags: OFN_EXPLORER
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR
                | OFN_DONTADDTORECENT,
            ..Default::default()
        };
        if unsafe { GetOpenFileNameW(&mut dlg) } == 0 {
            let code = unsafe { CommDlgExtendedError() };
            return if code == 0 {
                Ok(None)
            } else {
                Err(format!("File picker failed: {code:#x}"))
            };
        }
    }
    let n = buffer
        .iter()
        .position(|c| *c == 0)
        .ok_or("Invalid picker response")?;
    Ok(Some(std::ffi::OsString::from_wide(&buffer[..n]).into()))
}
pub(crate) fn shell_open(p: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let path: Vec<u16> = crate::converter::paths::external_path(p)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let verb: Vec<u16> = "open\0".encode_utf16().collect();
    let ret = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    } as isize;
    if ret <= 32 {
        Err(format!("Windows could not open this item (code {ret})."))
    } else {
        Ok(())
    }
}
pub(crate) fn reveal(p: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{ILCreateFromPathW, SHOpenFolderAndSelectItems},
    };
    let text: Vec<u16> = crate::converter::paths::external_path(p)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let pidl = unsafe { ILCreateFromPathW(text.as_ptr()) };
    if pidl.is_null() {
        return Err("Cannot locate result in Explorer.".into());
    }
    let hr = unsafe { SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0) };
    unsafe { CoTaskMemFree(pidl.cast()) };
    if hr < 0 {
        Err(format!("Reveal in Explorer failed: {hr:#x}"))
    } else {
        Ok(())
    }
}
pub(crate) fn select_file(window: &WebviewWindow) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    let filter: Vec<u16> = "Video files (*.mp4;*.webm)\0*.mp4;*.webm\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Choose a local wallpaper video\0".encode_utf16().collect();
    let mut result = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: result.as_mut_ptr(),
        nMaxFile: result.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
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

pub(crate) fn pick_startskin(window: &WebviewWindow) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    let filter: Vec<u16> = "Start Up Skin Pack (*.startskin)\0*.startskin\0\0"
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Import a .startskin pack\0".encode_utf16().collect();
    let mut result = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: result.as_mut_ptr(),
        nMaxFile: result.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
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

pub(crate) fn pick_wallpaper_media(window: &WebviewWindow) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    let filter: Vec<u16> =
        "Wallpaper Media (*.mp4;*.webm;*.gif;*.webp;*.png;*.jpg;*.jpeg)\0*.mp4;*.webm;*.gif;*.webp;*.png;*.jpg;*.jpeg\0\0"
            .encode_utf16()
            .collect();
    let title: Vec<u16> = "Choose a local wallpaper video or image\0"
        .encode_utf16()
        .collect();
    let mut result = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: result.as_mut_ptr(),
        nMaxFile: result.len() as u32,
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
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

fn sanitize_suggested_startskin_name(raw: &str) -> String {
    let mut clean: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    clean = clean.trim_matches(|c| c == '.' || c == ' ' || c == '-').to_string();
    if clean.is_empty() {
        clean = "custom-skin".to_string();
    }
    if clean.len() > 64 {
        clean.truncate(64);
    }
    if !clean.to_ascii_lowercase().ends_with(".startskin") {
        clean.push_str(".startskin");
    }
    clean
}

fn validate_local_save_target(raw: PathBuf) -> Result<PathBuf, String> {
    use crate::platform::windows::storage::{linked, local_drive};
    use std::path::Component;

    let mut path = raw;
    let has_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("startskin"));
    if !has_ext {
        let mut os = path.into_os_string();
        os.push(".startskin");
        path = PathBuf::from(os);
    }

    if !path.is_absolute() {
        return Err("Choose an absolute local path to save the .startskin pack.".into());
    }
    local_drive(&path)?;

    let mut walked = PathBuf::new();
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err("Save path must not contain parent directory traversal.".into());
        }
        walked.push(comp);
        if matches!(comp, Component::Normal(_)) {
            if let Ok(meta) = std::fs::symlink_metadata(&walked) {
                if linked(&meta) {
                    return Err(
                        "Cannot export .startskin to a symlink, junction, or cloud placeholder path."
                            .into(),
                    );
                }
            }
        }
    }

    let parent = path
        .parent()
        .ok_or_else(|| "Save path has no parent directory.".to_string())?;
    let parent_meta = std::fs::symlink_metadata(parent)
        .map_err(|e| format!("Save directory is unavailable: {e}"))?;
    if !parent_meta.is_dir() || linked(&parent_meta) {
        return Err("Save directory must be a real local folder.".into());
    }

    Ok(path)
}

pub(crate) fn save_startskin(
    window: &WebviewWindow,
    suggested_filename: &str,
) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    let filter: Vec<u16> = "Start Up Skin Pack (*.startskin)\0*.startskin\0\0"
        .encode_utf16()
        .collect();
    let def_ext: Vec<u16> = "startskin\0".encode_utf16().collect();
    let title: Vec<u16> = "Export .startskin pack\0".encode_utf16().collect();
    let mut result = vec![0u16; 32768];
    let suggested: Vec<u16> = sanitize_suggested_startskin_name(suggested_filename)
        .encode_utf16()
        .collect();
    let copy_len = suggested.len().min(result.len().saturating_sub(1));
    result[..copy_len].copy_from_slice(&suggested[..copy_len]);
    let mut dialog = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        nFilterIndex: 1,
        lpstrFile: result.as_mut_ptr(),
        nMaxFile: result.len() as u32,
        lpstrTitle: title.as_ptr(),
        lpstrDefExt: def_ext.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | OFN_OVERWRITEPROMPT
            | OFN_HIDEREADONLY
            | OFN_NOCHANGEDIR
            | OFN_DONTADDTORECENT,
        ..Default::default()
    };
    if unsafe { GetSaveFileNameW(&mut dialog) } == 0 {
        let code = unsafe { CommDlgExtendedError() };
        return if code == 0 {
            Ok(None)
        } else {
            Err(format!("Save file picker: Windows error {code:#x}"))
        };
    }
    let n = result
        .iter()
        .position(|&x| x == 0)
        .ok_or("Invalid picker response.")?;
    let chosen: PathBuf = std::ffi::OsString::from_wide(&result[..n]).into();
    Ok(Some(validate_local_save_target(chosen)?))
}
