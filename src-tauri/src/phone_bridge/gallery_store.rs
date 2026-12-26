//! Phone Gallery pending fetch tracking, image magic validation, no-clobber persistence,
//! and bounded disk cleanup for app-owned copies under `<config_dir>/phone_gallery/`.

use std::{
    collections::HashSet,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    time::SystemTime,
};

pub const MAX_GALLERY_TOTAL: usize = 200;
pub const MAX_GALLERY_FILE_BYTES: usize = 16 * 1024 * 1024;
/// Hard disk cap for app-owned copies saved in `phone_gallery/` (256 MiB).
pub const MAX_GALLERY_DISK_BYTES: u64 = 256 * 1024 * 1024;

/// Tracks explicitly requested photo IDs per active session generation so unsolicited
/// or stale `gallery_file` / `gallery_fetch_response` frames are rejected.
#[derive(Debug, Default)]
pub struct PendingGalleryFetches {
    clips: HashSet<(u64, String)>,
    entries: HashSet<(u64, String)>,
}

impl PendingGalleryFetches {
    pub fn request_clip(&mut self, session: u64, id: String) {
        self.clips.insert((session, id));
    }
    pub fn take_clip(&mut self, session: u64, id: &str) -> bool {
        self.clips.remove(&(session, id.into()))
    }
    pub fn pending(&self, session: u64, id: &str) -> bool {
        self.entries.contains(&(session, id.into()))
    }
    pub fn insert(&mut self, session_gen: u64, photo_id: String) {
        self.entries.insert((session_gen, photo_id));
    }

    pub fn take(&mut self, session_gen: u64, photo_id: &str) -> bool {
        self.entries.remove(&(session_gen, photo_id.to_string()))
    }

    pub fn remove(&mut self, session_gen: u64, photo_id: &str) {
        self.entries.remove(&(session_gen, photo_id.to_string()));
    }

    pub fn clear_session(&mut self, session_gen: u64) {
        self.clips.retain(|(sg, _)| *sg != session_gen);
        self.entries.retain(|(sg, _)| *sg != session_gen);
    }

    pub fn clear_all(&mut self) {
        self.clips.clear();
        self.entries.clear();
    }
}

/// Validates image magic bytes and returns `(validated_mime, canonical_ext)`.
/// Rejects non-image payloads and enforces the 16 MiB size cap.
pub fn validate_image_magic(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.is_empty() || bytes.len() > MAX_GALLERY_FILE_BYTES {
        return None;
    }
    if bytes.len() >= 3 && bytes[0..3] == [0xFF, 0xD8, 0xFF] {
        return Some(("image/jpeg", "jpg"));
    }
    if bytes.len() >= 8 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        return Some(("image/png", "png"));
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some(("image/webp", "webp"));
    }
    if bytes.len() >= 6 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    if bytes.len() >= 2 && &bytes[0..2] == b"BM" {
        return Some(("image/bmp", "bmp"));
    }
    None
}

/// Produces a safe local filename stem (no directories, no untrusted extension, no Windows reserved names).
pub fn sanitize_stem(name: &str, fallback_ts: u64) -> String {
    let file_part = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let stem_raw = match file_part.rfind('.') {
        Some(idx) if idx > 0 => &file_part[..idx],
        _ => file_part,
    };
    let clean: String = stem_raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(56)
        .collect();
    let upper = clean.to_ascii_uppercase();
    let reserved = matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if clean.is_empty() || is_windows_reserved_name(&clean) || reserved {
        format!("phone_photo_{fallback_ts}")
    } else {
        clean
    }
}

