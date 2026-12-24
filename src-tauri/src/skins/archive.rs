//! Security-hardened `.startskin` ZIP validator, atomic installer, and exporter.
use super::builtin;
use super::manifest::{self, SkinManifest};
use image::ImageFormat;
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

pub const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 48;
pub const MAX_ASSET_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_VIDEO_ASSET_BYTES: u64 = 50 * 1024 * 1024;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct InstalledSkin {
    pub manifest: SkinManifest,
    #[allow(dead_code)]
    pub dir: PathBuf,
}

fn validate_entry_path(raw_name: &str) -> Result<Option<String>, String> {
    if raw_name.is_empty()
        || raw_name.contains('\0')
        || raw_name.contains('\\')
        || raw_name.starts_with('/')
        || raw_name.contains(':')
    {
        return Err(format!("Blocked unsafe archive path '{raw_name}'."));
    }
    let parts: Vec<&str> = raw_name.split('/').collect();
    if parts.contains(&"..") {
        return Err(format!("Blocked Zip-Slip path traversal '{raw_name}'."));
    }
    // Allow benign directory entries like "assets/"
    if raw_name.ends_with('/') {
        let dir = raw_name.trim_end_matches('/');
        if dir == "assets" {
            return Ok(None);
        }
        return Err(format!(
            "Unsupported directory '{raw_name}' in .startskin archive (only root and assets/ allowed)."
        ));
    }

    if raw_name == "manifest.json" {
        return Ok(Some(raw_name.to_string()));
    }

    if let Some(file) = raw_name.strip_prefix("assets/") {
        if file.is_empty() || file.contains('/') || file.starts_with('.') {
            return Err(format!(
                "Invalid asset entry '{raw_name}' (must be a direct file in assets/)."
            ));
        }
        let ext = file
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        if matches!(
            ext.as_str(),
            "js" | "mjs" | "cjs" | "html" | "htm" | "css" | "svg" | "exe" | "bat" | "ps1" | "cmd"
                | "dll" | "vbs" | "sh"
        ) {
            return Err(format!(
                "Blocked executable or active content '{raw_name}' (.{ext} files are strictly forbidden in .startskin packs)."
            ));
        }
        if !matches!(
            ext.as_str(),
            "png" | "webp" | "jpg" | "jpeg" | "gif" | "mp4" | "webm" | "json"
        ) {
            return Err(format!(
                "Unsupported file '{raw_name}' in .startskin archive (allowed: png, webp, jpg, jpeg, gif, mp4, webm, json)."
            ));
        }
        return Ok(Some(raw_name.to_string()));
    }

    let ext = raw_name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if matches!(
        ext.as_str(),
        "js" | "mjs" | "html" | "htm" | "css" | "svg" | "exe" | "bat" | "ps1"
    ) {
        return Err(format!(
            "Blocked executable or active content '{raw_name}' inside .startskin archive."
        ));
    }

    Err(format!(
        "Unexpected root file '{raw_name}' (only manifest.json and assets/* are allowed)."
    ))
}

pub(super) fn is_video_asset(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".mp4") || lower.ends_with(".webm")
}

pub(crate) fn verify_video_magic(name: &str, bytes: &[u8]) -> Result<(), String> {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let ok = match ext.as_str() {
        "mp4" => {
            bytes.len() >= 16 && bytes[4..8] == *b"ftyp" && {
                let n = u32::from_be_bytes(bytes[0..4].try_into().unwrap_or([0; 4]));
                n == 1 || n >= 16
            }
        }
        "webm" => {
            let head = &bytes[..bytes.len().min(4096)];
            head.starts_with(&[0x1a, 0x45, 0xdf, 0xa3])
                && head.windows(4).any(|w| w.eq_ignore_ascii_case(b"webm"))
        }
        _ => false,
    };
    if !ok {
        return Err(format!(
            "Asset '{name}' magic bytes do not match a valid .{ext} video container."
        ));
    }
    Ok(())
}

