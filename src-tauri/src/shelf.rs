use crate::{
    converter::paths::{self, Commit, Resolution},
    settings::{Settings, Store},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard,
    },
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
pub(crate) fn config(app: &AppHandle) -> Settings {
    app.state::<Store>()
        .current
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}
pub(crate) fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
pub(crate) fn save<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let dir = path.parent().ok_or("Storage unavailable")?;
    fs::create_dir_all(dir).map_err(error)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
    serde_json::to_writer(&mut temp, value).map_err(error)?;
    temp.as_file().sync_all().map_err(error)?;
    temp.persist(path).map_err(error)?;
    Ok(())
}
#[derive(Clone, Serialize, Deserialize)]
struct Item {
    id: String,
    path: PathBuf,
    name: String,
    bytes: u64,
    origin: String,
    pinned: bool,
    bookmark: bool,
    image: bool,
    #[serde(default, skip_deserializing)]
    missing: bool,
    #[serde(default, skip_deserializing)]
    mtime: u64,
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    thumb: Option<String>,
}
/// Index and deferred cleanup are committed together. Old array-form indexes still load.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Index {
    rows: Vec<Item>,
    #[serde(default)]
    pending_cleanup: Vec<PathBuf>,
    #[serde(skip)]
    unavailable: bool,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum StoredIndex {
    Current(Index),
    Legacy(Vec<Item>),
}
#[derive(Default)]
struct GuestPaths {
    token: Option<u64>,
    paths: Vec<PathBuf>,
}
pub struct Shelf {
    path: PathBuf,
    rows: Mutex<Index>,
    guests: Mutex<GuestPaths>,
}

fn read_index(path: &Path) -> Result<Index, String> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && !crate::platform::storage::linked(&meta) => {}
        Ok(_) => return Err("Shelf index must be a regular local file.".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Index::default()),
        Err(e) => return Err(format!("Shelf temporarily unavailable; retry after restoring access: {e}")),
    }
    match fs::read(path) {
        Ok(bytes) => match serde_json::from_slice::<StoredIndex>(&bytes) {
            Ok(StoredIndex::Current(index)) => Ok(index),
            Ok(StoredIndex::Legacy(rows)) => Ok(Index { rows, ..Default::default() }),
            Err(_) => {
                // Never move or overwrite the active index (or a prior recovery copy).
                let corrupt = path.with_extension("json.corrupt");
                if let Ok(mut file) = fs::OpenOptions::new().write(true).create_new(true).open(corrupt) {
                    use std::io::Write;
                    let _ = file.write_all(&bytes).and_then(|_| file.sync_all());
                }
                Err("Shelf index is malformed; restore it from backup before changing the Shelf.".into())
            }
        },
        Err(e) => Err(format!("Shelf temporarily unavailable; retry after restoring access: {e}")),
    }
}

// Preserve a managed cleanup intent even if a sharing violation prevents stat/unlink now.
fn managed_location(gallery: &Path, path: &Path) -> bool {
    path.parent().is_some_and(|parent| {
        parent == gallery || fs::canonicalize(parent).is_ok_and(|canon| {
            fs::canonicalize(gallery).ok() == Some(canon)
        })
    })
}
fn same_path(a: &Path, b: &Path) -> bool {
    a == b || a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
        || fs::canonicalize(a).is_ok_and(|canonical| fs::canonicalize(b).ok() == Some(canonical))
}
fn protected_path(paths: &[PathBuf], path: &Path) -> bool {
    paths.iter().any(|p| same_path(p, path))
}

fn local_stat(p: &Path) -> Option<(u64, u64)> {
    crate::conversion::pickers::local_path(p).ok()?;
    let metadata = p.symlink_metadata().ok()?;
    if !metadata.is_file() || crate::platform::storage::linked(&metadata) {
        return None;
    }
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    Some((metadata.len(), mtime))
}
fn local_size(p: &Path) -> Option<u64> {
    local_stat(p).map(|(len, _)| len)
}
fn valid(p: &Path) -> bool {
    local_size(p).is_some()
}
fn definitively_missing(p: &Path) -> bool {
    match fs::symlink_metadata(p) {
        Ok(meta) => !meta.is_file() || crate::platform::storage::linked(&meta),
        Err(e) => e.kind() == ErrorKind::NotFound,
    }
}
pub(crate) fn download_metadata(p: &Path) -> Option<fs::Metadata> {
    if !finished(p) {
        return None;
    }
    let meta = p.symlink_metadata().ok()?;
    if !meta.is_file() || crate::platform::storage::linked(&meta) {
        return None;
    }
    #[cfg(windows)]
    if crate::platform::windows::storage::hidden_download(&meta) {
        return None;
    }
    Some(meta)
}

