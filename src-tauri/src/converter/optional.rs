//! Optional local processes. Inputs come from an accepted shell drop; commands
//! are passed argv, never shell text. The parent owns no-clobber publication.
use serde::Serialize;
use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default, Serialize)]
pub struct Engines {
    pub ffmpeg: Option<PathBuf>,
    pub ffprobe: Option<PathBuf>,
    pub soffice: Option<PathBuf>,
    pub pdf_writer: bool,
    pub pdf_impress: bool,
}

fn args(values: &[&str]) -> Vec<OsString> {
    values.iter().map(OsString::from).collect()
}
fn name(base: &str) -> String {
    format!("{base}{}", env::consts::EXE_SUFFIX)
}
fn local(p: &Path) -> bool {
    if !p.is_absolute() {
        return false;
    }
    #[cfg(windows)]
    {
        crate::platform::storage::local_drive(p).is_ok()
    }
    #[cfg(not(windows))]
    {
        !p.as_os_str().to_string_lossy().starts_with("//")
    }
}

pub(crate) fn executable(p: &Path, base: &str) -> Option<PathBuf> {
    if !local(p) || !p.file_name()?.eq_ignore_ascii_case(OsStr::new(&name(base))) {
        return None;
    }
    #[cfg(windows)]
    // Keep Windows' canonical path form for ownership comparisons (managed vs. external).
    let canonical = crate::platform::windows::storage::local_engine_path(p)?
        .canonicalize()
        .ok()?;
    #[cfg(not(windows))]
    let canonical = p.canonicalize().ok()?;
    if !local(&canonical) || !canonical.is_file() {
        return None;
    }
    // Allow a PATH symlink only when it resolves to the same, expected executable.
    canonical
        .file_name()?
        .eq_ignore_ascii_case(OsStr::new(&name(base)))
        .then_some(canonical)
}
fn paths() -> Vec<PathBuf> {
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| local(p))
        .collect();
    #[cfg(windows)]
    {
        let add = |dirs: &mut Vec<PathBuf>, key: &str, suffix: &str| {
            if let Some(dir) = env::var_os(key).map(PathBuf::from).filter(|p| local(p)) {
                dirs.push(dir.join(suffix));
            }
        };
        for key in ["ProgramFiles", "ProgramFiles(x86)"] {
            add(&mut dirs, key, "LibreOffice/program");
            add(&mut dirs, key, "ffmpeg/bin");
        }
        for (key, dir) in [
            ("LOCALAPPDATA", "Microsoft/WinGet/Links"),
            ("USERPROFILE", "scoop/shims"),
            ("USERPROFILE", "scoop/apps/ffmpeg/current/bin"),
            ("SCOOP", "apps/ffmpeg/current/bin"),
            ("ChocolateyInstall", "bin"),
            ("ProgramData", "chocolatey/bin"),
        ] {
            add(&mut dirs, key, dir);
        }
        if let Some(local_app) = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| local(p))
        {
            let root = local_app.join("Microsoft/WinGet/Packages");
            if let Some(entries) = crate::platform::windows::storage::local_engine_path(&root)
                .and_then(|p| fs::read_dir(p).ok())
            {
                for item in entries.flatten().take(2048).filter(|i| {
                    i.file_name()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .starts_with("gyan.ffmpeg_")
                }) {
                    dirs.push(item.path().join("bin"));
                    if let Some(versions) =
                        crate::platform::windows::storage::local_engine_path(&item.path())
                            .and_then(|p| fs::read_dir(p).ok())
                    {
                        for v in versions.flatten().take(128) {
                            dirs.push(v.path().join("bin"));
                        }
                    }
                }
            }
        }
    }
    dirs.dedup();
    dirs
}

use crate::platform::engine_child;