pub(super) fn verify_raster_magic(name: &str, bytes: &[u8]) -> Result<(), String> {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    let expected = match ext.as_str() {
        "png" => ImageFormat::Png,
        "webp" => ImageFormat::WebP,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        _ => return Ok(()),
    };
    let actual = image::guess_format(bytes)
        .map_err(|_| format!("Asset '{name}' is not a valid {ext} image."))?;
    if actual != expected {
        return Err(format!(
            "Asset '{name}' magic bytes do not match extension '.{ext}'."
        ));
    }
    let (w, h) = image::ImageReader::with_format(std::io::Cursor::new(bytes), expected)
        .into_dimensions()
        .map_err(|_| "Invalid image dimensions")?;
    if w > 4096 || h > 4096 || w == 0 || h == 0 {
        return Err("Image exceeds dimension limit".into());
    }
    Ok(())
}

#[test]
fn reject_wide_png() {
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(4097, 1)
        .write_to(&mut out, ImageFormat::Png)
        .unwrap();
    assert!(verify_raster_magic("wide.png", out.get_ref()).is_err());
}

fn check_lottie_value(val: &serde_json::Value, depth: usize) -> Result<(), String> {
    if depth > 64 {
        return Err("Lottie JSON exceeds safe nesting depth.".into());
    }
    match val {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let kl = k.to_ascii_lowercase();
                if matches!(kl.as_str(), "script" | "eval" | "function" | "onclick" | "onerror") {
                    return Err(format!("Lottie JSON contains forbidden key '{k}'."));
                }
                // Lottie stores JavaScript expressions under key "x" as a string.
                if k == "x" && v.is_string() {
                    return Err("Lottie JSON expressions ('x') are forbidden for security.".into());
                }
                check_lottie_value(v, depth + 1)?;
            }
        }
        serde_json::Value::Array(arr) => {
            for item in arr {
                check_lottie_value(item, depth + 1)?;
            }
        }
        serde_json::Value::String(s) => {
            let sl = s.to_ascii_lowercase();
            if sl.contains("<script") || sl.contains("javascript:") || sl.contains("foreignobject") {
                return Err("Lottie JSON contains forbidden script-like content.".into());
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn verify_lottie_json(name: &str, bytes: &[u8]) -> Result<(), String> {
    let parsed: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| format!("Lottie asset '{name}' is not valid JSON: {e}"))?;
    if !parsed.is_object() {
        return Err(format!("Lottie asset '{name}' must be a JSON object."));
    }
    check_lottie_value(&parsed, 0)?;
    fn count(v: &serde_json::Value) -> usize {
        match v {
            serde_json::Value::Object(o) => {
                o.get("layers")
                    .and_then(|l| l.as_array())
                    .map_or(0, Vec::len)
                    + o.values().map(count).sum::<usize>()
            }
            serde_json::Value::Array(a) => a.iter().map(count).sum(),
            _ => 0,
        }
    }
    if count(&parsed) > 256
        || (parsed["op"].as_f64().unwrap_or_default() - parsed["ip"].as_f64().unwrap_or_default())
            .abs()
            > 3600.0
    {
        return Err("Lottie complexity limit exceeded".into());
    }
    Ok(())
}

/// Validates a `.startskin` ZIP archive against all security & size limits without installing it.
pub fn validate_archive(archive_path: &Path) -> Result<SkinManifest, String> {
    parse_and_validate_archive(archive_path).map(|(manifest, _)| manifest)
}

fn parse_and_validate_archive(
    archive_path: &Path,
) -> Result<(SkinManifest, HashMap<String, Vec<u8>>), String> {
    let meta = fs::metadata(archive_path)
        .map_err(|e| format!("Cannot read .startskin archive: {e}"))?;
    if !meta.is_file() {
        return Err("Selected .startskin path is not a file.".into());
    }
    if meta.len() == 0 || meta.len() > MAX_ARCHIVE_BYTES {
        return Err(format!(
            "Archive size exceeds the {} MiB safety limit.",
            MAX_ARCHIVE_BYTES / (1024 * 1024)
        ));
    }

    let file =
        File::open(archive_path).map_err(|e| format!("Cannot open .startskin archive: {e}"))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| format!("Invalid .startskin ZIP archive: {e}"))?;

    if archive.is_empty() || archive.len() > MAX_ENTRIES {
        return Err(format!(
            "Archive entry count ({}) exceeds the {} entry safety limit.",
            archive.len(),
            MAX_ENTRIES
        ));
    }

    let mut seen_lower = HashSet::new();
    let mut files: HashMap<String, Vec<u8>> = HashMap::new();
    let mut total_uncompressed: u64 = 0;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("Corrupt ZIP entry #{i}: {e}"))?;

        // Reject Unix symlinks (S_IFLNK = 0o120000).
        if let Some(mode) = entry.unix_mode() {
            if (mode & 0o170000) == 0o120000 {
                return Err(format!(
                    "Blocked symlink entry '{}' inside .startskin archive.",
                    entry.name()
                ));
            }
        }

        if entry.name_raw() != entry.name().as_bytes() || entry.enclosed_name().is_none() {
            return Err(format!(
                "Blocked unsafe archive entry name '{}'.",
                entry.name()
            ));
        }

        let Some(clean_name) = validate_entry_path(entry.name())? else {
            continue;
        };

        let lower = clean_name.to_ascii_lowercase();
        if !seen_lower.insert(lower) {
            return Err(format!(
                "Duplicate normalized entry '{clean_name}' in .startskin archive."
            ));
        }

        let entry_cap = if is_video_asset(&clean_name) {
            MAX_VIDEO_ASSET_BYTES
        } else {
            MAX_ASSET_BYTES
        };
        let declared_size = entry.size();
        if declared_size > entry_cap {
            return Err(format!(
                "Entry '{clean_name}' exceeds the {} MiB per-asset limit.",
                entry_cap / (1024 * 1024)
            ));
        }
        if total_uncompressed.saturating_add(declared_size) > MAX_UNCOMPRESSED_BYTES {
            return Err(format!(
                "Archive uncompressed size exceeds the {} MiB safety limit.",
                MAX_UNCOMPRESSED_BYTES / (1024 * 1024)
            ));
        }

        let mut buf = Vec::with_capacity(declared_size.min(64 * 1024) as usize);
        (&mut entry)
            .take(entry_cap + 1)
            .read_to_end(&mut buf)
            .map_err(|e| format!("Failed reading '{clean_name}': {e}"))?;

        if buf.len() as u64 > entry_cap || buf.len() as u64 != declared_size {
            return Err(format!(
                "Entry '{clean_name}' size mismatch or limit exceeded."
            ));
        }
        total_uncompressed = total_uncompressed.saturating_add(buf.len() as u64);
        if total_uncompressed > MAX_UNCOMPRESSED_BYTES {
            return Err(format!(
                "Archive uncompressed size exceeds the {} MiB safety limit.",
                MAX_UNCOMPRESSED_BYTES / (1024 * 1024)
            ));
        }

        if clean_name.starts_with("assets/") {
            if clean_name.to_ascii_lowercase().ends_with(".json") {
                verify_lottie_json(&clean_name, &buf)?;
            } else if is_video_asset(&clean_name) {
                verify_video_magic(&clean_name, &buf)?;
            } else {
                verify_raster_magic(&clean_name, &buf)?;
            }
        }

        files.insert(clean_name, buf);
    }

    let manifest_bytes = files
        .get("manifest.json")
        .ok_or_else(|| "Archive is missing root manifest.json.".to_string())?;
    let manifest = manifest::parse_and_validate(manifest_bytes, false)?;

    if builtin::is_builtin(&manifest.id) {
        return Err(format!(
            "Cannot overwrite built-in skin pack '{}'. Choose a unique id.",
            manifest.id
        ));
    }

    for asset in manifest.referenced_assets() {
        if !files.contains_key(asset) {
            return Err(format!(
                "Manifest references missing asset '{asset}' not found in archive."
            ));
        }
    }

    Ok((manifest, files))
}