/// Atomically writes `bytes` into `dir` using a temp file + `persist_noclobber` with
/// sequential suffixing (`stem.ext`, `stem (1).ext`, ...) so existing files are never overwritten.
pub fn write_gallery_noclobber(
    dir: &Path,
    raw_name: &str,
    ext: &str,
    bytes: &[u8],
    fallback_ts: u64,
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create gallery folder: {e}"))?;
    // Private staging is not part of the gallery budget scan. Flush bytes before publishing
    // a unique name; the Shelf will plan victims only after publication and commit its index
    // before deleting any prior copy.
    let dir_meta = fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
    if !dir_meta.is_dir() || crate::platform::storage::linked(&dir_meta) {
        return Err("Invalid gallery directory".into());
    }
    let staging = dir.join(".staging");
    fs::create_dir_all(&staging).map_err(|e| format!("Failed to create gallery staging: {e}"))?;
    let staging_meta = fs::symlink_metadata(&staging).map_err(|e| e.to_string())?;
    if !staging_meta.is_dir() || crate::platform::storage::linked(&staging_meta) {
        return Err("Invalid gallery staging directory".into());
    }
    let mut temp = tempfile::NamedTempFile::new_in(&staging)
        .map_err(|e| format!("Failed to create temp gallery file: {e}"))?;
    temp.write_all(bytes)
        .map_err(|e| format!("Failed to write gallery bytes: {e}"))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| format!("Failed to flush gallery file: {e}"))?;

    let stem = sanitize_stem(raw_name, fallback_ts);
    for idx in 0u32..10_000 {
        let candidate_name = if idx == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({idx}).{ext}")
        };
        let target = dir.join(candidate_name);
        match temp.persist_noclobber(&target) {
            Ok(_) => return Ok(target),
            Err(err) if err.error.kind() == ErrorKind::AlreadyExists => {
                temp = err.file;
                continue;
            }
            Err(err) => {
                return Err(format!("Failed to persist gallery file: {}", err.error));
            }
        }
    }
    Err("Could not allocate unique gallery filename".into())
}

fn is_windows_reserved_name(stem: &str) -> bool {
    let upper = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .replace('¹', "1")
        .replace('²', "2")
        .replace('³', "3")
        .to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Sanitizes an arbitrary incoming phone filename (photo, video, PDF, DOCX, ZIP, audio, APK, etc.)
/// into `(safe_stem, optional_safe_ext)` with zero path traversal, control chars, or Windows
/// reserved device names.
pub fn sanitize_received_filename(raw_name: &str, fallback_ts: u64) -> (String, Option<String>) {
    let file_part = raw_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw_name)
        .trim();
    let (raw_stem, raw_ext) = match file_part.rfind('.') {
        Some(idx) if idx > 0 && idx + 1 < file_part.len() => {
            (&file_part[..idx], Some(&file_part[idx + 1..]))
        }
        _ => (file_part, None),
    };
    let clean_ext = raw_ext.and_then(|e| {
        let filtered: String = e
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(16)
            .collect();
        if filtered.is_empty() {
            None
        } else {
            Some(filtered)
        }
    });
    let mut clean_stem: String = raw_stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    while clean_stem.contains("..") {
        clean_stem = clean_stem.replace("..", "_");
    }
    clean_stem = clean_stem
        .trim_matches(|c: char| c == '.' || c.is_whitespace())
        .chars()
        .take(80)
        .collect::<String>()
        .trim_end_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string();
    if clean_stem.is_empty() || is_windows_reserved_name(&clean_stem) {
        clean_stem = format!("phone_file_{fallback_ts}");
    }
    (clean_stem, clean_ext)
}

/// Atomically persists an existing `NamedTempFile` into `dir` with no-clobber deduplication
/// (`name.ext`, `name (1).ext`, `name (2).ext`, ...).
pub fn persist_temp_noclobber(
    dir: &Path,
    mut temp: tempfile::NamedTempFile,
    stem: &str,
    ext: Option<&str>,
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to create destination folder: {e}"))?;
    let meta = fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
    if !meta.is_dir() || crate::platform::storage::linked(&meta) {
        return Err("Invalid destination directory".into());
    }
    for idx in 0u32..10_000 {
        let candidate_name = match (idx, ext) {
            (0, Some(e)) => format!("{stem}.{e}"),
            (0, None) => stem.to_string(),
            (n, Some(e)) => format!("{stem} ({n}).{e}"),
            (n, None) => format!("{stem} ({n})"),
        };
        let target = dir.join(candidate_name);
        match temp.persist_noclobber(&target) {
            Ok(_) => return Ok(target),
            Err(err) if err.error.kind() == ErrorKind::AlreadyExists => {
                temp = err.file;
                continue;
            }
            Err(err) => {
                return Err(format!("Failed to persist received file: {}", err.error));
            }
        }
    }
    Err("Could not allocate unique filename for received file".into())
}