pub fn finished(p: &Path) -> bool {
    let name = p
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    !name.starts_with('.')
        && !name.starts_with("~$")
        && ![
            ".crdownload",
            ".part",
            ".tmp",
            ".opdownload",
            ".download",
            ".partial",
        ]
        .iter()
        .any(|x| name.ends_with(x))
}
fn trim(rows: &mut Vec<Item>, limit: usize, protected: &[PathBuf]) {
    rows.sort_by_key(|r| !(r.pinned || r.bookmark));
    while rows.len() > limit {
        let Some(i) = rows.iter().rposition(|r| !r.pinned && !r.bookmark && !protected_path(protected, &r.path)) else {
            break;
        };
        rows.remove(i);
    }
}
impl Shelf {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("shelf.json");
        let index = read_index(&path).unwrap_or_else(|_| Index { unavailable: true, ..Default::default() });
        let shelf = Self {
            path,
            rows: Mutex::new(index),
            guests: Mutex::default(),
        };
        if let Ok(mut index) = shelf.rows.lock() {
            if !index.unavailable {
                shelf.retry_cleanup(&mut index, &[]);
            }
        }
        shelf
    }
    fn available(&self) -> Result<MutexGuard<'_, Index>, String> {
        let mut index = self.rows.lock().map_err(error)?;
        if index.unavailable {
            *index = read_index(&self.path)?;
        }
        Ok(index)
    }
    fn gallery(&self) -> Result<PathBuf, String> {
        Ok(self.path.parent().ok_or("Missing Shelf directory")?.join("phone_gallery"))
    }
    fn retry_cleanup(&self, index: &mut Index, incoming: &[PathBuf]) {
        if index.pending_cleanup.is_empty() {
            return;
        }
        let Ok(gallery) = self.gallery() else { return };
        let mut next = index.clone();
        next.pending_cleanup.retain(|path| {
            // Never unlink a currently indexed or re-staged path; queued entries can survive
            // a crash between index publication and deletion.
            if index.rows.iter().any(|r| same_path(&r.path, path)) {
                return false;
            }
            // A fresh no-clobber destination may reuse a deleted name if a previous
            // journal update failed. Never treat that fresh file as a pending old victim.
            if protected_path(incoming, path) {
                return true;
            }
            use crate::phone_bridge::gallery_store::Cleanup;
            matches!(crate::phone_bridge::gallery_store::cleanup_managed(&gallery, path), Cleanup::Retry)
        });
        if next.pending_cleanup != index.pending_cleanup && save(&self.path, &next).is_ok() {
            *index = next;
        }
    }
    fn change(
        &self,
        limit: usize,
        protected: &[PathBuf],
        incoming: &[PathBuf],
        require_clean: bool,
        update: impl FnOnce(&mut Vec<Item>) -> Result<Vec<PathBuf>, String>,
    ) -> Result<(), String> {
        let mut lock = self.available()?;
        self.retry_cleanup(&mut lock, incoming);
        // If a prior eviction hasn't been reclaimed (e.g. file locked by Explorer), refuse
        // additional admissions so one failed unlink cannot grow the cache without bound.
        if require_clean && !lock.pending_cleanup.is_empty() {
            return Err("Gallery cleanup pending; close apps using removed files and retry.".into());
        }
        let mut next = lock.clone();
        let victims = update(&mut next.rows)?;
        trim(&mut next.rows, limit, protected);
        let gallery = self.gallery()?;
        for path in lock.rows.iter().map(|r| &r.path).chain(victims.iter()) {
            if !next.rows.iter().any(|r| same_path(&r.path, path))
                && managed_location(&gallery, path)
                && !protected_path(&next.pending_cleanup, path)
            {
                next.pending_cleanup.push(path.clone());
            }
        }
        // Durable queue and row set share a single atomic index replacement. Never unlink
        // any old bytes if planning or persistence fails.
        if let Err(e) = save(&self.path, &next) {
            lock.unavailable = true;
            return Err(e);
        }
        *lock = next;
        self.retry_cleanup(&mut lock, &[]);
        Ok(())
    }
    #[cfg(test)]
    fn insert(&self, files: &[PathBuf], origin: &str, limit: usize) -> Result<String, String> {
        self.insert_for_guest(files, origin, limit, None)
    }
    fn insert_for_guest(
        &self,
        files: &[PathBuf],
        origin: &str,
        limit: usize,
        guest_token: Option<u64>,
    ) -> Result<String, String> {
        // Guest and ordinary phone admissions take this same lock before the index lock,
        // so a concurrent Gallery/File Beam cannot evict active-batch paths.
        let mut guests = self.guests.lock().map_err(error)?;
        if guest_token.is_some() && guests.token != guest_token {
            return Err("Guest session ended".into());
        }
        let mut highlight = String::new();
        let gallery = self.gallery()?;
        let mut protected = guests.paths.clone();
        if guest_token.is_some() {
            protected.extend(files.iter().cloned());
        }
        self.change(limit, &protected, files, origin == "phone", |rows| {
            let mut victims = Vec::new();
            if origin == "phone" {
                use crate::phone_bridge::gallery_store::{plan_eviction, MAX_GALLERY_DISK_BYTES};
                // The newly persisted file is already in the scan. Reserve zero extra bytes.
                let keep: Vec<_> = rows
                    .iter()
                    .filter(|r| r.pinned || r.bookmark)
                    .map(|r| r.path.clone())
                    .chain(protected.iter().cloned())
                    .chain(files.iter().cloned())
                    .collect();
                victims = plan_eviction(&gallery, MAX_GALLERY_DISK_BYTES, 0, &keep)?;
                rows.retain(|r| !protected_path(&victims, &r.path));
            }
            for path in files {
                if !valid(path) {
                    return Err("Only regular local files can be staged.".into());
                }
                let meta = path.symlink_metadata().map_err(error)?;
                if !meta.is_file() || crate::platform::storage::linked(&meta) {
                    return Err("Only regular local files can be staged.".into());
                }
                let id = crate::clipboard::hash(path.to_string_lossy().as_bytes());
                let old = rows.iter().position(|x| x.id == id).map(|i| rows.remove(i));
                if old.is_none() && rows.iter().filter(|v| v.pinned || v.bookmark || protected_path(&protected, &v.path)).count() >= limit {
                    return Err("Shelf full; unpin or clear items and retry.".into());
                }
                if origin == "download" && old.is_some() {
                    if let Some(previous) = old {
                        rows.insert(0, previous)
                    }
                    continue;
                }
                let name = path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                rows.insert(
                    0,
                    Item {
                        id: id.clone(),
                        path: path.clone(),
                        name,
                        bytes: meta.len(),
                        origin: origin.into(),
                        pinned: old.as_ref().is_some_and(|x| x.pinned),
                        bookmark: old.is_some_and(|x| x.bookmark),
                        image: image::ImageFormat::from_path(path)
                            .is_ok_and(|f| f.reading_enabled()),
                        missing: false,
                        mtime: local_stat(path).map_or(0, |(_, m)| m),
                        thumb: None,
                    },
                );
                highlight = id;
            }
            // Guest protects its new row as well as previous receipts; never exceed row cap
            // merely because all rows are protected.
            if guest_token.is_some() && rows.iter().filter(|r| r.pinned || r.bookmark || protected_path(&protected, &r.path)).count() > limit {
                return Err("Guest batch has reached the Shelf item limit.".into());
            }
            Ok(victims)
        })?;
        if guest_token.is_some() {
            guests.paths.extend(files.iter().cloned());
        }
        Ok(highlight)
    }
    fn modify(
        &self,
        action: &str,
        id: &str,
        limit: usize,
        confirmed: &[String],
    ) -> Result<(), String> {
        let _admission = crate::phone_bridge::session::ADMISSION.lock().map_err(error)?;
        let guests = self.guests.lock().map_err(error)?;
        self.change(limit, &guests.paths, &[], false, |rows| {
            if matches!(action, "clean_missing" | "keep_managed" | "clear") {
                rows.retain(|row| !definitively_missing(&row.path));
                if action == "clean_missing" {
                    return Ok(Vec::new());
                }
                if action == "keep_managed" {
                    let dir = self
                        .path
                        .parent()
                        .ok_or("Missing Shelf directory")?
                        .join("phone_gallery");
                    rows.retain(|r| {
                        r.pinned
                            || r.bookmark
                            || managed_location(&dir, &r.path)
                    });
                    return Ok(Vec::new());
                }
            }
            if matches!(action, "remove" | "clear" | "clear_all") {
                let dir = self
                    .path
                    .parent()
                    .ok_or("Missing Shelf directory")?
                    .join("phone_gallery");
                for row in rows.iter() {
                    let removes = match action {
                        "remove" => row.id == id,
                        "clear" => !row.pinned && !row.bookmark,
                        _ => true,
                    };
                    if removes
                        && !confirmed.contains(&row.id)
                        && managed_location(&dir, &row.path)
                    {
                        return Err(
                            "Shelf changed. Confirm deletion of managed copies again.".into()
                        );
                    }
                }
            }
            match action {
                "clear" => rows.retain(|x| x.pinned || x.bookmark),
                "clear_all" => rows.clear(),
                _ => {
                    let i = rows
                        .iter()
                        .position(|r| r.id == id)
                        .ok_or("Item no longer available")?;
                    match action {
                        "pin" => rows[i].pinned = !rows[i].pinned,
                        "bookmark" => rows[i].bookmark = !rows[i].bookmark,
                        "remove" => {
                            rows.remove(i);
                        }
                        _ => return Err("Unknown Shelf action".into()),
                    }
                }
            }
            Ok(Vec::new())
        })
    }
    fn paths(&self, ids: &[String]) -> Result<Vec<PathBuf>, String> {
        let rows = self.available()?;
        ids.iter()
            .map(|id| {
                rows.rows.iter()
                    .find(|x| x.id == *id && valid(&x.path))
                    .map(|x| x.path.clone())
                    .ok_or_else(|| "File is missing".into())
            })
            .collect()
    }
}
fn accepts(s: &Settings, paths: &[PathBuf], origin: &str) -> bool {
    s.shelf_enabled
        && (origin != "download" || s.shelf_watch_downloads && paths.iter().all(|p| finished(p)))
}
pub fn land(app: &AppHandle, paths: &[PathBuf], origin: &str, before: u64) -> Result<(), String> {
    if matches!(origin, "converted" | "compressed" | "merged") {
        crate::usage_receipt::add(
            app,
            crate::usage_receipt::Metric::Converted,
            paths.len() as u64,
        )
    }
    stage(app, paths, origin, before, false).map(|_| ())
}
pub enum StageOutcome {
    Staged(String),
    Skipped(String),
}

