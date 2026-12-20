//! All network-capable actions originate in explicit Settings commands.
//! Local status, detection, queue inspection and application startup do not download anything.
mod store;
mod transfer;
use super::{config, lock};
use crate::{
    converter::optional::detect,
    platform::engine_install as os,
    preferences::{change, on_main, settings_only},
    settings::Settings,
};
use serde::Serialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use store::R;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
#[derive(Clone, Serialize, Debug)]
pub struct Progress {
    engine: String,
    stage: String,
    downloaded: u64,
    total: Option<u64>,
    speed: Option<u64>,
    eta: Option<u64>,
    message: String,
}
impl Progress {
    fn new(engine: &str, stage: &str, message: &str) -> Self {
        Self {
            engine: engine.into(),
            stage: stage.into(),
            downloaded: 0,
            total: None,
            speed: None,
            eta: None,
            message: message.into(),
        }
    }
}
#[derive(Clone, Serialize)]
pub struct EngineInfo {
    path: Option<String>,
    version: Option<String>,
    bytes: Option<u64>,
    managed: bool,
}
#[derive(Clone, Serialize)]
pub struct Status {
    directory: String,
    winget: bool,
    media: EngineInfo,
    document: EngineInfo,
    progress: Option<Progress>,
}
#[derive(Default)]
pub struct EngineManager {
    action: Mutex<Option<(String, Arc<AtomicBool>)>>,
    progress: Mutex<Option<Progress>>,
}
struct Slot<'a>(&'a EngineManager);
impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *lock(&self.0.action) = None
    }
}
impl EngineManager {
    fn begin(&self, k: &str) -> R<(Slot<'_>, Arc<AtomicBool>)> {
        let mut lane = lock(&self.action);
        if lane.is_some() {
            return Err("Another engine operation is running. Wait or choose Cancel.".into());
        }
        let c = Arc::new(AtomicBool::new(false));
        *lane = Some((k.into(), c.clone()));
        drop(lane);
        Ok((Slot(self), c))
    }
    fn cancel(&self, k: &str) -> R<()> {
        let g = lock(&self.action);
        let (_, c) = g
            .as_ref()
            .filter(|(id, _)| id == k)
            .ok_or("No matching install is running.")?;
        c.store(true, Ordering::Release);
        Ok(())
    }
    fn report(&self, app: &AppHandle, p: Progress) {
        *lock(&self.progress) = Some(p.clone());
        let _ = app.emit_to("settings", "engine:progress", p);
    }
}
fn base(app: &AppHandle, s: &Settings) -> R<PathBuf> {
    let path = if s.engines_dir.is_empty() {
        os::user_engine_dir().unwrap_or(
            app.path()
                .app_local_data_dir()
                .map_err(|e| e.to_string())?
                .join("engines"),
        )
    } else {
        PathBuf::from(&s.engines_dir)
    };
    super::pickers::local_path(&path)?;
    Ok(path)
}
pub fn resolved_paths(app: &AppHandle, s: &Settings) -> (String, String) {
    let mut ff = s.conversion_ffmpeg_path.clone();
    let mut lo = s.conversion_soffice_path.clone();
    if let Ok(base) = base(app, s) {
        if ff.is_empty() {
            if let Some(gen) = store::active(&base) {
                ff = gen.join("ffmpeg.exe").to_string_lossy().into_owned()
            }
        }
        if lo.is_empty() {
            let p = base.join("libreoffice/program/soffice.exe");
            if super::pickers::local_path(&p).is_ok() && p.is_file() {
                lo = p.to_string_lossy().into_owned()
            }
        }
    }
    (ff, lo)
}
fn office_receipt(app: &AppHandle) -> R<PathBuf> {
    Ok(app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("managed-office-v1.json"))
}
fn own_office(app: &AppHandle, exe: Option<&Path>) -> bool {
    let Some(exe) = exe else { return false };
    let Ok(p) = office_receipt(app) else {
        return false;
    };
    if !fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && !store::link(&m) && m.len() < 65536) {
        return false;
    }
    fs::read(p)
        .ok()
        .and_then(|v| serde_json::from_slice::<PathBuf>(&v).ok())
        .is_some_and(|q| q == exe)
}
fn write_receipt(app: &AppHandle, exe: &Path) -> R<()> {
    let p = office_receipt(app)?;
    let parent = p.parent().ok_or("No app config directory")?;
    store::safe_dir(parent, true)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut tmp, exe).map_err(|e| e.to_string())?;
    tmp.flush()
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    tmp.persist(p).map_err(|e| e.to_string())?;
    Ok(())
}
fn sum_office(exe: &Path) -> Option<u64> {
    let program = exe.parent()?;
    if !program.file_name()?.eq_ignore_ascii_case("program") {
        return None;
    }
    let root = program.parent()?;
    if !root.join("share/registry").is_dir() {
        return None;
    }
    let mut todo = vec![root.to_owned()];
    let mut size = 0u64;
    let mut nodes = 0;
    let mut ids = std::collections::HashSet::new();
    while let Some(dir) = todo.pop() {
        for entry in dir.read_dir().ok()? {
            nodes += 1;
            if nodes > 120000 {
                return None;
            }
            let p = entry.ok()?.path();
            let m = fs::symlink_metadata(&p).ok()?;
            if store::link(&m) {
                continue;
            }
            if m.is_file() {
                size = size.checked_add(m.len())?
            } else if m.is_dir() && ids.insert(p.clone()) {
                todo.push(p)
            }
        }
    }
    Some(size)
}
fn status(app: &AppHandle) -> R<Status> {
    let s = config(app);
    let root = base(app, &s)?;
    let (f, l) = resolved_paths(app, &s);
    let found = detect(&f, &l);
    let own = store::active(&root).and_then(|p| fs::canonicalize(p.join("ffmpeg.exe")).ok());
    let managed =
        own.is_some() && own == found.ffmpeg.as_ref().and_then(|p| fs::canonicalize(p).ok());
    let media = EngineInfo {
        managed,
        bytes: if managed {
            store::disk_bytes(&root)
        } else {
            found.ffmpeg.as_ref().and_then(|p| {
                let a = fs::metadata(p).ok()?.len();
                let b = match found.ffprobe.as_ref() {
                    Some(q) => fs::metadata(q).ok()?.len(),
                    None => 0,
                };
                a.checked_add(b)
            })
        },
        version: found.ffmpeg.as_ref().and_then(|p| os::version(p, true)),
        path: found.ffmpeg.map(|p| p.to_string_lossy().into_owned()),
    };
    let document = EngineInfo {
        managed: own_office(app, found.soffice.as_deref()),
        bytes: found.soffice.as_ref().and_then(|p| sum_office(p)),
        version: found.soffice.as_ref().and_then(|p| os::version(p, false)),
        path: found.soffice.map(|p| p.to_string_lossy().into_owned()),
    };
    Ok(Status {
        directory: root.display().to_string(),
        winget: os::winget().is_some(),
        media,
        document,
        progress: lock(&app.state::<EngineManager>().progress).clone(),
    })
}
#[tauri::command]
pub async fn engine_status(app: AppHandle, window: WebviewWindow) -> R<Status> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || status(&app))
        .await
        .map_err(|e| e.to_string())?
}
fn change_folder(
    app: &AppHandle,
    from: &Path,
    to: &Path,
    persist: impl FnOnce() -> R<()>,
    c: &AtomicBool,
) -> R<()> {
    if from == to {
        return Ok(());
    }
    if to.starts_with(from) || from.starts_with(to) {
        return Err(
            "Choose a separate storage folder, not a folder inside the current engine store."
                .into(),
        );
    }
    store::safe_dir(to, true)?;
    let moved = store::migrate(from, to, c)?;
    if let Err(e) = persist() {
        // A post-commit UI notification can fail even if the new preference is durable.
        if moved && base(app, &config(app)).as_deref() != Ok(to) {
            let _ = store::uninstall(to);
        }
        return Err(e);
    }
    if moved {
        store::uninstall(from).map_err(|e|format!("The engine is ready in its new folder, but the old files could not be removed: {e}"))?
    }
    Ok(())
}
#[tauri::command]
pub async fn engine_pick_directory(app: AppHandle, window: WebviewWindow) -> R<Status> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let manager = app.state::<EngineManager>();
        let (_slot, c) = manager.begin("storage")?;
        let selected = on_main(&app, move |_| os::choose_folder(&window))?;
        if let Some(p) = selected {
            let from = base(&app, &config(&app))?;
            let to = p.join("START-UP/engines");
            let value = to
                .to_str()
                .ok_or("The selected folder cannot be saved.")?
                .to_owned();
            change_folder(
                &app,
                &from,
                &to,
                || {
                    change(
                        &app,
                        move |s| {
                            let mut s = s.clone();
                            s.engines_dir = value;
                            Ok(s)
                        },
                        None,
                    )
                    .map(|_| ())
                },
                &c,
            )?;
            super::engine_available(&app, "ffmpeg");
        }
        status(&app)
    })
    .await
    .map_err(|e| e.to_string())?
}
fn media(
    app: &AppHandle,
    action: &str,
    root: &Path,
    c: &AtomicBool,
    send: &impl Fn(Progress),
) -> R<()> {
    if action == "uninstall" {
        send(Progress::new(
            "ffmpeg",
            "removing",
            "Removing only the app-managed Media Engine.",
        ));
        return store::uninstall(root);
    }
    store::safe_dir(root, true)?;
    let scratch = tempfile::Builder::new()
        .prefix(".download-")
        .tempdir_in(root)
        .map_err(|e| e.to_string())?;
    let sha = scratch.path().join("release.sha256");
    let pkg = scratch.path().join("release.zip");
    send(Progress::new(
        "ffmpeg",
        "downloading",
        "Checking the release with its publisher.",
    ));
    transfer::get(scratch.path(), &sha, true, c, send)?;
    let digest = store::checksum(&fs::read_to_string(&sha).map_err(|e| e.to_string())?)?;
    transfer::get(scratch.path(), &pkg, false, c, send)?;
    send(Progress::new(
        "ffmpeg",
        "verifying",
        "Verifying the archive length and publisher SHA-256.",
    ));
    let verified = store::verify(&pkg, digest, c)?;
    send(Progress::new(
        "ffmpeg",
        "extracting",
        "Installing FFmpeg and FFprobe into local storage.",
    ));
    store::install(verified, root, c)?;
    // A managed install explicitly selected here supersedes a stale manual override.
    if !config(app).conversion_ffmpeg_path.is_empty() {
        change(
            app,
            |s| {
                let mut n = s.clone();
                n.conversion_ffmpeg_path.clear();
                Ok(n)
            },
            None,
        )?;
    }
    super::engine_available(app, "ffmpeg");
    Ok(())
}
fn office(app: &AppHandle, action: &str, c: &AtomicBool, send: &impl Fn(Progress)) -> R<()> {
    let s = config(app);
    let (_, l) = resolved_paths(app, &s);
    let prior = detect("", &l).soffice;
    if action == "uninstall" {
        if !own_office(app, prior.as_deref()) {
            return Err(
                "LibreOffice is managed outside this app. Your installation was left untouched."
                    .into(),
            );
        }
        transfer::office(action, c, send)?;
        if let Ok(p) = office_receipt(app) {
            let _ = fs::remove_file(p);
        }
        return Ok(());
    }
    let default_prior = detect("", "").soffice;
    let owned = own_office(app, default_prior.as_deref());
    if action == "install" && prior.is_some() {
        super::engine_available(app, "soffice");
        return Ok(());
    }
    send(Progress::new(
        "soffice",
        "installing",
        "Windows App Installer is starting. Review any Windows permission prompt.",
    ));
    transfer::office(action, c, send)?;
    let detected = detect("", "").soffice.ok_or(
        "Windows finished, but LibreOffice was not detected. Choose Locate Existing or Re-check.",
    )?;
    if default_prior.is_none() || owned {
        write_receipt(app, &detected)?;
    }
    if !s.conversion_soffice_path.is_empty() {
        change(
            app,
            |s| {
                let mut n = s.clone();
                n.conversion_soffice_path.clear();
                Ok(n)
            },
            None,
        )?;
    }
    super::engine_available(app, "soffice");
    Ok(())
}
#[tauri::command]
pub async fn engine_action(
    app: AppHandle,
    window: WebviewWindow,
    engine: String,
    action: String,
) -> R<()> {
    settings_only(&window)?;
    if !matches!(engine.as_str(), "ffmpeg" | "soffice") {
        return Err("Unknown engine.".into());
    }
    if action == "official" {
        return os::official(if engine == "ffmpeg" {
            os::MEDIA_PAGE
        } else {
            os::OFFICE_PAGE
        });
    }
    if action == "cancel" {
        return app.state::<EngineManager>().cancel(&engine);
    }
    if !matches!(action.as_str(), "install" | "update" | "uninstall") {
        return Err("Unknown engine action.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let manager = app.state::<EngineManager>();
        let (_slot, c) = manager.begin(&engine)?;
        let root = base(&app, &config(&app))?;
        let send = |p| manager.report(&app, p);
        let result = if engine == "ffmpeg" {
            media(&app, &action, &root, &c, &send)
        } else {
            office(&app, &action, &c, &send)
        };
        match &result {
            Ok(()) => {
                if action == "uninstall" {
                    let rt = app.state::<super::Runtime>();
                    *lock(&rt.cache) = None;
                }
                send(Progress::new(
                    &engine,
                    if action == "uninstall" {
                        "removed"
                    } else {
                        "ready"
                    },
                    if action == "uninstall" {
                        "Engine removed. Your converted files were not changed."
                    } else {
                        "Ready to convert."
                    },
                ));
            }
            Err(e) => send(Progress::new(
                &engine,
                if c.load(Ordering::Acquire) {
                    "cancelled"
                } else {
                    "error"
                },
                e,
            )),
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}
