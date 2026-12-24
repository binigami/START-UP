use super::{err, Path, PathBuf, WebviewWindow};
use std::{
    ffi::{OsStr, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    process::Command,
};
use windows_sys::Win32::{
    System::Com::CoTaskMemFree,
    UI::{Controls::Dialogs::*, Shell::*},
};
fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
pub(super) fn local_drive(p: &Path) -> Result<(), String> {
    use std::path::{Component, Prefix};
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    let c = match p.components().next() {
        Some(Component::Prefix(k)) => match k.kind() {
            Prefix::Disk(c) | Prefix::VerbatimDisk(c) => c,
            _ => return Err("Network/device paths are not supported.".into()),
        },
        _ => return Err("Choose a local drive.".into()),
    };
    if !matches!(
        unsafe { GetDriveTypeW([u16::from(c), 58, 92, 0].as_ptr()) },
        2 | 3 | 5 | 6
    ) {
        return Err("Choose a local drive.".into());
    }
    Ok(())
}
pub(super) fn pick(w: &WebviewWindow, folder: bool) -> Result<Option<PathBuf>, String> {
    let hwnd = w.hwnd().map_err(err)?.0;
    let mut buf = vec![0u16; 32768];
    if folder {
        let title = wide("Choose a launcher folder");
        let mut display = [0u16; 260];
        let bi = BROWSEINFOW {
            hwndOwner: hwnd,
            pszDisplayName: display.as_mut_ptr(),
            lpszTitle: title.as_ptr(),
            ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
            ..Default::default()
        };
        let id = unsafe { SHBrowseForFolderW(&bi) };
        if id.is_null() {
            return Ok(None);
        }
        let ok = unsafe { SHGetPathFromIDListEx(id, buf.as_mut_ptr(), buf.len() as u32, 0) };
        unsafe { CoTaskMemFree(id.cast()) };
        if ok == 0 {
            return Err("Could not locate that folder.".into());
        }
    } else {
        let filter = wide("Windows application (*.exe)\0*.exe\0");
        let mut item = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: hwnd,
            lpstrFilter: filter.as_ptr(),
            lpstrFile: buf.as_mut_ptr(),
            nMaxFile: buf.len() as u32,
            nFilterIndex: 1,
            Flags: OFN_EXPLORER
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR
                | OFN_DONTADDTORECENT,
            ..Default::default()
        };
        if unsafe { GetOpenFileNameW(&mut item) } == 0 {
            let e = unsafe { CommDlgExtendedError() };
            return if e == 0 {
                Ok(None)
            } else {
                Err(format!("Windows picker error {e:#x}"))
            };
        }
    }
    let n = buf
        .iter()
        .position(|c| *c == 0)
        .ok_or("Invalid file picker result.")?;
    Ok(Some(OsString::from_wide(&buf[..n]).into()))
}
pub(super) fn open(p: &Path, folder: bool) -> Result<(), String> {
    if !folder {
        return Command::new(p).spawn().map(|_| ()).map_err(err);
    }
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(p).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    } as isize;
    if result <= 32 {
        Err(format!("Windows could not open this folder ({result})."))
    } else {
        Ok(())
    }
}
pub(crate) fn downloads_dir() -> Result<PathBuf, String> {
    known(&FOLDERID_Downloads)
}

fn known(guid: &windows_sys::core::GUID) -> Result<PathBuf, String> {
    let mut path = std::ptr::null_mut();
    let hr = unsafe { SHGetKnownFolderPath(guid, 0, std::ptr::null_mut(), &mut path) };
    if hr < 0 || path.is_null() {
        return Err("System folder could not be located.".into());
    }
    let mut n = 0;
    unsafe {
        while *path.add(n) != 0 {
            n += 1;
        }
        let p = OsString::from_wide(std::slice::from_raw_parts(path, n));
        CoTaskMemFree(path.cast());
        Ok(p.into())
    }
}
pub(super) fn builtin(k: &str) -> Result<(), String> {
    let mut cmd = match k {
        "this_pc" => {
            let mut c = Command::new(known(&FOLDERID_Windows)?.join("explorer.exe"));
            c.arg("shell:MyComputerFolder");
            c
        }
        "task_manager" => Command::new(known(&FOLDERID_System)?.join("Taskmgr.exe")),
        "browser" => {
            let mut buf = vec![0u16; 32768];
            let mut count = buf.len() as u32;
            let hr = unsafe {
                AssocQueryStringW(
                    ASSOCF_IS_PROTOCOL,
                    ASSOCSTR_EXECUTABLE,
                    wide("https").as_ptr(),
                    wide("open").as_ptr(),
                    buf.as_mut_ptr(),
                    &mut count,
                )
            };
            if hr != 0 || count < 2 || count as usize > buf.len() {
                return Err(
                    "Windows has no usable default browser. Set one in Default apps.".into(),
                );
            }
            let exe = PathBuf::from(OsString::from_wide(&buf[..count as usize - 1]));
            let mut c = Command::new(super::checked(&exe, false)?);
            c.arg("about:blank");
            c
        }
        _ => return Err("Unknown local action.".into()),
    };
    cmd.spawn().map(|_| ()).map_err(err)
}

/// Opens a strictly validated `http://` or `https://` URL in the default Windows browser.
pub(super) fn open_url(url: &str) -> Result<(), String> {
    let mut buf = vec![0u16; 32768];
    let mut count = buf.len() as u32;
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_IS_PROTOCOL,
            ASSOCSTR_EXECUTABLE,
            wide("https").as_ptr(),
            wide("open").as_ptr(),
            buf.as_mut_ptr(),
            &mut count,
        )
    };
    if hr == 0 && count >= 2 && (count as usize) <= buf.len() {
        let exe = PathBuf::from(OsString::from_wide(&buf[..count as usize - 1]));
        if let Ok(checked_exe) = super::checked(&exe, false) {
            return Command::new(checked_exe)
                .arg(url)
                .spawn()
                .map(|_| ())
                .map_err(err);
        }
    }
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    } as isize;
    if result <= 32 {
        Err(format!("Windows could not open link ({result})."))
    } else {
        Ok(())
    }
}