/// Call while holding ADMISSION, before a new final name is allocated. A previously
/// queued name could be available again even though its last journal update failed.
pub(crate) fn prepare_phone_admission(app: &AppHandle) -> Result<(), String> {
    let shelf = app.state::<Shelf>();
    let mut index = shelf.available()?;
    shelf.retry_cleanup(&mut index, &[]);
    if !index.pending_cleanup.is_empty() {
        return Err("Gallery cleanup pending; close apps using removed files and retry.".into());
    }
    Ok(())
}

// Each listener owns exactly one batch; an expired worker cannot clear a newer listener's batch.
static NEXT_GUEST: AtomicU64 = AtomicU64::new(1);
pub(crate) struct GuestBatch {
    app: AppHandle,
    token: u64,
}
impl GuestBatch {
    pub(crate) fn begin(app: &AppHandle) -> Result<Self, String> {
        let token = NEXT_GUEST.fetch_add(1, Ordering::Relaxed);
        let shelf = app.state::<Shelf>();
        *shelf.guests.lock().map_err(error)? = GuestPaths { token: Some(token), paths: vec![] };
        Ok(Self { app: app.clone(), token })
    }
    pub(crate) fn stage(&self, path: &Path) -> Result<StageOutcome, String> {
        if crate::safe_mode::active() {
            return Err("Guest session ended".into());
        }
        stage_inner(&self.app, &[path.to_path_buf()], "phone", 0, false, Some(self.token))
    }
}
impl Drop for GuestBatch {
    fn drop(&mut self) {
        if let Some(shelf) = self.app.try_state::<Shelf>() {
            if let Ok(mut guests) = shelf.guests.lock() {
                if guests.token == Some(self.token) {
                    *guests = GuestPaths::default();
                }
            }
        }
    }
}
pub fn stage(
    app: &AppHandle,
    paths: &[PathBuf],
    origin: &str,
    before: u64,
    picker: bool,
) -> Result<StageOutcome, String> {
    stage_inner(app, paths, origin, before, picker, None)
}
fn stage_inner(
    app: &AppHandle,
    paths: &[PathBuf],
    origin: &str,
    before: u64,
    picker: bool,
    guest_token: Option<u64>,
) -> Result<StageOutcome, String> {
    let s = config(app);
    if paths.is_empty() || !accepts(&s, paths, origin) {
        return Ok(StageOutcome::Skipped(
            "Shelf is disabled or staging was declined".into(),
        ));
    }
    let selection = if picker {
        paths
            .iter()
            .map(|p| crate::clipboard::hash(p.to_string_lossy().as_bytes()))
            .collect::<Vec<_>>()
    } else {
        vec![]
    };
    let _admission = if origin == "phone" {
        // Phone Beam, Gallery and Web-Drop already hold their reservation through commit.
        None
    } else {
        Some(crate::phone_bridge::session::ADMISSION.lock().map_err(error)?)
    };
    let id = app
        .state::<Shelf>()
        .insert_for_guest(paths, origin, s.shelf_max_items.into(), guest_token)?;
    let bytes = paths
        .last()
        .and_then(|p| p.metadata().ok())
        .map_or(0, |m| m.len());
    let _ = app.emit(
        "shelf:changed",
        serde_json::json!({"id":id,"origin":origin,"before":before,"bytes":bytes,"picker":picker,"selection":selection}),
    );
    Ok(StageOutcome::Staged(id))
}
pub fn image_file(p: &Path) -> Result<image::DynamicImage, String> {
    use image::ImageDecoder;
    if !valid(p) || p.metadata().map_err(error)?.len() > 64 << 20 {
        return Err("Missing or oversized image".into());
    }
    let mut reader = image::ImageReader::open(p)
        .map_err(error)?
        .with_guessed_format()
        .map_err(error)?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(160 << 20);
    limits.max_image_width = Some(16000);
    limits.max_image_height = Some(16000);
    reader.limits(limits);
    let mut d = reader.into_decoder().map_err(error)?;
    if d.total_bytes() > 112 << 20 {
        return Err("Image exceeds memory limit".into());
    }
    let o = d.orientation().map_err(error)?;
    let mut image = image::DynamicImage::from_decoder(d).map_err(error)?;
    image.apply_orientation(o);
    Ok(image)
}
use crate::converter::pdf_ops::merge;
#[tauri::command]
pub async fn shelf_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    ids: Vec<String>,
) -> Result<serde_json::Value, String> {
    if !matches!(
        window.label(),
        "notch" | "dock" | "settings" | "living-menu"
    ) {
        return Err("local shell or settings window required".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if crate::safe_mode::active() {
            return if action == "list" {
                Ok(serde_json::json!([]))
            } else {
                Err("File Shelf is hidden in Screen-Share Safe Mode".into())
            };
        }
        let shelf = app.state::<Shelf>();
        let cfg = config(&app);
        if !cfg.shelf_enabled {
            return Err("Shelf disabled".into());
        }
        let id = ids.first().map_or("", String::as_str);
        match action.as_str() {
            "list" => {
                let mut items = shelf.available()?.rows.clone();
                for row in &mut items {
                    match local_stat(&row.path) {
                        Some((bytes, mtime)) => {
                            row.missing = false;
                            row.bytes = bytes;
                            row.mtime = mtime;
                        }
                        None => {
                            row.missing = true;
                        }
                    }
                }
                let dir = shelf
                    .path
                    .parent()
                    .ok_or("Missing Shelf directory")?
                    .join("phone_gallery");
                let mut json = serde_json::to_value(&items).map_err(error)?;
                for (i, r) in items.iter().enumerate() {
                    json[i]["managed"] =
                        crate::phone_bridge::gallery_store::is_direct_managed_file(&dir, &r.path)
                            .into();
                }
                return Ok(if crate::safe_mode::active() {
                    serde_json::json!([])
                } else {
                    json
                });
            }
            "save_copy" if ids.len() == 1 => {
                let src = shelf.paths(&ids)?.remove(0);
                if let Some(dir) =
                    crate::platform::dialog::pick(&window, crate::platform::dialog::Kind::Output)?
                {
                    crate::phone_bridge::gallery_store::copy_file_to_folder_noclobber(
                        &src,
                        &dir,
                        src.file_name().and_then(|s| s.to_str()).unwrap_or("file"),
                        0,
                    )?;
                    return Ok(true.into());
                }
                return Ok(false.into());
            }
            "thumb" if cfg.shelf_show_thumbnails && ids.len() == 1 => {
                let paths = shelf.paths(&ids)?;
                let first = paths.first().ok_or("File is missing")?;
                let img = image_file(first)?;
                return Ok(crate::clipboard::thumbnail(&img).into());
            }
            "merge" => {
                let files = shelf.paths(&ids)?;
                let dir = crate::conversion::output(&app, &cfg)?;
                let Resolution::Reserved(res) =
                    paths::resolve_output_path(&dir, "merged", "pdf", true)?
                else {
                    return Err("merged.pdf already exists".into());
                };
                let Commit::Saved(path, _) = res.write(|out| merge(&files, out))? else {
                    return Err("PDF already exists".into());
                };
                land(&app, &[path], "merged", 0)?;
            }
            "copy" | "drag" | "reveal" if ids.len() == 1 => {
                crate::clipboard::file_action(&action, &shelf.paths(&ids)?)?
            }
            _ => {
                let (action, confirmed) = match action.strip_prefix("confirmed_") {
                    Some(a @ ("remove" | "clear" | "clear_all")) => (a, ids.as_slice()),
                    _ => (action.as_str(), &[][..]),
                };
                shelf.modify(action, id, cfg.shelf_max_items.into(), confirmed)?;
                let _ = app.emit("shelf:changed", ());
            }
        }
        Ok(serde_json::Value::Null)
    })
    .await
    .map_err(error)?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn phone_rows_survive_then_evict_only_unpinned() {
        use crate::phone_bridge::gallery_store::deliver_received_file_to_disk;
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("phone_gallery");
        let staging = dir.join(".staging");
        fs::create_dir_all(&staging).unwrap();
        let shelf = Shelf::load(root.path());
        let mut first = String::new();
        for i in 0..3 {
            if i == 2 {
                shelf.modify("pin", &first, 20, &[]).unwrap();
            }
            let temp = tempfile::NamedTempFile::new_in(&staging).unwrap();
            temp.as_file().set_len(100 * 1024 * 1024).unwrap();
            deliver_received_file_to_disk(
                |path| {
                    let id = shelf.insert(&[path.to_path_buf()], "phone", 20)?;
                    if i == 0 {
                        first = id
                    }
                    Ok(())
                },
                &dir,
                temp,
                &format!("{i}.bin"),
                1,
                false,
                "",
            )
            .unwrap();
            let loaded = Shelf::load(root.path());
            let rows = loaded.rows.lock().unwrap();
            let rows = &rows.rows;
            assert_eq!(rows.len(), (i + 1).min(2));
            assert!(rows.iter().all(|r| r.path.exists()));
            assert!(rows.iter().any(|r| r.id == first));
        }
        assert!(!dir.join("1.bin").exists());
        assert!(dir.join("2.bin").exists());
    }
    #[test]
    fn managed_clear() {
        let d = tempfile::tempdir().unwrap();
        let s = Shelf::load(d.path());
        let dir = d.path().join("phone_gallery");
        fs::create_dir(&dir).unwrap();
        let a = dir.join("phone.jpg");
        let b = d.path().join("link.jpg");
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let id = s.insert(std::slice::from_ref(&a), "phone", 20).unwrap();
        let link = s.insert(std::slice::from_ref(&b), "dropped", 20).unwrap();
        s.modify("bookmark", &link, 20, &[]).unwrap();
        fs::remove_file(&b).unwrap();
        s.modify("keep_managed", "", 20, &[]).unwrap();
        assert_eq!(s.rows.lock().unwrap().rows.len(), 1);
        assert!(a.exists());
        s.modify("pin", &id, 20, &[]).unwrap();
        s.modify("clear", "", 20, &[]).unwrap();
        assert!(s.modify("clear_all", "", 20, &[]).is_err());
        s.modify("clear_all", "", 20, &[id]).unwrap();
        assert!(!a.exists());
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let copy = s.insert(std::slice::from_ref(&a), "phone", 20).unwrap();
        s.insert(std::slice::from_ref(&b), "dropped", 20).unwrap();
        s.modify("keep_managed", "", 20, &[]).unwrap();
        assert_eq!(s.rows.lock().unwrap().rows.len(), 1);
        assert!(b.exists() && a.exists());
        s.modify("clear", "", 20, &[copy]).unwrap();
        assert!(b.exists() && !a.exists());
        assert!(s.rows.lock().unwrap().rows.is_empty());
    }
    #[test]
    fn ordering() {
        let d = tempfile::tempdir().unwrap();
        let s = Shelf::load(d.path());
        let a = d.path().join("a.png");
        let b = d.path().join("b.png");
        fs::write(&a, "1").unwrap();
        fs::write(&b, "2").unwrap();
        let id = s.insert(std::slice::from_ref(&a), "dropped", 20).unwrap();
        s.insert(&[b], "converted", 20).unwrap();
        s.modify("pin", &id, 20, &[]).unwrap();
        s.modify("bookmark", &id, 20, &[]).unwrap();
        let loaded = Shelf::load(d.path());
        assert_eq!(loaded.rows.lock().unwrap().rows[0].id, id);
        s.modify("clear", "", 20, &[]).unwrap();
        assert_eq!(s.rows.lock().unwrap().rows.len(), 1);
        s.modify("remove", &id, 20, &[]).unwrap();
        assert!(a.exists());
        s.modify("clear_all", "", 20, &[]).unwrap();
    }
    #[test]
    fn downloads() {
        for p in ["x.tmp", "x.PART", "a.crdownload", "a.opdownload"] {
            assert!(!finished(Path::new(p)))
        }
        assert!(finished(Path::new("x.pdf")));
        let s = Settings::default();
        assert!(s.shelf_watch_downloads && s.shelf_enabled)
    }
    #[test]
    fn pages() {
        let d = tempfile::tempdir().unwrap();
        let pdf = d.path().join("out.pdf");
        let files = [d.path().join("z.png"), d.path().join("a.png")];
        assert!(merge(&[], &pdf).is_err());
        assert!(merge(&files, &pdf).is_err());
        for (f, (x, y)) in files.iter().zip([(40, 20), (10, 30)]) {
            image::RgbImage::new(x, y).save(f).unwrap()
        }
        merge(&files, &pdf).unwrap();
        let doc = lopdf::Document::load(pdf).unwrap();
        let pages = doc.get_pages();
        assert_eq!(pages.len(), 2);
        for (page, w, h) in [(1, 40., 20.), (2, 10., 30.)] {
            let a = doc
                .get_dictionary(pages[&page])
                .unwrap()
                .get(b"MediaBox")
                .unwrap()
                .as_array()
                .unwrap();
            assert_eq!(a[2].as_float().unwrap(), w);
            assert_eq!(a[3].as_float().unwrap(), h)
        }
    }
}

