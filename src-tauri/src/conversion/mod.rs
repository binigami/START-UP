//! The renderer knows session handles and output formats, never source paths.
//! Only the OS can supply the files in a session; only a confirmed native Drop
//! can consume it, once, from the same visible shell.
pub(crate) mod compression_bridge;
pub mod engines;
mod queue;
pub mod sample;
pub use queue::PendingView;
pub mod history;
pub mod pickers;
use crate::{
    converter::{
        self,
        optional::{detect, Engines},
        Options, Outcome,
    },
    features::notch::positioning::Shell,
    preferences::settings_only,
    settings::{Settings, Store},
};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, PhysicalPosition, WebviewWindow};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}
fn config(app: &AppHandle) -> Settings {
    lock(&app.state::<Store>().current).clone()
}
fn allowed(s: &Settings, k: Shell) -> bool {
    !crate::safe_mode::active()
        && s.conversion_enabled
        && match k {
            Shell::Bar => s.bar_enabled && s.conversion_allow_on_bar,
            Shell::Dock => s.dock_enabled && s.conversion_allow_on_dock,
        }
}
pub(crate) fn output(app: &AppHandle, s: &Settings) -> Result<PathBuf, String> {
    if s.conversion_output_dir.is_empty() {
        Ok(app
            .path()
            .document_dir()
            .map_err(|e| e.to_string())?
            .join("START-UP")
            .join("Conversions"))
    } else {
        let p = PathBuf::from(&s.conversion_output_dir);
        if !p.is_absolute() {
            return Err("Choose an absolute output folder in Settings.".into());
        }
        Ok(p)
    }
}
fn matte(s: &str) -> [u8; 3] {
    if s == "black" {
        return [0; 3];
    }
    if let Some(rgb) = s.strip_prefix('#').and_then(|x| {
        if x.len() == 6 {
            u32::from_str_radix(x, 16).ok()
        } else {
            None
        }
    }) {
        [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]
    } else {
        [255; 3]
    }
}
const TTL: Duration = Duration::from_secs(20);
const BATCH: usize = 64;
type Point = [f64; 2];
struct Ticket {
    paths: Vec<PathBuf>,
    requires: Option<&'static str>,
}
struct Session {
    token: u64,
    paths: Vec<PathBuf>,
    xy: Point,
    targets: Option<Value>,
    dropped: bool,
    at: Instant,
}
#[derive(Default)]
struct Drags {
    job: Option<(Shell, u64, bool)>,
    seq: u64,
    lanes: [Option<Session>; 2],
    pending: [Option<u64>; 2],
    inspecting: bool,
}
impl Drags {
    fn begin(&mut self, k: Shell, paths: Vec<PathBuf>, xy: Point, drop: bool) -> u64 {
        self.seq = self.seq.wrapping_add(1).max(1);
        let t = self.seq;
        self.lanes[k.idx()] = Some(Session {
            token: t,
            paths,
            targets: None,
            xy,
            dropped: drop,
            at: Instant::now(),
        });
        self.pending[k.idx()] = Some(t);
        t
    }
    fn consume(&mut self, k: Shell, t: u64, target: &str) -> Result<Ticket, String> {
        let l = &mut self.lanes[k.idx()];
        let s = l
            .as_ref()
            .filter(|s| s.token == t && s.dropped && s.at.elapsed() < TTL)
            .ok_or("The drop is no longer active.")?;
        let row = s
            .targets
            .as_ref()
            .and_then(Value::as_array)
            .and_then(|a| {
                a.iter()
                    .find(|r| r["id"] == target && r["placeholder"] == false)
            })
            .ok_or("This format is unavailable for this drop.")?;
        let requires = if row["enabled"] == true {
            None
        } else {
            Some(match row["status"].as_str() {
                Some("needs_media_engine") => "ffmpeg",
                Some("needs_document_engine") => "soffice",
                _ => return Err("This format is unavailable for this drop.".into()),
            })
        };
        Ok(Ticket {
            paths: l.take().expect("checked session").paths,
            requires,
        })
    }
}
#[derive(Default)]
pub struct Runtime {
    os_drag: [AtomicBool; 2],
    compression: Mutex<compression_bridge::Sessions>,
    drags: Mutex<Drags>,
    busy: AtomicBool,
    cache: Mutex<Option<(String, String, Engines)>>,
    waiting: Mutex<queue::Waiting>,
    history_lock: Mutex<()>,
    results: Mutex<[Option<(String, PathBuf)>; 2]>,
}
fn engines(app: &AppHandle, s: &Settings, recheck: bool) -> Engines {
    let state = app.state::<Runtime>();
    let (fpath, spath) = engines::resolved_paths(app, s);
    let mut cache = lock(&state.cache);
    if !recheck {
        if let Some((f, l, v)) = &*cache {
            if f == &fpath && l == &spath {
                return v.clone();
            }
        }
    }
    let e = detect(&fpath, &spath);
    *cache = Some((fpath, spath, e.clone()));
    e
}
#[tauri::command]
pub async fn conversion_engines(window: WebviewWindow, app: AppHandle) -> Result<Value, String> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move||{
 let manager=app.state::<engines::EngineManager>();let _check=manager.check_guard();let (_slot,_)=manager.begin("check")?;let s=config(&app);let e=engines(&app,&s,true);maybe_resume(&app,None); Ok(json!({"ffmpeg":e.ffmpeg,"ffprobe":e.ffprobe,"soffice":e.soffice,"pdf_writer":e.pdf_writer,"pdf_impress":e.pdf_impress,"images":converter::BUILTIN_IMAGES,"output_dir":output(&app,&s)?}))
 }).await.map_err(|e|e.to_string())?
}
#[tauri::command]
pub async fn conversion_preview(
    window: WebviewWindow,
    app: AppHandle,
    sample: String,
) -> Result<Vec<converter::Target>, String> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let s = config(&app);
        converter::preview(
            &sample,
            &engines(&app, &s, false),
            s.conversion_show_placeholders,
        )
        .map(|targets| visible_targets(targets, s.conversion_ready_only))
    })
    .await
    .map_err(|e| e.to_string())?
}
fn visible_targets(
    mut targets: Vec<converter::Target>,
    ready_only: bool,
) -> Vec<converter::Target> {
    if ready_only {
        targets.retain(|t| t.enabled)
    }
    targets
}

