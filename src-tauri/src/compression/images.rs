//! Decode source pixels once per operation. Search in memory; verify only the selected copy.
//! No animation, embedded preview or TIFF page is flattened.
use image::{
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngDecoder, PngEncoder},
        webp::{WebPDecoder, WebPEncoder},
    },
    DynamicImage, GenericImageView, ImageDecoder, ImageEncoder, ImageFormat, ImageReader, Limits,
};
use std::{
    fs::File,
    io::{BufReader, Cursor, Read, Seek, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
fn e(v: impl std::fmt::Display) -> String {
    v.to_string()
}
fn check(c: &AtomicBool) -> Result<(), String> {
    if c.load(Ordering::Relaxed) {
        Err("Compression cancelled.".into())
    } else {
        Ok(())
    }
}
fn open(path: &Path) -> Result<BufReader<File>, String> {
    Ok(BufReader::new(File::open(path).map_err(e)?))
}
fn reader(p: &Path) -> Result<ImageReader<BufReader<File>>, String> {
    let mut r = ImageReader::new(open(p)?)
        .with_guessed_format()
        .map_err(e)?;
    let mut lim = Limits::default();
    lim.max_image_width = Some(32768);
    lim.max_image_height = Some(32768);
    lim.max_alloc = Some(192 << 20);
    r.limits(lim);
    Ok(r)
}
// Follow marker lengths instead of searching a fixed prefix: multipicture metadata may
// follow many APP records. Treat appended photo/video payloads as additional content.
fn jpeg_has_secondary(p: &Path) -> Result<bool, String> {
    let f = open(p)?;
    if f.get_ref().metadata().map_err(e)?.len() > 96 << 20 {
        return Err("JPEG exceeds the safe 96 MiB inspection limit.".into());
    }
    let mut b = Vec::new();
    f.take((96 << 20) + 1).read_to_end(&mut b).map_err(e)?;
    if b.len() > 96 << 20 || !b.starts_with(&[255, 216]) {
        return Err("Incomplete JPEG.".into());
    }
    let mut i = 2;
    let mut scan = false;
    while i < b.len() {
        if scan {
            let jump = b[i..]
                .iter()
                .position(|x| *x == 255)
                .ok_or("Incomplete JPEG scan.")?;
            i += jump
        }
        if b.get(i) != Some(&255) {
            return Err("Invalid JPEG marker.".into());
        }
        while b.get(i) == Some(&255) {
            i += 1
        }
        let code = *b.get(i).ok_or("Incomplete JPEG marker.")?;
        i += 1;
        match code {
            0xd9 => return Ok(b[i..].iter().any(|x| *x != 0)),
            0xd8 => return Ok(true),
            0 if scan => continue,
            0xd0..=0xd7 if scan => continue,
            1 => continue,
            _ => {}
        }
        let lens = b.get(i..i + 2).ok_or("Incomplete JPEG header.")?;
        let n = usize::from(u16::from_be_bytes([lens[0], lens[1]]));
        if n < 2 {
            return Err("Invalid JPEG header.".into());
        }
        let seg = b.get(i + 2..i + n).ok_or("Incomplete JPEG segment.")?;
        if matches!(code, 0xe0..=0xef)
            && (seg.starts_with(b"MPF\0")
                || seg.windows(3).any(|x| x == [255, 216, 255])
                || [
                    b"MotionPhoto".as_slice(),
                    b"MicroVideo",
                    b"GainMap",
                    b"hdrgm:",
                ]
                .iter()
                .any(|name| seg.windows(name.len()).any(|w| w == *name)))
        {
            return Ok(true);
        }
        scan = code == 0xda;
        i += n;
    }
    Err("JPEG is missing its end marker.".into())
}
fn format(p: &Path) -> Result<ImageFormat, String> {
    let f = reader(p)?
        .format()
        .ok_or("The file is not a recognized image.")?;
    if Some(f) != ImageFormat::from_path(p).ok() {
        return Err("The filename does not match the image format.".into());
    }
    let multiple = match f {
        ImageFormat::Png => PngDecoder::new(open(p)?).map_err(e)?.is_apng().map_err(e)?,
        ImageFormat::WebP => WebPDecoder::new(open(p)?).map_err(e)?.has_animation(),
        ImageFormat::Tiff => {
            let mut t = tiff::decoder::Decoder::new(open(p)?).map_err(e)?;
            t.more_images() || t.find_tag(tiff::tags::Tag::SubIfd).map_err(e)?.is_some()
        }
        ImageFormat::Jpeg => jpeg_has_secondary(p)?,
        ImageFormat::Bmp => false,
        _ => return Err("This image format isn't supported for safe compression.".into()),
    };
    if multiple {
        return Err("This image contains additional frames or pages. It was left untouched to keep them all.".into());
    }
    Ok(f)
}
fn limit(w: u32, h: u32) -> Result<(), String> {
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 32_000_000 {
        Err("This image exceeds the safe 32-megapixel decode limit.".into())
    } else {
        Ok(())
    }
}
// A single policy drives both the measured slider floor and the bounded encoder search.
// Level 100 keeps full detail; at low levels JPEG reduces quality before sacrificing pixels.
fn plan(f: ImageFormat, w: u32, h: u32, level: u32) -> (u32, u32, u8) {
    let (pct, q) = if f == ImageFormat::Jpeg {
        if level >= 45 {
            (100, 72 + (level - 45) * 22 / 55)
        } else {
            (55 + level, 55 + level * 17 / 45)
        }
    } else {
        (55 + level * 45 / 100, 100)
    };
    let side = w.min(h);
    let pct = pct.max((512_u32.min(side) * 100).div_ceil(side));
    ((w * pct / 100).max(1), (h * pct / 100).max(1), q as u8)
}
fn write_tiff<W: Write + Seek>(im: &DynamicImage, w: &mut W) -> Result<(), String> {
    use tiff::encoder::{colortype, Compression, DeflateLevel, TiffEncoder};
    let (mut t, (a, b)) = (
        TiffEncoder::new(w)
            .map_err(e)?
            .with_compression(Compression::Deflate(DeflateLevel::Fast)),
        im.dimensions(),
    );
    match im {
        DynamicImage::ImageLuma8(v) => t.write_image::<colortype::Gray8>(a, b, v),
        DynamicImage::ImageLuma16(v) => t.write_image::<colortype::Gray16>(a, b, v),
        DynamicImage::ImageRgb8(v) => t.write_image::<colortype::RGB8>(a, b, v),
        DynamicImage::ImageRgba8(v) => t.write_image::<colortype::RGBA8>(a, b, v),
        DynamicImage::ImageRgb16(v) => t.write_image::<colortype::RGB16>(a, b, v),
        DynamicImage::ImageRgba16(v) => t.write_image::<colortype::RGBA16>(a, b, v),
        DynamicImage::ImageRgb32F(v) => t.write_image::<colortype::RGB32Float>(a, b, v),
        DynamicImage::ImageRgba32F(v) => t.write_image::<colortype::RGBA32Float>(a, b, v),
        DynamicImage::ImageLumaA16(_) => t.write_image::<colortype::RGBA16>(a, b, &im.to_rgba16()),
        _ => t.write_image::<colortype::RGBA8>(a, b, &im.to_rgba8()),
    }
    .map_err(e)
}
// Feed the typed contiguous raster directly. Generic DynamicImage pixel access promotes
// grayscale to RGBA and is needlessly expensive in the JPEG block loop.
pub(super) fn write_jpeg<W: Write>(
    im: &DynamicImage,
    sink: W,
    q: u8,
    icc: Option<&[u8]>,
) -> Result<(), String> {
    let mut buffer = std::io::BufWriter::with_capacity(64 << 10, sink);
    let mut enc = JpegEncoder::new_with_quality(&mut buffer, q);
    if let Some(profile) = icc {
        enc.set_icc_profile(profile.to_vec()).map_err(e)?;
    }
    enc.encode(im.as_bytes(), im.width(), im.height(), im.color().into())
        .map_err(e)?;
    buffer.flush().map_err(e)
}
fn candidate<W: Write + Seek>(
    im: &DynamicImage,
    mut w: W,
    f: ImageFormat,
    q: u8,
    icc: Option<&[u8]>,
) -> Result<(), String> {
    macro_rules! profile {
        ($encoder:expr) => {
            if let Some(profile) = icc {
                $encoder.set_icc_profile(profile.to_vec()).map_err(e)?
            }
        };
    }
    match f {
        ImageFormat::Png => {
            let mut enc =
                PngEncoder::new_with_quality(&mut w, CompressionType::Fast, FilterType::Sub);
            profile!(enc);
            im.write_with_encoder(enc).map_err(e)?;
        }
        ImageFormat::Jpeg => write_jpeg(im, &mut w, q, icc)?,
        ImageFormat::WebP => {
            let mut enc = WebPEncoder::new_lossless(&mut w);
            profile!(enc);
            im.write_with_encoder(enc).map_err(e)?;
        }
        ImageFormat::Tiff => write_tiff(im, &mut w)?,
        ImageFormat::Bmp => im.write_to(&mut w, f).map_err(e)?,
        _ => unreachable!(),
    };
    w.flush().map_err(e)
}
type Source = (ImageFormat, DynamicImage, Option<Vec<u8>>);
fn decode(input: &Path, c: &AtomicBool) -> Result<Source, String> {
    check(c)?;
    let f = format(input)?;
    let mut d = reader(input)?.into_decoder().map_err(e)?;
    let (w, h) = d.dimensions();
    limit(w, h)?;
    if d.total_bytes() > 160 << 20 {
        return Err("Image requires too much memory to compress safely.".into());
    }
    if d.exif_metadata()
        .map_err(e)?
        .is_some_and(|info| info.windows(3).any(|w| w == [255, 216, 255]))
    {
        return Err("The image contains an embedded preview. The original was kept intact.".into());
    }
    let orient = d.orientation().map_err(e)?;
    let icc = d.icc_profile().map_err(e)?;
    if icc.is_some() && matches!(f, ImageFormat::Tiff | ImageFormat::Bmp) {
        return Err("This color-profiled image was left unchanged to preserve its colors.".into());
    }
    let mut original = DynamicImage::from_decoder(d).map_err(e)?;
    original.apply_orientation(orient);
    check(c)?;
    Ok((f, original, icc))
}
fn scaled(original: &DynamicImage, w: u32, h: u32) -> Option<DynamicImage> {
    (original.dimensions() != (w, h)).then(|| original.thumbnail_exact(w, h))
}
pub(super) struct CancelableWriter<'a, W> {
    inner: W,
    cancel: &'a AtomicBool,
}
impl<'a, W> CancelableWriter<'a, W> {
    pub(super) fn new(inner: W, cancel: &'a AtomicBool) -> Self {
        Self { inner, cancel }
    }
}
impl<W: Write> Write for CancelableWriter<'_, W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(std::io::Error::other("Compression cancelled."));
        }
        self.inner.write(b)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}
