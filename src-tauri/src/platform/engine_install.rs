//! Platform-neutral interface for optional local engine installation.
use std::{
    path::Path,
    process::{Command, Stdio},
};
pub const MEDIA_PAGE: &str = "https://www.gyan.dev/ffmpeg/builds/";
pub const OFFICE_PAGE: &str = "https://www.libreoffice.org/download/";

#[cfg(windows)]
pub(crate) use super::windows::engine_install::{
    archive_handle, choose_folder, download, package, user_engine_dir, winget,
};
#[cfg(windows)]
use super::windows::engine_install::{hidden, official as open_publisher};
#[cfg(not(windows))]
pub(crate) use fallback::{
    archive_handle, choose_folder, download, package, user_engine_dir, winget,
};
#[cfg(not(windows))]
use fallback::{hidden, open_publisher};

pub fn official(page: &str) -> Result<(), String> {
    if page != MEDIA_PAGE && page != OFFICE_PAGE {
        return Err("Unknown publisher.".into());
    }
    open_publisher(page)
}
pub fn version(exe: &Path, media: bool) -> Option<String> {
    use std::{
        fs, thread,
        time::{Duration, Instant},
    };
    // Redirect bounded output to a private temp file, never PIPE-wait a blocked child.
    let log = tempfile::NamedTempFile::new().ok()?;
    let mut cmd = Command::new(exe);
    if media {
        cmd.arg("-version");
    } else {
        cmd.arg("--version");
    }
    let mut p = hidden(&mut cmd)
        .stdout(log.reopen().ok()?)
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let began = Instant::now();
    loop {
        match p.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(None)
                if began.elapsed() < Duration::from_secs(3)
                    && fs::metadata(log.path()).ok()?.len() < 1024 * 1024 =>
            {
                thread::sleep(Duration::from_millis(30))
            }
            _ => {
                let _ = p.kill();
                let _ = p.wait();
                return None;
            }
        }
    }
    if fs::metadata(log.path()).ok()?.len() > 1024 * 1024 {
        return None;
    }
    let content = fs::read(log.path()).ok()?;
    let text = String::from_utf8_lossy(&content);
    let mut words = text.split_whitespace();
    if media {
        if !words
            .next()?
            .eq_ignore_ascii_case(exe.file_stem()?.to_str()?)
            || words.next()? != "version"
        {
            return None;
        }
    } else if words.next()? != "LibreOffice" {
        return None;
    }
    let token = words.next()?;
    if token.len() > 128 || token.chars().any(char::is_control) {
        return None;
    }
    Some(token.to_owned())
}

#[cfg(not(windows))]
mod fallback {
    use super::*;
    use std::{path::PathBuf, process::Child};
    pub(crate) fn archive_handle(path: &Path) -> std::io::Result<std::fs::File> {
        std::fs::File::open(path)
    }
    pub(crate) fn choose_folder(_: &tauri::WebviewWindow) -> Result<Option<PathBuf>, String> {
        Err("Choose a folder from the Windows desktop app.".into())
    }
    pub(crate) fn download(_: &str, _: &Path, _: &Path, _: u64) -> Result<Child, String> {
        Err("The Media Engine installer is available in the Windows desktop app.".into())
    }
    pub(crate) fn package(_: &str) -> Result<Child, String> {
        Err("WinGet was not found. Choose Open Official Download, install LibreOffice, then Re-check.".into())
    }
    pub(crate) fn hidden(cmd: &mut Command) -> &mut Command {
        cmd.stdin(Stdio::null())
    }
    pub(crate) fn open_publisher(_: &str) -> Result<(), String> {
        Err("Open the publisher page on the Windows desktop.".into())
    }
    pub(crate) fn user_engine_dir() -> Option<PathBuf> {
        None
    }
    pub(crate) fn winget() -> Option<PathBuf> {
        None
    }
}
