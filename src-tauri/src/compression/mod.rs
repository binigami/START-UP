//! Compression is deliberately separate from same-format conversion: the native drop
//! first authorizes an estimate; only a second, explicit action may create an output.
mod documents;
mod images;
mod media;
mod office;
mod text;

use crate::converter::paths::{self, Commit, Resolution};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

pub(super) const UNCHANGED: &str = "Original is already as small as this safe method can make it.";
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Image,
    Pdf,
    Office,
    Media,
    Text,
}
pub(crate) fn kind(extension: &str) -> Option<Kind> {
    Some(match extension {
        "jpg" | "jpeg" | "png" | "webp" | "tiff" | "tif" | "bmp" => Kind::Image,
        "docx" | "pptx" | "xlsx" => Kind::Office,
        "pdf" => Kind::Pdf,
        "mp4" | "mkv" | "mov" | "webm" | "wav" | "mp3" => Kind::Media,
        "txt" | "csv" | "log" | "md" | "json" => Kind::Text,
        _ => return None,
    })
}
fn pending(c: &AtomicBool) -> Result<(), String> {
    if c.load(Ordering::Acquire) {
        Err("Compression cancelled. The original was not changed.".into())
    } else {
        Ok(())
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Input {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) original: u64,
    pub(crate) ext: String,
    category: Kind,
    modified: Option<SystemTime>,
}
impl Input {
    pub(crate) fn load(path: &Path) -> Result<Self, String> {
        crate::conversion::pickers::local_path(path)?;
        let meta =
            fs::symlink_metadata(path).map_err(|e| format!("Cannot read dropped file: {e}"))?;
        if !meta.is_file() || crate::platform::storage::linked(&meta) || meta.len() == 0 {
            return Err("Drop a non-empty, regular local file.".into());
        }
        let ext = path
            .extension()
            .and_then(|p| p.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let category = kind(&ext).ok_or("This file type cannot be safely compressed.")?;
        let name = path
            .file_name()
            .ok_or("The file has no name.")?
            .to_string_lossy()
            .into_owned();
        Ok(Self {
            path: path.to_owned(),
            name,
            original: meta.len(),
            ext,
            category,
            modified: meta.modified().ok(),
        })
    }
    fn unchanged(&self) -> Result<(), String> {
        let next = Self::load(&self.path)?;
        if next.original != self.original || next.modified != self.modified {
            Err("This file changed since it was dropped. Drop the new version again.".into())
        } else {
            Ok(())
        }
    }
    fn output_ext(&self) -> &str {
        if self.category == Kind::Text {
            "zip"
        } else {
            &self.ext
        }
    }
}
#[derive(Clone, Copy, serde::Serialize)]
pub(crate) struct Range {
    pub original_bytes: u64,
    pub lossless_floor_bytes: u64,
    pub safe_min_bytes: u64,
    pub recommended_bytes: u64,
}
pub(crate) fn estimate_safe_compression_range(
    s: &Input,
    engine: Option<&Path>,
    c: &AtomicBool,
) -> Result<Range, String> {
    pending(c)?;
    s.unchanged()?;
    let n = s.original;
    let (lossless, safe, recommended) = match s.category {
        Kind::Image => images::estimate(&s.path, n, c),
        Kind::Office => office::estimate(&s.path, n, c),
        Kind::Pdf => documents::estimate(&s.path, n, c),
        Kind::Text => text::estimate(&s.path, n, c),
        Kind::Media => media::estimate(&s.path, engine.ok_or("Needs Media Engine.")?, n, c),
    }?;
    pending(c)?;
    s.unchanged()?;
    let safe = safe.clamp(1, n);
    Ok(Range {
        original_bytes: n,
        lossless_floor_bytes: lossless.clamp(safe, n),
        safe_min_bytes: safe,
        recommended_bytes: recommended.clamp(safe, n),
    })
}
pub(crate) struct Request<'a> {
    pub source: &'a Input,
    pub out_dir: &'a Path,
    pub target: u64,
    pub lossless: bool,
    pub duplicates: bool,
    pub engine: Option<&'a Path>,
    pub cancel: &'a AtomicBool,
}
pub(crate) enum ResultFile {
    Saved(PathBuf, u64),
    Unchanged,
    Duplicate(PathBuf),
}
fn stem(path: &Path) -> String {
    // Reserve UTF-16 space for the suffix before the shared filename sanitizer
    // applies its own limit. A long original must never collide with the result.
    let raw = paths::sanitize(&path.file_stem().unwrap_or_default().to_string_lossy());
    let mut stem = String::new();
    let mut units = 0;
    for c in raw.chars() {
        units += c.len_utf16();
        if units > 110 {
            break;
        }
        stem.push(c);
    }
    stem.push_str("-compressed");
    stem
}
pub(crate) fn run(
    r: Request<'_>,
    mut report: impl FnMut(&str, Option<u8>),
) -> Result<ResultFile, String> {
    let input = r.source;
    pending(r.cancel)?;
    input.unchanged()?;
    let resolution = paths::resolve_output_path(
        r.out_dir,
        &stem(&input.path),
        input.output_ext(),
        r.duplicates,
    )?;
    let reservation = match resolution {
        Resolution::Reserved(r) => r,
        Resolution::Skipped(p) => return Ok(ResultFile::Duplicate(p)),
    };
    let target = r.target.clamp(1, input.original);
    let result = reservation.write_checked(
        |out| {
            // Percent belongs to the named operation, not a fictional overall clock.
            // Never fabricate a value while a codec or the filesystem is blocking.
            report("Scanning file…", None);
            match input.category {
                Kind::Image => {
                    images::encode(&input.path, out, target, r.lossless, r.cancel, &mut report)
                }
                Kind::Office => {
                    office::encode(&input.path, out, target, r.lossless, r.cancel, &mut report)
                }
                Kind::Pdf => {
                    documents::encode(&input.path, out, target, r.lossless, r.cancel, &mut report)
                }
                Kind::Text => {
                    text::encode(&input.path, out, target, r.lossless, r.cancel, &mut report)
                }
                Kind::Media => media::encode(
                    &input.path,
                    out,
                    r.engine.ok_or("Needs Media Engine.")?,
                    target,
                    r.lossless,
                    r.cancel,
                    &mut report,
                ),
            }?;
            // Each encoder already verified content, in its own format. Recheck the
            // original and output metadata here before handing off to no-clobber publication.
            report("Finalizing local copy…", None);
            pending(r.cancel)?;
            input.unchanged()?;
            let meta = fs::symlink_metadata(out).map_err(|e| e.to_string())?;
            if !meta.is_file() || meta.len() == 0 || crate::platform::storage::linked(&meta) {
                return Err("The output did not pass verification. The original is safe.".into());
            }
            if meta.len() >= input.original {
                return Err(UNCHANGED.into());
            }
            pending(r.cancel)
        },
        || pending(r.cancel),
    );
    match result {
        Ok(Commit::Saved(p, n)) => Ok(ResultFile::Saved(p, n)),
        Ok(Commit::Skipped(p)) => Ok(ResultFile::Duplicate(p)),
        Err(e) if e == UNCHANGED => {
            pending(r.cancel)?;
            input.unchanged()?;
            Ok(ResultFile::Unchanged)
        }
        Err(e) => Err(e),
    }
}
#[cfg(test)]
mod publication_tests {
    use super::*;
    #[test]
    fn never_publish_a_larger_copy_and_never_touch_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("tiny.md");
        fs::write(&p, b"a").unwrap();
        let source = Input::load(&p).unwrap();
        let cancel = AtomicBool::new(false);
        let out = dir.path().join("nested/outputs");
        let result = run(
            Request {
                source: &source,
                out_dir: &out,
                target: 1,
                lossless: true,
                duplicates: true,
                engine: None,
                cancel: &cancel,
            },
            |_, _| {},
        )
        .unwrap();
        assert!(matches!(result, ResultFile::Unchanged));
        assert_eq!(fs::read(&p).unwrap(), b"a");
        assert_eq!(fs::read_dir(out).unwrap().count(), 0);
    }
    #[test]
    fn publication_handles_cancel_retarget_duplicates_and_changed_source() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("notes.txt");
        let data = b"safe bytes".repeat(30_000);
        fs::write(&p, &data).unwrap();
        let out = dir.path().join("copies");
        let s = Input::load(&p).unwrap();
        let c = AtomicBool::new(false);
        let r = |duplicates| Request {
            source: &s,
            out_dir: &out,
            target: 12,
            lossless: false,
            duplicates,
            engine: None,
            cancel: &c,
        };
        let cancelled = run(r(false), |_, pct| {
            if pct.is_some() {
                c.store(true, Ordering::Release)
            }
        });
        assert!(cancelled.is_err());
        assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
        assert_eq!(fs::read(&p).unwrap(), data);
        c.store(false, Ordering::Release);
        let ResultFile::Saved(first, n) = run(r(false), |_, _| {}).unwrap() else {
            panic!()
        };
        assert!(first.ends_with("notes-compressed.zip") && n > 12 && n < s.original);
        assert!(matches!(
            run(r(false), |_, _| {}).unwrap(),
            ResultFile::Duplicate(_)
        ));
        assert!(
            matches!(run(r(true),|_,_|{}).unwrap(),ResultFile::Saved(path,_) if path.ends_with("notes-compressed-1.zip"))
        );
        fs::write(&p, b"changed").unwrap();
        assert!(run(r(true), |_, _| {}).is_err());
        assert_eq!(fs::read_dir(out).unwrap().count(), 2);
    }
    #[test]
    fn cancellation_during_integrity_removes_staging_and_keeps_source() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("example.log");
        let original = b"keep this output local".repeat(9000);
        fs::write(&path, &original).unwrap();
        let input = Input::load(&path).unwrap();
        let out = dir.path().join("out");
        let c = AtomicBool::new(false);
        let r = run(
            Request {
                source: &input,
                out_dir: &out,
                target: 1,
                lossless: true,
                duplicates: false,
                engine: None,
                cancel: &c,
            },
            |stage, _| {
                if stage == "Checking integrity…" {
                    c.store(true, Ordering::Release);
                }
            },
        );
        assert!(r.is_err());
        assert_eq!(fs::read(path).unwrap(), original);
        assert_eq!(fs::read_dir(out).unwrap().count(), 0);
    }
    #[test]
    fn long_names_always_keep_the_compressed_suffix() {
        let p = PathBuf::from(format!("{}.png", "ب".repeat(200)));
        let name = stem(&p);
        assert!(name.ends_with("-compressed") && name.encode_utf16().count() <= 125);
    }
}