/// Atomically copies `src` into a validated existing local non-reparse `dest_dir` with
/// no-clobber deduplication (`name.ext`, `name (1).ext`, ...) and post-persist containment check.
pub fn copy_file_to_folder_noclobber(
    src: &Path,
    dest_dir: &Path,
    raw_name: &str,
    fallback_ts: u64,
) -> Result<PathBuf, String> {
    let dest_str = dest_dir
        .to_str()
        .ok_or_else(|| "Dedicated phone save folder path is not valid UTF-8.".to_string())?;
    let validated_dir = crate::settings::phone_fields::validate_phone_save_folder(dest_str)?;
    let src_meta =
        fs::symlink_metadata(src).map_err(|e| format!("Could not read staged phone file: {e}"))?;
    if !src_meta.is_file() || crate::platform::storage::linked(&src_meta) {
        return Err("Staged phone file is not a regular local file.".into());
    }
    let mut reader =
        fs::File::open(src).map_err(|e| format!("Could not open staged phone file: {e}"))?;
    let mut temp = tempfile::NamedTempFile::new_in(&validated_dir)
        .map_err(|e| format!("Dedicated folder is not writable: {e}"))?;
    std::io::copy(&mut reader, &mut temp)
        .map_err(|e| format!("Failed copying phone file to dedicated folder: {e}"))?;
    temp.as_file()
        .sync_all()
        .map_err(|e| format!("Failed flushing phone file in dedicated folder: {e}"))?;
    let (stem, ext) = sanitize_received_filename(raw_name, fallback_ts);
    let saved = persist_temp_noclobber(&validated_dir, temp, &stem, ext.as_deref())?;
    if !is_direct_managed_file(&validated_dir, &saved) {
        let _ = fs::remove_file(&saved);
        return Err("Blocked symlink or reparse escape in dedicated phone folder.".into());
    }
    Ok(saved)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedFileDelivery {
    pub shelf_path: PathBuf,
    pub folder_path: Option<PathBuf>,
    pub folder_warning: Option<String>,
}

/// Dual-destination phone file delivery:
/// 1. Always persists the received file atomically into `staging_dir` (for PC File Shelf).
/// 2. If `folder_enabled && !folder_path.trim().is_empty()`, ALSO atomically copies the file
///    into `folder_path` with no-clobber deduplication. If the dedicated folder is missing or
///    unwritable, keeps `shelf_path` intact and records a non-fatal `folder_warning`.
pub fn deliver_received_file_to_disk(
    commit: impl FnOnce(&Path) -> Result<(), String>,
    staging_dir: &Path,
    temp: tempfile::NamedTempFile,
    raw_name: &str,
    fallback_ts: u64,
    folder_enabled: bool,
    folder_path: &str,
) -> Result<ReceivedFileDelivery, String> {
    let (stem, ext) = sanitize_received_filename(raw_name, fallback_ts);
    let shelf_path = persist_temp_noclobber(staging_dir, temp, &stem, ext.as_deref())?;
    if let Err(e) = commit(&shelf_path) {
        let _ = fs::remove_file(&shelf_path);
        return Err(e);
    }
    if !folder_enabled {
        return Ok(ReceivedFileDelivery {
            shelf_path,
            folder_path: None,
            folder_warning: None,
        });
    }
    let trimmed = folder_path.trim();
    if trimmed.is_empty() {
        return Ok(ReceivedFileDelivery {
            shelf_path,
            folder_path: None,
            folder_warning: Some(
                "Saved to File Shelf — choose a dedicated folder in Settings to also auto-save copies."
                    .into(),
            ),
        });
    }
    match copy_file_to_folder_noclobber(&shelf_path, Path::new(trimmed), raw_name, fallback_ts) {
        Ok(copied) => Ok(ReceivedFileDelivery {
            shelf_path,
            folder_path: Some(copied),
            folder_warning: None,
        }),
        Err(err) => Ok(ReceivedFileDelivery {
            shelf_path,
            folder_path: None,
            folder_warning: Some(format!("Saved to File Shelf — folder copy skipped: {err}")),
        }),
    }
}

/// Returns true only if `candidate` is a direct regular non-symlink child of `gallery_dir`.
pub(crate) fn is_direct_managed_file(gallery_dir: &Path, candidate: &Path) -> bool {
    let Ok(canon_dir) = fs::canonicalize(gallery_dir) else {
        return false;
    };
    let Some(parent) = candidate.parent() else {
        return false;
    };
    let Ok(canon_parent) = fs::canonicalize(parent) else {
        return false;
    };
    if canon_parent != canon_dir {
        return false;
    }
    let Ok(meta) = fs::symlink_metadata(candidate) else {
        return false;
    };
    meta.is_file() && !crate::platform::storage::linked(&meta)
}

/// A failed unlink is retried from the durable Shelf index instead of silently forgotten.
pub(crate) enum Cleanup {
    Complete,
    Retry,
}
pub(crate) fn cleanup_managed(gallery_dir: &Path, path: &Path) -> Cleanup {
    let Some(parent) = path.parent() else { return Cleanup::Complete };
    // A vanished gallery directory has no remaining managed files; a temporary sharing or
    // access error is different. Reject link/reparse directories even if canonicalization
    // would otherwise match.
    match fs::symlink_metadata(gallery_dir) {
        Ok(meta) if meta.is_dir() && !crate::platform::storage::linked(&meta) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => return Cleanup::Complete,
        _ => return Cleanup::Retry,
    }
    let Ok(canon_dir) = fs::canonicalize(gallery_dir) else { return Cleanup::Retry };
    match fs::canonicalize(parent) {
        Ok(canon_parent) if canon_parent == canon_dir => {}
        Ok(_) => return Cleanup::Complete,
        Err(e) if e.kind() == ErrorKind::NotFound => return Cleanup::Complete,
        Err(_) => return Cleanup::Retry,
    }
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !crate::platform::storage::linked(&meta) => {}
        Ok(_) => return Cleanup::Complete,
        Err(e) if e.kind() == ErrorKind::NotFound => return Cleanup::Complete,
        Err(_) => return Cleanup::Retry,
    }
    match fs::remove_file(path) {
        Ok(()) => Cleanup::Complete,
        Err(e) if e.kind() == ErrorKind::NotFound => Cleanup::Complete,
        Err(_) => Cleanup::Retry,
    }
}