/// Validates a `.startskin` ZIP archive against all security & size limits,
/// then atomically installs it into `<skins_root>/<safe_id>/`.
pub fn validate_and_install(
    archive_path: &Path,
    skins_root: &Path,
) -> Result<InstalledSkin, String> {
    let (manifest, files) = parse_and_validate_archive(archive_path)?;

    fs::create_dir_all(skins_root)
        .map_err(|e| format!("Cannot create skins directory: {e}"))?;

    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp_dir = skins_root.join(format!(
        ".tmp-{}-{}-{}",
        manifest.id,
        std::process::id(),
        seq
    ));
    let bak_dir = skins_root.join(format!(
        ".bak-{}-{}-{}",
        manifest.id,
        std::process::id(),
        seq
    ));
    let final_dir = skins_root.join(&manifest.id);

    let write_res: Result<(), String> = (|| {
        fs::create_dir_all(&tmp_dir).map_err(|e| format!("Create staging dir: {e}"))?;
        let canonical_manifest = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| format!("Serialize manifest: {e}"))?;
        fs::write(tmp_dir.join("manifest.json"), canonical_manifest)
            .map_err(|e| format!("Write manifest.json: {e}"))?;

        for (rel, bytes) in &files {
            if rel == "manifest.json" {
                continue;
            }
            let target = tmp_dir.join(rel);
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("Create assets dir: {e}"))?;
            }
            fs::write(&target, bytes).map_err(|e| format!("Write {rel}: {e}"))?;
        }

        atomic_replace_dir(&tmp_dir, &final_dir, &bak_dir, &manifest.id)?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(err);
    }

    Ok(InstalledSkin {
        manifest,
        dir: final_dir,
    })
}

