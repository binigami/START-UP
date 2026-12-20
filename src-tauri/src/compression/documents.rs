//! In-place PDF image-stream optimisation. Never rasterize pages, rewrite content operators,
//! substitute fonts, remove attachments, or attempt to open a protected PDF.
use image::{DynamicImage, GenericImageView, GrayImage, ImageReader, RgbImage};
use lopdf::{xref::XrefEntry, Dictionary, Document, Object, ObjectId, Stream};
use std::borrow::Cow;
use std::collections::HashSet;
use std::{
    fs::{self, File},
    io::{BufWriter, Cursor, Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
const CAP: u64 = 64 << 20;
fn io(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn check(c: &AtomicBool) -> Result<(), String> {
    if c.load(Ordering::Relaxed) {
        Err("Compression cancelled.".into())
    } else {
        Ok(())
    }
}
fn protected() -> String {
    "Password-protected or signed PDFs are left unchanged. No pages were modified.".into()
}
fn named(d: &Dictionary, k: &[u8], n: &[u8]) -> bool {
    d.get(k).and_then(Object::as_name).is_ok_and(|v| v == n)
}
fn signature(o: &Object) -> bool {
    let d = match o {
        Object::Dictionary(d) => d,
        Object::Stream(s) => &s.dict,
        Object::Array(a) => return a.iter().any(signature),
        _ => return false,
    };
    d.has(b"ByteRange")
        || named(d, b"Type", b"Sig")
        || named(d, b"FT", b"Sig")
        || named(d, b"Type", b"DocTimeStamp")
        || d.iter().any(|(_, v)| signature(v))
}
fn has_name(buf: &[u8], name: &[u8]) -> bool {
    // Scan PDF names, accepting #xx-escaped spellings. Refuse conservatively even for an older encrypted revision.
    fn hex(x: u8) -> Option<u8> {
        (x as char).to_digit(16).map(|n| n as u8)
    }
    fn end(x: u8) -> bool {
        x == 0 || x.is_ascii_whitespace() || b"/()<>[]{}%".contains(&x)
    }
    let mut i = 0;
    while i < buf.len() {
        if buf[i] != b'/' {
            i += 1;
            continue;
        }
        i += 1;
        let mut j = i;
        let mut matched = true;
        let mut n = 0;
        while j < buf.len() && !end(buf[j]) && n <= name.len() {
            let mut v = buf[j];
            j += 1;
            if v == b'#' && j + 1 < buf.len() {
                if let (Some(a), Some(b)) = (hex(buf[j]), hex(buf[j + 1])) {
                    v = (a << 4) | b;
                    j += 2
                }
            }
            if name.get(n) != Some(&v) {
                matched = false;
                break;
            }
            n += 1
        }
        if matched && n == name.len() && (j == buf.len() || end(buf[j])) {
            return true;
        }
    }
    false
}
fn load(p: &Path, c: &AtomicBool) -> Result<Document, String> {
    check(c)?;
    let sz = fs::metadata(p).map_err(io)?.len();
    if sz == 0 || sz > CAP {
        return Err("PDF is empty or exceeds the safe 64 MiB working limit.".into());
    }
    let mut bytes = Vec::new();
    File::open(p)
        .map_err(io)?
        .take(CAP + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if bytes.len() as u64 != sz || !bytes.starts_with(b"%PDF-") {
        return Err("This is not a complete PDF.".into());
    }
    if has_name(&bytes, b"Encrypt") || has_name(&bytes, b"ByteRange") {
        return Err(protected());
    }
    check(c)?;
    let doc = Document::load_mem_with_options(
        &bytes,
        lopdf::LoadOptions {
            strict: true,
            max_decompressed_size: Some(16 << 20),
            ..Default::default()
        },
    )
    .map_err(|_| "The PDF could not be parsed safely. The original was kept.".to_string())?;
    if doc.trailer.has(b"Encrypt")
        || doc.encryption_state.is_some()
        || doc.objects.values().any(signature)
    {
        return Err(protected());
    }
    // Do not republish a parser-repaired file which dropped an unreadable indirect object.
    if doc.objects.len() > 180_000 || doc.max_id > 1_000_000 {
        return Err("This PDF is too complex to verify safely.".into());
    }
    for (&id, entry) in &doc.reference_table.entries {
        let gen = match entry {
            XrefEntry::Normal { generation, .. } => *generation,
            XrefEntry::Compressed { .. } => 0,
            _ => continue,
        };
        if id != 0 && !doc.objects.contains_key(&(id, gen)) {
            return Err("This PDF has an unreadable object. Its original was kept.".into());
        }
    }
    let pages = doc.get_pages();
    if pages.is_empty() {
        return Err("No readable PDF pages were found.".into());
    }
    check(c)?;
    Ok(doc)
}
fn image(s: &Stream) -> bool {
    named(&s.dict, b"Subtype", b"Image")
}
fn dimensions(s: &Stream) -> Option<(u32, u32)> {
    let dim = |key: &[u8]| {
        u32::try_from(s.dict.get(key).ok()?.as_i64().ok()?)
            .ok()
            .filter(|v| *v > 0 && *v <= 32768)
    };
    let (w, h) = (dim(b"Width")?, dim(b"Height")?);
    (u64::from(w) * u64::from(h) <= 16_000_000).then_some((w, h))
}
// Common generators wrap JPEG/Flate in ASCII85 for printable PDFs. Do not interpret
// arbitrary filter/decode chains as plain RGB pixels.
fn filters(s: &Stream) -> Option<(bool, &[u8])> {
    if !s.dict.has(b"Filter") {
        return Some((false, b""));
    }
    let f = s.filters().ok()?;
    match f.as_slice() {
        [one] if matches!(*one, b"DCTDecode" | b"FlateDecode") => Some((false, *one)),
        [b"ASCII85Decode", one] if matches!(*one, b"DCTDecode" | b"FlateDecode") => {
            Some((true, *one))
        }
        _ => None,
    }
}
fn simple(s: &Stream) -> bool {
    image(s)
        && dimensions(s).is_some()
        && s.dict
            .get(b"BitsPerComponent")
            .and_then(Object::as_i64)
            .is_ok_and(|n| n == 8)
        && [b"DeviceRGB".as_slice(), b"DeviceGray"]
            .iter()
            .any(|n| named(&s.dict, b"ColorSpace", n))
        && [
            b"SMask".as_slice(),
            b"Mask",
            b"ImageMask",
            b"Decode",
            b"DecodeParms",
            b"Alternates",
            b"F",
            b"OPI",
            b"SMaskInData",
        ]
        .iter()
        .all(|k| !s.dict.has(k))
        && filters(s).is_some()
}
fn payload(s: &Stream) -> Option<(Cow<'_, [u8]>, &[u8])> {
    let (wrapped, codec) = filters(s)?;
    let bytes = if wrapped {
        let mut d = Dictionary::new();
        d.set("Filter", "ASCII85Decode");
        Cow::Owned(
            Stream::new(d, s.content.clone())
                .decompressed_content_with_limit(32 << 20)
                .ok()?,
        )
    } else {
        Cow::Borrowed(s.content.as_slice())
    };
    Some((bytes, codec))
}
fn pixels(s: &Stream, bytes: &[u8], codec: &[u8]) -> Option<DynamicImage> {
    let (w, h) = dimensions(s)?;
    let gray = named(&s.dict, b"ColorSpace", b"DeviceGray");
    if codec == b"DCTDecode" {
        let r = ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Jpeg);
        if r.into_dimensions().ok()? != (w, h) {
            return None;
        }
        let im = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg).ok()?;
        return match (&im, gray) {
            (DynamicImage::ImageLuma8(_), true) | (DynamicImage::ImageRgb8(_), false) => Some(im),
            _ => None,
        };
    }
    let need = u64::from(w) * u64::from(h) * if gray { 1 } else { 3 };
    let pixels = if codec == b"FlateDecode" {
        let mut pix = Vec::new();
        flate2::read::ZlibDecoder::new(bytes)
            .take(need + 1)
            .read_to_end(&mut pix)
            .ok()?;
        pix
    } else {
        if bytes.len() as u64 != need {
            return None;
        }
        bytes.to_vec()
    };
    if pixels.len() as u64 != need {
        return None;
    }
    if gray {
        GrayImage::from_raw(w, h, pixels).map(DynamicImage::ImageLuma8)
    } else {
        RgbImage::from_raw(w, h, pixels).map(DynamicImage::ImageRgb8)
    }
}
#[cfg(test)]
fn photo(s: &Stream) -> Option<DynamicImage> {
    let (b, k) = payload(s)?;
    pixels(s, &b, k)
}
#[derive(Clone)]
struct Candidate {
    bytes: Vec<u8>,
    codec: &'static str,
    w: u32,
    h: u32,
    fresh_jpeg: bool,
}
impl Candidate {
    fn apply(self, s: &mut Stream) {
        s.dict.set("Filter", self.codec);
        s.dict.set("Width", i64::from(self.w));
        s.dict.set("Height", i64::from(self.h));
        s.set_content(self.bytes);
    }
}
type Choice = Option<Candidate>; // None retains the original stream verbatim.
fn size(p: &Choice, s: &Stream) -> u64 {
    p.as_ref().map_or(s.content.len(), |x| x.bytes.len()) as u64
}
fn lossless_choice(
    s: &Stream,
    bytes: &[u8],
    codec: &[u8],
    c: &AtomicBool,
) -> Result<Choice, String> {
    let (w, h) = dimensions(s).ok_or("Unsupported image size.")?;
    let (data, name) = match codec {
        b"" => {
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            for chunk in bytes.chunks(64 << 10) {
                check(c)?;
                z.write_all(chunk).map_err(io)?;
            }
            (z.finish().map_err(io)?, "FlateDecode")
        }
        b"DCTDecode" if bytes.len() < s.content.len() => (bytes.to_vec(), "DCTDecode"),
        b"FlateDecode" if bytes.len() < s.content.len() => (bytes.to_vec(), "FlateDecode"),
        _ => return Ok(None),
    };
    Ok((data.len() + 40 < s.content.len()).then_some(Candidate {
        bytes: data,
        codec: name,
        fresh_jpeg: false,
        w,
        h,
    }))
}
// Lowest permitted quality/side length is identical in estimates and encoding.
// Work only on simple colour images, never masked images or fixed page/vector content.
fn jpeg_candidate(im: &DynamicImage, level: u32, c: &AtomicBool) -> Result<Candidate, String> {
    let (w, h) = im.dimensions();
    let shorter = w.min(h);
    let pct = if level >= 45 {
        100
    } else {
        62 + 38 * level / 45
    };
    let pct = pct.max((shorter.min(800) * 100).div_ceil(shorter));
    let (w, h) = ((w * pct / 100).max(1), (h * pct / 100).max(1));
    let q = if level >= 45 {
        74 + (level - 45) * 20 / 55
    } else {
        56 + level * 18 / 45
    };
    let resized = (pct < 100).then(|| im.thumbnail_exact(w, h));
    let im = resized.as_ref().unwrap_or(im);
    check(c)?;
    let mut buffer = Vec::new();
    let mut sink = super::images::CancelableWriter::new(&mut buffer, c);
    super::images::write_jpeg(im, &mut sink, q as u8, None)?;
    check(c)?;
    Ok(Candidate {
        bytes: buffer,
        codec: "DCTDecode",
        fresh_jpeg: true,
        w,
        h,
    })
}
// Two page resources may point to different object IDs but identical encoded pixels.
// Group only when the exact bytes AND every supported decoding parameter agree. Preserve
// separate object IDs and each dictionary (intent, interpolation, names, etc.) on output.
fn eligible_groups(doc: &mut Document) -> Vec<Vec<ObjectId>> {
    use std::collections::{hash_map::Entry, HashMap};
    let masks: HashSet<_> = doc
        .objects
        .values()
        .filter_map(|v| v.as_stream().ok())
        .flat_map(|s| {
            [b"SMask".as_slice(), b"Mask"]
                .into_iter()
                .filter_map(|k| s.dict.get(k).and_then(Object::as_reference).ok())
        })
        .collect();
    let reachable = doc.traverse_objects(|_| {});
    let mut groups = Vec::<Vec<ObjectId>>::new();
    let mut seen = HashMap::new();
    for id in reachable {
        let Some(s) = doc
            .objects
            .get(&id)
            .and_then(|v| v.as_stream().ok())
            .filter(|s| simple(s) && !masks.contains(&id))
        else {
            continue;
        };
        let key = (
            dimensions(s),
            named(&s.dict, b"ColorSpace", b"DeviceGray"),
            filters(s),
            s.content.as_slice(),
        );
        match seen.entry(key) {
            Entry::Vacant(v) => {
                v.insert(groups.len());
                groups.push(vec![id]);
            }
            Entry::Occupied(o) => groups[*o.get()].push(id),
        }
    }
    groups
}
struct Count(u64);
impl Write for Count {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 += buf.len() as u64;
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
// Bound the non-image part of the actual writer layout, including expanded object-stream
// members and sparse xref entries. Counting the length of a stream slice never scans its pixels.
fn fixed_budget(doc: &Document, replaceable: u64, c: &AtomicBool) -> Result<u64, String> {
    let mut count = Count(512 + doc.binary_mark.len() as u64 + doc.version.len() as u64);
    lopdf::Writer::write_object(&mut count, &Object::Dictionary(doc.trailer.clone()))
        .map_err(io)?;
    for v in doc.objects.values().filter(|v| !storage(v)) {
        check(c)?;
        lopdf::Writer::write_object(&mut count, v).map_err(io)?;
        count.0 += 96; // indirect header+footer, sparse xref entry and possible new filter dictionary.
    }
    Ok(count.0.saturating_sub(replaceable))
}
pub(super) fn estimate(p: &Path, n: u64, c: &AtomicBool) -> Result<(u64, u64, u64), String> {
    let mut doc = load(p, c)?;
    let groups = eligible_groups(&mut doc);
    let total = groups
        .iter()
        .flatten()
        .map(|id| doc.objects[id].as_stream().unwrap().content.len() as u64)
        .sum();
    let fixed = fixed_budget(&doc, total, c)?;
    let (mut exact, mut safe) = (fixed, fixed);
    for group in groups {
        check(c)?;
        let s = doc.objects[&group[0]].as_stream().unwrap();
        let mut original = s.content.len() as u64;
        let mut minimum = original;
        if let Some((bytes, k)) = payload(s) {
            if let Some(im) = pixels(s, &bytes, k) {
                let plain = lossless_choice(s, &bytes, k, c)?;
                original = size(&plain, s);
                drop(plain);
                let floor = jpeg_candidate(&im, 0, c)?;
                minimum = original.min(floor.bytes.len() as u64);
            }
        }
        exact += original * group.len() as u64;
        safe += minimum * group.len() as u64;
    }
    let safe = safe.min(n).max(1);
    let exact = exact.min(n).max(safe);
    Ok((exact, safe, safe + (exact - safe) / 2))
}
fn storage(o: &Object) -> bool {
    o.type_name()
        .is_ok_and(|t| matches!(t, b"XRef" | b"ObjStm" | b"Linearized"))
}
fn equal(a: &Object, b: &Object) -> bool {
    match (a, b) {
        (Object::Stream(a), Object::Stream(b)) => {
            a.content == b.content && dict_equal(&a.dict, &b.dict)
        }
        (Object::Dictionary(a), Object::Dictionary(b)) => dict_equal(a, b),
        (Object::Array(a), Object::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| equal(a, b))
        }
        (Object::String(a, _), Object::String(b, _)) => a == b,
        _ => a == b,
    }
}
fn dict_equal(a: &Dictionary, b: &Dictionary) -> bool {
    a.iter().count() == b.iter().count()
        && a.iter().all(|(k, v)| b.get(k).is_ok_and(|w| equal(v, w)))
}
fn verify(intended: &Document, actual: &Document, c: &AtomicBool) -> Result<(), String> {
    if intended.get_pages() != actual.get_pages()
        || intended.trailer.get(b"Root").ok() != actual.trailer.get(b"Root").ok()
    {
        return Err("PDF page count or order changed.".into());
    }
    for (id, object) in &intended.objects {
        check(c)?;
        if storage(object) {
            continue;
        }
        if !actual.objects.get(id).is_some_and(|got| equal(object, got)) {
            return Err(
                "A PDF content object did not survive verification. The original was kept.".into(),
            );
        }
    }
    Ok(())
}
struct Plan {
    ids: Vec<ObjectId>,
    preferred: Choice,
    floor: Choice,
    saving: u64,
    deferred: Option<(DynamicImage, usize, u8)>,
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
    let mut doc = load(input, c)?;
    let n = fs::metadata(input).map_err(io)?.len();
    let groups = eligible_groups(&mut doc);
    let total: u64 = groups
        .iter()
        .flatten()
        .map(|id| doc.objects[id].as_stream().unwrap().content.len() as u64)
        .sum();
    let fixed = fixed_budget(&doc, total, c)?;
    let budget = (target.saturating_sub(fixed) as u128 * 95 / 100) as u64;
    let mut forecast = fixed;
    let mut plans = Vec::new();
    let mut retained = 0usize;
    let count = groups.len();
    for (i, ids) in groups.into_iter().enumerate() {
        let id = ids[0];
        let copies = ids.len() as u64;
        check(c)?;
        let s = doc.objects[&id].as_stream().unwrap();
        let original = s.content.len() as u64;
        let label = format!("Optimizing image {}/{}…", i + 1, count);
        report(&label, Some((i * 100 / count) as u8));
        let Some((bytes, k)) = payload(s) else {
            forecast += original * copies;
            continue;
        };
        let Some(im) = pixels(s, &bytes, k) else {
            forecast += original * copies;
            continue;
        };
        let mut preferred = lossless_choice(s, &bytes, k, c)?;
        let allot = (u128::from(budget) * u128::from(original) / u128::from(total.max(1))) as u64;
        let mut floor = None;
        let mut saving = 0;
        let mut defer = None;
        if !lossless && (size(&preferred, s) > allot || count > 1) {
            // Search only this unique decoded photo. Leave the PDF and its page streams alone.
            // Retain a smaller fallback for multi-photo documents in which another photo
            // cannot meet its proportional share. Never flatten pages to hit the budget.
            let mut level = if size(&preferred, s) <= allot {
                0
            } else if k == b"DCTDecode" {
                // Source is already JPEG: aim by its byte ratio, preserving full dimensions.
                60 + (u128::from(allot.min(bytes.len() as u64)) * 40
                    / u128::from(bytes.len().max(1) as u64)) as u32
            } else {
                100
            };
            for pass in 1..=5 {
                // In the usual few-photo PDF, keep decoded pixels briefly instead of
                // pre-encoding a fallback that may never be used. Larger jobs have a hard
                // 32 MiB retained-raster cap: make their fallback now and release the image.
                if level == 0
                    && size(&preferred, s) <= allot
                    && retained.saturating_add(im.as_bytes().len()) <= 32 << 20
                {
                    defer = Some(pass);
                    retained += im.as_bytes().len();
                    break;
                }
                report(
                    &format!("Optimizing image {}/{} · pass {pass}…", i + 1, count),
                    None,
                );
                let candidate = jpeg_candidate(&im, level, c)?;
                let len = candidate.bytes.len() as u64;
                let old = size(&preferred, s);
                if len + 32 < old {
                    if old > allot {
                        preferred = Some(candidate);
                    } else if level == 0 {
                        saving = old - len;
                        floor = Some(candidate);
                    }
                }
                if level == 0 {
                    break;
                }
                if size(&preferred, s) <= allot && count == 1 {
                    break;
                }
                if size(&preferred, s) <= allot || pass >= 4 {
                    level = 0;
                } else {
                    let ratio = allot as f64 / len.max(1) as f64;
                    if level >= 45 {
                        // Quantization alone sometimes barely changes an already quantized JPEG.
                        // Test a near-full image before jumping to the 62% readability floor.
                        level = if ratio < 0.73 || pass >= 2 || level == 45 {
                            44
                        } else {
                            ((level as f64 - (1. - ratio) * 90.).round() as u32)
                                .max(45)
                                .min(level - 1)
                        };
                    } else {
                        let current = (62. + 38. * level as f64 / 45.) / 100.;
                        let wanted = (current * (0.95 * ratio).sqrt()).min(current - 0.01);
                        level = (((wanted * 100. - 62.) * 45. / 38.).round().max(0.) as u32)
                            .min(level - 1);
                    }
                }
            }
        }
        forecast += size(&preferred, s) * copies;
        plans.push(Plan {
            ids,
            preferred,
            floor,
            saving: saving * copies,
            deferred: defer.map(|pass| (im, i + 1, pass)),
        });
    }
    // Use reserved fallbacks in decreasing order of savings only if needed. If all floors
    // are exhausted, the caller reports the measured closest safe size, not pretend success.
    plans.sort_by_key(|p| std::cmp::Reverse(p.saving));
    let mut changed = false;
    for mut p in plans {
        check(c)?;
        if let Some((im, index, pass)) = p.deferred.take() {
            if forecast > target {
                report(
                    &format!("Optimizing image {index}/{} · pass {pass}…", count),
                    None,
                );
                let candidate = jpeg_candidate(&im, 0, c)?;
                let saved = size(&p.preferred, doc.objects[&p.ids[0]].as_stream().unwrap())
                    .saturating_sub(candidate.bytes.len() as u64);
                if saved > 32 {
                    p.saving = saved * p.ids.len() as u64;
                    p.floor = Some(candidate);
                }
            }
        }
        let use_floor = forecast > target && p.saving > 0;
        if use_floor {
            forecast -= p.saving;
        }
        let chosen = if use_floor { p.floor } else { p.preferred };
        if let Some(chosen) = chosen {
            // One real decode of each *selected* lossy replacement, never every search trial.
            if chosen.fresh_jpeg {
                let im =
                    image::load_from_memory_with_format(&chosen.bytes, image::ImageFormat::Jpeg)
                        .map_err(io)?;
                if im.dimensions() != (chosen.w, chosen.h)
                    || im.color()
                        != if named(
                            &doc.objects[&p.ids[0]].as_stream().unwrap().dict,
                            b"ColorSpace",
                            b"DeviceGray",
                        ) {
                            image::ColorType::L8
                        } else {
                            image::ColorType::Rgb8
                        }
                {
                    return Err("Could not verify an embedded PDF photo.".into());
                }
            }
            // Clone only the final compressed stream for distinct IDs. Decode, search and
            // validate once even when many PDF resource dictionaries contain the same photo.
            let (last, rest) = p.ids.split_last().unwrap();
            for id in rest {
                chosen
                    .clone()
                    .apply(doc.objects.get_mut(id).unwrap().as_stream_mut().unwrap());
            }
            chosen.apply(doc.objects.get_mut(last).unwrap().as_stream_mut().unwrap());
            changed = true;
        }
    }
    check(c)?;
    if !changed {
        return Err(super::UNCHANGED.into());
    }
    doc.trailer.remove(b"Prev");
    doc.trailer.remove(b"XRefStm");
    report("Writing PDF…", None);
    let mut sink = BufWriter::new(super::images::CancelableWriter::new(
        File::create(out).map_err(io)?,
        c,
    ));
    doc.save_to(&mut sink).map_err(io)?;
    sink.flush().map_err(io)?;
    drop(sink);
    check(c)?;
    if fs::metadata(out).map_err(io)?.len() >= n {
        return Err(super::UNCHANGED.into());
    }
    report("Checking integrity…", None);
    let actual = load(out, c)?;
    verify(&doc, &actual, c)?;
    check(c)
}
#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;
    fn fixture() -> (Document, ObjectId, Vec<ObjectId>) {
        let mut d = Document::with_version("1.4");
        let tree = d.new_object_id();
        let mut state = 17_u32;
        let pixels: Vec<u8> = (0..(192 * 128 * 3))
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        let pic=d.add_object(Stream::new(dictionary!{"Type"=>"XObject","Subtype"=>"Image","Width"=>192,"Height"=>128,"ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8},pixels));
        let font =
            d.add_object(dictionary! {"Type"=>"Font","Subtype"=>"Type1","BaseFont"=>"Helvetica"});
        let mut pages = Vec::new();
        let mut contents = Vec::new();
        for label in ["one", "two"] {
            let c=d.add_object(Stream::new(Dictionary::new(),format!("q 60 0 0 42 10 20 cm /Im0 Do Q\n0 0 m 20 20 l S\nBT /F1 12 Tf 0 50 Td ({label}) Tj ET").into_bytes()));
            let p=d.add_object(dictionary!{"Type"=>"Page","Parent"=>tree,"MediaBox"=>vec![0.into(),0.into(),200.into(),200.into()],"Resources"=>dictionary!{"XObject"=>dictionary!{"Im0"=>pic},"Font"=>dictionary!{"F1"=>font}},"Contents"=>c});
            pages.push(p.into());
            contents.push(c);
        }
        d.objects.insert(
            tree,
            (dictionary! {"Type"=>"Pages","Count"=>2,"Kids"=>pages}).into(),
        );
        let cat = d.add_object(dictionary! {"Type"=>"Catalog","Pages"=>tree});
        d.trailer.set("Root", cat);
        (d, pic, contents)
    }
    #[test]
    fn unreachable_pdf_target_preserves_all_pages_text_vectors_and_photos() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("pages.pdf");
        let out = dir.path().join("new.pdf");
        let (mut d, img, contents) = fixture();
        d.save(&input).unwrap();
        let c = AtomicBool::new(false);
        let n = input.metadata().unwrap().len();
        let (exact, minimum, rec) = estimate(&input, n, &c).unwrap();
        assert!(minimum <= rec && rec <= exact);
        encode(&input, &out, 1, false, &c, &mut |_, _| {}).unwrap();
        assert!(out.metadata().unwrap().len() < n && out.metadata().unwrap().len() > 1);
        let got = load(&out, &c).unwrap();
        assert_eq!(got.get_pages(), d.get_pages());
        for id in contents {
            let a = d.get_object(id).unwrap().as_stream().unwrap();
            let b = got.get_object(id).unwrap().as_stream().unwrap();
            assert_eq!(
                a.get_plain_content().unwrap(),
                b.get_plain_content().unwrap()
            )
        }
        let s = got.get_object(img).unwrap().as_stream().unwrap();
        assert!(named(&s.dict, b"Filter", b"DCTDecode"));
        assert_eq!(photo(s).unwrap().dimensions(), (192, 128));
        assert_eq!(
            got.extract_text(&[1, 2])
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>(),
            ["one", "two"]
        );
    }
    #[test]
    fn signed_and_encrypted_and_corrupt_pdfs_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("doc.pdf");
        let c = AtomicBool::new(false);
        for key in ["signature", "encrypted"] {
            let (mut d, _, _) = fixture();
            if key == "signature" {
                d.add_object(dictionary!{"Type"=>"Sig","ByteRange"=>vec![0.into(),1.into(),2.into(),3.into()]});
            } else {
                let encrypt = d.add_object(dictionary! {"Filter"=>"Standard"});
                d.trailer.set("Encrypt", encrypt);
            }
            d.save(&p).unwrap();
            assert_eq!(load(&p, &c).unwrap_err(), protected());
        }
        assert!(has_name(b"<< /Encr#79pt 12 0 R >>", b"Encrypt"));
        fs::write(&p, b"%PDF-1.6\ntruncated").unwrap();
        assert!(load(&p, &c).is_err());
    }
    #[test]
    fn shared_images_are_planned_once_and_orphans_and_masks_keep_their_bytes() {
        let (mut d, id, _) = fixture();
        let dir = tempfile::tempdir().unwrap();
        let original = d.get_object(id).unwrap().clone();
        let orphan = d.add_object(original.clone());
        let unreachable = d.add_object(original.clone());
        let duplicate = d.add_object(original.clone());
        let mut masked = original.clone();
        masked.as_stream_mut().unwrap().dict.set("SMask", orphan);
        let mask_obj = d.add_object(masked.clone());
        // Additional references, not extra image work for the eligible shared object.
        d.trailer.set(
            "Preserved",
            Object::Array(vec![
                Object::Reference(mask_obj),
                Object::Reference(id),
                Object::Reference(duplicate),
            ]),
        );
        let p = dir.path().join("shared.pdf");
        let out = dir.path().join("out.pdf");
        d.save(&p).unwrap();
        let c = AtomicBool::new(false);
        let n = p.metadata().unwrap().len();
        let (_, floor, _) = estimate(&p, n, &c).unwrap();
        assert!(floor < n);
        let mut events = Vec::new();
        encode(&p, &out, floor, false, &c, &mut |s, _| {
            events.push(s.to_owned())
        })
        .unwrap();
        assert!(out.metadata().unwrap().len() <= floor);
        assert_eq!(
            events
                .iter()
                .filter(|s| s.as_str() == "Optimizing image 1/1…")
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|s| s.as_str() == "Writing PDF…")
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|s| s.as_str() == "Checking integrity…")
                .count(),
            1
        );
        let actual = load(&out, &c).unwrap();
        assert!(equal(actual.get_object(orphan).unwrap(), &original));
        assert!(equal(actual.get_object(unreachable).unwrap(), &original));
        assert!(equal(
            actual.get_object(duplicate).unwrap(),
            actual.get_object(id).unwrap()
        ));
        assert!(equal(actual.get_object(mask_obj).unwrap(), &masked));
    }
    #[test]
    fn optimized_gray_pdf_image_keeps_one_component() {
        let (mut d, id, _) = fixture();
        let img = d.get_object_mut(id).unwrap().as_stream_mut().unwrap();
        img.dict.set("ColorSpace", "DeviceGray");
        img.set_content(
            img.content
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| p[0])
                .collect(),
        );
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("gray.pdf");
        let out = dir.path().join("out.pdf");
        d.save(&p).unwrap();
        let c = AtomicBool::new(false);
        encode(&p, &out, 1, false, &c, &mut |_, _| {}).unwrap();
        let actual = load(&out, &c).unwrap();
        let gray = photo(actual.get_object(id).unwrap().as_stream().unwrap()).unwrap();
        assert_eq!(gray.color(), image::ColorType::L8);
    }
    #[test]
    fn soft_mask_and_unrecognized_filters_are_not_reencoded() {
        let dir = tempfile::tempdir().unwrap();
        for key in ["SMask", "Filter"] {
            let (mut d, img, _) = fixture();
            let original = d.get_object(img).unwrap().clone();
            let other = d.add_object(original.clone());
            d.trailer.set("OtherImage", other);
            let mask = d.add_object(original);
            let s = d.get_object_mut(img).unwrap().as_stream_mut().unwrap();
            if key == "SMask" {
                s.dict.set("SMask", mask);
            } else {
                s.dict.set("Filter", "JPXDecode");
            }
            let before = s.clone();
            let p = dir.path().join(format!("{key}.pdf"));
            let out = dir.path().join(format!("{key}-out.pdf"));
            d.save(&p).unwrap();
            let c = AtomicBool::new(false);
            encode(&p, &out, 1, false, &c, &mut |_, _| {}).unwrap();
            let actual = load(&out, &c).unwrap();
            assert!(equal(
                actual.get_object(img).unwrap(),
                &Object::Stream(before)
            ));
        }
    }
}