/// Legacy helper used by regression fixtures; real Shelf mutations journal cleanup first.
#[cfg(test)]
pub fn cleanup_removed_shelf_files(gallery_dir: &Path, removed_paths: &[PathBuf]) -> usize {
    removed_paths.iter().filter(|path| {
        is_direct_managed_file(gallery_dir, path)
            && matches!(cleanup_managed(gallery_dir, path), Cleanup::Complete)
    }).count()
}

/// Enforces the managed disk cap (default 256 MiB) on `phone_gallery/` by deleting the
/// oldest non-protected regular files first. Never touches files outside `gallery_dir`.
#[cfg(test)]
pub fn reserve_budget(
    dir: &Path,
    max: u64,
    incoming: u64,
    protected: &[PathBuf],
    evicted: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let planned = plan_eviction(dir, max, incoming, protected)?;
    for path in planned {
        fs::remove_file(&path).map_err(|_| "Could not reclaim gallery space")?;
        evicted.push(path);
    }
    Ok(())
}

// Compute victims without mutating disk. The Shelf publishes the new row set before cleanup.
pub(crate) fn plan_eviction(
    dir: &Path,
    max: u64,
    incoming: u64,
    protected: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    let mut evicted = Vec::new();
    let full = "Gallery cache full (pinned items preserved) \u{2014} unpin or clear items";
    let budget = max.checked_sub(incoming).ok_or(full)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut total = 0u64;
    let mut pinned = 0u64;
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.file_name().is_some_and(|n| n == ".staging") {
            continue;
        }
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if !meta.is_file() || crate::platform::storage::linked(&meta) {
            continue;
        }
        total = total.saturating_add(meta.len());
        if protected.iter().any(|p| {
            p == &path
                || p.to_string_lossy()
                    .eq_ignore_ascii_case(&path.to_string_lossy())
                || fs::canonicalize(p)
                    .is_ok_and(|canon| fs::canonicalize(&path).ok() == Some(canon))
        }) {
            pinned = pinned.saturating_add(meta.len());
        } else {
            files.push((
                meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                path,
                meta.len(),
            ));
        }
    }
    if pinned > budget {
        return Err(full.into());
    }
    files.sort_by_key(|entry| entry.0);
    for (_, path, len) in files {
        if total <= budget {
            break;
        }
        evicted.push(path);
        total = total.saturating_sub(len);
    }
    if total > budget {
        Err(full.into())
    } else {
        Ok(evicted)
    }
}

