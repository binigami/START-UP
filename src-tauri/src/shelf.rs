use crate::{
    converter::paths::{self, Commit, Resolution},
    settings::{Settings, Store},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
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
pub struct Shelf {
    path: PathBuf,
    rows: Mutex<Vec<Item>>,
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
fn trim(rows: &mut Vec<Item>, limit: usize) {
    rows.sort_by_key(|r| !(r.pinned || r.bookmark));
    while rows.len() > limit && rows.last().is_some_and(|r| !r.pinned && !r.bookmark) {
        rows.pop();
    }
}
impl Shelf {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join("shelf.json");
        let rows = match fs::read(&path) {
            Ok(bytes) => match serde_json::from_slice(&bytes) {
                Ok(parsed) => parsed,
                Err(_) => {
                    // Preserve malformed shelf.json before any future save overwrites it.
                    let corrupt = dir.join("shelf.json.corrupt");
                    let _ = fs::rename(&path, &corrupt)
                        .or_else(|_| fs::copy(&path, &corrupt).map(|_| ()));
                    Vec::new()
                }
            },
            Err(_) => Vec::new(),
        };
        Self {
            path,
            rows: Mutex::new(rows),
        }
    }
    fn change(
        &self,
        limit: usize,
        update: impl FnOnce(&mut Vec<Item>) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut lock = self.rows.lock().map_err(error)?;
        let mut next = lock.clone();
        update(&mut next)?;
        trim(&mut next, limit);
        save(&self.path, &next)?;
        let removed_paths: Vec<PathBuf> = lock
            .iter()
            .filter(|old| !next.iter().any(|n| n.path == old.path))
            .map(|old| old.path.clone())
            .collect();
        *lock = next;
        drop(lock);
        if !removed_paths.is_empty() {
            if let Some(dir) = self.path.parent() {
                let gallery_dir = dir.join("phone_gallery");
                crate::phone_bridge::gallery_store::cleanup_removed_shelf_files(
                    &gallery_dir,
                    &removed_paths,
                );
            }
        }
        Ok(())
    }
    fn insert(&self, files: &[PathBuf], origin: &str, limit: usize) -> Result<String, String> {
        let mut highlight = String::new();
        let mut victims = Vec::new();
        let gallery = self
            .path
            .parent()
            .ok_or("Missing Shelf directory")?
            .join("phone_gallery");
        self.change(limit, |rows| {
            if origin == "phone" {
                use crate::phone_bridge::gallery_store::{plan_eviction, MAX_GALLERY_DISK_BYTES};
                // The just-persisted file is already in the scan. Protect it and reserve zero extra bytes.
                let protected: Vec<_> = rows
                    .iter()
                    .filter(|r| r.pinned || r.bookmark)
                    .map(|r| r.path.clone())
                    .chain(files.iter().cloned())
                    .collect();
                victims = plan_eviction(&gallery, MAX_GALLERY_DISK_BYTES, 0, &protected)?;
                rows.retain(|r| !victims.contains(&r.path));
            }
            for path in files {
                if !valid(path) {
                    return Err("Only regular local files can be staged.".into());
                }
                let id = crate::clipboard::hash(path.to_string_lossy().as_bytes());
                let old = rows.iter().position(|x| x.id == id).map(|i| rows.remove(i));
                if old.is_none() && rows.iter().filter(|v| v.pinned || v.bookmark).count() >= limit
                {
                    return Err("Unpin a Shelf item to make room.".into());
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
                        bytes: path.metadata().map_err(error)?.len(),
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
            Ok(())
        })?;
        // Also reclaim any unreferenced gallery orphans in the eviction plan.
        crate::phone_bridge::gallery_store::cleanup_removed_shelf_files(&gallery, &victims);
        Ok(highlight)
    }
    fn modify(
        &self,
        action: &str,
        id: &str,
        limit: usize,
        confirmed: &[String],
    ) -> Result<(), String> {
        self.change(limit, |rows| {
            if matches!(action, "clean_missing" | "keep_managed" | "clear") {
                rows.retain(|row| local_stat(&row.path).is_some());
                if action == "clean_missing" {
                    return Ok(());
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
                            || crate::phone_bridge::gallery_store::is_direct_managed_file(
                                &dir, &r.path,
                            )
                    });
                    return Ok(());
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
                        && crate::phone_bridge::gallery_store::is_direct_managed_file(
                            &dir, &row.path,
                        )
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
            Ok(())
        })
    }
    fn paths(&self, ids: &[String]) -> Result<Vec<PathBuf>, String> {
        let rows = self.rows.lock().map_err(error)?;
        ids.iter()
            .map(|id| {
                rows.iter()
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

// Serialize reservation with pin/bookmark changes, including the eviction receipt.
pub fn admit_gallery(app: &AppHandle, dir: &Path, incoming: u64) -> Result<(), String> {
    let shelf = app.state::<Shelf>();
    let mut rows = shelf.rows.lock().map_err(error)?;
    let protected = rows
        .iter()
        .filter(|r| r.pinned || r.bookmark)
        .map(|r| r.path.clone())
        .collect::<Vec<_>>();
    let mut evicted = Vec::new();
    let result = crate::phone_bridge::gallery_store::reserve_budget(
        dir,
        crate::phone_bridge::gallery_store::MAX_GALLERY_DISK_BYTES,
        incoming,
        &protected,
        &mut evicted,
    );
    if !evicted.is_empty() {
        rows.retain(|r| !evicted.contains(&r.path));
        let persisted = save(&shelf.path, &*rows);
        drop(rows);
        let _ = app.emit(
            "shelf:changed",
            serde_json::json!({"origin":"gallery_eviction"}),
        );
        persisted?;
    }
    result
}
pub fn stage(
    app: &AppHandle,
    paths: &[PathBuf],
    origin: &str,
    before: u64,
    picker: bool,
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
    let id = app
        .state::<Shelf>()
        .insert(paths, origin, s.shelf_max_items.into())?;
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
        "notch" | "dock" | "settings" | "start-drawer"
    ) {
        return Err("local shell or settings window required".into());
    }
    if window.label() == "start-drawer" && !matches!(action.as_str(), "list" | "reveal") {
        return Err("Start Drawer only allows read-only Shelf list/reveal actions.".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let shelf = app.state::<Shelf>();
        let cfg = config(&app);
        if !cfg.shelf_enabled {
            return Err("Shelf disabled".into());
        }
        let id = ids.first().map_or("", String::as_str);
        match action.as_str() {
            "list" => {
                let mut items = shelf.rows.lock().map_err(error)?.clone();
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
                return Ok(json);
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
        assert_eq!(s.rows.lock().unwrap().len(), 1);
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
        assert_eq!(s.rows.lock().unwrap().len(), 1);
        assert!(b.exists() && a.exists());
        s.modify("clear", "", 20, &[copy]).unwrap();
        assert!(b.exists() && !a.exists());
        assert!(s.rows.lock().unwrap().is_empty());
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
        assert_eq!(loaded.rows.lock().unwrap()[0].id, id);
        s.modify("clear", "", 20, &[]).unwrap();
        assert_eq!(s.rows.lock().unwrap().len(), 1);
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
fn corrupt_shelf_json_is_preserved_before_overwrite() {
    let d = tempfile::tempdir().unwrap();
    let shelf_path = d.path().join("shelf.json");
    fs::write(&shelf_path, "{ not valid json !!!").unwrap();
    let shelf = Shelf::load(d.path());
    assert!(shelf.rows.lock().unwrap().is_empty());
    let corrupt_path = d.path().join("shelf.json.corrupt");
    assert!(corrupt_path.exists());
    assert_eq!(
        fs::read_to_string(&corrupt_path).unwrap(),
        "{ not valid json !!!"
    );
}
