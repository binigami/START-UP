//! Local Win32 process, publisher launch, and folder picker adapter.
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
fn system32(exe: &str) -> Result<PathBuf, String> {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut wide = [0u16; 32768];
    let n = unsafe { GetSystemDirectoryW(wide.as_mut_ptr(), wide.len() as u32) } as usize;
    if n == 0 || n >= wide.len() {
        return Err("Could not locate the Windows system folder.".into());
    }
    use std::os::windows::ffi::OsStringExt;
    Ok(PathBuf::from(std::ffi::OsString::from_wide(&wide[..n])).join(exe))
}
pub(crate) fn user_engine_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("START-UP").join("engines"))
}
pub(crate) fn hidden(cmd: &mut Command) -> &mut Command {
    cmd.creation_flags(0x08000000).stdin(Stdio::null())
}
pub(crate) fn winget() -> Option<PathBuf> {
    let p =
        PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Microsoft/WindowsApps/winget.exe");
    p.exists().then_some(p)
}
pub fn download(url: &str, headers: &Path, dest: &Path, max: u64) -> Result<Child, String> {
    let exe = system32("curl.exe")?;
    let mut cmd = Command::new(exe);
    hidden(&mut cmd);
    // -q must be the first flag: never load a user curlrc, implicit proxy auth, or redirects.
    cmd.args([
        "-q",
        "--silent",
        "--show-error",
        "--fail",
        "--proto",
        "=https",
        "--proto-redir",
        "=https",
        "--tlsv1.2",
        "--connect-timeout",
        "15",
        "--max-time",
        "900",
        "--speed-time",
        "30",
        "--speed-limit",
        "1024",
        "--max-redirs",
        "0",
        "--max-filesize",
        &max.to_string(),
        "--dump-header",
    ])
    .arg(headers)
    .arg("--output")
    .arg(dest)
    .arg("--")
    .arg(url);
    cmd.stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            format!(
                "Windows could not start its download tool: {e}. Use the official download page."
            )
        })
}
pub fn package(action: &str) -> Result<Child, String> {
    let bin = winget().ok_or(
        "WinGet was not found. Choose Open Official Download, install LibreOffice, then Re-check.",
    )?;
    let mut cmd = Command::new(bin);
    hidden(&mut cmd);
    match action {
        "install" | "update" => {
            cmd.args([
                "install",
                "-e",
                "--id",
                "TheDocumentFoundation.LibreOffice",
                "--source",
                "winget",
                "--silent",
                "--accept-package-agreements",
                "--accept-source-agreements",
                "--disable-interactivity",
            ]);
            if action == "update" {
                cmd.arg("--force");
            }
        }
        "uninstall" => {
            cmd.args([
                "uninstall",
                "-e",
                "--id",
                "TheDocumentFoundation.LibreOffice",
                "--silent",
                "--disable-interactivity",
            ]);
        }
        _ => return Err("Unknown application action.".into()),
    }
    cmd.stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| {
            format!("Windows App Installer did not start: {e}. Use the official download page.")
        })
}
pub(crate) fn official(page: &str) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let wide = |s: &str| {
        OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<_>>()
    };
    let op = wide("open");
    let uri = wide(page);
    let p = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            uri.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if p as isize <= 32 {
        Err("Windows could not open the publisher page in your browser.".into())
    } else {
        Ok(())
    }
}
/// Keep the downloaded archive read-only until decompression completes.
pub(crate) fn archive_handle(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(path)
}
pub(crate) fn choose_folder(w: &tauri::WebviewWindow) -> Result<Option<PathBuf>, String> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
    let hwnd = w.hwnd().map_err(|e| e.to_string())?.0;
    let title: Vec<u16> = "Choose storage for START-UP engines (a dedicated subfolder is used)\0"
        .encode_utf16()
        .collect();
    let mut display = [0u16; 260];
    let mut path = vec![0u16; 32768];
    let dlg = BROWSEINFOW {
        hwndOwner: hwnd,
        pszDisplayName: display.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..Default::default()
    };
    let item = unsafe { SHBrowseForFolderW(&dlg) };
    if item.is_null() {
        return Ok(None);
    }
    let ok = unsafe { SHGetPathFromIDListEx(item, path.as_mut_ptr(), path.len() as u32, 0) };
    unsafe { CoTaskMemFree(item.cast()) };
    if ok == 0 {
        return Err("Windows could not resolve this folder.".into());
    }
    let n = path
        .iter()
        .position(|v| *v == 0)
        .ok_or("Invalid folder path.")?;
    Ok(Some(PathBuf::from(std::ffi::OsString::from_wide(
        &path[..n],
    ))))
}