impl<W: Seek> Seek for CancelableWriter<'_, W> {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}
fn encode_level(
    source: &Source,
    level: u32,
    c: &AtomicBool,
) -> Result<(Vec<u8>, (u32, u32)), String> {
    check(c)?;
    let (f, original, icc) = source;
    let (w, h, q) = plan(*f, original.width(), original.height(), level);
    let im = scaled(original, w, h);
    check(c)?;
    let mut bytes = Cursor::new(Vec::new());
    candidate(
        im.as_ref().unwrap_or(original),
        CancelableWriter {
            inner: &mut bytes,
            cancel: c,
        },
        *f,
        q,
        icc.as_deref(),
    )?;
    check(c)?;
    Ok((bytes.into_inner(), (w, h)))
}
pub(super) fn estimate(p: &Path, n: u64, c: &AtomicBool) -> Result<(u64, u64, u64), String> {
    let source = decode(p, c)?;
    // Measure the actual lowest permitted candidate, not a guessed percentage of file size.
    let (floor, _) = encode_level(&source, 0, c)?;
    let safe = n.min(floor.len() as u64).max(1);
    Ok((n, safe, safe + (n - safe) / 2))
}
pub(super) fn encode(
    input: &Path,
    out: &Path,
    target: u64,
    lossless: bool,
    c: &AtomicBool,
    report: &mut dyn FnMut(&str, Option<u8>),
) -> Result<(), String> {
    report("Scanning file…", None);
    let source = decode(input, c)?;
    let (f, original, _) = &source;
    if *f == ImageFormat::Jpeg && lossless {
        return Err(super::UNCHANGED.into());
    }
    let n = input.metadata().map_err(e)?.len();
    let mut best: Option<(Vec<u8>, (u32, u32), u32)> = None;
    let mut fits: Option<(u32, u64)> = None;
    let mut misses: Option<(u32, u64)> = None;
    let mut level = if !lossless && *f == ImageFormat::Jpeg && target < n && n > 0 {
        // Start near the wanted byte ratio instead of blindly encoding at maximum quality.
        // Clamping to high initial quality avoids downscaling before a full-size trial.
        60 + (u128::from(target) * 40 / u128::from(n)) as u32
    } else {
        100
    };
    let mut tried_floor = false;
    let mut tried = Vec::new();
    let max_passes = if lossless { 1 } else { 5 };
    for pass in 1..=max_passes {
        let dims = plan(*f, original.width(), original.height(), level);
        if tried.contains(&dims) {
            // Different levels can select identical pixels for a small lossless-format source.
            if fits.is_some()
                || tried_floor
                || *f != ImageFormat::Jpeg && original.width().min(original.height()) <= 512
            {
                break;
            }
            level = 0;
        }
        let dims = plan(*f, original.width(), original.height(), level);
        if tried.contains(&dims) {
            break;
        }
        tried.push(dims);
        tried_floor |= level == 0;
        report(&format!("Encoding pass {pass}/{max_passes}…"), None);
        let (bytes, dims) = encode_level(&source, level, c)?;
        let size = bytes.len() as u64;
        let keep = size < n
            && best.as_ref().is_none_or(|(old, _, old_level)| {
                let old_size = old.len() as u64;
                if old_size <= target {
                    size <= target && level > *old_level
                } else {
                    size < old_size
                }
            });
        if keep {
            best = Some((bytes, dims, level));
        }
        if size <= target {
            fits = Some((level, size));
            // The chosen size is a cap, not a requirement to waste extra bytes. Refine
            // until near the cap, or stop after three real trials with an under-budget copy.
            if level == 100 || size >= target.saturating_mul(93) / 100 || pass >= 3 {
                break;
            }
        } else {
            misses = Some((level, size));
        }
        if lossless || (tried_floor && fits.is_none()) {
            break;
        }
        if let Some((low, lo_size)) = fits {
            if let Some((hi, hi_size)) = misses {
                if hi <= low + 1 {
                    break;
                }
                // Byte measurements on both sides: interpolate instead of blindly bisecting.
                let frac = ((target as f64 * 0.985 - lo_size as f64)
                    / (hi_size.saturating_sub(lo_size).max(1) as f64))
                    .clamp(0.06, 0.94);
                level = (low + ((hi - low) as f64 * frac).round() as u32).clamp(low + 1, hi - 1);
            } else {
                let ratio = target as f64 / lo_size.max(1) as f64;
                level = ((low as f64 + (ratio - 1.) * 48.)
                    .round()
                    .max((low + 1) as f64) as u32)
                    .min(100);
            }
        } else if pass >= 3 || level == 0 {
            level = 0;
        } else {
            // Area is quadratic in side length. Aim just inside the byte budget to absorb entropy variation.
            let ratio = ((target as f64 * 0.96 / size.max(1) as f64).sqrt()).min(0.98);
            let projected = if *f == ImageFormat::Jpeg {
                (level as f64 - (1. - ratio * ratio) * 44.).round()
            } else {
                let current = 55. + level as f64 * 0.45;
                ((current * ratio - 55.) / 0.45).round()
            };
            level = (projected.max(0.) as u32).min(level.saturating_sub(1));
        }
    }
    check(c)?;
    let Some((bytes, dims, _)) = best else {
        return Err(super::UNCHANGED.into());
    };
    report("Checking integrity…", None);
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), *f);
    let mut limits = Limits::default();
    limits.max_alloc = Some(192 << 20);
    reader.limits(limits);
    let restored = reader.decode().map_err(e)?;
    if restored.dimensions() != dims {
        return Err("Image dimensions did not pass verification.".into());
    }
    if *f != ImageFormat::Jpeg {
        let expected = scaled(original, dims.0, dims.1);
        let expected = expected.as_ref().unwrap_or(original);
        // Chunk comparison provides cancellation without extra giant RGBA buffers.
        let same = if expected.color() == restored.color() {
            if expected.as_bytes().len() != restored.as_bytes().len() {
                false
            } else {
                let mut same = true;
                for (a, b) in expected
                    .as_bytes()
                    .chunks(1 << 20)
                    .zip(restored.as_bytes().chunks(1 << 20))
                {
                    check(c)?;
                    if a != b {
                        same = false;
                        break;
                    }
                }
                same
            }
        } else {
            expected.pixels().eq(restored.pixels())
        };
        if !same {
            return Err("The image or its transparency did not survive encoding.".into());
        }
    }
    check(c)?;
    let mut sink = CancelableWriter {
        inner: File::create(out).map_err(e)?,
        cancel: c,
    };
    for chunk in bytes.chunks(256 << 10) {
        sink.write_all(chunk).map_err(e)?;
    }
    sink.flush().map_err(e)?;
    check(c)
}
#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb, RgbImage, Rgba};
    #[test]
    fn lossless_png_alpha_and_tiny_optimized_input() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.png");
        let out = dir.path().join("out.png");
        let im = DynamicImage::ImageRgba8(ImageBuffer::from_fn(180, 120, |x, y| {
            Rgba([(x / 6) as u8, 9, 120, if y > 90 { 0 } else { 180 }])
        }));
        im.write_with_encoder(PngEncoder::new_with_quality(
            File::create(&src).unwrap(),
            CompressionType::Uncompressed,
            FilterType::NoFilter,
        ))
        .unwrap();
        let c = AtomicBool::new(false);
        let n = src.metadata().unwrap().len();
        let (f, m, r) = estimate(&src, n, &c).unwrap();
        assert!(m <= r && r <= f && f <= n);
        encode(&src, &out, 1, true, &c, &mut |_, _| {}).unwrap();
        let res = image::open(&out).unwrap();
        assert_eq!(res.to_rgba8(), im.to_rgba8());
        assert!(out.metadata().unwrap().len() < n);
        let tiny = dir.path().join("tiny.png");
        let one = DynamicImage::ImageRgba8(ImageBuffer::from_pixel(1, 1, Rgba([0, 10, 40, 0])));
        candidate(
            &one,
            File::create(&tiny).unwrap(),
            ImageFormat::Png,
            95,
            None,
        )
        .unwrap();
        assert_eq!(
            encode(&tiny, &out, 1, false, &c, &mut |_, _| {}).unwrap_err(),
            super::super::UNCHANGED
        );
    }
    #[test]
    fn jpeg_exif_orientation_applied_and_output_decodes() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.jpg");
        let out = dir.path().join("out.jpg");
        let im = RgbImage::from_fn(240, 120, |x, y| {
            let k = (x * 3 + y * 7) % 43;
            if x < 120 {
                Rgb([220 + k as u8 / 2, 10, 10])
            } else {
                Rgb([9, 14, 220 + k as u8 / 2])
            }
        });
        let mut b = Vec::new();
        JpegEncoder::new_with_quality(&mut b, 100)
            .encode_image(&im)
            .unwrap();
        let exif=b"Exif\0\0II\x2a\x00\x08\x00\x00\x00\x01\x00\x12\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00\x00\x00\x00\x00";
        let mut oriented = vec![255, 216, 255, 225];
        oriented.extend(((exif.len() + 2) as u16).to_be_bytes());
        oriented.extend(exif);
        oriented.extend(&b[2..]);
        std::fs::write(&src, oriented).unwrap();
        encode(
            &src,
            &out,
            1,
            false,
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .unwrap();
        let got = image::open(&out).unwrap().to_rgb8();
        assert_eq!(got.dimensions(), (120, 240));
        assert!(got.get_pixel(60, 25)[0] > 190 && got.get_pixel(60, 200)[2] > 190);
    }
    #[test]
    fn real_bmp_tiff_and_webp_keep_the_same_format_without_bloat() {
        let tmp = tempfile::tempdir().unwrap();
        let rgb = DynamicImage::ImageRgb8(RgbImage::from_fn(724, 724, |x, y| {
            Rgb([(x % 251) as u8, (y % 241) as u8, ((x * y) % 251) as u8])
        }));
        for (ext, fmt) in [
            ("bmp", ImageFormat::Bmp),
            ("webp", ImageFormat::WebP),
            ("tiff", ImageFormat::Tiff),
        ] {
            let input = tmp.path().join(format!("input.{ext}"));
            let out = tmp.path().join(format!("out.{ext}"));
            rgb.save_with_format(&input, fmt).unwrap();
            encode(
                &input,
                &out,
                1,
                false,
                &AtomicBool::new(false),
                &mut |_, _| {},
            )
            .unwrap();
            let r = reader(&out).unwrap();
            assert_eq!(r.format(), Some(fmt));
            let got = r.decode().unwrap();
            assert!(got.width() >= 512 && got.height() >= 512);
            assert!(out.metadata().unwrap().len() < input.metadata().unwrap().len());
        }
    }
    #[test]
    fn jpeg_appended_video_and_mpf_after_large_metadata_are_not_flattened() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("portrait.jpg");
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode_image(&RgbImage::from_pixel(2, 2, Rgb([9, 10, 11])))
            .unwrap();
        let mut compound = jpeg.clone();
        compound.extend(b"video data");
        std::fs::write(&p, &compound).unwrap();
        assert!(jpeg_has_secondary(&p).unwrap());
        let mut late = jpeg[..2].to_vec();
        for _ in 0..9 {
            late.extend([255, 239, 255, 255]);
            late.resize(late.len() + 65533, 42)
        }
        late.extend([255, 226, 0, 6]);
        late.extend(b"MPF\0");
        late.extend(&jpeg[2..]);
        std::fs::write(&p, late).unwrap();
        assert!(jpeg_has_secondary(&p).unwrap());
    }
    #[test]
    fn bounded_image_search_reaches_measured_floor_and_verifies_once() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("noisy.png");
        let out = dir.path().join("result.png");
        let mut state = 0x65b3_894du32;
        let im = RgbImage::from_fn(880, 720, |x, y| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            Rgb([state as u8, x as u8, y as u8])
        });
        im.save(&p).unwrap();
        let n = p.metadata().unwrap().len();
        let c = AtomicBool::new(false);
        let (_, floor, _) = estimate(&p, n, &c).unwrap();
        assert!(floor < n);
        let mut events = Vec::new();
        encode(&p, &out, floor, false, &c, &mut |s, _| {
            events.push(s.to_string())
        })
        .unwrap();
        assert!(out.metadata().unwrap().len() <= floor);
        assert!((1..=5).contains(
            &events
                .iter()
                .filter(|s| s.starts_with("Encoding pass"))
                .count()
        ));
        assert_eq!(
            events
                .iter()
                .filter(|s| s.starts_with("Checking integrity"))
                .count(),
            1
        );
    }
    #[test]
    fn interrupted_codec_writes_never_create_the_output() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("local.jpg");
        let out = dir.path().join("out.jpg");
        RgbImage::from_pixel(800, 600, Rgb([100, 23, 200]))
            .save(&p)
            .unwrap();
        let c = AtomicBool::new(false);
        let result = encode(&p, &out, 1, false, &c, &mut |stage, _| {
            if stage.starts_with("Encoding pass") {
                c.store(true, Ordering::Release)
            }
        });
        assert!(result.unwrap_err().contains("cancelled"));
        assert!(!out.exists());
    }
    #[test]
    fn multipage_tiff_is_not_flattened_and_invalid_image_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("two.tiff");
        {
            let mut t = tiff::encoder::TiffEncoder::new(File::create(&p).unwrap()).unwrap();
            for px in [[12u8], [78]] {
                t.write_image::<tiff::encoder::colortype::Gray8>(1, 1, &px)
                    .unwrap()
            }
        }
        let c = AtomicBool::new(false);
        let o = dir.path().join("out.tiff");
        assert!(encode(&p, &o, 1, false, &c, &mut |_, _| {})
            .unwrap_err()
            .contains("additional frames"));
        assert!(!o.exists());
        std::fs::write(&p, b"broken").unwrap();
        assert!(estimate(&p, 6, &c).is_err());
    }
}
