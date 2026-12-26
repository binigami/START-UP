//! Two-step capability: a confirmed Explorer drop may scan exactly one path.
//! The panel receives sizes and an opaque token, not a renderer-writable filename.
use super::*;
use crate::compression::{self, Input, Range, Request, ResultFile};
use std::sync::Arc;

#[derive(Clone)]
struct Plan {
    source: Input,
    range: Range,
}
struct Slot {
    token: u64,
    cancel: Arc<AtomicBool>,
    plan: Option<Plan>,
}
#[derive(Default)]
pub(super) struct Sessions([Option<Slot>; 2]);
impl Sessions {
    pub(super) fn cancel(&mut self, k: Shell, token: Option<u64>) {
        if self.0[k.idx()]
            .as_ref()
            .is_some_and(|s| token.is_none_or(|t| s.token == t))
        {
            if let Some(s) = self.0[k.idx()].take() {
                s.cancel.store(true, Ordering::Release)
            }
        }
    }
    pub(super) fn occupied(&self, k: Shell) -> bool {
        self.0[k.idx()].is_some()
    }
    pub(super) fn new_scan(&mut self, k: Shell, t: u64) -> Arc<AtomicBool> {
        self.cancel(k, None);
        let cancel = Arc::new(AtomicBool::new(false));
        self.0[k.idx()] = Some(Slot {
            token: t,
            cancel: cancel.clone(),
            plan: None,
        });
        cancel
    }
    fn put(&mut self, k: Shell, t: u64, plan: Plan) -> Result<(), String> {
        self.0[k.idx()]
            .as_mut()
            .filter(|p| p.token == t)
            .ok_or("This compression panel was closed.")?
            .plan = Some(plan);
        Ok(())
    }
    fn claim(&mut self, k: Shell, t: u64) -> Result<(Plan, Arc<AtomicBool>), String> {
        let s = self.0[k.idx()]
            .as_mut()
            .filter(|s| s.token == t)
            .ok_or("This compression panel is no longer open.")?;
        Ok((
            s.plan
                .take()
                .ok_or("Already used or not ready. Drop the file again.")?,
            s.cancel.clone(),
        ))
    }
}
// Keep the event names and status values already understood by conversion history.
// The additional fields distinguish a compression notice from an ordinary batch.
struct Events<'a> {
    app: &'a AppHandle,
    shell: Shell,
    token: &'a str,
    name: &'a str,
    source_bytes: u64,
    target_bytes: Option<u64>,
    started: Instant,
}
impl Events<'_> {
    fn send(
        &self,
        status: &str,
        msg: &str,
        pct: Option<u8>,
        outcome: Option<&str>,
        size: Option<u64>,
        silent: bool,
    ) {
        let elapsed_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let payload = json!({
            "compression": true, "token": self.token, "index":1, "total":1,
            "name": self.name, "source_bytes": self.source_bytes, "target_bytes": self.target_bytes,
            "status":status, "message":msg, "percent":pct, "elapsed_ms":elapsed_ms,
            "outcome":outcome,"output_bytes":size,"silent":silent
        });
        if let Err(e) = self
            .app
            .emit_to(self.shell.label(), "conversion:progress", payload)
        {
            eprintln!("[compression] progress: {e}");
        }
    }
    fn working(&self, msg: &str, pct: Option<u8>) {
        self.send("working", msg, pct, None, None, false);
    }
    fn finish(&self, status: &str, msg: &str, outcome: &str, size: Option<u64>, silent: bool) {
        let pct = (status == "saved").then_some(100);
        if !silent {
            self.send(status, msg, pct, Some(outcome), size, false);
        }
        self.send("done", msg, pct, Some(outcome), size, silent);
    }
}
fn engine_for(app: &AppHandle, cfg: &Settings, source: &Input) -> Option<PathBuf> {
    if compression::kind(&source.ext) == Some(compression::Kind::Media) {
        engines(app, cfg, false).ffmpeg
    } else {
        None
    }
}
pub(super) fn scan(
    app: &AppHandle,
    k: Shell,
    t: u64,
    paths: Vec<PathBuf>,
    resumed: Option<Arc<AtomicBool>>,
) -> Result<(), String> {
    let [path] = paths.as_slice() else {
        return Err("Drop one file at a time to choose its compression size.".into());
    };
    let source = Input::load(path)?;
    let rt = app.state::<Runtime>();
    let cfg = config(app);
    let is_resume = resumed.is_some();
    let c = match resumed {
        Some(c) => c,
        None => {
            let mut panels = lock(&rt.compression);
            if rt.busy.load(Ordering::Acquire) {
                return Err("A conversion or engine setup is already running.".into());
            }
            if panels.occupied(k) {
                return Err("Finish or cancel the open compression panel first.".into());
            }
            panels.new_scan(k, t)
        }
    };
    let token = t.to_string();
    let name = source.name.clone();
    let events = Events {
        app,
        shell: k,
        token: &token,
        name: &name,
        source_bytes: source.original,
        target_bytes: None,
        started: Instant::now(),
    };
    events.working("Scanning file…", None);
    let engine = engine_for(app, &cfg, &source);
    let result: Result<(), String> = (|| {
        let range = compression::estimate_safe_compression_range(&source, engine.as_deref(), &c)?;
        if !allowed(&config(app), k) {
            return Err("Compression is disabled on this shell.".into());
        }
        if compression::kind(&source.ext) == Some(compression::Kind::Office)
            && range.safe_min_bytes == source.original
        {
            lock(&rt.compression).cancel(k, Some(t));
            maybe_resume(app, None);
            events.finish(
                "skipped",
                "Already compact",
                "optimized",
                None,
                !cfg.compression_notify_optimized,
            );
            return Ok(());
        }
        lock(&rt.compression).put(k, t, Plan { source, range })?;
        let mut result = serde_json::to_value(range).map_err(|e| e.to_string())?;
        let data = result.as_object_mut().ok_or("Invalid size estimate.")?;
        data.extend(
            json!({"token":t.to_string(),"name":name,"resumed":is_resume,
          "allow_aggressive":cfg.compression_allow_aggressive,"mode":cfg.compression_mode,
          "custom_target_bytes":cfg.compression_custom_target_bytes})
            .as_object()
            .unwrap()
            .clone(),
        );
        app.emit_to(k.label(), "compression:estimate", result)
            .map_err(|e| e.to_string())
    })();
    if let Err(reason) = &result {
        let dismissed = c.load(Ordering::Acquire);
        lock(&rt.compression).cancel(k, Some(t));
        maybe_resume(app, None);
        if !dismissed {
            events.finish("error", reason, "error", None, false);
        }
    }
    result
}
fn bytes(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2} MB", n as f64 / 1e6)
    } else if n >= 1000 {
        format!("{:.1} KB", n as f64 / 1000.)
    } else {
        format!("{n} B")
    }
}
#[tauri::command]
pub async fn compression_start(
    window: WebviewWindow,
    app: AppHandle,
    token: String,
    target_bytes: u64,
    lossless_only: bool,
) -> Result<(), String> {
    let k = Shell::from_label(window.label())?;
    let t = token
        .parse::<u64>()
        .map_err(|_| "Invalid compression ticket.")?;
    tauri::async_runtime::spawn_blocking(move || {
        let rt = app.state::<Runtime>();
        let cfg = config(&app);
        if !allowed(&cfg, k) {
            return Err("Compression is disabled on this shell.".into());
        }
        if rt.busy.swap(true, Ordering::AcqRel) {
            return Err("Another conversion is running. Try again when it finishes.".into());
        }
        let busy = Busy(&rt);
        let (plan, cancel) = lock(&rt.compression).claim(k, t)?;
        let r = plan.range;
        let target = if cfg.compression_allow_aggressive {
            target_bytes.clamp(1, r.original_bytes)
        } else {
            target_bytes.clamp(r.safe_min_bytes, r.original_bytes)
        };
        let events = Events {
            app: &app,
            shell: k,
            token: &token,
            name: &plan.source.name,
            source_bytes: plan.source.original,
            target_bytes: Some(target_bytes),
            started: Instant::now(),
        };
        events.working("Scanning file…", None);
        let engine = engine_for(&app, &cfg, &plan.source);
        lock(&rt.drags).job = Some((k, t, false));
        let result: Result<(), String> = (|| {
            let dir = if cfg.compression_output_dir.is_empty() {
                output(&app, &cfg)?
            } else {
                PathBuf::from(&cfg.compression_output_dir)
            };
            let mut last_stage = String::new();
            let mut last_pct = None;
            let out = compression::run(
                Request {
                    source: &plan.source,
                    out_dir: &dir,
                    target,
                    lossless: lossless_only,
                    duplicates: cfg.compression_save_duplicates,
                    engine: engine.as_deref(),
                    cancel: &cancel,
                },
                |stage, pct| {
                    // Do not emit hundreds of identical messages on large files. A
                    // new operation may legitimately start its own percent at zero.
                    if stage != last_stage || pct != last_pct {
                        events.working(stage, pct);
                        last_stage.clear();
                        last_stage.push_str(stage);
                        last_pct = pct;
                    }
                },
            )?;
            match out {
                ResultFile::Saved(path, n) => {
                    remember_result(&rt, k, &token, &path);
                    if let Err(e) = history::append(
                        &app,
                        &plan.source.name,
                        path.extension().and_then(|x| x.to_str()).unwrap_or(""),
                        "compress",
                        &path,
                        plan.source.original,
                        n,
                    ) {
                        eprintln!("[compression] saved, but history unavailable: {e}")
                    }
                    if n > target_bytes {
                        let reason = if lossless_only {
                            "lossless compression cannot reach this target"
                        } else {
                            "going smaller would exceed the safe quality limits"
                        };
                        let msg = format!(
                            "Closest safe size: {} (target {}; {}).",
                            bytes(n),
                            bytes(target_bytes),
                            reason
                        );
                        events.finish("saved", &msg, "floor", Some(n), false);
                    } else {
                        let msg =
                            format!("Saved in {:.1}s", events.started.elapsed().as_secs_f64());
                        events.finish("saved", &msg, "success", Some(n), false);
                    }
                    if let Err(e) =
                        crate::shelf::land(&app, &[path], "compressed", plan.source.original)
                    {
                        let _ = app.emit("shelf:error", e);
                    }
                }
                ResultFile::Unchanged => {
                    let msg = format!(
                        "Already optimized ({}). Original kept.",
                        bytes(plan.source.original)
                    );
                    events.finish(
                        "skipped",
                        &msg,
                        "optimized",
                        None,
                        !cfg.compression_notify_optimized,
                    );
                }
                ResultFile::Duplicate(path) => {
                    remember_result(&rt, k, &token, &path);
                    events.finish(
                        "skipped",
                        "A compressed copy already exists. No file was replaced.",
                        "duplicate",
                        None,
                        false,
                    );
                }
            }
            Ok(())
        })();
        if let Err(reason) = &result {
            if cancel.load(Ordering::Acquire) {
                events.finish(
                    "error",
                    "Cancelled. Original kept.",
                    "cancelled",
                    None,
                    false,
                );
            } else {
                events.finish("error", reason, "error", None, false);
            }
        }
        lock(&rt.compression).cancel(k, Some(t));
        drop(busy);
        maybe_resume(&app, None);
        result
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_native_panel_ticket_cannot_be_reused_or_cross_shell() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.txt");
        std::fs::write(&path, b"ok").unwrap();
        let source = Input::load(&path).unwrap();
        let mut s = Sessions::default();
        let old = s.new_scan(Shell::Bar, 1);
        let new = s.new_scan(Shell::Bar, 2);
        assert!(old.load(Ordering::Acquire) && !new.load(Ordering::Acquire));
        let plan = Plan {
            source,
            range: Range {
                original_bytes: 2,
                lossless_floor_bytes: 2,
                safe_min_bytes: 2,
                recommended_bytes: 2,
            },
        };
        assert!(s.put(Shell::Bar, 1, plan.clone()).is_err());
        s.put(Shell::Bar, 2, plan).unwrap();
        assert!(s.claim(Shell::Dock, 2).is_err());
        assert!(s.claim(Shell::Bar, 2).is_ok());
        assert!(s.claim(Shell::Bar, 2).is_err());
        s.cancel(Shell::Bar, Some(1));
        assert!(!new.load(Ordering::Acquire));
        s.cancel(Shell::Bar, Some(2));
        assert!(new.load(Ordering::Acquire));
    }
    #[test]
    fn real_compress_targets_route_to_engine_or_panel_never_placeholder() {
        let e = Engines::default();
        let rows = converter::preview("mp4", &e, true).unwrap();
        let row = rows.iter().find(|r| r.id == "compress").unwrap();
        assert!(!row.enabled && !row.placeholder);
        assert_eq!(row.status, "needs_media_engine");
        for sample in ["png", "pdf"] {
            let rows = converter::preview(sample, &e, false).unwrap();
            assert!(rows
                .iter()
                .any(|r| r.id == "compress" && r.enabled && !r.placeholder))
        }
        let tmp = tempfile::tempdir().unwrap();
        let name = tmp.path().join("legacy.log");
        std::fs::write(&name, b"first line").unwrap();
        let rows = converter::inspect(std::slice::from_ref(&name), &e, false).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "compress");
        let paths = vec![name];
        let mut d = Drags::default();
        let id = d.begin(Shell::Dock, paths.clone(), [0., 0.], true);
        d.lanes[1].as_mut().unwrap().targets = Some(json!([row]));
        let ticket = d.consume(Shell::Dock, id, "compress").unwrap();
        assert_eq!(ticket.requires, Some("ffmpeg"));
        let job = queue::Job::capture(id, Shell::Dock, paths, "compress".into(), "ffmpeg").unwrap();
        let mut q = queue::Waiting::default();
        q.set(job).unwrap();
        assert!(q.claim(&id.to_string(), false, true, true).is_err());
        assert!(q
            .claim(&id.to_string(), true, true, true)
            .unwrap()
            .is_some());
        assert!(q.claim(&id.to_string(), true, true, true).is_err());
    }
}