fn run(exe: &Path, argv: &[OsString], timeout: Duration, capture: bool) -> Result<Vec<u8>, String> {
    run_report(exe, argv, timeout, capture, None)
}
type Meter<'a> = Option<(u64, &'a mut dyn FnMut(u8))>;
fn ff_percent(ts: u64, duration: u64) -> Option<u8> {
    (duration > 0).then(|| ((ts.saturating_mul(100) / duration).min(99)) as u8)
}
fn run_report(
    exe: &Path,
    argv: &[OsString],
    timeout: Duration,
    capture: bool,
    meter: Meter<'_>,
) -> Result<Vec<u8>, String> {
    run_media_checked(exe, argv, timeout, capture, meter, None)
}
/// Common bounded pipe reader and child-tree guard for local media operations.
pub(crate) fn run_media_checked(
    exe: &Path,
    argv: &[OsString],
    timeout: Duration,
    capture: bool,
    mut meter: Meter<'_>,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<u8>, String> {
    use std::sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    };
    if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
        return Err("Compression cancelled. The original is untouched.".into());
    }
    let timestamp = Arc::new(AtomicU64::new(0));
    let want_time = meter.is_some();
    const LIMIT: usize = 65536;
    #[cfg(windows)]
    let companion =
        crate::platform::windows::storage::local_engine_path(&exe.with_file_name("soffice.com"));
    #[cfg(windows)]
    let exe = if exe
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case(OsStr::new("soffice.exe")))
    {
        companion
            .as_deref()
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .is_some_and(|n| n.eq_ignore_ascii_case(OsStr::new("soffice.com")))
            })
            .unwrap_or(exe)
    } else {
        exe
    };
    let mut cmd = Command::new(exe);
    cmd.args(argv)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(if capture || want_time {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    // Absolute engine and input paths avoid current-directory PATH lookup.
    if let Some(bin) = exe.parent() {
        cmd.current_dir(bin);
    }
    engine_child::configure(&mut cmd);
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Could not start the local engine: {e}"))?;
    let job = match engine_child::Tree::attach(&child) {
        Ok(job) => job,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("Could not isolate the local engine: {e}"));
        }
    };
    let (tx, rx) = mpsc::sync_channel(1);
    if let Some(mut pipe) = child.stdout.take() {
        let clock = timestamp.clone();
        thread::spawn(move || {
            let mut line = Vec::with_capacity(96);
            let mut buf = [0u8; 8192];
            let mut output = Vec::new();
            loop {
                match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if want_time {
                            for &ch in &buf[..n] {
                                if ch == b'\n' {
                                    if let Some(t) = std::str::from_utf8(&line)
                                        .ok()
                                        .and_then(|l| l.trim_end().strip_prefix("out_time_us="))
                                        .and_then(|t| t.parse().ok())
                                    {
                                        clock.store(t, Ordering::Relaxed);
                                    }
                                    line.clear();
                                } else if line.len() < 96 {
                                    line.push(ch)
                                }
                            }
                        } else {
                            let keep = n.min(LIMIT - output.len());
                            output.extend_from_slice(&buf[..keep]);
                        }
                    }
                }
            }
            let _ = tx.send(output);
        });
    }
    let start = Instant::now();
    let mut last_pct = None;
    loop {
        if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
            job.stop();
            let _ = child.kill();
            let _ = child.wait();
            return Err("Compression cancelled. The original is untouched.".into());
        }
        if let Some((duration, notify)) = meter.as_mut() {
            if let Some(p) = ff_percent(timestamp.load(Ordering::Relaxed), *duration) {
                if last_pct != Some(p) {
                    notify(p);
                    last_pct = Some(p);
                }
            }
        }
        match child.try_wait() {
            Ok(Some(code)) => {
                if !code.success() {
                    return Err(format!("Local engine failed ({code}). The format, codec or input may not be supported."));
                }
                break;
            }
            Ok(None) if start.elapsed() < timeout => thread::sleep(Duration::from_millis(24)),
            _ => {
                job.stop();
                let _ = child.kill();
                let _ = child.wait();
                return Err(
                    "Local engine timed out or stopped responding; no result was saved.".into(),
                );
            }
        }
    }
    if capture {
        rx.recv_timeout(Duration::from_secs(2))
            .map_err(|_| "Could not read the local engine response.".into())
    } else {
        Ok(Vec::new())
    }
}

fn find(base: &str, override_path: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    // An invalid explicit override must not silently enable another installation.
    let probe = |p: &Path| -> Option<PathBuf> {
        let p = executable(p, base)?;
        let version = run(
            &p,
            &args(&[if base == "soffice" {
                "--version"
            } else {
                "-version"
            }]),
            Duration::from_secs(4),
            true,
        )
        .ok()?;
        let sig = if base == "soffice" {
            "libreoffice".to_string()
        } else {
            format!("{base} version ")
        };
        String::from_utf8_lossy(&version)
            .trim_start()
            .to_ascii_lowercase()
            .starts_with(&sig)
            .then_some(p)
    };
    if !override_path.is_empty() {
        return probe(Path::new(override_path));
    }
    dirs.iter()
        .filter_map(|d| probe(&d.join(name(base))))
        .next()
}
fn pdf_filters(exe: &Path) -> (bool, bool) {
    let Some(dir) = exe.parent() else {
        return (false, false);
    };
    let Some(root) = dir.parent() else {
        return (false, false);
    };
    // An incomplete/stripped LibreOffice can silently ingest the raw PDF as
    // plain text when --infilter names a missing import component.
    let registry = root.join("share/registry/pdfimport.xcd");
    let importer = dir.join(name("xpdfimport"));
    #[cfg(windows)]
    let (Some(registry), Some(importer)) = (
        crate::platform::windows::storage::local_engine_path(&registry),
        crate::platform::windows::storage::local_engine_path(&importer),
    ) else {
        return (false, false);
    };
    let (Ok(reg), true) = (fs::File::open(registry), importer.is_file()) else {
        return (false, false);
    };
    let mut bytes = Vec::new();
    if reg.take(2 * 1024 * 1024).read_to_end(&mut bytes).is_err() {
        return (false, false);
    }
    let text = String::from_utf8_lossy(&bytes);
    (
        text.contains("writer_pdf_import"),
        text.contains("impress_pdf_import"),
    )
}
pub fn detect(ffmpeg_override: &str, soffice_override: &str) -> Engines {
    let mut dirs = paths();
    let ffmpeg = find("ffmpeg", ffmpeg_override, &dirs);
    if let Some(dir) = ffmpeg.as_ref().and_then(|p| p.parent()) {
        dirs.insert(0, dir.to_owned());
    }
    let ffprobe = ffmpeg.as_ref().and_then(|_| find("ffprobe", "", &dirs));
    let soffice = find("soffice", soffice_override, &dirs);
    let (pdf_writer, pdf_impress) = soffice.as_deref().map_or((false, false), pdf_filters);
    Engines {
        ffmpeg,
        ffprobe,
        soffice,
        pdf_writer,
        pdf_impress,
    }
}