#[test]
fn disabled_feed_and_missing_files() {
    let cfg = Settings {
        shelf_watch_downloads: false,
        ..Default::default()
    };
    assert!(!accepts(&cfg, &[PathBuf::from("valid.pdf")], "download"));
    assert!(accepts(&cfg, &[PathBuf::from("valid.pdf")], "dropped"));
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("temporary");
    fs::write(&file, "ok").unwrap();
    let shelf = Shelf::load(d.path());
    let id = shelf
        .insert(std::slice::from_ref(&file), "dropped", 20)
        .unwrap();
    fs::remove_file(&file).unwrap();
    assert!(shelf.paths(&[id]).is_err());
}

#[test]
fn corrupt_shelf_json_is_preserved_and_remains_unavailable() {
    let d = tempfile::tempdir().unwrap();
    let shelf_path = d.path().join("shelf.json");
    fs::write(&shelf_path, "{ not valid json !!!").unwrap();
    let shelf = Shelf::load(d.path());
    assert!(shelf.available().is_err());
    let corrupt_path = d.path().join("shelf.json.corrupt");
    assert!(corrupt_path.exists());
    assert_eq!(fs::read(&shelf_path).unwrap(), fs::read(&corrupt_path).unwrap());
    assert_eq!(
        fs::read_to_string(&corrupt_path).unwrap(),
        "{ not valid json !!!"
    );
}