#[test]
fn pinned_budget_reserved_before_write() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("pin.png");
    let q = dir.path().join("other.png");
    fs::write(&p, [1; 8]).unwrap();
    fs::write(&q, [2; 4]).unwrap();
    let mut removed = Vec::new();
    assert!(reserve_budget(dir.path(), 12, 5, std::slice::from_ref(&p), &mut removed).is_err());
    assert!(q.exists());
    reserve_budget(dir.path(), 12, 4, std::slice::from_ref(&p), &mut removed).unwrap();
    assert!(p.exists());
    assert_eq!(removed, [q]);
}

#[test]
fn received_phone_file_sanitization_and_dual_destination_delivery() {
    // 1. Path traversal, illegal chars, control chars, and Windows reserved names
    assert_eq!(
        sanitize_received_filename("../../secret/report.pdf", 100),
        ("report".into(), Some("pdf".into()))
    );
    assert_eq!(
        sanitize_received_filename(r"..\..\CON.exe", 100),
        ("phone_file_100".into(), Some("exe".into()))
    );
    assert_eq!(
        sanitize_received_filename("..hidden..file.docx", 100),
        ("_hidden_file".into(), Some("docx".into()))
    );
    assert_eq!(
        sanitize_received_filename("NUL", 200),
        ("phone_file_200".into(), None)
    );

    let staging = tempfile::tempdir().unwrap();
    let dedicated = tempfile::tempdir().unwrap();

    // 2. Folder toggle OFF -> stages ONLY to Shelf staging dir
    let mut t1 = tempfile::NamedTempFile::new_in(staging.path()).unwrap();
    t1.write_all(b"pdf-bytes-1").unwrap();
    let d1 = deliver_received_file_to_disk(
        |_| Ok(()),
        staging.path(),
        t1,
        "invoice.pdf",
        1000,
        false,
        dedicated.path().to_str().unwrap(),
    )
    .unwrap();
    assert!(d1.shelf_path.exists());
    assert_eq!(d1.shelf_path.file_name().unwrap(), "invoice.pdf");
    assert!(d1.folder_path.is_none());
    assert!(d1.folder_warning.is_none());
    assert_eq!(fs::read_dir(dedicated.path()).unwrap().count(), 0);

    // 3. Folder toggle ON -> stages to Shelf AND copies with no-clobber deduplication
    let mut t2 = tempfile::NamedTempFile::new_in(staging.path()).unwrap();
    t2.write_all(b"pdf-bytes-2").unwrap();
    let d2 = deliver_received_file_to_disk(
        |_| Ok(()),
        staging.path(),
        t2,
        "invoice.pdf",
        1001,
        true,
        dedicated.path().to_str().unwrap(),
    )
    .unwrap();
    assert_eq!(d2.shelf_path.file_name().unwrap(), "invoice (1).pdf");
    let fp2 = d2.folder_path.expect("expected dedicated folder copy");
    assert_eq!(fp2.file_name().unwrap(), "invoice.pdf");
    assert_eq!(fs::read(&fp2).unwrap(), b"pdf-bytes-2");
    assert!(d2.folder_warning.is_none());

    // Rapid second file with same name -> no-clobber "invoice (1).pdf" in dedicated folder
    let mut t3 = tempfile::NamedTempFile::new_in(staging.path()).unwrap();
    t3.write_all(b"pdf-bytes-3").unwrap();
    let d3 = deliver_received_file_to_disk(
        |_| Ok(()),
        staging.path(),
        t3,
        "invoice.pdf",
        1002,
        true,
        dedicated.path().to_str().unwrap(),
    )
    .unwrap();
    assert_eq!(d3.shelf_path.file_name().unwrap(), "invoice (2).pdf");
    let fp3 = d3.folder_path.expect("expected deduped folder copy");
    assert_eq!(fp3.file_name().unwrap(), "invoice (1).pdf");
    assert_eq!(fs::read(&fp3).unwrap(), b"pdf-bytes-3");

    // 4. Missing dedicated folder -> keeps file safely on Shelf with non-fatal warning
    let missing_dir = dedicated.path().join("does-not-exist");
    let mut t4 = tempfile::NamedTempFile::new_in(staging.path()).unwrap();
    t4.write_all(b"zip-bytes").unwrap();
    let d4 = deliver_received_file_to_disk(
        |_| Ok(()),
        staging.path(),
        t4,
        "archive.zip",
        1003,
        true,
        missing_dir.to_str().unwrap(),
    )
    .unwrap();
    assert!(d4.shelf_path.exists());
    assert_eq!(d4.shelf_path.file_name().unwrap(), "archive.zip");
    assert!(d4.folder_path.is_none());
    assert!(d4.folder_warning.is_some());
}

