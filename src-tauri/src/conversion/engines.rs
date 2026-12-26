//! All network-capable actions originate in explicit Settings commands.
//! Local status, detection, queue inspection and application startup do not download anything.
mod store;
mod transfer;
use super::{config, lock};
use crate::{
    converter::optional::{detect, detect_office},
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
    thread,
    time::{Duration, Instant},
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
    cleanup_bytes: Option<u64>,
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
    checks: Mutex<()>,
    snapshot: Mutex<Option<Status>>,
    progress: Mutex<Option<Progress>>,
}
pub(super) struct Slot<'a>(&'a EngineManager);
impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *lock(&self.0.action) = None
    }
}
struct Mutation<'a>(&'a super::Runtime, AppHandle);
impl Mutation<'_> {
    fn reserve<'a>(rt: &'a super::Runtime, app: &AppHandle) -> R<Mutation<'a>> {
        // The compression size panel can still be probing engine metadata
        // before the conversion lane is claimed. Use its guard to prevent a
        // simultaneous direct compression scan and engine mutation.
        let panels = lock(&rt.compression);
        if panels.occupied(super::Shell::Bar) || panels.occupied(super::Shell::Dock) {
            return Err(
                "Finish or close the open compression panel before changing engines.".into(),
            );
        }
        if rt.busy.swap(true, Ordering::AcqRel) {
            return Err("Finish the running conversion before changing engines.".into());
        }
        drop(panels);
        Ok(Mutation(rt, app.clone()))
    }
}
impl Drop for Mutation<'_> {
    fn drop(&mut self) {
        // Clear cache even on a partial filesystem failure.
        *lock(&self.0.cache) = None;
        self.0.busy.store(false, Ordering::Release);
        super::maybe_resume(&self.1, None);
    }
}
pub(crate) static STOPPING: AtomicBool = AtomicBool::new(false);
impl EngineManager {
    pub fn shutdown(&self) {
        STOPPING.store(true, Ordering::Release);
        if let Some((_, c)) = lock(&self.action).as_ref() {
            c.store(true, Ordering::Release);
        }
        for _ in 0..100 {
            if lock(&self.action).is_none() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    }
    pub(super) fn check_guard(&self) -> std::sync::MutexGuard<'_, ()> {
        lock(&self.checks)
    }
    pub(super) fn begin(&self, k: &str) -> R<(Slot<'_>, Arc<AtomicBool>)> {
        let mut lane = lock(&self.action);
        if lane.is_some() || STOPPING.load(Ordering::Acquire) {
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
    let mut path = if s.engines_dir.is_empty() {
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
    // Keep an existing pre-Sprint-33 default managed install discoverable,
    // without moving large files or changing a user's explicit choice.
    if s.engines_dir.is_empty() && !store::has_managed_files(&path) {
        if let Some(local_app) = path.parent().and_then(Path::parent) {
            let legacy = local_app.join("START-UP/engines");
            if store::has_managed_files(&legacy) {
                path = legacy;
            }
        }
    }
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
fn display_path(p: &str) -> String {
    // Never surface the raw extended-length or UNC-prefixed form in the UI.
    if let Some(r) = p.strip_prefix(r"\\?\") {
        if let Some(unc) = r.strip_prefix("UNC\\") {
            return format!("\\\\{unc}");
        }
        return r.to_string();
    }
    p.to_string()
}
fn media_directory(root: R<PathBuf>) -> String {
    root.map(|r| display_path(&r.to_string_lossy()))
        .unwrap_or_else(|e| format!("Media folder unavailable: {e}"))
}
#[test]
fn display_paths_keep_drive_and_unc_roots() {
    assert_eq!(display_path(r"\\?\C:\Program Files"), r"C:\Program Files");
    assert_eq!(display_path(r"\\?\UNC\server\files"), r"\\server\files");
}
#[test]
fn invalid_media_folder_is_a_card_warning() {
    assert_eq!(
        media_directory(Err("denied".into())),
        "Media folder unavailable: denied"
    );
}
fn status(app: &AppHandle) -> R<Status> {
    let s = config(app);
    let root = base(app, &s);
    let (f, l) = resolved_paths(app, &s);
    let found = detect(&f, &l);
    let own = root
        .as_ref()
        .ok()
        .and_then(|r| store::active(r))
        .and_then(|p| fs::canonicalize(p.join("ffmpeg.exe")).ok());
    let managed =
        own.is_some() && own == found.ffmpeg.as_ref().and_then(|p| fs::canonicalize(p).ok());
    let residual = root.as_ref().is_ok_and(|r| store::has_managed_files(r));
    let media = EngineInfo {
        managed,
        cleanup_bytes: (!managed && residual)
            .then(|| root.as_ref().ok().and_then(|r| store::disk_bytes(r)))
            .flatten(),
        bytes: if managed {
            root.as_ref().ok().and_then(|r| store::disk_bytes(r))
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
        path: found.ffmpeg.map(|p| display_path(&p.to_string_lossy())),
    };
    let document = EngineInfo {
        managed: own_office(app, found.soffice.as_deref()),
        cleanup_bytes: None,
        bytes: found.soffice.as_ref().and_then(|p| sum_office(p)),
        version: found.soffice.as_ref().and_then(|p| os::version(p, false)),
        path: found.soffice.map(|p| display_path(&p.to_string_lossy())),
    };
    Ok(Status {
        directory: media_directory(root),
        winget: os::winget().is_some(),
        media,
        document,
        progress: lock(&app.state::<EngineManager>().progress).clone(),
    })
}
#[tauri::command]
pub async fn engine_status(app: AppHandle, window: WebviewWindow) -> R<Status> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let manager = app.state::<EngineManager>();
        let _check = manager.check_guard();
        let Ok((_slot, _)) = manager.begin("check") else {
            let mut last = lock(&manager.snapshot)
                .clone()
                .ok_or("An engine operation is running.")?;
            last.progress = lock(&manager.progress).clone();
            return Ok(last);
        };
        let state = status(&app)?;
        *lock(&manager.snapshot) = Some(state.clone());
        Ok(state)
    })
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
        let rt = app.state::<super::Runtime>();
        let selected = on_main(&app, move |_| os::choose_folder(&window))?;
        if let Some(p) = selected {
            let mutation = Mutation::reserve(&rt, &app)?;
            let from = base(&app, &config(&app))?;
            super::pickers::local_path(&p)?;
            let to = p;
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
            drop(mutation);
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
    let _root_pins = store::pin_existing_dirs(root)?;
    let scratch = tempfile::Builder::new()
        .prefix(".download-")
        .tempdir_in(root)
        .map_err(|e| e.to_string())?;
    let _scratch_pins = store::pin_existing_dirs(scratch.path())?;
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
        "Verifying SHA-256 against the publisher’s release.",
    ));
    let verified = store::verify(&pkg, digest, c)?;
    send(Progress::new(
        "ffmpeg",
        "extracting",
        "Setting up FFmpeg and FFprobe in your local engine folder.",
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
    Ok(())
}
fn office(app: &AppHandle, action: &str, c: &AtomicBool, send: &impl Fn(Progress)) -> R<()> {
    let s = config(app);
    let (_, l) = resolved_paths(app, &s);
    let prior = detect_office(&l);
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
    let default_prior = detect_office("");
    let owned = own_office(app, default_prior.as_deref());
    if action == "install" && prior.is_some() {
        return Ok(());
    }
    send(Progress::new(
        "soffice",
        "installing",
        "Installing LibreOffice via Windows Package Manager — approve Windows UAC if prompted…",
    ));
    transfer::office(action, c, send)?;
    // A silent MSI can finish writing LibreOffice a moment after WinGet reports
    // success, so retry detection briefly instead of failing instantly.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut standard = detect_office("");
    let detected = loop {
        let (_, custom) = resolved_paths(app, &config(app));
        store::cancelled(c)?;
        let found = standard.clone().or_else(|| {
            (!custom.is_empty())
                .then(|| detect_office(&custom))
                .flatten()
        });
        if found.is_some() {
            break found;
        }
        if c.load(Ordering::Acquire) || Instant::now() >= deadline {
            break None;
        }
        for _ in 0..15 {
            store::cancelled(c)?;
            if Instant::now() >= deadline {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        store::cancelled(c)?;
        if Instant::now() >= deadline {
            break None;
        }
        standard = detect_office("");
    };
    let detected = detected.ok_or(
        "Windows finished, but LibreOffice was not detected. Choose Locate soffice.exe or Re-check.",
    )?;
    if standard.is_some() && (default_prior.is_none() || owned) {
        if let Err(e) = write_receipt(app, &detected) {
            // The installation has succeeded. Do not mark it as app-owned if
            // the receipt cannot be persisted; Windows can still uninstall it.
            eprintln!("[engines] Could not record LibreOffice ownership: {e}");
        }
    }
    if standard.is_some() && !s.conversion_soffice_path.is_empty() {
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
        return os::official(&engine);
    }
    if action == "cancel" {
        return app.state::<EngineManager>().cancel(&engine);
    }
    if !matches!(action.as_str(), "install" | "update" | "uninstall") {
        return Err("Unknown engine action.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let manager = app.state::<EngineManager>();
        let (slot, c) = manager.begin(&engine)?;
        let rt = app.state::<super::Runtime>();
        let mutation = Mutation::reserve(&rt, &app)?;
        let send = |p| manager.report(&app, p);
        send(Progress::new(
            &engine,
            "preparing",
            "Preparing the engine operation…",
        ));
        let result = store::cancelled(&c).and_then(|_| {
            store::cancelled(&c)?;
            if engine == "ffmpeg" {
                media(&app, &action, &base(&app, &config(&app))?, &c, &send)
            } else {
                office(&app, &action, &c, &send)
            }
        });
        drop(mutation);
        drop(slot);
        match &result {
            Ok(()) => {
                if action != "uninstall" {
                    // The conversion lane and detection cache must be released before
                    // resuming the queued native drop.
                    super::engine_available(&app, &engine);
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