#[cfg(test)]
mod transaction_tests {
    use super::*;
    use crate::phone_bridge::gallery_store::{
        deliver_received_file_to_disk, MAX_GALLERY_DISK_BYTES,
    };

    fn sized_file(path: &Path, size: u64) {
        fs::File::create(path).unwrap().set_len(size).unwrap();
    }

    #[test]
    fn gallery_commit_failure_preserves_victims_and_index() {
        let d = tempfile::tempdir().unwrap();
        let gallery = d.path().join("phone_gallery");
        let staging = gallery.join(".staging");
        fs::create_dir_all(&staging).unwrap();
        let shelf = Shelf::load(d.path());
        let old = gallery.join("old.bin");
        let pin = gallery.join("pin.bin");
        sized_file(&old, MAX_GALLERY_DISK_BYTES / 2);
        sized_file(&pin, MAX_GALLERY_DISK_BYTES / 2);
        shelf.insert(std::slice::from_ref(&old), "phone", 20).unwrap();
        let pin_id = shelf.insert(std::slice::from_ref(&pin), "phone", 20).unwrap();
        shelf.modify("pin", &pin_id, 20, &[]).unwrap();
        let index_path = d.path().join("shelf.json");
        let backup = d.path().join("prior-index");
        fs::rename(&index_path, &backup).unwrap();
        // Atomic replace now fails, independently of user/root privilege.
        fs::create_dir(&index_path).unwrap();
        let temp = tempfile::NamedTempFile::new_in(&staging).unwrap();
        temp.as_file().set_len(1).unwrap();
        let received = deliver_received_file_to_disk(
            |path| shelf.insert(&[path.to_owned()], "phone", 20).map(|_| ()),
            &gallery, temp, "new.bin", 42, false, "",
        );
        assert!(received.is_err());
        assert!(old.exists() && pin.exists());
        assert!(!gallery.join("new.bin").exists());
        fs::remove_dir(&index_path).unwrap();
        fs::rename(&backup, &index_path).unwrap();
        let index = shelf.available().unwrap();
        assert_eq!(index.rows.len(), 2);
        assert!(index.rows.iter().any(|row| row.id == pin_id && row.pinned));
        assert!(index.pending_cleanup.is_empty());
        drop(index);
        let temp = tempfile::NamedTempFile::new_in(&staging).unwrap();
        temp.as_file().set_len(1).unwrap();
        deliver_received_file_to_disk(
            |path| shelf.insert(&[path.to_owned()], "phone", 20).map(|_| ()),
            &gallery, temp, "new.bin", 42, false, "",
        ).unwrap();
        assert!(!old.exists() && pin.exists() && gallery.join("new.bin").exists());
    }