#[derive(Debug, Default)]
struct Streams {
    video: Option<String>,
    audio: Option<String>,
    duration_us: Option<u64>,
}
fn demux(ext: &str) -> Option<&'static str> {
    match ext {
        "mp4" | "m4v" | "mov" | "m4a" => Some("mov"),
        "mkv" | "webm" => Some("matroska"),
        "avi" => Some("avi"),
        "mp3" => Some("mp3"),
        "wav" => Some("wav"),
        "flac" => Some("flac"),
        "ogg" => Some("ogg"),
        "aac" => Some("aac"),
        _ => None,
    }
}
pub(crate) fn input_args(src: &Path, ext: &str) -> Result<Vec<OsString>, String> {
    let demux = demux(ext).ok_or("Unsupported local media format.")?;
    let mut a = args(&["-protocol_whitelist", "file", "-f", demux]);
    if demux == "mov" {
        a.extend(args(&["-enable_drefs", "0", "-use_absolute_path", "0"]));
    }
    a.push("-i".into());
    a.push(super::paths::external_path(src).as_os_str().into());
    Ok(a)
}
fn inspect(exe: &Path, src: &Path, ext: &str, limit: Duration) -> Result<Streams, String> {
    let mut a = args(&[
        "-v",
        "error",
        "-show_entries",
        "stream=codec_name,codec_type:stream_disposition=attached_pic:format=duration",
        "-of",
        "json",
    ]);
    a.extend(input_args(src, ext)?);
    let out = run(exe, &a, limit, true)?;
    let v: serde_json::Value =
        serde_json::from_slice(&out).map_err(|_| "Could not inspect local media streams.")?;
    let duration_us = v["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|s| s.is_finite() && *s > 0.)
        .map(|s| (s * 1_000_000.).round() as u64)
        .filter(|n| *n > 0);
    let mut s = Streams {
        duration_us,
        ..Streams::default()
    };
    for stream in v["streams"].as_array().ok_or("No media streams found.")? {
        let Some(codec) = stream["codec_name"].as_str() else {
            continue;
        };
        match stream["codec_type"].as_str() {
            Some("video")
                if s.video.is_none()
                    && stream["disposition"]["attached_pic"].as_u64() != Some(1) =>
            {
                s.video = Some(codec.into())
            }
            Some("audio") if s.audio.is_none() => s.audio = Some(codec.into()),
            _ => {}
        }
    }
    Ok(s)
}
pub fn media_audio(src: &Path, engines: &Engines) -> Option<bool> {
    use std::{
        collections::VecDeque,
        sync::{Mutex, OnceLock},
        time::SystemTime,
    };
    type Entry = (PathBuf, PathBuf, u64, SystemTime, bool);
    static CACHE: OnceLock<Mutex<VecDeque<Entry>>> = OnceLock::new();
    let ext = src.extension()?.to_str()?.to_ascii_lowercase();
    let exe = engines.ffprobe.as_deref()?;
    let meta = src.metadata().ok()?;
    let key = (src, exe, meta.len(), meta.modified().ok()?);
    let cache = CACHE.get_or_init(|| Mutex::new(VecDeque::new()));
    if let Some(hit) = cache
        .lock()
        .ok()?
        .iter()
        .find(|e| (e.0.as_path(), e.1.as_path(), e.2, e.3) == key)
    {
        return Some(hit.4);
    }
    let audio = inspect(exe, src, &ext, Duration::from_millis(375))
        .ok()?
        .audio
        .is_some();
    let mut c = cache.lock().ok()?;
    if c.len() >= 32 {
        c.pop_front();
    }
    c.push_back((src.into(), exe.into(), key.2, key.3, audio));
    Some(audio)
}
fn copyable(target: &str, s: &Streams) -> bool {
    let (Some(video), audio) = (s.video.as_deref(), s.audio.as_deref()) else {
        return false;
    };
    let (v, a): (&[&str], &[&str]) = match target {
        "mp4" | "mov" | "m4v" => (&["h264", "hevc", "mpeg4"], &["aac", "mp3", "alac"]),
        "mkv" => (
            &[
                "h264",
                "hevc",
                "av1",
                "mpeg4",
                "vp8",
                "vp9",
                "mpeg2video",
                "mjpeg",
            ],
            &[
                "aac",
                "mp3",
                "alac",
                "opus",
                "vorbis",
                "flac",
                "ac3",
                "eac3",
                "pcm_s16le",
                "pcm_s24le",
            ],
        ),
        "webm" => (&["vp8", "vp9", "av1"], &["vorbis", "opus"]),
        "avi" => (&["mpeg4", "mjpeg"], &["mp3", "pcm_s16le"]),
        _ => return false,
    };
    v.contains(&video) && audio.is_none_or(|c| a.contains(&c))
}
fn ffmpeg_args(
    src: &Path,
    input: &str,
    out: &Path,
    target: &str,
    quality: &str,
    probe: Option<&Streams>,
) -> Result<Vec<OsString>, String> {
    let i = match quality {
        "compact" => 0,
        "high" => 2,
        _ => 1,
    };
    let kb = ["128k", "192k", "256k"][i];
    let mut a = args(&[
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-n",
        "-threads",
        "2",
        "-filter_threads",
        "1",
    ]);
    a.extend(input_args(src, input)?);
    a.extend(args(&[
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
        "-sn",
        "-dn",
    ]));
    let mux = match target {
        "mp4" | "m4v" | "mov" | "mkv" | "avi" | "webm" => {
            if probe.is_some_and(|s| s.video.is_none()) {
                return Err("This source has no video stream.".into());
            }
            a.extend(args(&["-map", "0:V:0", "-map", "0:a:0?"]));
            if probe.is_some_and(|s| copyable(target, s)) {
                a.extend(args(&["-c", "copy"]));
            } else {
                // yuv420 encoders require even dimensions; pad instead of cropping.
                a.extend(args(&[
                    "-vf",
                    "pad=ceil(iw/2)*2:ceil(ih/2)*2",
                    "-pix_fmt",
                    "yuv420p",
                    "-threads",
                    "2",
                ]));
                match target {
                    "webm" => a.extend(args(&[
                        "-c:v",
                        "libvpx-vp9",
                        "-b:v",
                        "0",
                        "-crf",
                        ["36", "31", "26"][i],
                        "-deadline",
                        "good",
                        "-cpu-used",
                        "4",
                        "-row-mt",
                        "1",
                        "-c:a",
                        "libopus",
                        "-b:a",
                        kb,
                    ])),
                    "avi" => a.extend(args(&[
                        "-c:v",
                        "mpeg4",
                        "-q:v",
                        ["7", "4", "2"][i],
                        "-c:a",
                        "libmp3lame",
                        "-b:a",
                        kb,
                    ])),
                    _ => a.extend(args(&[
                        "-c:v",
                        "libx264",
                        "-crf",
                        ["28", "23", "19"][i],
                        "-preset",
                        "veryfast",
                        "-c:a",
                        "aac",
                        "-b:a",
                        kb,
                    ])),
                }
            }
            match target {
                "mp4" | "m4v" | "mov" => {
                    a.extend(args(&["-movflags", "+faststart"]));
                    if target == "mov" {
                        "mov"
                    } else {
                        "mp4"
                    }
                }
                "mkv" => "matroska",
                _ => target,
            }
        }
        "mp3" | "wav" | "m4a" | "flac" | "ogg" | "aac" => {
            if probe.is_some_and(|s| s.audio.is_none()) {
                return Err("This source has no audio stream to extract.".into());
            }
            a.extend(args(&["-map", "0:a:0", "-vn"]));
            match target {
                "mp3" => a.extend(args(&["-c:a", "libmp3lame", "-b:a", kb])),
                "wav" => a.extend(args(&["-c:a", "pcm_s16le"])),
                "flac" => a.extend(args(&["-c:a", "flac"])),
                "ogg" => a.extend(args(&["-c:a", "libvorbis", "-q:a", ["3", "5", "7"][i]])),
                _ => a.extend(args(&["-c:a", "aac", "-b:a", kb])),
            }
            if target == "m4a" {
                a.extend(args(&["-movflags", "+faststart"]));
                "mp4"
            } else if target == "aac" {
                "adts"
            } else {
                target
            }
        }
        _ => return Err("No local media encoder for that target.".into()),
    };
    a.extend(args(&["-f", mux]));
    a.push(super::paths::external_path(out).as_os_str().into());
    Ok(a)
}

// Per-job profile: disable macros and external link updates. Never borrow an
// existing interactive LibreOffice instance or allow document macros to run.
const SAFE_PROFILE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry">
<item oor:path="/org.openoffice.Office.Common/Security/Scripting"><prop oor:name="DisableMacrosExecution" oor:op="fuse"><value>true</value></prop><prop oor:name="MacroSecurityLevel" oor:op="fuse"><value>3</value></prop><prop oor:name="BlockUntrustedRefererLinks" oor:op="fuse"><value>true</value></prop></item>
<item oor:path="/org.openoffice.Office.Writer/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>0</value></prop></item>
<item oor:path="/org.openoffice.Office.Calc/Content/Update"><prop oor:name="Link" oor:op="fuse"><value>0</value></prop></item>
</oor:items>"#;
fn file_url(p: &Path) -> Result<String, String> {
    tauri::Url::from_file_path(super::paths::presentation_path(p))
        .map(|u| u.to_string())
        .map_err(|_| "Invalid absolute local file path.".into())
}
fn lo_args(
    source: &Path,
    profile: &Path,
    folder: &Path,
    from: &str,
    to: &str,
) -> Result<Vec<OsString>, String> {
    let (infilter, filter) = match (from, to) {
        ("docx" | "rtf" | "odt", "pdf") => (None, "pdf:writer_pdf_Export"),
        ("pptx" | "odp", "pdf") => (None, "pdf:impress_pdf_Export"),
        ("docx" | "rtf" | "odt", "txt") => (None, "txt:Text (encoded):UTF8"),
        ("pdf", "fodt") => (Some("writer_pdf_import"), "fodt:OpenDocument Text Flat XML"),
        ("pdf", "fodp") => (
            Some("impress_pdf_import"),
            "fodp:OpenDocument Presentation Flat XML",
        ),
        ("fodt", "docx") => (None, "docx:Office Open XML Text"),
        ("fodp", "pptx") => (None, "pptx:Impress MS PowerPoint 2007 XML"),
        ("pdf", "docx") => (Some("writer_pdf_import"), "docx:Office Open XML Text"),
        ("pdf", "pptx") => (
            Some("impress_pdf_import"),
            "pptx:Impress MS PowerPoint 2007 XML",
        ),
        ("pdf", "txt") => (Some("writer_pdf_import"), "txt:Text (encoded):UTF8"),
        _ => return Err("No local document conversion for this format pair.".into()),
    };
    let mut a = args(&[
        "--headless",
        "--nologo",
        "--nodefault",
        "--norestore",
        "--nolockcheck",
    ]);
    a.push(format!("-env:UserInstallation={}", file_url(profile)?).into());
    if let Some(f) = infilter {
        a.push(format!("--infilter={f}").into());
    }
    a.extend(args(&["--convert-to", filter, "--outdir"]));
    a.push(super::paths::external_path(folder).as_os_str().into());
    a.push(file_url(source)?.into());
    Ok(a)
}
fn verify_document(path: &Path, target: &str, pdf_input: bool) -> Result<(), String> {
    let mut file = fs::File::open(path)
        .map_err(|_| "LibreOffice produced no file. The input or filter is not supported.")?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("No regular output file.".into());
    }
    let mut head = vec![0u8; 32768];
    let n = file.read(&mut head).map_err(|e| e.to_string())?;
    let start = &head[..n];
    if target == "pdf" && start.starts_with(b"%PDF-")
        || matches!(target, "docx" | "pptx") && start.starts_with(b"PK\x03\x04")
    {
        return Ok(());
    }
    if target == "txt" {
        let prefix = String::from_utf8_lossy(start);
        let trimmed = prefix.trim_start_matches('\u{feff}').trim_start();
        if pdf_input
            && (trimmed.starts_with("%PDF-")
                || (trimmed.contains("endobj") && trimmed.contains(" obj")))
        {
            return Err("The PDF import filter returned raw PDF data; no output was saved.".into());
        }
        if start.contains(&0) {
            return Err("Text extraction yielded binary data; no output was saved.".into());
        }
        if !trimmed.is_empty() {
            return Ok(());
        }
        // Do not mistake an opening blank page for an image-only PDF.
        let mut tail = [0u8; 8192];
        while let Ok(n) = file.read(&mut tail) {
            if n == 0 {
                break;
            }
            if tail[..n].iter().any(|&x| !x.is_ascii_whitespace()) {
                return Ok(());
            }
        }
        return Err(if pdf_input {
            "Scanned/image PDF — no selectable text"
        } else {
            "No selectable text in this document"
        }
        .into());
    }
    Err("The engine returned an empty or invalid output file.".into())
}
/// Read only actual Writer paragraphs / Impress text shapes from the local
/// importer's flat ODF. Never decode or dump the original PDF container bytes.
fn imported_text(path: &Path, presentation: bool) -> Result<String, String> {
    use quick_xml::{events::Event, Reader};
    let file =
        fs::File::open(path).map_err(|_| "LibreOffice PDF import failed; no result saved.")?;
    if file.metadata().map_err(|e| e.to_string())?.len() > 96 * 1024 * 1024 {
        return Err("This PDF exceeds the local import size limit.".into());
    }
    let mut reader = Reader::from_reader(std::io::BufReader::new(file));
    let section: &str = if presentation {
        "office:presentation"
    } else {
        "office:text"
    };
    let (mut buf, mut txt, mut found, mut inside, mut paragraph) =
        (Vec::new(), String::new(), false, false, 0u32);
    // Writer's PDF filter can serialize page-anchored frames in reverse
    // drawing order. Flat XML order is not necessarily document reading order.
    let mut frames: Vec<((u32, i64, i64), usize, usize)> = Vec::new();
    let mut active = None;
    let mut frame_depth = 0u32;
    fn coordinate(raw: &str) -> i64 {
        for (unit, scale) in [
            ("in", 25400.),
            ("mm", 1000.),
            ("cm", 10000.),
            ("pt", 25400. / 72.),
            ("px", 25400. / 96.),
        ] {
            if let Some(n) = raw
                .strip_suffix(unit)
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|n| n.is_finite())
            {
                return (n * scale).round() as i64;
            }
        }
        0
    }
    loop {
        match reader
            .read_event_into(&mut buf)
            .map_err(|_| "Invalid imported PDF document.")?
        {
            Event::Start(e) if e.name().as_ref() == section => {
                found = true;
                inside = true;
            }
            Event::End(e) if e.name().as_ref() == section => inside = false,
            Event::Start(e) if inside && !presentation && e.name().as_ref() == "draw:frame" => {
                frame_depth += 1;
                if frame_depth == 1 {
                    let attr = |n: &str| {
                        e.try_get_attribute(n)
                            .ok()
                            .flatten()
                            .map(|a| a.value.into_owned())
                    };
                    if let Some(page) =
                        attr("text:anchor-page-number").and_then(|p| p.parse::<u32>().ok())
                    {
                        active = Some((
                            (
                                page,
                                coordinate(&attr("svg:y").unwrap_or_default()),
                                coordinate(&attr("svg:x").unwrap_or_default()),
                            ),
                            txt.len(),
                        ));
                    }
                }
            }
            Event::End(e) if inside && !presentation && e.name().as_ref() == "draw:frame" => {
                frame_depth = frame_depth.saturating_sub(1);
                if frame_depth == 0 {
                    if let Some((key, start)) = active.take() {
                        if txt.len() > start {
                            frames.push((key, start, txt.len()));
                        }
                    }
                }
                if frames.len() > 100_000 {
                    return Err("Too many PDF text frames.".into());
                }
            }
            Event::Start(e) if inside && matches!(e.name().as_ref(), "text:p" | "text:h") => {
                paragraph += 1
            }
            Event::End(e) if inside && matches!(e.name().as_ref(), "text:p" | "text:h") => {
                paragraph = paragraph.saturating_sub(1);
                txt.push('\n');
            }
            Event::Empty(e) if inside && paragraph > 0 => match e.name().as_ref() {
                "text:s" => {
                    let count = e
                        .try_get_attribute("text:c")
                        .ok()
                        .flatten()
                        .and_then(|a| a.value.parse::<usize>().ok())
                        .unwrap_or(1);
                    txt.extend(std::iter::repeat_n(' ', count.min(1024)));
                }
                "text:tab" => txt.push('\t'),
                "text:line-break" => txt.push('\n'),
                _ => {}
            },
            Event::Text(t) if inside && paragraph > 0 => txt.push_str(&t.xml10_content()),
            Event::CData(t) if inside && paragraph > 0 => txt.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if inside && paragraph > 0 => {
                let c = match &*r {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    _ => r
                        .resolve_char_ref()
                        .map_err(|_| "Invalid PDF text reference.")?
                        .ok_or("Unsupported PDF text reference.")?,
                };
                txt.push(c);
            }
            Event::DocType(_) => return Err("Unexpected DTD in imported document.".into()),
            Event::Eof => break,
            _ => {}
        }
        if txt.len() > 16 * 1024 * 1024 {
            return Err("Extracted PDF text exceeds the safe size limit.".into());
        }
        buf.clear();
    }
    if !frames.is_empty() {
        let mut pos = 0;
        let all_anchored = frames.iter().all(|(_, a, b)| {
            let blank = txt[pos..*a].trim().is_empty();
            pos = *b;
            blank
        }) && txt[pos..].trim().is_empty();
        if all_anchored {
            frames.sort_by_key(|(key, _, _)| *key);
            let mut ordered = String::with_capacity(txt.len());
            for (_, a, b) in frames {
                ordered.push_str(&txt[a..b]);
            }
            txt = ordered;
        }
    }
    let first = txt.trim_start_matches('\u{feff}').trim_start();
    if !found
        || first.starts_with("%PDF-")
        || (first.contains("\nxref\n") && first.contains("%%EOF"))
    {
        return Err(
            "The local PDF import filter did not decode this document; no result was saved.".into(),
        );
    }
    Ok(txt)
}

