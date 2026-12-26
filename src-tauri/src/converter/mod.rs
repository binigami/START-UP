//! The desktop bridge supplies trusted native drop paths, not paths from a webview.
//! Preview, drop planning, and execution all use the same conservative route table.
mod images;
mod office_header;
pub(crate) mod optional;
pub(crate) mod paths;
pub(crate) mod pdf_ops;

pub(crate) use optional::Engines;
use serde::Serialize;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

pub(crate) const BUILTIN_IMAGES: &[&str] = &["PNG", "JPG", "BMP", "TIFF", "GIF", "ICO", "WEBP"];
const IMAGES: &[&str] = &["png", "jpg", "webp", "bmp", "tiff", "gif", "ico"];
const VIDEO_IN: &[&str] = &["mp4", "mkv", "mov", "webm", "avi", "m4v"];
const VIDEO_OUT: &[&str] = &[
    "mp4", "mkv", "mov", "webm", "avi", "m4v", "mp3", "wav", "m4a",
];
const AUDIO: &[&str] = &["mp3", "wav", "flac", "m4a", "ogg", "aac"];
const DOCUMENTS: &[&str] = &["pdf", "docx", "odt", "rtf", "pptx", "odp", "xlsx"];
const MAX_BATCH: usize = 64;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Target {
    pub id: String,
    pub label: String,
    pub hint: String,
    pub enabled: bool,
    pub placeholder: bool,
    pub status: &'static str,
}
impl Engines {
    pub(crate) fn compression_media_ready(&self) -> bool {
        matches!((&self.ffmpeg,&self.ffprobe),(Some(a),Some(b)) if a.parent().is_some() && a.parent()==b.parent())
    }
}
pub(crate) struct Options {
    pub output_dir: PathBuf,
    pub save_duplicates: bool,
    pub quality: String,
    pub matte: [u8; 3],
}
pub(crate) enum Outcome {
    Saved {
        path: PathBuf,
        source_bytes: u64,
        output_bytes: u64,
    },
    Skipped {
        path: PathBuf,
    },
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    Image,
    Video,
    Audio,
    Document,
    Text,
}
fn category(format: &str) -> Option<Category> {
    if matches!(format, "txt" | "csv" | "log" | "json" | "md") {
        Some(Category::Text)
    } else if IMAGES.contains(&format) {
        Some(Category::Image)
    } else if VIDEO_IN.contains(&format) {
        Some(Category::Video)
    } else if AUDIO.contains(&format) {
        Some(Category::Audio)
    } else if DOCUMENTS.contains(&format) {
        Some(Category::Document)
    } else {
        None
    }
}
fn matches_header(f: &str, b: &[u8]) -> bool {
    if IMAGES.contains(&f) {
        return image::guess_format(b)
            .ok()
            .is_some_and(|g| image::ImageFormat::from_extension(f) == Some(g));
    }
    let riff = |k: &[u8]| b.starts_with(b"RIFF") && b.get(8..12) == Some(k);
    match f {
        "txt" | "csv" | "log" | "json" | "md" => {
            // Do not feed a renamed archive or executable to the text route. Do not decode
            // or normalize actual text: ANSI/UTF-16 and original line endings are preserved.
            let pe = b.starts_with(b"MZ")
                && b.get(60..64).is_some_and(|a| {
                    let pos = u32::from_le_bytes([a[0], a[1], a[2], a[3]]) as usize;
                    pos.checked_add(4).and_then(|end| b.get(pos..end)) == Some(b"PE\0\0")
                });
            !pe && ![
                b"PK\x03\x04".as_slice(),
                b"PK\x05\x06",
                b"7z\xbc\xaf\x27\x1c",
                b"Rar!\x1a\x07",
                b"\x1f\x8b",
                b"\x7fELF",
                b"\x89PNG\r\n\x1a\n",
            ]
            .iter()
            .any(|sig| b.starts_with(sig))
        }
        "mp4" | "mov" | "m4a" | "m4v" => {
            b.get(4..8) == Some(b"ftyp")
                || (f == "mov"
                    && matches!(b.get(4..8), Some(b"moov" | b"mdat" | b"wide" | b"free")))
        }
        "webm" | "mkv" => b.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
        "avi" => riff(b"AVI "),
        "wav" => riff(b"WAVE") || b.starts_with(b"RF64") && b.get(8..12) == Some(b"WAVE"),
        "mp3" => {
            b.starts_with(b"ID3")
                || b.get(..2)
                    .is_some_and(|p| p[0] == 255 && p[1] & 0xe0 == 0xe0 && p[1] & 6 != 0)
        }
        "aac" => {
            b.starts_with(b"ADIF")
                || b.starts_with(b"ID3")
                || b.get(..2)
                    .is_some_and(|p| p[0] == 255 && p[1] & 0xf6 == 0xf0)
        }
        "flac" => b.starts_with(b"fLaC"),
        "ogg" => b.starts_with(b"OggS"),
        "pdf" => {
            b.starts_with(b"%PDF-")
                || b.iter()
                    .take(1024)
                    .position(|c| *c == b'%')
                    .is_some_and(|i| b[i..].starts_with(b"%PDF-"))
        }
        "rtf" => b.starts_with(b"{\\rtf"),
        "docx" | "odt" | "pptx" | "odp" | "xlsx" => b.starts_with(b"PK\x03\x04"),
        _ => false,
    }
}
struct Input {
    path: PathBuf,
    format: String,
    size: u64,
}
fn load(path: &Path) -> Result<Input, String> {
    if !path.is_absolute() {
        return Err("Drop a local file from Explorer.".into());
    }
    #[cfg(windows)]
    {
        paths::local_drive(path)?;
        // Do not hydrate cloud placeholders or follow a local junction into a remote share.
        let mut parent = PathBuf::new();
        for c in path.components() {
            parent.push(c);
            if let std::path::Component::Normal(_) = c {
                let m = fs::symlink_metadata(&parent).map_err(|e| e.to_string())?;
                if paths::is_link(&m) {
                    return Err("Choose a regular, locally stored file rather than a link or cloud placeholder.".into());
                }
            }
        }
    }
    let raw = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let format = match raw.as_str() {
        "jpeg" => "jpg",
        "tif" => "tiff",
        s => s,
    };
    if category(format).is_none() {
        return Err(if matches!(format, "zip" | "7z" | "rar" | "gz" | "xz") {
            "Already compressed. The original archive was left untouched."
        } else {
            "This file type isn’t supported. The original was left untouched."
        }
        .into());
    }
    // Reject devices, pipes and folders before opening a potentially blocking stream.
    let path = fs::canonicalize(path).map_err(|e| format!("Cannot read dropped file: {e}"))?;
    #[cfg(windows)]
    paths::local_drive(&path)?;
    let m = fs::metadata(&path).map_err(|e| e.to_string())?;
    if !m.is_file() {
        return Err("Drop regular files, not folders or special files.".into());
    }
    if m.len() == 0 {
        return Err("The dropped file is empty.".into());
    }
    if IMAGES.contains(&format) && m.len() > 512 << 20 {
        return Err("Image exceeds the 512 MiB input limit.".into());
    }
    let mut header = [0u8; 4096];
    let mut file = File::open(&path).map_err(|e| e.to_string())?;
    let mut read = 0;
    while read < header.len() {
        match file.read(&mut header[read..]) {
            Ok(0) => break,
            Ok(n) => read += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    if !matches_header(format, &header[..read])
        || !office_header::matches(&mut file, format, m.len(), &header[..read])
            .map_err(|e| e.to_string())?
    {
        return Err(format!("File content does not match its .{raw} extension."));
    }
    Ok(Input {
        path,
        format: format.into(),
        size: m.len(),
    })
}
fn routes(input: &str, audio: Option<bool>) -> Vec<&'static str> {
    let result: &[&str] = match category(input) {
        Some(Category::Image) => IMAGES,
        Some(Category::Video) => VIDEO_OUT,
        Some(Category::Audio) => AUDIO,
        Some(Category::Document) => match input {
            "xlsx" => &["pdf"],
            "pdf" => &["docx", "pptx", "txt"],
            "docx" | "odt" | "rtf" => &["pdf", "txt"],
            "pptx" | "odp" => &["pdf", "docx"],
            _ => &["pdf"],
        },
        _ => &[],
    };
    result
        .iter()
        .copied()
        .filter(|r| {
            *r != input
                && !(category(input) == Some(Category::Video)
                    && audio == Some(false)
                    && AUDIO.contains(r))
        })
        .collect()
}
fn choice(input: &str, id: &str, e: &Engines) -> Target {
    let (enabled, status, why) = match category(input) {
        Some(Category::Video | Category::Audio) if e.ffmpeg.is_none() => {
            (false, "needs_media_engine", "Needs Media Engine · FFmpeg converts audio and video on this PC")
        }
        Some(Category::Document) if e.soffice.is_none() => {
            (false, "needs_document_engine", "Needs Document Engine · LibreOffice converts documents on this PC")
        }
        Some(Category::Document)
            if input == "pdf"
                && ((id == "pptx" && !e.pdf_impress) || (id != "pptx" && !e.pdf_writer)) =>
        {
            (false, "unavailable", "The installed Document Engine lacks its PDF import filter. Install a complete LibreOffice to use this format.")
        }
        Some(Category::Document)
            if matches!(input, "pptx" | "odp")
                && id == "docx"
                && !e.pdf_writer =>
        {
            (
                false,
                "unavailable",
                "The installed Document Engine lacks its PDF import filter. Install a complete LibreOffice to use this format.",
            )
        }
        _ if input == "pdf" && id == "docx" => (true, "best_effort", "Best-Effort Layout"),
        _ => (true, "ready", ""),
    };
    let hint = match (input, id) {
        (_, "bmp") => "Larger · uncompressed",
        ("jpg", "png" | "tiff" | "webp") => "Larger · lossless",
        ("pdf", "docx") => "Text stays editable; complex tables or fonts may shift slightly.",
        ("pdf", "pptx") => "Editable slides via LibreOffice",
        ("pdf", "txt") => "Selectable text only; no OCR",
        ("pptx", "docx") | ("odp", "docx") => "Each slide becomes a document page; text stays editable.",
        (_, "gif") => "Still image · up to 256 colors",
        ("gif" | "tiff" | "webp", _) if category(input) == Some(Category::Image) => {
            "First image/frame only"
        }
        (_, "ico") => "Fit within 256 × 256; preserves proportions",
        (_, "webp") if category(input) == Some(Category::Image) => "Lossless WebP · built in",
        _ => "",
    };
    Target {
        id: id.into(),
        label: id.to_ascii_uppercase(),
        hint: [why, hint]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        enabled,
        status,
        placeholder: false,
    }
}
fn pdf_target(id: &str, label: &str) -> Target {
    Target {
        id: id.into(),
        label: label.into(),
        enabled: true,
        placeholder: false,
        status: "ready",
        hint: "Offline PDF tools".into(),
    }
}
fn plan(
    inputs: &[(&str, Option<bool>)],
    e: &Engines,
    placeholders: bool,
) -> Result<Vec<Target>, String> {
    let Some((first, audio)) = inputs.first().copied() else {
        return Err("No files in this drop.".into());
    };
    let cat = category(first).ok_or("Unsupported file type.")?;
    if !inputs.iter().all(|(f, _)| category(f) == Some(cat)) {
        return Err("Mixed file types — drop one type at a time".into());
    }
    let mut shared = routes(first, audio);
    for (format, a) in &inputs[1..] {
        let other = routes(format, *a);
        shared.retain(|v| other.contains(v));
    }
    let mut out = shared
        .into_iter()
        .map(|id| {
            let primary = choice(first, id, e);
            inputs
                .iter()
                .skip(1)
                .map(|(f, _)| choice(f, id, e))
                .find(|c| !c.enabled)
                .unwrap_or(primary)
        })
        .collect::<Vec<_>>();
    // Shell actions are handled separately from the single-file encoders.
    if inputs.len() == 1 && crate::compression::kind(first).is_some() {
        let media = crate::compression::kind(first) == Some(crate::compression::Kind::Media);
        let missing = media && !e.compression_media_ready();
        out.push(Target {
            id: "compress".into(),
            label: "Compress".into(),
            hint: if missing {
                "Needs Media Engine · FFmpeg and ffprobe keep every track"
            } else {
                "Choose a safe target size; the original stays untouched"
            }
            .into(),
            enabled: !missing,
            placeholder: false,
            status: if missing {
                "needs_media_engine"
            } else {
                "ready"
            },
        });
    }
    if placeholders || inputs.len() == 1 {
        let all_pdf = inputs.iter().all(|(f, _)| *f == "pdf");
        if cat == Category::Image {
            out.push(pdf_target("merge_pdf", "Merge into PDF"));
        }
        if all_pdf {
            out.push(pdf_target("split_images", "Split into page PDFs"));
        }
    }
    if out.is_empty() {
        return Err("No common conversion target for these files.".into());
    }
    Ok(out)
}
pub(crate) fn inspect(
    paths: &[PathBuf],
    engines: &Engines,
    show_placeholders: bool,
) -> Result<Vec<Target>, String> {
    if paths.len() > MAX_BATCH {
        return Err(format!("Drop at most {MAX_BATCH} files at once."));
    }
    let items = paths
        .iter()
        .map(|p| load(p))
        .collect::<Result<Vec<_>, _>>()?;
    let mut meta = Vec::with_capacity(items.len());
    // Reject mixed file types before launching optional media probes.
    if items
        .windows(2)
        .any(|w| category(&w[0].format) != category(&w[1].format))
    {
        return Err("Mixed file types — drop one type at a time".into());
    }
    let started = std::time::Instant::now();
    for (index, s) in items.iter().enumerate() {
        let audio = if category(&s.format) != Some(Category::Video) || engines.ffprobe.is_none() {
            None
        } else if index < 3 && started.elapsed() < std::time::Duration::from_millis(480) {
            optional::media_audio(&s.path, engines).or(Some(false))
        } else {
            Some(false)
        };
        meta.push((s.format.as_str(), audio));
    }
    plan(&meta, engines, show_placeholders)
}
pub(crate) fn preview(
    sample: &str,
    engines: &Engines,
    show_placeholders: bool,
) -> Result<Vec<Target>, String> {
    let f = match sample.to_ascii_lowercase().as_str() {
        "png" => "png",
        "pdf" => "pdf",
        "mp4" => "mp4",
        _ => return Err("Unknown preview sample.".into()),
    };
    plan(&[(f, Some(true))], engines, show_placeholders)
}
#[cfg(test)]
pub(crate) fn convert_one(
    source: &Path,
    target: &str,
    options: &Options,
    engines: &Engines,
) -> Result<Outcome, String> {
    convert_reporting(source, target, options, engines, |_, _| {})
}
/// Percent is reported only when the underlying engine supplies a duration and timestamp.
pub(crate) fn convert_reporting(
    source: &Path,
    target: &str,
    options: &Options,
    engines: &Engines,
    mut report: impl FnMut(&'static str, Option<u8>),
) -> Result<Outcome, String> {
    report("Preparing", None);
    if matches!(target,"split_images"|"merge_pdf"){return Err("Use the PDF batch tools.".into())}
    if target=="compress" {
        return Err("Choose a size in the Safe-Window panel first.".into());
    }
    let s = load(source)?;
    let audio = if category(&s.format) == Some(Category::Video) && AUDIO.contains(&target) {
        optional::media_audio(&s.path, engines)
    } else {
        None
    };
    let target = plan(&[(s.format.as_str(), audio)], engines, false)?
        .into_iter()
        .find(|t| t.id == target)
        .ok_or("This is not a valid output for the dropped file.")?;
    if !target.enabled {
        return Err(target.hint);
    }
    let stem = source
        .file_stem()
        .ok_or("File has no name.")?
        .to_string_lossy();
    let r = match paths::resolve_output_path(
        &options.output_dir,
        &stem,
        &target.id,
        options.save_duplicates,
    )? {
        paths::Resolution::Skipped(path) => return Ok(Outcome::Skipped { path }),
        paths::Resolution::Reserved(r) => r,
    };
    let result = r.write(|out| {
        report("Converting", None);
        if category(&s.format) == Some(Category::Image) {
            images::encode(&s.path, out, &target.id, &options.quality, options.matte)
        } else {
            optional::encode(
                &s.path,
                &s.format,
                out,
                &target.id,
                &options.quality,
                engines,
                &mut |percent| report("Converting", Some(percent)),
            )
        }?;
        report("Verifying", None);
        Ok(())
    })?;
    Ok(match result {
        paths::Commit::Saved(path, output_bytes) => Outcome::Saved {
            path,
            source_bytes: s.size,
            output_bytes,
        },
        paths::Commit::Skipped(path) => Outcome::Skipped { path },
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_matrix_intersects_formats_and_keeps_placeholders_honest() {
        let e = Engines::default();
        let p = preview("PNG", &e, true).unwrap();
        assert_eq!(p.iter().filter(|t| t.label == "JPG").count(), 1);
        assert!(p.iter().any(|t| t.id == "merge_pdf" && t.enabled));
        assert!(p.iter().any(|t| t.id == "compress"));
        assert!(p
            .iter()
            .all(|t| t.id != "mp4" && t.id != "png" && t.id != "pdf"));
        let v = preview("MP4", &e, true).unwrap();
        assert!(v.iter().all(|t| t.id != "pdf" && t.id != "mp4"));
        assert!(v.iter().any(|t| t.id == "mp3"
            && !t.enabled
            && t.status == "needs_media_engine"
            && t.hint.contains("Needs Media Engine")));
        let xlsx = plan(&[("xlsx", None)], &e, true).unwrap();
        assert!(xlsx.iter().any(|t| t.id == "pdf" && !t.enabled));
        for deck in ["pptx", "odp"] {
            let targets = plan(&[(deck, None)], &e, true).unwrap();
            let pdf = targets.iter().find(|t| t.id == "pdf").unwrap();
            let docx = targets.iter().find(|t| t.id == "docx").unwrap();
            assert!(!pdf.enabled, "pdf must require the document engine");
            assert_eq!(pdf.status, "needs_document_engine");
            assert!(!docx.enabled, "docx target must require the document engine");
            assert!(docx.hint.contains("Each slide becomes a document page"));
            let ready = Engines {
                soffice: Some(PathBuf::from("x")),
                pdf_writer: true,
                ..Engines::default()
            };
            let ready_targets = plan(&[(deck, None)], &ready, true).unwrap();
            let ready_pdf = ready_targets.iter().find(|t| t.id == "pdf").unwrap();
            let ready_docx = ready_targets
                .iter()
                .find(|t| t.id == "docx")
                .unwrap();
            assert!(ready_pdf.enabled, "pdf target must enable with a document engine");
            assert!(ready_docx.enabled, "docx target must enable once the writer filter exists");
        }
        let pdf = preview("PDF", &e, true).unwrap();
        assert!(pdf.iter().all(|t| t.id != "xlsx"));
        assert!(pdf.iter().any(|t| t.id == "split_images" && t.enabled));
        assert!(pdf.iter().any(|t| t.id == "docx" && !t.enabled));
        assert!(preview("PDF", &e, false)
            .unwrap()
            .iter()
            .all(|t| !t.placeholder));
        assert!(plan(&[("mkv", Some(false))], &e, false)
            .unwrap()
            .iter()
            .all(|t| !AUDIO.contains(&t.id.as_str())));
        assert!(plan(&[("png", None), ("mp4", Some(true))], &e, true)
            .unwrap_err()
            .starts_with("Mixed file types"));
        let batch = plan(&[("jpg", None), ("png", None)], &e, true).unwrap();
        assert!(batch.iter().all(|t| t.id != "jpg" && t.id != "png"));
    }
    #[test]
    fn header_sniff_and_convert_enforce_native_plan() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("example.jpeg");
        fs::write(&p, b"%PDF-1.6 fake").unwrap();
        assert!(inspect(std::slice::from_ref(&p), &Engines::default(), true)
            .unwrap_err()
            .contains("does not match"));
        let im = image::RgbImage::from_pixel(8, 9, image::Rgb([100, 20, 30]));
        im.save(&p).unwrap();
        let o = Options {
            output_dir: d.path().join("results"),
            save_duplicates: false,
            quality: "balanced".into(),
            matte: [255; 3],
        };
        assert!(convert_one(&p, "mp4", &o, &Engines::default()).is_err());
        assert!(!o.output_dir.exists());
        assert!(convert_one(&p, "compress", &o, &Engines::default()).is_err());
        let Outcome::Saved {
            path,
            output_bytes,
            source_bytes,
        } = convert_one(&p, "png", &o, &Engines::default()).unwrap()
        else {
            panic!()
        };
        assert!(output_bytes > 0 && source_bytes > 0);
        assert!(image::open(path).is_ok());
        assert!(
            matches!(convert_one(&p,"png",&o,&Engines::default()),Ok(Outcome::Skipped{path}) if path.ends_with("example.png"))
        );
    }
    #[test]
    fn all_42_image_pairs_and_sequential_duplicate_policy_match_disk() {
        use image::GenericImageView;
        let d = tempfile::tempdir().unwrap();
        let source = d.path().join("ہیلو sample.png");
        image::RgbaImage::from_pixel(32, 16, image::Rgba([212, 66, 43, 0]))
            .save(&source)
            .unwrap();
        let e = Engines::default();
        let mut o = Options {
            output_dir: d.path().join("generated"),
            save_duplicates: false,
            quality: "balanced".into(),
            matte: [255; 3],
        };
        let mut seeds = vec![("png", source.clone())];
        for &id in IMAGES.iter().filter(|id| **id != "png") {
            let Outcome::Saved { path, .. } = convert_one(&source, id, &o, &e).unwrap() else {
                panic!()
            };
            seeds.push((id, path));
        }
        for (from, file) in seeds {
            o.output_dir = d.path().join(format!("out-{from}"));
            for &to in IMAGES.iter().filter(|id| **id != from) {
                let mut stages = Vec::new();
                let Outcome::Saved { path, .. } =
                    convert_reporting(&file, to, &o, &e, |stage, _| stages.push(stage)).unwrap()
                else {
                    panic!()
                };
                assert_eq!(stages, ["Preparing", "Converting", "Verifying"]);
                assert_eq!(image::open(path).unwrap().dimensions(), (32, 16));
            }
        }
        let dup = d.path().join("hi.png");
        fs::copy(&source, &dup).unwrap();
        o.output_dir = d.path().join("nested/deep/recreate");
        o.save_duplicates = true;
        let output = |v| match v {
            Outcome::Saved { path, .. } | Outcome::Skipped { path } => {
                path.file_name().unwrap().to_string_lossy().into_owned()
            }
        };
        assert_eq!(output(convert_one(&dup, "jpg", &o, &e).unwrap()), "hi.jpg");
        assert_eq!(
            output(convert_one(&dup, "jpg", &o, &e).unwrap()),
            "hi-1.jpg"
        );
        assert_eq!(
            output(convert_one(&dup, "jpg", &o, &e).unwrap()),
            "hi-2.jpg"
        );
        o.save_duplicates = false;
        assert!(matches!(
            convert_one(&dup, "jpg", &o, &e).unwrap(),
            Outcome::Skipped { .. }
        ));
        assert_eq!(
            output(convert_one(&dup, "webp", &o, &e).unwrap()),
            "hi.webp"
        );
        let long = d.path().join(format!("{}.png", "A".repeat(220)));
        fs::copy(&source, &long).unwrap();
        assert!(matches!(
            convert_one(&long, "jpg", &o, &e).unwrap(),
            Outcome::Saved { .. }
        ));
        let empty = d.path().join("blank.png");
        fs::write(&empty, b"").unwrap();
        assert!(convert_one(&empty, "jpg", &o, &e).is_err());
    }
}