    #[test]
    fn unavailable_index_refuses_write_then_recovers_legacy_rows_and_pins() {
        let d = tempfile::tempdir().unwrap();
        let file = d.path().join("pinned.txt");
        fs::write(&file, "owned").unwrap();
        let original = Shelf::load(d.path());
        let id = original.insert(std::slice::from_ref(&file), "dropped", 20).unwrap();
        original.modify("pin", &id, 20, &[]).unwrap();
        let rows = original.available().unwrap().rows.clone();
        let index_path = d.path().join("shelf.json");
        fs::remove_file(&index_path).unwrap();
        fs::create_dir(&index_path).unwrap();
        let shelf = Shelf::load(d.path());
        assert!(shelf.modify("clear_all", "", 20, &[]).is_err());
        assert!(index_path.is_dir());
        fs::remove_dir(&index_path).unwrap();
        save(&index_path, &rows).unwrap(); // Legacy array payload.
        let index = shelf.available().unwrap();
        assert_eq!(index.rows.len(), 1);
        assert!(index.rows[0].pinned);
        assert_eq!(index.rows[0].id, id);
        drop(index);
        shelf.modify("clear", "", 20, &[]).unwrap();
        assert_eq!(Shelf::load(d.path()).available().unwrap().rows.len(), 1);
    }