// Wry on Windows already calls ScreenToClient before publishing the physical
// IDropTarget point. Subtracting the monitor/window origin a second time breaks
// displays to the left of the primary. Divide once, using this window's DPI.
fn logical(pos: PhysicalPosition<f64>, scale: f64) -> Option<Point> {
    (scale.is_finite() && scale > 0. && pos.x.is_finite() && pos.y.is_finite())
        .then_some([pos.x / scale, pos.y / scale])
}
fn drag_msg(app: &AppHandle, k: Shell, phase: &str, s: &Session, with_targets: bool) {
    let mut data = json!({"phase":phase,"token":s.token.to_string(),"x":s.xy[0],"y":s.xy[1],"count":s.paths.len()});
    if with_targets {
        data["targets"] = s.targets.clone().unwrap_or_else(|| json!([]))
    }
    if let Err(e) = app.emit_to(k.label(), "conversion:drag", data) {
        eprintln!("[conversion] {phase}: {e}")
    };
}
fn inspect_queue(app: AppHandle) {
    let rt = app.state::<Runtime>();
    loop {
        let task = {
            let mut d = lock(&rt.drags);
            let t = [Shell::Bar, Shell::Dock].into_iter().find_map(|k| {
                let t = d.pending[k.idx()].take()?;
                let s = d.lanes[k.idx()].as_ref().filter(|s| s.token == t)?;
                Some((k, t, s.paths.clone()))
            });
            if t.is_none() {
                d.inspecting = false
            }
            t
        };
        let Some((k, t, paths)) = task else { return };
        let cfg = config(&app);
        let found = if allowed(&cfg, k) {
            converter::inspect(
                &paths,
                &engines(&app, &cfg, false),
                cfg.conversion_show_placeholders,
            )
            .and_then(|a| {
                let a = visible_targets(a, cfg.conversion_ready_only);
                if a.is_empty() {
                    return Err(
                        "No ready formats for this file. You can install an engine in Settings."
                            .into(),
                    );
                }
                serde_json::to_value(a).map_err(|e| e.to_string())
            })
        } else {
            Err("Conversion is disabled.".into())
        };
        let found = if (cfg.shelf_enabled
            || (k == Shell::Bar && crate::phone_bridge::connected_phone_info(&app).is_some()))
            && paths
                .iter()
                .all(|p| pickers::local_path(p).is_ok() && p.is_file())
        {
            let mut rows = found.unwrap_or_else(|_| json!([]));
            if let Some(items) = rows.as_array_mut() {
                items.retain(|row| row["id"] != "merge_pdf" && row["id"] != "send_to_phone");
                if cfg.shelf_enabled {
                    if paths.iter().all(|p| {
                        p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                            || image::ImageFormat::from_path(p).is_ok_and(|f| f.reading_enabled())
                    }) {
                        items.push(json!({"id":"merge_pdf","label":"Merge into PDF","hint":"Choose page order in Shelf","enabled":true,"placeholder":false,"status":"ready"}));
                    }
                    items.insert(0,json!({"id":"shelf","label":"Shelf","hint":"Hold files here","enabled":true,"placeholder":false,"status":"ready"}));
                }
                if k == Shell::Bar {
                    if let Some((phone_name, link)) =
                        crate::phone_bridge::connected_phone_info(&app)
                    {
                        let insert_idx = usize::from(cfg.shelf_enabled && !items.is_empty());
                        items.insert(
                            insert_idx,
                            json!({
                                "id": "send_to_phone",
                                "label": "Send to Phone",
                                "hint": format!("{phone_name} · {link}"),
                                "enabled": true,
                                "placeholder": false,
                                "status": "ready"
                            }),
                        );
                    }
                }
            }
            Ok(rows)
        } else {
            found
        };
        // Serialize publication with actual OLE events on the UI dispatcher.
        // In particular, never hold a mutex on the worker while waiting on a WebView.
        let a = app.clone();
        let publish = move || {
            let state = a.state::<Runtime>();
            let mut drags = lock(&state.drags);
            let lane = &mut drags.lanes[k.idx()];
            let Some(session) = lane.as_mut().filter(|s| s.token == t && !s.dropped) else {
                return;
            };
            match found {
                Ok(targets) => {
                    session.targets = Some(targets);
                    drag_msg(&a, k, "enter", session, true);
                }
                Err(message) => {
                    let payload = json!({"phase":"error","token":t.to_string(),"message":message,"x":session.xy[0],"y":session.xy[1]});
                    *lane = None;
                    state.os_drag[k.idx()].store(false, Ordering::Relaxed);
                    drop(drags);
                    let _ = a.emit_to(k.label(), "conversion:drag", payload);
                }
            }
        };
        if let Err(e) = app.run_on_main_thread(publish) {
            eprintln!("[conversion] publish formats: {e}");
        }
    }
}
#[cfg(windows)]
pub fn dragging_files(app: &AppHandle, k: Shell) -> bool {
    app.try_state::<Runtime>()
        .is_some_and(|r| r.os_drag[k.idx()].load(Ordering::Relaxed))
}
pub fn invalidate(app: &AppHandle, k: Shell) {
    if let Some(rt) = app.try_state::<Runtime>() {
        lock(&rt.compression).cancel(k, None);
        if !crate::safe_mode::active() {
            maybe_resume(app, None);
        }
        rt.os_drag[k.idx()].store(false, Ordering::Relaxed);
        let mut d = lock(&rt.drags);
        d.pending[k.idx()] = None;
        if let Some((owner, _, cancel)) = d.job.as_mut() {
            if *owner == k {
                *cancel = true
            }
        }
        if let Some(s) = d.lanes[k.idx()].take() {
            drop(d);
            drag_msg(app, k, "leave", &s, false)
        }
    }
}
fn native_drop_allowed(safe: bool, enabled: bool) -> bool {
    !safe && enabled
}
#[test]
fn safe_mode_blocks_all_native_drop_targets() {
    assert!(native_drop_allowed(false, true));
    assert!(!native_drop_allowed(true, true));
    assert!(!native_drop_allowed(false, false));
}
pub fn native_event(win: &tauri::Window, k: Shell, evt: &DragDropEvent) {
    let app = win.app_handle();
    let Some(rt) = app.try_state::<Runtime>() else {
        return;
    };
    let Some(store) = app.try_state::<Store>() else {
        return;
    };
    let enabled = {
        let s = lock(&store.current);
        native_drop_allowed(
            crate::safe_mode::active(),
            s.shelf_enabled
                || allowed(&s, k)
                || (k == Shell::Bar && crate::phone_bridge::connected_phone_info(app).is_some()),
        )
    };
    let i = k.idx();
    if !matches!(evt, DragDropEvent::Over { .. }) {
        rt.os_drag[i].store(enabled && matches!(evt,DragDropEvent::Enter{paths,..} if !paths.is_empty() && paths.len()<=BATCH), Ordering::Relaxed);
    }
    let mut d = lock(&rt.drags);
    if !enabled {
        d.lanes[i] = None;
        d.pending[i] = None;
        return;
    }
    match evt {
        DragDropEvent::Enter { paths, position } | DragDropEvent::Drop { paths, position } => {
            let Some(xy) = win
                .scale_factor()
                .ok()
                .and_then(|dpi| logical(*position, dpi))
            else {
                return;
            };
            // Native hover and OLE callbacks are independently scheduled. Reject
            // any fast Enter/Drop that landed in the stable canvas's blank space.
            if !app
                .try_state::<crate::shells::Desktop>()
                .is_some_and(|desktop| desktop.accepts_drop(k, xy))
            {
                rt.os_drag[i].store(false, Ordering::Relaxed);
                if d.lanes[i].as_ref().is_some_and(|s| !s.dropped) {
                    if let Some(s) = d.lanes[i].take() {
                        drag_msg(app, k, "leave", &s, false);
                    }
                    d.pending[i] = None;
                }
                return;
            }
            if paths.is_empty() || paths.len() > BATCH {
                d.lanes[i] = None;
                let _=app.emit_to(k.label(),"conversion:drag",json!({"phase":"error","message":"Drop between 1 and 64 local files.","x":xy[0],"y":xy[1]}));
                return;
            }
            let drop = matches!(evt, DragDropEvent::Drop { .. });
            if drop {
                if let Some(s) = d.lanes[i]
                    .as_mut()
                    .filter(|s| s.paths == *paths && !s.dropped && s.targets.is_some())
                {
                    s.xy = xy;
                    s.dropped = true;
                    s.at = Instant::now();
                    drag_msg(app, k, "drop", s, true);
                } else {
                    let token = d.lanes[i]
                        .take()
                        .map(|s| s.token.to_string())
                        .unwrap_or_default();
                    d.pending[i] = None;
                    let _=app.emit_to(k.label(),"conversion:drag",json!({"phase":"error","token":token,"x":xy[0],"y":xy[1],"message":"Drop again once the formats are visible."}));
                }
                return;
            }
            d.begin(k, paths.clone(), xy, drop);
            if !d.inspecting {
                d.inspecting = true;
                let a = app.clone();
                tauri::async_runtime::spawn_blocking(move || inspect_queue(a));
            }
        }
        DragDropEvent::Over { position } => {
            if let Some(s) = d.lanes[i].as_mut().filter(|s| !s.dropped) {
                if let Some(xy) = win
                    .scale_factor()
                    .ok()
                    .and_then(|dpi| logical(*position, dpi))
                {
                    if xy != s.xy {
                        s.xy = xy;
                        s.at = Instant::now();
                        if s.targets.is_some() {
                            drag_msg(app, k, "over", s, false)
                        }
                    }
                }
            }
        }
        DragDropEvent::Leave => {
            // OLE sometimes emits DragLeave after Drop; keep a dropped ticket alive for the JS hit test.
            if d.lanes[i].as_ref().is_some_and(|s| !s.dropped) {
                if let Some(s) = d.lanes[i].take() {
                    drag_msg(app, k, "leave", &s, false)
                }
                d.pending[i] = None
            }
        }
        _ => {}
    }
}
#[tauri::command]
pub fn conversion_cancel(
    window: WebviewWindow,
    app: AppHandle,
    token: String,
) -> Result<(), String> {
    let k = Shell::from_label(window.label())?;
    let rt = app.state::<Runtime>();
    let mut d = lock(&rt.drags);
    let released = if let Ok(t) = token.parse::<u64>() {
        let mut panels = lock(&rt.compression);
        let old = panels.occupied(k);
        panels.cancel(k, Some(t));
        old && !panels.occupied(k)
    } else {
        false
    };
    if let Some((owner, t, cancel)) = d.job.as_mut() {
        if *owner == k && Some(*t) == token.parse().ok() {
            *cancel = true
        }
    }
    if d.lanes[k.idx()]
        .as_ref()
        .is_some_and(|s| Some(s.token) == token.parse().ok())
    {
        rt.os_drag[k.idx()].store(false, Ordering::Relaxed);
        d.lanes[k.idx()] = None;
        d.pending[k.idx()] = None
    }
    let removed = lock(&rt.waiting).cancel_owned(k, &token);
    drop(d);
    if removed {
        publish_pending(&app);
    }
    if released {
        maybe_resume(&app, None)
    }
    Ok(())
}
#[derive(Serialize, Clone)]
struct Progress<'a> {
    token: &'a str,
    status: &'a str,
    index: usize,
    total: usize,
    name: &'a str,
    message: &'a str,
    source_bytes: Option<u64>,
    output_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    percent: Option<u8>,
}
fn emit(app: &AppHandle, k: Shell, p: &Progress<'_>) {
    if let Err(e) = app.emit_to(k.label(), "conversion:progress", p) {
        eprintln!("[conversion] progress: {e}")
    }
}
struct Busy<'a>(&'a Runtime);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        lock(&self.0.drags).job = None;
        self.0.busy.store(false, Ordering::Release)
    }
}
#[tauri::command]
pub async fn conversion_drop(
    window: WebviewWindow,
    app: AppHandle,
    token: String,
    target: String,
) -> Result<(), String> {
    let k = Shell::from_label(window.label())?;
    let t = token.parse().map_err(|_| "Invalid drop ticket.")?;
    tauri::async_runtime::spawn_blocking(move || {
        if crate::safe_mode::active() {
            return Err("File drops are disabled in Screen-Share Safe Mode".into());
        }
        let rt = app.state::<Runtime>();
        let cfg = config(&app);
        if matches!(target.as_str(),"shelf"|"merge_pdf")&&cfg.shelf_enabled{
            let ticket=lock(&rt.drags).consume(k,t,&target)?;
            return crate::shelf::stage(&app,&ticket.paths,"dropped",0,target=="merge_pdf").map(|_|())
        }
        if target == "send_to_phone" && k == Shell::Bar {
            let ticket = lock(&rt.drags).consume(k, t, &target)?;
            return crate::phone_bridge::enqueue_file_beams(&app, ticket.paths);
        }
        if !allowed(&cfg, k) {
            return Err("Conversion is disabled.".into());
        }
        let mut drags = lock(&rt.drags);
        let ticket = drags.consume(k, t, &target)?;
        if let Some(engine) = ticket.requires {
            if cfg.conversion_ready_only {
                return Err("Ready-only formats are enabled.".into());
            }
            lock(&rt.waiting).set(queue::Job::capture(t,k,ticket.paths,target,engine)?)?;
            drop(drags);
            publish_pending(&app);
            let payload=json!({"token":token,"status":"queued","message":"File is waiting in Settings › Conversion › Engines.","index":0,"total":0});
            let _=app.emit_to(k.label(),"conversion:progress",payload);
            if cfg.conversion_engine_autopopup && !crate::safe_mode::active() {
                // The drop is still queued; report the routing failure without
                // falsely cancelling its pending ticket.
                crate::studio::show_engines(&app, engine).unwrap_or_else(|e| {
                    eprintln!("[conversion] Open Engine Manager: {e}");
                });
            }
            // Handles the race where installation completed between DragEnter and Drop.
            maybe_resume(&app,Some(engine));
            return Ok(())
        }
        if target == "compress" {
            drop(drags);
            return compression_bridge::scan(&app,k,t,ticket.paths,None)
        }
        if rt.busy.swap(true, Ordering::AcqRel) {
            return Err("A conversion or engine setup is already running. Try this drop again when ready.".into())
        }
        // Publish the cancellable job in the same lock acquisition as consuming
        // the native drop so Escape cannot fall into the gap between them.
        drags.job=Some((k,t,false));
        drop(drags);
        let guarded=Busy(&rt);
        let result=run_files(&app,k,t,ticket.paths,&target);
        drop(guarded); maybe_resume(&app,None);result.map(|_|())
    }).await.map_err(|e|e.to_string())?
}
struct BatchResult {
    message: String,
    failed: bool,
}
fn run_files(
    app: &AppHandle,
    k: Shell,
    t: u64,
    paths: Vec<PathBuf>,
    target: &str,
) -> Result<BatchResult, String> {
    let rt = app.state::<Runtime>();
    let cfg = config(app);
    let token = t.to_string();
    let opt = Options {
        output_dir: output(app, &cfg)?,
        save_duplicates: cfg.conversion_save_duplicates,
        quality: cfg.conversion_quality_preset.clone(),
        matte: matte(&cfg.conversion_jpg_matte),
    };
    if target == "split_images" {
        let mut count = 0;
        let mut job_total = converter::pdf_ops::SplitBudget::default();
        for input in &paths {
            let cancelled = || {
                !allowed(&config(app), k)
                    || lock(&rt.drags)
                        .job
                        .is_some_and(|(owner, id, cancel)| owner == k && id == t && cancel)
            };
            let result = converter::pdf_ops::split(
                input,
                &opt.output_dir,
                cancelled,
                |path, index, total| {
                    remember_result(&rt, k, &token, &path);
                    count += 1;
                    emit(
                        app,
                        k,
                        &Progress {
                            token: &token,
                            status: "working",
                            index,
                            total,
                            name: "",
                            message: "Saving PDF pages",
                            source_bytes: None,
                            output_bytes: None,
                            percent: Some((100 * index / total) as u8),
                        },
                    );
                    Ok(())
                },
                &mut job_total,
            );
            match result {
                Ok(()) => {
                    crate::usage_receipt::add(app, crate::usage_receipt::Metric::Converted, 1)
                }
                Err(reason) => {
                    let message = format!("Saved {count} page PDFs in {}. Split stopped: {reason} Previously saved pages and the original are unchanged.", opt.output_dir.display());
                    emit(
                        app,
                        k,
                        &Progress {
                            token: &token,
                            status: "error",
                            index: count,
                            total: count,
                            name: "",
                            message: &message,
                            source_bytes: None,
                            output_bytes: None,
                            percent: None,
                        },
                    );
                    return Err(message);
                }
            }
        }
        let message = format!("Saved {count} page PDFs in {}", opt.output_dir.display());
        emit(
            app,
            k,
            &Progress {
                token: &token,
                status: "done",
                index: count,
                total: count,
                name: "",
                message: &message,
                source_bytes: None,
                output_bytes: None,
                percent: None,
            },
        );
        if cfg.conversion_open_folder_after {
            if let Err(reason) = pickers::open_dir(&opt.output_dir) {
                eprintln!("[conversion] PDF pages saved but could not open folder: {reason}");
            }
        }
        return Ok(BatchResult {
            message,
            failed: false,
        });
    }
    let e = engines(app, &cfg, false);
    let total = paths.len();
    let mut saved = 0;
    let mut skipped = 0;
    let mut errors = 0;
    let mut first_error = None;
    let mut cancelled = 0;
    for (ix, path) in paths.iter().enumerate() {
        if !allowed(&config(app), k) || lock(&rt.drags).job.is_some_and(|j| j.2) {
            cancelled = total - ix;
            break;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let mut p = Progress {
            token: &token,
            status: "working",
            index: ix + 1,
            total,
            name: &name,
            message: "Converting",
            source_bytes: None,
            output_bytes: None,
            percent: None,
        };
        match converter::convert_reporting(path, target, &opt, &e, |stage, pct| {
            p.message = stage;
            p.percent = pct;
            emit(app, k, &p);
            p.percent = None;
        }) {
            Ok(Outcome::Saved {
                path,
                source_bytes,
                output_bytes,
            }) => {
                saved += 1;
                if let Err(e) =
                    crate::shelf::land(app, std::slice::from_ref(&path), "converted", source_bytes)
                {
                    let _ = app.emit("shelf:error", e);
                }
                if let Err(e) = history::append(
                    app,
                    &name,
                    target,
                    "convert",
                    &path,
                    source_bytes,
                    output_bytes,
                ) {
                    eprintln!("[conversion] saved file but history unavailable: {e}")
                }
                remember_result(&rt, k, &token, &path);
                p.status = "saved";
                p.percent = Some(100);
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                p.name = &name;
                let msg = format!("Converted: {name}");
                p.message = &msg;
                p.source_bytes = Some(source_bytes);
                p.output_bytes = Some(output_bytes);
                emit(app, k, &p);
            }
            Ok(Outcome::Skipped { path }) => {
                skipped += 1;
                remember_result(&rt, k, &token, &path);
                p.status = "skipped";
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let msg = format!("Already converted: {name}");
                p.name = &name;
                p.message = &msg;
                emit(app, k, &p);
            }
            Err(e) => {
                errors += 1;
                if first_error.is_none() {
                    first_error = Some(e.clone());
                }
                p.status = "error";
                p.message = &e;
                emit(app, k, &p);
            }
        }
    }
    let mut msg = format!("{saved} converted · {skipped} skipped · {errors} failed");
    if cancelled > 0 {
        msg.push_str(&format!(" · {cancelled} cancelled"));
    }
    emit(
        app,
        k,
        &Progress {
            token: &token,
            status: "done",
            index: total,
            total,
            name: "",
            message: &msg,
            source_bytes: None,
            output_bytes: None,
            percent: None,
        },
    );
    if saved > 0
        && cancelled == 0
        && !lock(&rt.drags).job.is_some_and(|j| j.2)
        && cfg.conversion_open_folder_after
    {
        pickers::open_dir(&opt.output_dir)?
    }
    if let Some(why) = first_error {
        msg.push_str(" · ");
        msg.push_str(&why);
    }
    Ok(BatchResult {
        message: msg,
        failed: errors != 0 || cancelled != 0,
    })
}
pub(crate) fn publish_pending(app: &AppHandle) {
    let auto = config(app).conversion_engine_autopopup;
    let v = lock(&app.state::<Runtime>().waiting).view(auto);
    let _ = app.emit_to("settings", "conversion:pending", v);
}
#[tauri::command]
pub fn conversion_pending(
    window: WebviewWindow,
    app: AppHandle,
) -> Result<Option<PendingView>, String> {
    settings_only(&window)?;
    let popup = config(&app).conversion_engine_autopopup;
    let rt = app.state::<Runtime>();
    let view = lock(&rt.waiting).view(popup);
    Ok(view)
}
pub fn engine_available(app: &AppHandle, engine: &str) {
    let a = app.clone();
    let key = engine.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(rt) = a.try_state::<Runtime>() else {
            return;
        };
        *lock(&rt.cache) = None;
        maybe_resume(&a, Some(&key));
    });
}
fn maybe_resume(app: &AppHandle, engine: Option<&str>) {
    let rt = app.state::<Runtime>();
    let s = config(app);
    if engines::STOPPING.load(Ordering::Acquire)
        || crate::safe_mode::active()
        || !s.conversion_auto_resume
    {
        return;
    }
    let Some(p) = lock(&rt.waiting).view(s.conversion_engine_autopopup) else {
        return;
    };
    if engine.is_some_and(|key| key != p.engine && !(key == "libreoffice" && p.engine == "soffice"))
    {
        return;
    }
    let a = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _ = resume(&a, &p.id, true);
    });
}
fn resume(app: &AppHandle, id: &str, automatic: bool) -> Result<(), String> {
    let rt = app.state::<Runtime>();
    let cfg = config(app);
    if automatic && !cfg.conversion_auto_resume {
        return Ok(());
    }
    let pending = lock(&rt.waiting)
        .view(false)
        .filter(|p| p.id == id)
        .ok_or("This drop is no longer waiting.")?;
    let e = engines(app, &cfg, false);
    let ready = match pending.engine {
        "ffmpeg" => {
            e.ffmpeg.is_some() && (pending.target != "compress" || e.compression_media_ready())
        }
        "soffice" => e.soffice.is_some(),
        _ => false,
    };
    if rt.busy.swap(true, Ordering::AcqRel) {
        return Err("Another conversion is running.".into());
    }
    let _busy = Busy(&rt);
    // Serialize final permission check with consumption. Not Now and two
    // overlapping ready notifications cannot both consume the same drop.
    let consent = config(app).conversion_auto_resume;
    // Reserve the panel before consuming a waiting ticket. An engine-ready event must
    // never replace another open size editor or drop its file on the floor.
    let mut drags = lock(&rt.drags);
    let (job, compression_slot) = {
        let mut waiting = lock(&rt.waiting);
        let owner = waiting.owner(id).ok_or("This drop is no longer waiting.")?;
        if !allowed(&cfg, owner) {
            return Err("Show the original shell before resuming this drop.".into());
        }
        let mut panels = lock(&rt.compression);
        if pending.target == "compress" && panels.occupied(owner) {
            return if automatic {
                Ok(())
            } else {
                Err("Finish or cancel the open compression panel first.".into())
            };
        }
        let Some(job) = waiting.claim(id, ready, automatic, consent)? else {
            return Ok(());
        };
        let slot = (job.target == "compress").then(|| panels.new_scan(owner, job.token));
        (job, slot)
    };
    let t = job.token;
    let shell = job.shell;
    let target = job.target.clone();
    drags.job = Some((shell, t, false));
    drop(drags);
    publish_pending(app);
    let res = if !allowed(&config(app), shell) {
        Err("This shell's conversion was disabled; drop the file again when ready.".into())
    } else {
        job.paths().and_then(|paths| {
            if target == "compress" {
                compression_bridge::scan(app, shell, t, paths, compression_slot).map(|_| {
                    BatchResult {
                        message: "Choose your target size in the compression panel.".into(),
                        failed: false,
                    }
                })
            } else {
                run_files(app, shell, t, paths, &target)
            }
        })
    };
    if res.is_err() && target == "compress" {
        lock(&rt.compression).cancel(shell, Some(t));
    }
    let (status, message) = match &res {
        Ok(m) => (if m.failed { "error" } else { "done" }, &m.message),
        Err(m) => ("error", m),
    };
    let _ = app.emit_to(
        "settings",
        "conversion:queue_result",
        json!({"id":id,"status":status,"message":message}),
    );
    drop(_busy);
    maybe_resume(app, None);
    res.map(|_| ())
}
#[tauri::command]
pub async fn conversion_pending_action(
    window: WebviewWindow,
    app: AppHandle,
    id: String,
    action: String,
) -> Result<(), String> {
    settings_only(&window)?;
    match action.as_str() {
        "cancel" => {
            lock(&app.state::<Runtime>().waiting).take(&id)?;
            publish_pending(&app);
            Ok(())
        }
        "convert" => tauri::async_runtime::spawn_blocking(move || resume(&app, &id, false))
            .await
            .map_err(|e| e.to_string())?,
        _ => Err("Unknown pending-drop action.".into()),
    }
}
fn remember_result(rt: &Runtime, k: Shell, t: &str, path: &Path) {
    lock(&rt.results)[k.idx()] = Some((t.into(), path.to_owned()));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_over_is_already_client_relative_at_negative_origin() {
        let origin = [-1920., -360.];
        let abs = [-1770., -285.];
        let local = PhysicalPosition::new(abs[0] - origin[0], abs[1] - origin[1]);
        assert_eq!(logical(local, 1.5), Some([100., 50.]));
        assert!(logical(local, 0.).is_none());
    }
    #[test]
    fn only_one_os_drop_on_the_original_shell_can_authorize_an_enabled_format() {
        let mut d = Drags::default();
        let t = d.begin(Shell::Bar, vec!["/tmp/source.png".into()], [0., 0.], false);
        d.lanes[0].as_mut().unwrap().targets = Some(
            json!([{"id":"jpg","enabled":true,"placeholder":false},{"id":"compress","enabled":false,"placeholder":true}]),
        );
        assert!(d.consume(Shell::Bar, t, "jpg").is_err());
        d.lanes[0].as_mut().unwrap().dropped = true;
        assert!(d.consume(Shell::Dock, t, "jpg").is_err());
        assert!(d.consume(Shell::Bar, t, "compress").is_err());
        assert_eq!(d.consume(Shell::Bar, t, "jpg").unwrap().paths.len(), 1);
        assert!(d.consume(Shell::Bar, t, "jpg").is_err());
    }
    #[test]
    fn missing_engine_target_requires_real_drop_and_never_accepts_nonengine_disables() {
        let mut d = Drags::default();
        let t = d.begin(Shell::Bar, vec!["/tmp/clip.mp4".into()], [0., 0.], false);
        let lane = d.lanes[0].as_mut().unwrap();
        lane.targets = Some(json!([
          {"id":"webm","enabled":false,"placeholder":false,"status":"needs_media_engine"},
          {"id":"txt","enabled":false,"placeholder":false,"status":"unavailable"},
          {"id":"compress","enabled":false,"placeholder":true,"status":"needs_media_engine"}
        ]));
        assert!(d.consume(Shell::Bar, t, "webm").is_err());
        d.lanes[0].as_mut().unwrap().dropped = true;
        for target in ["txt", "compress", "pdf"] {
            assert!(d.consume(Shell::Bar, t, target).is_err());
        }
        assert!(d.consume(Shell::Dock, t, "webm").is_err());
        assert_eq!(
            d.consume(Shell::Bar, t, "webm").unwrap().requires,
            Some("ffmpeg")
        );
        assert!(d.consume(Shell::Bar, t, "webm").is_err());
    }
    #[test]
    fn ready_only_hides_missing_engines_and_nonworking_placeholders() {
        let e = Engines::default();
        assert!(visible_targets(converter::preview("MP4", &e, true).unwrap(), true).is_empty());
        let png = visible_targets(converter::preview("PNG", &e, true).unwrap(), true);
        assert!(!png.is_empty());
        assert!(png.iter().all(|r| r.enabled && !r.placeholder));
        let all = visible_targets(converter::preview("PDF", &e, true).unwrap(), false);
        assert!(all.iter().any(|r| r.status == "needs_document_engine"));
    }
}