/// Atomically writes a validated `.startskin` archive (`.tmp` -> `validate_archive` -> rename).
pub fn write_and_validate_archive(
    manifest: &SkinManifest,
    assets: &[(String, Vec<u8>)],
    output_zip: &Path,
) -> Result<SkinManifest, String> {
    let serialized =
        serde_json::to_vec_pretty(manifest).map_err(|e| format!("Serialize manifest: {e}"))?;
    let validated = manifest::parse_and_validate(&serialized, false)?;
    if builtin::is_builtin(&validated.id) {
        return Err(format!(
            "Exported pack id '{}' collides with a built-in pack id.",
            validated.id
        ));
    }
    let canonical_manifest = serde_json::to_vec_pretty(&validated)
        .map_err(|e| format!("Serialize canonical manifest: {e}"))?;

    let parent = output_zip
        .parent()
        .ok_or_else(|| "Export path has no parent directory.".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("Create export directory: {e}"))?;

    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = output_zip
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("pack.startskin");
    let tmp_path = parent.join(format!(
        ".tmp-{}-{}-{}",
        file_name,
        std::process::id(),
        seq
    ));
    let bak_path = parent.join(format!(
        ".bak-{}-{}-{}",
        file_name,
        std::process::id(),
        seq
    ));

    let write_res: Result<SkinManifest, String> = (|| {
        {
            let out = File::create(&tmp_path)
                .map_err(|e| format!("Create temporary .startskin archive: {e}"))?;
            let mut writer = ZipWriter::new(out);
            let opts = SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .last_modified_time(zip::DateTime::default());

            writer
                .start_file("manifest.json", opts)
                .map_err(|e| format!("Write manifest entry: {e}"))?;
            writer
                .write_all(&canonical_manifest)
                .map_err(|e| format!("Write manifest data: {e}"))?;

            let mut sorted_assets: Vec<&(String, Vec<u8>)> = assets.iter().collect();
            sorted_assets.sort_by(|a, b| a.0.cmp(&b.0));
            for (rel, data) in sorted_assets {
                let clean = manifest::validate_asset_path("asset", rel)?;
                writer
                    .start_file(&clean, opts)
                    .map_err(|e| format!("Write asset entry '{clean}': {e}"))?;
                writer
                    .write_all(data)
                    .map_err(|e| format!("Write asset data '{clean}': {e}"))?;
            }

            writer
                .finish()
                .map_err(|e| format!("Finalize .startskin archive: {e}"))?;
        }

        // Strict round-trip self-check before finalizing atomically.
        let checked = validate_archive(&tmp_path)?;
        atomic_replace_file(&tmp_path, output_zip, &bak_path)?;
        Ok(checked)
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}

/// Strips built-in-only fields and ensures a non-builtin export ID so exported
/// built-in showcase packs are 100% importable by `validate_and_install`.
pub fn prepare_exportable_manifest(source: &SkinManifest) -> SkinManifest {
    let mut m = source.clone();
    if builtin::is_builtin(&m.id) {
        m.id = format!("{}-pack", m.id);
    }
    if let Some(n) = &mut m.notch {
        n.builtin_mascot = None;
    }
    if let Some(d) = &mut m.dock {
        d.builtin_emblem = None;
    }
    if let Some(w) = &mut m.wallpaper {
        w.builtin_preset = None;
    }
    m
}

/// Exports any installed built-in or user skin pack to `output_zip` with
/// strict `validate_archive` self-check and atomic rename.
pub fn export_installed_pack(
    manifest: &SkinManifest,
    source_dir: Option<&Path>,
    output_zip: &Path,
) -> Result<SkinManifest, String> {
    let export_manifest = prepare_exportable_manifest(manifest);
    let mut assets = Vec::new();
    if let Some(dir) = source_dir {
        for rel in export_manifest.referenced_assets() {
            let clean = manifest::validate_asset_path("asset", rel)?;
            let data = super::bounded_read(dir.join(&clean))
                .map_err(|e| format!("Read skin asset '{clean}': {e}"))?;
            assets.push((clean, data));
        }
    }
    write_and_validate_archive(&export_manifest, &assets, output_zip)
}

/// Atomically replaces `final_file` with `tmp_file` using a sibling backup `bak_file`.
fn atomic_replace_file(tmp_file: &Path, final_file: &Path, bak_file: &Path) -> Result<(), String> {
    let had_existing = final_file.exists();
    if had_existing {
        if bak_file.exists() {
            let _ = fs::remove_file(bak_file);
        }
        fs::rename(final_file, bak_file)
            .map_err(|e| format!("Backup existing export file: {e}"))?;
    }
    if let Err(e) = fs::rename(tmp_file, final_file) {
        if had_existing {
            let _ = fs::rename(bak_file, final_file);
        }
        return Err(format!("Finalize .startskin export: {e}"));
    }
    if had_existing {
        let _ = fs::remove_file(bak_file);
    }
    Ok(())
}

/// Packs a validated skin directory into a `.startskin` ZIP archive.
#[allow(dead_code)]
pub fn pack_skin_dir(source_dir: &Path, output_zip: &Path) -> Result<(), String> {
    let manifest_path = source_dir.join("manifest.json");
    let manifest_bytes =
        super::bounded_read(&manifest_path).map_err(|e| format!("Read manifest.json: {e}"))?;
    let manifest = manifest::parse_and_validate(&manifest_bytes, false)?;
    export_installed_pack(&manifest, Some(source_dir), output_zip).map(|_| ())
}

/// Atomically replaces `final_dir` with `tmp_dir` using a sibling backup `bak_dir`.
/// Deletes `bak_dir` only after `tmp_dir -> final_dir` succeeds; restores `bak_dir`
/// automatically if moving `tmp_dir` into place fails.
fn atomic_replace_dir(
    tmp_dir: &Path,
    final_dir: &Path,
    bak_dir: &Path,
    id: &str,
) -> Result<(), String> {
    let had_existing = final_dir.exists();
    if had_existing {
        if bak_dir.exists() {
            let _ = fs::remove_dir_all(bak_dir);
        }
        fs::rename(final_dir, bak_dir)
            .map_err(|e| format!("Backup existing skin '{id}': {e}"))?;
    }
    if let Err(e) = fs::rename(tmp_dir, final_dir) {
        if had_existing {
            let _ = fs::rename(bak_dir, final_dir);
        }
        return Err(format!("Finalize skin install '{id}': {e}"));
    }
    if had_existing {
        let _ = fs::remove_dir_all(bak_dir);
    }
    Ok(())
}

#[cfg(test)]
mod atomic_replace_tests {
    use super::*;

    #[test]
    fn atomic_replace_dir_updates_and_rolls_back_on_rename_failure() {
        let root = tempfile::tempdir().unwrap();
        let final_dir = root.path().join("my-skin");
        let tmp_dir = root.path().join(".tmp-my-skin");
        let bak_dir = root.path().join(".bak-my-skin");

        fs::create_dir_all(&final_dir).unwrap();
        fs::write(final_dir.join("version.txt"), "v1").unwrap();

        // 1. Rollback case: missing tmp_dir causes rename failure -> v1 is automatically restored!
        let err = atomic_replace_dir(&tmp_dir, &final_dir, &bak_dir, "my-skin").unwrap_err();
        assert!(err.contains("Finalize skin install"));
        assert!(final_dir.exists());
        assert!(!bak_dir.exists());
        assert_eq!(fs::read_to_string(final_dir.join("version.txt")).unwrap(), "v1");

        // 2. Success case: valid tmp_dir replaces v1 with v2 and deletes .bak
        fs::create_dir_all(&tmp_dir).unwrap();
        fs::write(tmp_dir.join("version.txt"), "v2").unwrap();
        atomic_replace_dir(&tmp_dir, &final_dir, &bak_dir, "my-skin").unwrap();
        assert!(final_dir.exists());
        assert!(!tmp_dir.exists());
        assert!(!bak_dir.exists());
        assert_eq!(fs::read_to_string(final_dir.join("version.txt")).unwrap(), "v2");
    }
}