    #[test]
    fn pending_cleanup_survives_restart_and_never_unlinks_indexed_or_external_file() {
        let d = tempfile::tempdir().unwrap();
        let gallery = d.path().join("phone_gallery");
        fs::create_dir(&gallery).unwrap();
        let shelf = Shelf::load(d.path());
        let keep = gallery.join("keep.bin");
        let old = gallery.join("old.bin");
        let user_original = d.path().join("outside.txt");
        for p in [&keep, &old, &user_original] {
            fs::write(p, "data").unwrap();
        }
        shelf.insert(std::slice::from_ref(&keep), "phone", 20).unwrap();
        let mut index = shelf.available().unwrap().clone();
        index.pending_cleanup = vec![keep.clone(), old.clone(), user_original.clone()];
        save(&shelf.path, &index).unwrap();
        // Simulate interruption directly after durable index commit, before unlink.
        let loaded = Shelf::load(d.path());
        assert!(keep.exists() && user_original.exists());
        assert!(!old.exists());
        assert!(loaded.available().unwrap().pending_cleanup.is_empty());
    }

    #[cfg(windows)]
    #[test]
    fn locked_managed_copy_remains_in_pending_cleanup_until_retry() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = tempfile::tempdir().unwrap();
        let gallery = d.path().join("phone_gallery");
        fs::create_dir(&gallery).unwrap();
        let shelf = Shelf::load(d.path());
        let old = gallery.join("locked.bin");
        fs::write(&old, "data").unwrap();
        let id = shelf.insert(std::slice::from_ref(&old), "phone", 20).unwrap();
        // Deny delete-sharing, so Windows cannot unlink while the handle is live.
        let handle = fs::OpenOptions::new().read(true).share_mode(1).open(&old).unwrap();
        shelf.modify("remove", &id, 20, std::slice::from_ref(&id)).unwrap();
        assert!(old.exists());
        assert_eq!(read_index(&shelf.path).unwrap().pending_cleanup.as_slice(), std::slice::from_ref(&old));
        drop(handle);
        let loaded = Shelf::load(d.path());
        assert!(!old.exists());
        assert!(loaded.available().unwrap().pending_cleanup.is_empty());
    }

    #[test]
    fn guest_batch_paths_protected_across_phone_and_guest_admissions() {
        let d = tempfile::tempdir().unwrap();
        let gallery = d.path().join("phone_gallery");
        fs::create_dir(&gallery).unwrap();
        let staging = gallery.join(".staging");
        fs::create_dir(&staging).unwrap();
        let shelf = Shelf::load(d.path());
        shelf.guests.lock().unwrap().token = Some(7);
        for _ in 0..2 {
            let temp = tempfile::NamedTempFile::new_in(&staging).unwrap();
            temp.as_file().set_len(100 * 1024 * 1024).unwrap();
            deliver_received_file_to_disk(
                |path| shelf.insert_for_guest(&[path.to_owned()], "phone", 20, Some(7)).map(|_| ()),
                &gallery, temp, "same.bin", 42, false, "",
            ).unwrap();
        }
        for token in [None, Some(7)] {
            let temp = tempfile::NamedTempFile::new_in(&staging).unwrap();
            temp.as_file().set_len(100 * 1024 * 1024).unwrap();
            assert!(deliver_received_file_to_disk(
                |path| shelf.insert_for_guest(&[path.to_owned()], "phone", 20, token).map(|_| ()),
                &gallery, temp, "third", 42, false, "",
            ).is_err());
            assert!(gallery.join("same.bin").exists() && gallery.join("same (1).bin").exists());
            assert!(!gallery.join("third").exists());
        }
        assert_eq!(shelf.available().unwrap().rows.len(), 2);
        *shelf.guests.lock().unwrap() = GuestPaths::default();
        // Protection is scoped to one active session, not a permanent pin.
        let temp = tempfile::NamedTempFile::new_in(&staging).unwrap();
        temp.as_file().set_len(100 * 1024 * 1024).unwrap();
        deliver_received_file_to_disk(
            |path| shelf.insert(&[path.to_owned()], "phone", 20).map(|_| ()),
            &gallery, temp, "third", 42, false, "",
        ).unwrap();
        assert_eq!(shelf.available().unwrap().rows.len(), 2);
        assert!(gallery.join("third").exists());
    }
}