#[test]
fn staging_budget_and_commit_order() {
    for n in ["CON.extra.pdf", "COM¹.log", "LPT².a.exe", "COM³.log"] {
        assert_eq!(sanitize_received_filename(n, 1).0, "phone_file_1");
    }
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let staging = dir.join(".staging");
    fs::create_dir(&staging).unwrap();
    let size = 100 * 1024 * 1024;
    let mut rows = Vec::new();
    for i in 0..3 {
        let temp = tempfile::NamedTempFile::new_in(&staging).unwrap();
        temp.as_file().set_len(size).unwrap();
        let mut removed = vec![];
        let pins = if i == 2 { &rows[..1] } else { &rows[..0] };
        reserve_budget(dir, MAX_GALLERY_DISK_BYTES, size, pins, &mut removed).unwrap();
        assert_eq!(removed.len(), usize::from(i == 2));
        rows.retain(|p| !removed.contains(p));
        deliver_received_file_to_disk(
            |p| {
                rows.push(p.to_owned());
                Ok(())
            },
            dir,
            temp,
            &format!("{i}.bin"),
            1,
            false,
            "",
        )
        .unwrap();
        assert_eq!(rows.len(), (i + 1).min(2));
        assert!(rows.iter().all(|p| p.exists()));
    }
    assert!(rows[0].ends_with("0.bin"));
    let dest = tempfile::tempdir().unwrap();
    let temp = tempfile::NamedTempFile::new_in(staging).unwrap();
    assert!(deliver_received_file_to_disk(
        |_| Err("pinned".into()),
        dir,
        temp,
        "failed.bin",
        1,
        true,
        dest.path().to_str().unwrap()
    )
    .is_err());
    assert!(!dir.join("failed.bin").exists());
    assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);
}
