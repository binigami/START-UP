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
    entries: HashSet<(u64, String)>,
}

impl PendingGalleryFetches {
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
        self.entries.retain(|(sg, _)| *sg != session_gen);
    }

    pub fn clear_all(&mut self) {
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
    if clean.is_empty() || reserved {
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
    let mut temp = tempfile::NamedTempFile::new_in(dir)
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

/// Returns true only if `candidate` is a direct regular non-symlink child of `gallery_dir`.
fn is_direct_managed_file(gallery_dir: &Path, candidate: &Path) -> bool {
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

/// Deletes orphaned app-owned copies inside `phone_gallery/` when they are evicted or
/// removed from the File Shelf. Strictly ignores any user-owned file outside `phone_gallery/`.
pub fn cleanup_removed_shelf_files(gallery_dir: &Path, removed_paths: &[PathBuf]) -> usize {
    if !gallery_dir.is_dir() {
        return 0;
    }
    let mut deleted = 0usize;
    for path in removed_paths {
        if is_direct_managed_file(gallery_dir, path) && fs::remove_file(path).is_ok() {
            deleted += 1;
        }
    }
    deleted
}

/// Enforces the managed disk cap (default 256 MiB) on `phone_gallery/` by deleting the
/// oldest non-protected regular files first. Never touches files outside `gallery_dir`.
pub fn enforce_disk_budget(gallery_dir: &Path, max_bytes: u64, protect: Option<&Path>) -> usize {
    let Ok(entries) = fs::read_dir(gallery_dir) else {
        return 0;
    };
    let protect_canon = protect.and_then(|p| fs::canonicalize(p).ok());

    let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
    let mut total_bytes: u64 = 0;

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if !meta.is_file() || crate::platform::storage::linked(&meta) {
            continue;
        }
        let len = meta.len();
        total_bytes = total_bytes.saturating_add(len);
        let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        files.push((path, len, mtime));
    }

    if total_bytes <= max_bytes {
        return 0;
    }

    // Evict oldest files first.
    files.sort_by_key(|(_, _, mtime)| *mtime);

    let mut deleted = 0usize;
    for (path, len, _) in files {
        if total_bytes <= max_bytes {
            break;
        }
        if let Some(ref prot) = protect_canon {
            if fs::canonicalize(&path).ok().as_ref() == Some(prot) {
                continue;
            }
        }
        if fs::remove_file(&path).is_ok() {
            total_bytes = total_bytes.saturating_sub(len);
            deleted += 1;
        }
    }
    deleted
}