pub fn encode(
    src: &Path,
    input_format: &str,
    output: &Path,
    target: &str,
    quality: &str,
    engines: &Engines,
    notify: &mut dyn FnMut(u8),
) -> Result<(), String> {
    if !local(src) || !local(output) || !src.is_file() || output.exists() {
        return Err("Expected a local input and a fresh staging path.".into());
    }
    if input_format == target {
        return Err("Choose a different output format.".into());
    }
    if demux(input_format).is_some() {
        let exe = engines
            .ffmpeg
            .as_deref()
            .ok_or("Needs FFmpeg — set up in Features › Conversion")?;
        let probe = engines
            .ffprobe
            .as_deref()
            .and_then(|p| inspect(p, src, input_format, Duration::from_secs(6)).ok());
        let mut a = ffmpeg_args(src, input_format, output, target, quality, probe.as_ref())?;
        if let Some(duration) = probe.as_ref().and_then(|s| s.duration_us) {
            a.splice(0..0, args(&["-progress", "pipe:1", "-nostats"]));
            run_report(
                exe,
                &a,
                Duration::from_secs(1800),
                false,
                Some((duration, notify)),
            )?;
        } else {
            run(exe, &a, Duration::from_secs(1800), false)?;
        }
        if fs::metadata(output).map_or(true, |m| !m.is_file() || m.len() == 0) {
            return Err("The local media engine produced no output.".into());
        }
        return Ok(());
    }
    let exe = engines
        .soffice
        .as_deref()
        .ok_or("Needs LibreOffice — set up in Features › Conversion")?;
    if input_format == "pdf"
        && !(if target == "pptx" {
            engines.pdf_impress
        } else {
            engines.pdf_writer
        })
    {
        return Err("The installed LibreOffice lacks the required PDF import filter.".into());
    }
    let stage = output
        .parent()
        .ok_or("Missing conversion staging directory")?;
    let job = tempfile::Builder::new()
        .prefix("office-")
        .tempdir_in(stage)
        .map_err(|e| e.to_string())?;
    let profile = job.path().join("profile");
    let profile_user = profile.join("user");
    fs::create_dir_all(&profile_user).map_err(|e| e.to_string())?;
    fs::File::create(profile_user.join("registrymodifications.xcu"))
        .and_then(|mut f| f.write_all(SAFE_PROFILE.as_bytes()))
        .map_err(|e| e.to_string())?;
    let emitted = job.path().join("out");
    fs::create_dir(&emitted).map_err(|e| e.to_string())?;
    let mut flat;
    let (input, from) = if input_format == "pdf" {
        let slides = target == "pptx";
        let intermediate = if slides { "fodp" } else { "fodt" };
        let a = lo_args(src, &profile, &emitted, "pdf", intermediate)?;
        run(exe, &a, Duration::from_secs(120), false)?;
        let mut leaf = src.file_stem().ok_or("Missing input filename")?.to_owned();
        leaf.push(".");
        leaf.push(intermediate);
        flat = emitted.join(leaf);
        let text = imported_text(&flat, slides)?;
        if target == "txt" {
            if text.trim().is_empty() {
                return Err("Scanned/image PDF — no selectable text".into());
            }
            return fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(output)
                .and_then(|mut file| file.write_all(text.as_bytes()))
                .map_err(|e| e.to_string());
        }
        // Keep flat staging outside the final export directory.
        let stage = job
            .path()
            .join(flat.file_name().ok_or("Missing staging file")?);
        fs::rename(&flat, &stage).map_err(|e| e.to_string())?;
        flat = stage;
        (flat.as_path(), intermediate)
    } else {
        (src, input_format)
    };
    let a = lo_args(input, &profile, &emitted, from, target)?;
    run(exe, &a, Duration::from_secs(120), false)?;
    let leaf = src.file_stem().ok_or("Missing input filename")?;
    let mut filename = leaf.to_owned();
    filename.push(".");
    filename.push(target);
    let actual = emitted.join(filename);
    if fs::symlink_metadata(&actual).map_or(true, |m| !m.file_type().is_file()) {
        return Err("LibreOffice did not generate a document with the requested filter.".into());
    }
    verify_document(&actual, target, input_format == "pdf")?;
    fs::rename(actual, output).map_err(|e| format!("Could not stage the converted document: {e}"))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn as_text(a: &[OsString]) -> Vec<String> {
        a.iter().map(|v| v.to_string_lossy().into_owned()).collect()
    }
    fn has(a: &[String], x: &str, y: &str) -> bool {
        a.windows(2).any(|w| w[0] == x && w[1] == y)
    }
    #[test]
    fn percent_is_measured_and_not_complete_until_published() {
        assert_eq!(ff_percent(10, 0), None);
        assert_eq!(ff_percent(1_500_000, 6_000_000), Some(25));
        assert_eq!(ff_percent(12_000_000, 6_000_000), Some(99));
    }
    #[test]
    fn remux_only_if_compatible_and_no_mov_flags_for_matroska() {
        let s = Streams {
            video: Some("h264".into()),
            audio: Some("aac".into()),
            ..Streams::default()
        };
        for target in ["mp4", "mkv", "mov", "m4v"] {
            let a = as_text(
                &ffmpeg_args(
                    Path::new("a.mp4"),
                    "mp4",
                    Path::new("b.out"),
                    target,
                    "high",
                    Some(&s),
                )
                .unwrap(),
            );
            assert!(has(&a, "-c", "copy"));
            assert_eq!(has(&a, "-movflags", "+faststart"), target != "mkv");
        }
        let a = as_text(
            &ffmpeg_args(
                Path::new("a.mkv"),
                "mkv",
                Path::new("b.webm"),
                "webm",
                "balanced",
                Some(&s),
            )
            .unwrap(),
        );
        for (k, v) in [
            ("-c:v", "libvpx-vp9"),
            ("-deadline", "good"),
            ("-cpu-used", "4"),
            ("-row-mt", "1"),
            ("-crf", "31"),
            ("-c:a", "libopus"),
            ("-protocol_whitelist", "file"),
            ("-f", "matroska"),
        ] {
            assert!(has(&a, k, v));
        }
    }
    #[test]
    fn literal_file_arguments_and_quality_profiles() {
        let src = Path::new("file with spaces & $wow; hi.mkv");
        let out = Path::new("output target.mp4");
        for (quality, crf, rate) in [
            ("compact", "28", "128k"),
            ("balanced", "23", "192k"),
            ("high", "19", "256k"),
        ] {
            let a = as_text(&ffmpeg_args(src, "mkv", out, "mp4", quality, None).unwrap());
            assert!(has(&a, "-i", src.to_str().unwrap()));
            assert!(has(&a, "-crf", crf));
            assert!(has(&a, "-b:a", rate));
            assert_eq!(a.last().unwrap(), out.to_str().unwrap());
        }
        let s = Streams {
            video: Some("h264".into()),
            audio: None,
            ..Streams::default()
        };
        assert!(ffmpeg_args(src, "mkv", out, "mp3", "balanced", Some(&s)).is_err());
        assert!(input_args(src, "m3u8").is_err());
    }
    #[test]
    fn separate_profiles_safe_urls_and_missing_engine_errors() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("Raw & # test.pdf");
        fs::write(&src, b"fixture").unwrap();
        let out = t.path().join("result.docx");
        let profile = t.path().join("separate #1");
        let a = as_text(&lo_args(&src, &profile, t.path(), "pdf", "docx").unwrap());
        assert!(a
            .iter()
            .any(|x| x.starts_with("-env:UserInstallation=file:///")
                && x.ends_with("separate%20%231")));
        assert!(a.iter().any(|x| x == "--infilter=writer_pdf_import"));
        assert!(
            a.last().unwrap().ends_with("Raw%20&%20%23%20test.pdf")
                || a.last().unwrap().ends_with("Raw%20%26%20%23%20test.pdf")
        );
        assert!(encode(
            &src,
            "pdf",
            &out,
            "docx",
            "balanced",
            &Engines::default(),
            &mut |_| {}
        )
        .unwrap_err()
        .contains("Needs LibreOffice"));
        assert!(encode(
            &src,
            "mp4",
            &out,
            "mp3",
            "balanced",
            &Engines::default(),
            &mut |_| {}
        )
        .unwrap_err()
        .contains("Needs FFmpeg"));
    }
    #[test]
    fn reject_empty_and_raw_pdf_text() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("stage.txt");
        for bytes in ["\u{feff}   \n", "\u{feff}%PDF-1.7\nxref\n"] {
            fs::write(&p, bytes).unwrap();
            assert!(verify_document(&p, "txt", true).is_err());
        }
        fs::write(&p, "\u{feff}Actual text").unwrap();
        assert!(verify_document(&p, "txt", true).is_ok());
    }
    #[test]
    fn imported_flat_files_keep_frame_text_and_reject_fallback_or_wrong_document() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("output.fodt");
        fs::write(&p,r#"<office:document><office:body><office:text><draw:frame><draw:text-box><text:p>Hello &amp; world<text:s text:c="2"/>15&#37;</text:p></draw:text-box></draw:frame></office:text></office:body></office:document>"#).unwrap();
        assert_eq!(imported_text(&p, false).unwrap(), "Hello & world  15%\n");
        assert!(imported_text(&p, true).is_err());
        fs::write(&p,"<office:document><office:text><text:p>%PDF-1.7 raw bytes</text:p></office:text></office:document>").unwrap();
        assert!(imported_text(&p, false).is_err());
        fs::write(&p,"<office:document><office:presentation><draw:page><text:p>Slide</text:p></draw:page></office:presentation></office:document>").unwrap();
        assert_eq!(imported_text(&p, true).unwrap(), "Slide\n");
    }
    #[test]
    fn pdf_frame_reading_order_uses_page_and_vertical_position_not_paint_order() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("pages.fodt");
        let mut doc = String::from("<office:text>");
        for (page, y, text) in [
            (2, ".5in", "second"),
            (1, "30mm", "lower"),
            (1, ".4in", "first"),
        ] {
            doc.push_str(&format!(r#"<draw:frame text:anchor-page-number="{page}" svg:y="{y}"><text:p>{text}</text:p></draw:frame>"#));
        }
        doc.push_str("</office:text>");
        fs::write(&p, doc).unwrap();
        assert_eq!(imported_text(&p, false).unwrap(), "first\nlower\nsecond\n");
    }
    #[test]
    fn explicit_executable_must_be_absolute_and_named() {
        assert!(executable(Path::new("ffmpeg"), "ffmpeg").is_none());
        let d = tempfile::tempdir().unwrap();
        let bad = d.path().join(name("different"));
        fs::write(&bad, b"not an engine").unwrap();
        assert!(executable(&bad, "ffmpeg").is_none());
    }
}
