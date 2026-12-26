//! Follow only release aliases and release packages on the Windows build publisher's HTTPS host.
use super::{
    store::{cancelled, MAX_ARCHIVE, R},
    Progress,
};
use crate::platform::engine_install as os;
use std::{
    fs,
    io::Read,
    path::Path,
    process::Child,
    sync::{atomic::AtomicBool, mpsc},
    thread,
    time::{Duration, Instant},
};
pub(super) const BASE: &str = "https://www.gyan.dev/ffmpeg/builds/";
pub(super) fn allowed(s: &str, hash: bool) -> bool {
    let Some(path) = s.strip_prefix(BASE) else {
        return false;
    };
    let Some(path) = (if hash {
        path.strip_suffix(".sha256")
    } else {
        Some(path)
    }) else {
        return false;
    };
    if path == "ffmpeg-release-essentials.zip" {
        return true;
    }
    let Some(v) = path
        .strip_prefix("packages/ffmpeg-")
        .and_then(|v| v.strip_suffix("-essentials_build.zip"))
    else {
        return false;
    };
    !v.is_empty()
        && v.len() <= 64
        && v.as_bytes()[0].is_ascii_digit()
        && v.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}
#[derive(Default)]
struct Header {
    status: u16,
    location: Option<String>,
    size: Option<u64>,
}
fn header(path: &Path) -> R<Header> {
    if fs::metadata(path).map_or(0, |m| m.len()) > 128 * 1024 {
        return Err("Invalid server headers.".into());
    }
    let s = fs::read_to_string(path).unwrap_or_default();
    let mut h = Header::default();
    for line in s.lines() {
        let line = line.trim_end_matches('\r');
        if line.starts_with("HTTP/") {
            h = Header {
                status: line
                    .split_whitespace()
                    .nth(1)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0),
                ..Default::default()
            };
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.eq_ignore_ascii_case("location") {
                h.location = Some(v.trim().to_string())
            } else if k.eq_ignore_ascii_case("content-length") {
                h.size = v.trim().parse().ok()
            }
        }
    }
    Ok(h)
}
fn stop(p: &mut Child) {
    let _ = p.kill();
    let _ = p.wait();
}
fn checked_size(count: u64, announced: Option<u64>, max: u64) -> R<()> {
    if count == 0 || count > max || announced.is_some_and(|v| v != count) {
        Err("The file was incomplete or too large. Nothing was installed.".into())
    } else {
        Ok(())
    }
}
pub(super) fn get(
    dir: &Path,
    out: &Path,
    hash: bool,
    c: &AtomicBool,
    send: &impl Fn(Progress),
) -> R<()> {
    get_with(dir, out, hash, c, send, os::download)
}
fn get_with(
    dir: &Path,
    out: &Path,
    hash: bool,
    c: &AtomicBool,
    send: &impl Fn(Progress),
    start: impl Fn(&str, &Path, &Path, u64) -> R<Child>,
) -> R<()> {
    let max = if hash { 4096 } else { MAX_ARCHIVE };
    let suffix = if hash { ".sha256" } else { "" };
    let mut url = format!("{BASE}ffmpeg-release-essentials.zip{suffix}");
    let headers = dir.join("headers");
    for _ in 0..4 {
        cancelled(c)?;
        if !allowed(&url, hash) {
            return Err("The publisher redirected outside the approved release location. Nothing was installed.".into());
        }
        for p in [&headers, out] {
            match fs::remove_file(p) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e.to_string()),
            }
        }
        let mut child = start(&url, &headers, out, max)?;
        let began = Instant::now();
        let status = loop {
            if let Err(e) = cancelled(c) {
                stop(&mut child);
                return Err(e);
            }
            let n = fs::metadata(out).map_or(0, |m| m.len());
            let h = match header(&headers) {
                Ok(v) => v,
                Err(e) => {
                    stop(&mut child);
                    return Err(e);
                }
            };
            if n > max || h.size.is_some_and(|t| t > max) {
                stop(&mut child);
                return Err("The release exceeds the size limit. Nothing was installed.".into());
            }
            if !hash && h.status == 200 {
                let speed = (n as f64 / began.elapsed().as_secs_f64().max(0.001)) as u64;
                let mut p = Progress::new(
                    "ffmpeg",
                    "downloading",
                    "Downloading the Media Engine from its publisher.",
                );
                p.downloaded = n;
                p.total = h.size;
                p.speed = (speed > 0).then_some(speed);
                p.eta = p.total.and_then(|t| t.saturating_sub(n).checked_div(speed));
                send(p);
            }
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) => (),
                Err(e) => {
                    stop(&mut child);
                    return Err(e.to_string());
                }
            }
            thread::sleep(Duration::from_millis(140));
        };
        let h = header(&headers)?;
        if !status.success() {
            return Err("Download was blocked, interrupted, or timed out. Check your connection and security notifications, then Retry.".into());
        }
        if matches!(h.status, 301 | 302 | 303 | 307 | 308) {
            let next = h
                .location
                .ok_or("The publisher did not provide a redirect location.")?;
            url = if next.starts_with("/ffmpeg/builds/") {
                format!("https://www.gyan.dev{next}")
            } else {
                next
            };
            continue;
        }
        if h.status != 200 {
            return Err(format!(
                "Publisher returned HTTP {}. Nothing was installed.",
                h.status
            ));
        }
        let bytes = fs::metadata(out).map_err(|e| e.to_string())?.len();
        checked_size(bytes, h.size, max)?;
        if !hash && h.size.is_none() {
            return Err(
                "The publisher did not report the archive length. Retry for a verifiable download."
                    .into(),
            );
        }
        return Ok(());
    }
    Err("The publisher sent too many redirects. No engine was installed.".into())
}
#[derive(Clone, PartialEq)]
struct PackageTick {
    stage: &'static str,
    message: &'static str,
    bytes: Option<(u64, u64)>,
}
fn win_size(value: &str, unit: &str) -> Option<u64> {
    let n = value.parse::<f64>().ok()?;
    let multiplier = match unit
        .trim_matches(|c: char| !c.is_ascii_alphabetic())
        .to_ascii_lowercase()
        .as_str()
    {
        "b" => 1.,
        "kb" | "kib" => 1024.,
        "mb" | "mib" => 1048576.,
        "gb" | "gib" => 1073741824.,
        _ => return None,
    };
    (0. ..=1_000_000_000.)
        .contains(&n)
        .then_some((n * multiplier) as u64)
}
fn winget_tick(s: &str) -> Option<PackageTick> {
    for line in s.rsplit(['\n', '\r']) {
        let tok: Vec<&str> = line.split_whitespace().collect();
        for t in tok.windows(5).rev() {
            if t[2] == "/" {
                if let (Some(v), Some(total)) = (win_size(t[0], t[1]), win_size(t[3], t[4])) {
                    if total > 0 && v <= total {
                        return Some(PackageTick {
                            stage: "downloading",
                            message:
                                "Windows is downloading LibreOffice (size reported by WinGet).",
                            bytes: Some((v, total)),
                        });
                    }
                }
            }
        }
        let lower = line.to_lowercase();
        if lower.contains("verif") {
            return Some(PackageTick {
                stage: "verifying",
                message: "Windows is verifying the installer.",
                bytes: None,
            });
        }
        if lower.contains("download") {
            return Some(PackageTick {
                stage: "downloading",
                message: "Windows is downloading LibreOffice.",
                bytes: None,
            });
        }
        if lower.contains("install") {
            return Some(PackageTick {
                stage: "installing",
                message: "Windows is running the package installer.",
                bytes: None,
            });
        }
    }
    None
}
pub(super) fn office(action: &str, c: &AtomicBool, send: &impl Fn(Progress)) -> R<()> {
    let mut child = os::package(action)?;
    let (tx, rx) = mpsc::sync_channel::<PackageTick>(10);
    if let Some(mut stream) = child.stdout.take() {
        thread::spawn(move || {
            let mut buf = [0; 2048];
            while let Ok(n) = stream.read(&mut buf) {
                if n == 0 {
                    break;
                }
                if let Some(p) = winget_tick(&String::from_utf8_lossy(&buf[..n])) {
                    let _ = tx.try_send(p);
                }
            }
        });
    }
    let mut last = None;
    let t = Instant::now();
    loop {
        if super::STOPPING.load(std::sync::atomic::Ordering::Acquire) {
            // Let Windows Installer finish independently on app exit.
            return Err("Closing engine manager.".into());
        }
        if cancelled(c).is_err() {
            stop(&mut child);
            return Err("Cancelled the WinGet request. Windows Installer may still finish independently; check its prompt, then Check again.".into());
        }
        if t.elapsed() > Duration::from_secs(1800) {
            stop(&mut child);
            return Err("Windows App Installer timed out. Check its prompt or choose Manual Install on Website.".into());
        }
        for tick in rx.try_iter() {
            if last.as_ref() != Some(&tick) {
                let stage = if action == "uninstall" {
                    "removing"
                } else {
                    tick.stage
                };
                let mut progress = Progress::new("soffice", stage, tick.message);
                if let Some((v, total)) = tick.bytes {
                    progress.downloaded = v;
                    progress.total = Some(total);
                    let speed = (v as f64 / t.elapsed().as_secs_f64().max(0.001)) as u64;
                    progress.speed = (speed > 0).then_some(speed);
                    progress.eta = total.saturating_sub(v).checked_div(speed);
                }
                send(progress);
                last = Some(tick);
            }
        }
        match child.try_wait(){Ok(Some(s)) if s.success()=>return Ok(()),Ok(Some(s))=>return Err(format!("WinGet stopped ({s}; code {}). Check the UAC prompt or choose Manual Install on Website.", s.code().map_or_else(|| "unavailable".into(), |v| format!("0x{:08X}", v as u32)))),Ok(None)=>(),Err(e)=>{stop(&mut child);return Err(e.to_string())}}
        thread::sleep(Duration::from_millis(150));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aliases_allow_publisher_packages_only() {
        for hash in [true, false] {
            let suffix = if hash { ".sha256" } else { "" };
            for path in [
                "ffmpeg-release-essentials.zip",
                "packages/ffmpeg-9.1-essentials_build.zip",
            ] {
                assert!(allowed(&format!("{BASE}{path}{suffix}"), hash));
            }
            for path in [
                "http://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip",
                "https://evil.example/ffmpeg-release-essentials.zip",
                "https://www.gyan.dev@evil.example/ffmpeg/builds/ffmpeg-release-essentials.zip",
                "https://www.gyan.dev/ffmpeg/builds/packages/../data.zip",
                "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip?download=1",
            ] {
                assert!(!allowed(path, hash));
            }
        }
    }
    #[test]
    fn reject_short_and_oversized_files() {
        assert!(checked_size(0, None, 20).is_err());
        assert!(checked_size(18, Some(19), 20).is_err());
        assert!(checked_size(21, Some(21), 20).is_err());
        assert!(checked_size(20, Some(20), 20).is_ok())
    }
    #[test]
    fn winget_reports_only_published_progress() {
        assert_eq!(
            winget_tick("  █████   1.5 MB / 6.00 MB  ").unwrap().bytes,
            Some((1572864, 6291456))
        );
        assert_eq!(
            winget_tick("Successfully verified installer hash")
                .unwrap()
                .stage,
            "verifying"
        );
        assert!(winget_tick("…").is_none());
        assert!(winget_tick("9.2 MB / 2 MB").is_none());
    }
    #[test]
    fn read_only_final_http_headers() {
        let tmp = tempfile::NamedTempFile::new().unwrap();
        fs::write(tmp.path(),"HTTP/1.1 200 Connection established\r\n\r\nHTTP/2 303\r\nlocation: https://www.gyan.dev/\r\ncontent-length: 32\r\n").unwrap();
        let h = header(tmp.path()).unwrap();
        assert_eq!(h.status, 303);
        assert_eq!(h.size, Some(32));
    }
}

#[cfg(test)]
mod stream_tests {
    use super::*;
    #[test]
    fn child_fixture_writer() {
        let Ok(dest) = std::env::var("STARTUP_QA_ENGINE_DEST") else {
            return;
        };
        let headers = std::env::var("STARTUP_QA_ENGINE_HEADERS").unwrap();
        let count = 1024 * 32;
        fs::write(
            headers,
            format!("HTTP/1.1 200 OK\r\nContent-Length: {count}\r\n\r\n"),
        )
        .unwrap();
        use std::io::Write;
        let mut out = fs::File::create(dest).unwrap();
        for _ in 0..32 {
            out.write_all(&[7; 1024]).unwrap();
            out.flush().unwrap();
            thread::sleep(Duration::from_millis(25));
        }
    }
    #[test]
    fn cancel_during_transfer_cleans_staging_and_retry_succeeds() {
        let temp = tempfile::tempdir().unwrap();
        let c = AtomicBool::new(false);
        let start = |_: &str, h: &Path, p: &Path, _: u64| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "conversion::engines::transfer::stream_tests::child_fixture_writer",
                    "--nocapture",
                ])
                .env("STARTUP_QA_ENGINE_DEST", p)
                .env("STARTUP_QA_ENGINE_HEADERS", h)
                .stdout(std::process::Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())
        };
        {
            let scratch = tempfile::tempdir_in(temp.path()).unwrap();
            let e = get_with(
                scratch.path(),
                &scratch.path().join("release.zip"),
                false,
                &c,
                &|progress| {
                    if progress.downloaded > 0 {
                        assert!(progress.downloaded < 32768);
                        c.store(true, std::sync::atomic::Ordering::Release)
                    }
                },
                start,
            )
            .unwrap_err();
            assert_eq!(e, "Cancelled.");
        }
        assert_eq!(temp.path().read_dir().unwrap().count(), 0);
        c.store(false, std::sync::atomic::Ordering::Release);
        let scratch = tempfile::tempdir_in(temp.path()).unwrap();
        let out = scratch.path().join("release.zip");
        get_with(scratch.path(), &out, false, &c, &|_| {}, start).unwrap();
        assert_eq!(fs::metadata(out).unwrap().len(), 32768);
    }
}
