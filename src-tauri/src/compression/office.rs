//! Rewrite only raster parts of an unsigned, bounded OOXML package.
use super::{pending, AtomicBool, Path, UNCHANGED};
use image::{ImageEncoder, ImageFormat, ImageReader};
use std::{
    collections::HashSet,
    fs::File,
    io::{Cursor, Read, Write},
};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};
type Result<T> = std::result::Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    format!("Office package: {e}")
}
fn open(path: &Path) -> Result<ZipArchive<File>> {
    let a = ZipArchive::new(File::open(path).map_err(err)?).map_err(err)?;
    if a.len() > 16000 || a.decompressed_size().is_none_or(|n| n > 1024 * 1024 * 1024) {
        return Err(err("archive exceeds safe limits"));
    }
    if a.file_names()
        .any(|n| n.to_lowercase().starts_with("_xmlsignatures/"))
    {
        return Err(err("signed files cannot be modified"));
    }
    if a.index_for_name("[Content_Types].xml").is_none() {
        return Err(err("missing content types"));
    }
    Ok(a)
}
fn prefix(p: &Path) -> &'static str {
    match p
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "docx" => "word/media/",
        "pptx" => "ppt/media/",
        _ => "xl/media/",
    }
}
fn raster(name: &str, dir: &str) -> Option<ImageFormat> {
    let part = name.strip_prefix(dir)?;
    if part.contains('/') || part.contains('\\') {
        return None;
    }
    match part.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "jpeg" | "jpg" => Some(ImageFormat::Jpeg),
        "png" => Some(ImageFormat::Png),
        "bmp" => Some(ImageFormat::Bmp),
        "webp" => Some(ImageFormat::WebP),
        _ => None,
    }
}
fn optimize(bytes: &[u8], fmt: ImageFormat, quality: Option<u8>) -> Option<Vec<u8>> {
    if image::guess_format(bytes).ok() != Some(fmt) {
        return None;
    }
    // Keep metadata-bearing, animated and high precision images intact.
    match fmt {
        ImageFormat::Png => {
            let mut rest = bytes.get(8..)?;
            while rest.len() >= 12 {
                let n = u32::from_be_bytes(rest[..4].try_into().ok()?) as usize;
                if !matches!(&rest[4..8], b"IHDR" | b"IDAT" | b"IEND") {
                    return None;
                }
                rest = rest.get(n + 12..)?;
            }
        }
        ImageFormat::Jpeg
            if quality.is_some()
                && !bytes
                    .windows(2)
                    .any(|w| matches!(w, [255, 225..=239] | [255, 254])) => {}
        _ => return None,
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), fmt);
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(128 << 20);
    lim.max_image_width = Some(12000);
    lim.max_image_height = Some(12000);
    reader.limits(lim);
    let img = reader.decode().ok()?;
    if img.color().bits_per_pixel() > 32 {
        return None;
    }
    let mut out = vec![];
    if fmt == ImageFormat::Png {
        use image::codecs::png::*;
        PngEncoder::new_with_quality(&mut out, CompressionType::Best, FilterType::Adaptive)
            .write_image(
                img.as_bytes(),
                img.width(),
                img.height(),
                img.color().into(),
            )
            .ok()?;
    } else {
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality?)
            .encode_image(&img)
            .ok()?
    }
    if out.len() >= bytes.len() {
        return None;
    }
    let decoded = image::load_from_memory_with_format(&out, fmt).ok()?;
    (img.width() == decoded.width()
        && img.height() == decoded.height()
        && (fmt != ImageFormat::Png || img == decoded))
        .then_some(out)
}
fn deflated(bytes: &[u8]) -> Result<u64> {
    let mut z = flate2::write::DeflateEncoder::new(std::io::sink(), flate2::Compression::best());
    z.write_all(bytes).map_err(err)?;
    z.try_finish().map_err(err)?;
    Ok(z.total_out())
}
fn process(
    p: &Path,
    out: Option<&Path>,
    quality: Option<u8>,
    c: &AtomicBool,
    mut stage: impl FnMut(&str, Option<u8>),
) -> Result<(u64, u64)> {
    let mut a = open(p)?;
    let mut w = out
        .map(File::create)
        .transpose()
        .map_err(err)?
        .map(ZipWriter::new);
    let dir = prefix(p);
    let mut saved = 0;
    let mut lossless = 0;
    let mut changed = HashSet::new();
    let count = a.len();
    for i in 0..count {
        pending(c)?;
        let mut entry = a.by_index(i).map_err(err)?;
        if entry.name_raw() != entry.name().as_bytes() || entry.enclosed_name().is_none() {
            return Err(err("unsafe entry name"));
        }
        let name = entry.name().to_string();
        if let Some(fmt) = raster(&name, dir).filter(|_| (1..=32 << 20).contains(&entry.size())) {
            let mut bytes = Vec::new();
            let size = entry.size();
            (&mut entry)
                .take(size + 1)
                .read_to_end(&mut bytes)
                .map_err(err)?;
            if bytes.len() as u64 != size {
                return Err(err("invalid entry size"));
            }
            let candidate = optimize(&bytes, fmt, quality);
            let payload = candidate.as_deref().unwrap_or(&bytes);
            let cost = deflated(payload)?;
            let saving = entry.compressed_size().saturating_sub(cost);
            if saving > 0 {
                saved += saving;
                if fmt != ImageFormat::Jpeg || candidate.is_none() {
                    lossless += saving
                }
                if let Some(writer) = &mut w {
                    let opts = SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated)
                        .compression_level(Some(9));
                    writer.start_file(&name, opts).map_err(err)?;
                    writer.write_all(payload).map_err(err)?;
                    if candidate.is_some() {
                        changed.insert(i);
                    }
                }
            } else if let Some(writer) = &mut w {
                writer.raw_copy_file(entry).map_err(err)?
            }
        } else if let Some(writer) = &mut w {
            writer.raw_copy_file(entry).map_err(err)?
        }
        stage(
            "Optimizing Office images",
            Some(((i + 1) * 100 / count) as u8),
        );
    }
    if let (Some(writer), Some(path)) = (w, out) {
        writer.finish().map_err(err)?.sync_all().map_err(err)?;
        stage("Verifying Office package", None);
        verify(p, path, &changed, c)?;
        if path.metadata().map_err(err)?.len() >= p.metadata().map_err(err)?.len() {
            return Err(UNCHANGED.into());
        }
    }
    Ok((lossless, saved))
}
fn verify(original: &Path, result: &Path, changed: &HashSet<usize>, c: &AtomicBool) -> Result<()> {
    let mut a = open(original)?;
    let mut b = open(result)?;
    if a.len() != b.len() {
        return Err(err("entry count changed"));
    }
    for i in 0..a.len() {
        pending(c)?;
        let x = a.by_index(i).map_err(err)?;
        let mut y = b.by_index(i).map_err(err)?;
        let media = raster(x.name(), prefix(original)).is_some();
        if x.name_raw() != y.name_raw()
            || media && y.size() == 0
            || (!media || !changed.contains(&i)) && (x.size() != y.size() || x.crc32() != y.crc32())
        {
            return Err(err("part failed verification"));
        }
        let size = y.size();
        if std::io::copy(&mut (&mut y).take(size + 1), &mut std::io::sink()).map_err(err)? != size {
            return Err(err("truncated part"));
        }
    }
    Ok(())
}
pub(super) fn estimate(p: &Path, n: u64, c: &AtomicBool) -> Result<(u64, u64, u64)> {
    let (lossless, safe) = process(p, None, Some(80), c, |_, _| {})?;
    if safe < 512 {
        return Ok((n, n, n));
    }
    Ok((
        n.saturating_sub(lossless),
        n.saturating_sub(safe),
        n.saturating_sub(safe * 3 / 4),
    ))
}
pub(super) fn encode(
    p: &Path,
    out: &Path,
    target: u64,
    lossless: bool,
    c: &AtomicBool,
    stage: impl FnMut(&str, Option<u8>),
) -> Result<()> {
    let n = p.metadata().map_err(err)?.len();
    let quality = (!lossless).then_some(if target < n / 2 { 80 } else { 89 });
    process(p, Some(out), quality, c, stage).map(|_| ())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(p: &Path, xml: &str, include: bool) {
        let mut w = ZipWriter::new(File::create(p).unwrap());
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for name in [
            "[Content_Types].xml",
            "_rels/.rels",
            match prefix(p) {
                "word/media/" => "word/document.xml",
                "ppt/media/" => "ppt/presentation.xml",
                _ => "xl/workbook.xml",
            },
            "ppt/slides/slide1.xml",
        ] {
            w.start_file(name, opts).unwrap();
            w.write_all(xml.as_bytes()).unwrap()
        }
        if include {
            let img = image::RgbaImage::from_pixel(256, 256, image::Rgba([22, 45, 99, 77]));
            let mut b = Vec::new();
            image::codecs::png::PngEncoder::new_with_quality(
                &mut b,
                image::codecs::png::CompressionType::Uncompressed,
                image::codecs::png::FilterType::NoFilter,
            )
            .write_image(&img, 256, 256, image::ExtendedColorType::Rgba8)
            .unwrap();
            w.start_file(format!("{}a.PNG", prefix(p)), opts).unwrap();
            w.write_all(&b).unwrap()
        }
        w.finish().unwrap();
    }
    #[test]
    fn packages() {
        let dir = tempfile::tempdir().unwrap();
        let c = AtomicBool::new(false);
        for ext in ["docx", "pptx", "xlsx"] {
            let p = dir.path().join(format!("a.{ext}"));
            let out = dir.path().join(format!("b.{ext}"));
            fixture(&p, "<a/>", true);
            let n = p.metadata().unwrap().len();
            assert!(estimate(&p, n, &c).unwrap().1 < n);
            encode(&p, &out, n / 2, false, &c, |_, _| {}).unwrap();
            let mut a = open(&out).unwrap();
            assert_eq!(a.len(), 5);
            let mut bytes = vec![];
            a.by_name(&format!("{}a.PNG", prefix(&p)))
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            assert_eq!(
                image::load_from_memory(&bytes)
                    .unwrap()
                    .to_rgba8()
                    .get_pixel(0, 0)
                    .0,
                [22, 45, 99, 77]
            );
            let mut xml = String::new();
            a.by_name("_rels/.rels")
                .unwrap()
                .read_to_string(&mut xml)
                .unwrap();
            assert_eq!(xml, "<a/>");
            drop(a);
            fixture(&out, "<b/>", true);
            assert!(verify(&p, &out, &HashSet::new(), &c).is_err());
        }
    }
    #[test]
    fn compression_routes_without_engines() {
        for ext in ["docx", "pptx", "xlsx"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join(format!("sample.{ext}"));
            fixture(&path, "<document/>", true);
            let rows = crate::converter::inspect(&[path], &Default::default(), false).unwrap();
            assert!(rows
                .iter()
                .any(|t| t.id == "compress" && t.enabled && !t.placeholder));
            assert!(!rows.iter().any(|t| t.id == "pdf" && t.enabled));
        }
    }
    #[test]
    fn compact_rollback() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("small.docx");
        fixture(&p, "<x/>", false);
        let c = AtomicBool::new(false);
        let input = super::super::Input::load(&p).unwrap();
        assert!(matches!(
            super::super::run(
                super::super::Request {
                    source: &input,
                    out_dir: d.path(),
                    target: 1,
                    duplicates: false,
                    lossless: true,
                    engine: None,
                    cancel: &c
                },
                |_, _| {}
            ),
            Ok(super::super::ResultFile::Unchanged)
        ));
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 1)
    }
}
