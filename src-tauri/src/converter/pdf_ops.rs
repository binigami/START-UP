use super::paths::{resolve_output_path, Commit, Resolution};
use crate::shelf::{error, image_file};
use std::path::{Path, PathBuf};
fn read(p: &Path) -> Result<lopdf::Document, String> {
    super::load(p)?;
    let d = lopdf::Document::load(p).map_err(error)?;
    if d.is_encrypted() || d.get_pages().is_empty() {
        return Err("Choose an unlocked PDF containing pages".into());
    }
    Ok(d)
}
const PDF_CAP: u64 = 150 << 20;
const SPLIT_PAGES: usize = 500;
const SPLIT_OUTPUT_CAP: u64 = 1 << 30;

/// Verify actual PDF structure without accepting a repaired xref or only a magic header.
/// Bound both the raw input and each decompressed object/xref stream.
pub(super) fn verified_pdf(p: &Path, max_pages: usize) -> Result<lopdf::Document, String> {
    use lopdf::{xref::XrefEntry, Document, Object};
    use std::{collections::HashSet, fs, io::Read};
    let meta = fs::symlink_metadata(p).map_err(error)?;
    if !meta.is_file() || super::paths::is_link(&meta) || !(1..=PDF_CAP).contains(&meta.len()) {
        return Err("Choose a regular PDF no larger than 150 MiB.".into());
    }
    let mut bytes = Vec::new();
    let file = fs::File::open(p).map_err(error)?;
    file.take(PDF_CAP + 1)
        .read_to_end(&mut bytes)
        .map_err(error)?;
    if bytes.len() as u64 != meta.len()
        || !bytes.starts_with(b"%PDF-")
        || !bytes.trim_ascii_end().ends_with(b"%%EOF")
    {
        return Err("This is not a complete PDF.".into());
    }
    let d = Document::load_mem_with_options(
        &bytes,
        lopdf::LoadOptions {
            strict: true,
            max_decompressed_size: Some(16 << 20),
            ..Default::default()
        },
    )
    .map_err(|_| "Could not parse a complete, unlocked PDF.")?;
    drop(bytes);
    if d.is_encrypted() || d.trailer.has(b"Encrypt") || d.encryption_state.is_some() {
        return Err("Choose an unlocked PDF containing pages.".into());
    }
    if d.objects.len() > 180_000 || d.max_id > 1_000_000 {
        return Err("This PDF has too many objects to verify safely.".into());
    }
    for (&id, entry) in &d.reference_table.entries {
        let generation = match entry {
            XrefEntry::Normal { generation, .. } => *generation,
            XrefEntry::Compressed { .. } => 0,
            _ => continue,
        };
        if id != 0 && !d.objects.contains_key(&(id, generation)) {
            return Err("This PDF contains an unreadable object.".into());
        }
    }
    let catalog = d.catalog().map_err(error)?;
    if catalog.get_type().ok() != Some(b"Catalog") {
        return Err("Missing PDF document catalog.".into());
    }
    let tree = catalog
        .get(b"Pages")
        .and_then(Object::as_reference)
        .map_err(error)?;
    // Do not trust /Count or a lenient iterator that silently skips broken Kids.
    // Inspect the actual tree, reject cycles/duplicates, and limit depth and work.
    fn walk(
        d: &Document,
        id: lopdf::ObjectId,
        parent: Option<lopdf::ObjectId>,
        depth: usize,
        seen: &mut HashSet<lopdf::ObjectId>,
        count: &mut usize,
        max: usize,
    ) -> Result<(), String> {
        if depth > 64 || seen.len() >= 2 * max + 1000 || !seen.insert(id) {
            return Err("PDF page tree is cyclic or too complex.".into());
        }
        let node = d.get_dictionary(id).map_err(error)?;
        if (parent.is_none() && node.has(b"Parent"))
            || parent
                .is_some_and(|p| node.get(b"Parent").and_then(Object::as_reference).ok() != Some(p))
        {
            return Err("PDF page tree has an invalid parent.".into());
        }
        match node.get_type().map_err(error)? {
            b"Page" if parent.is_some() => {
                *count += 1;
                if *count > max {
                    return Err(format!("PDF exceeds the {max}-page limit."));
                }
            }
            b"Pages" => {
                let declared = node.get(b"Count").and_then(Object::as_i64).map_err(error)?;
                if declared < 0 || declared as u64 > max as u64 {
                    return Err(format!(
                        "PDF exceeds the {max}-page limit or has an invalid page count."
                    ));
                }
                let before = *count;
                let kids = node
                    .get_deref(b"Kids", d)
                    .and_then(Object::as_array)
                    .map_err(error)?;
                for kid in kids {
                    walk(
                        d,
                        kid.as_reference().map_err(error)?,
                        Some(id),
                        depth + 1,
                        seen,
                        count,
                        max,
                    )?;
                }
                if *count - before != declared as usize {
                    return Err("PDF page count does not match the page tree.".into());
                }
            }
            _ => return Err("Invalid PDF page tree object.".into()),
        }
        Ok(())
    }
    let mut count = 0;
    walk(
        &d,
        tree,
        None,
        0,
        &mut HashSet::new(),
        &mut count,
        max_pages,
    )?;
    if count == 0 {
        return Err("No readable PDF pages found.".into());
    }
    Ok(d)
}

#[derive(Default)]
pub(crate) struct SplitBudget {
    bytes: u64,
    pages: usize,
}
pub(crate) fn split(
    p: &Path,
    dir: &Path,
    cancelled: impl Fn() -> bool,
    mut saved: impl FnMut(PathBuf, usize, usize) -> Result<(), String>,
    job_total: &mut SplitBudget,
) -> Result<(), String> {
    let check = || {
        if cancelled() {
            Err("Split cancelled.".to_string())
        } else {
            Ok(())
        }
    };
    check()?;
    // Existing native-drop validation rejects nonlocal paths and reparse components.
    super::load(p)?;
    let original = verified_pdf(p, SPLIT_PAGES.saturating_sub(job_total.pages))?;
    let n = original.get_pages().len();
    // A single job-wide output byte budget spans the whole multi-PDF batch; the
    // per-file caller accumulates into `job_total` so later inputs share the cap.
    let mut total_bytes = job_total.bytes;
    for i in 1..=n {
        check()?;
        let Resolution::Reserved(res) =
            resolve_output_path(dir, &format!("page-{i:03}"), "pdf", true)?
        else {
            return Err("Page exists".into());
        };
        let Commit::Saved(path, _) = res.write_checked(
            |out| {
                check()?;
                let mut d = original.clone();
                d.delete_pages(
                    &(1..=n as u32)
                        .filter(|j| *j != i as u32)
                        .collect::<Vec<_>>(),
                );
                d.prune_objects();
                d.save(out).map_err(error)?;
                drop(d);
                check()?;
                let size = std::fs::metadata(out).map_err(error)?.len();
                let remaining = SPLIT_OUTPUT_CAP.saturating_sub(total_bytes);
                if size > remaining {
                    return Err("Split would exceed the 1 GiB total output limit.".into());
                }
                if verified_pdf(out, 1)?.get_pages().len() != 1 {
                    return Err("Page verification failed".into());
                }
                total_bytes += size;
                Ok(())
            },
            check,
        )?
        else {
            return Err("Page already exists".into());
        };
        job_total.bytes = total_bytes;
        job_total.pages += 1;
        saved(path, i, n)?;
    }

    Ok(())
}
pub(crate) fn merge(files: &[PathBuf], out: &Path) -> Result<(), String> {
    use lopdf::{dictionary, Document, Object, Stream};
    if files.len() < 2 || files.len() > 250 {
        return Err("Select 2 to 250 images or PDFs.".into());
    }
    let mut doc = Document::with_version("1.5");
    let pages = doc.new_object_id();
    let mut kids = vec![];
    let mut count = 0;
    let mut total = 0;
    for p in files {
        if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
            total += p.metadata().map_err(error)?.len() as usize;
            if total > 128 << 20 {
                return Err("Selected files exceed the PDF size limit".into());
            }
            let mut d = read(p)?;
            count += d.get_pages().len();
            d.renumber_objects_with(doc.max_id + 1);
            let tree = d
                .catalog()
                .and_then(|c| c.get(b"Pages"))
                .and_then(Object::as_reference)
                .map_err(error)?;
            d.get_dictionary_mut(tree)
                .map_err(error)?
                .set("Parent", pages);
            kids.push(Object::Reference(tree));
            doc.max_id = d.max_id;
            doc.objects.append(&mut d.objects);
            continue;
        }
        count += 1;
        let image = image_file(p)?;
        let (w, h) = (image.width(), image.height());
        let mut rgb = image.to_rgb8();
        if image.color().has_alpha() {
            for (px, rgba) in rgb.pixels_mut().zip(image.to_rgba8().pixels()) {
                let a = rgba[3] as u32;
                for v in &mut px.0 {
                    *v = ((*v as u32 * a + 255 * (255 - a)) / 255) as u8
                }
            }
        }
        let mut data = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 90)
            .encode_image(&rgb)
            .map_err(error)?;
        total += data.len();
        if total > 128 << 20 {
            return Err("Selected images exceed the PDF size limit".into());
        }
        let img=doc.add_object(Stream::new(dictionary!{"Type"=>"XObject","Subtype"=>"Image","Width"=>w,"Height"=>h,"ColorSpace"=>"DeviceRGB","BitsPerComponent"=>8,"Filter"=>"DCTDecode"},data));
        let scale = (842.0 / w.max(h) as f32).min(1.);
        let (x, y) = (w as f32 * scale, h as f32 * scale);
        let content = doc.add_object(Stream::new(
            dictionary! {},
            format!("q {x:.5} 0 0 {y:.5} 0 0 cm /Photo Do Q").into_bytes(),
        ));
        kids.push(Object::Reference(doc.add_object(dictionary!{"Type"=>"Page","Parent"=>pages,"MediaBox"=>vec![0.into(),0.into(),x.into(),y.into()],"Resources"=>dictionary!{"XObject"=>dictionary!{"Photo"=>img}},"Contents"=>content})));
    }
    doc.objects.insert(
        pages,
        Object::Dictionary(dictionary! {"Type"=>"Pages","Count"=>count as i64,"Kids"=>kids}),
    );
    let root = doc.add_object(dictionary! {"Type"=>"Catalog","Pages"=>pages});
    doc.trailer.set("Root", root);
    doc.prune_objects();
    doc.save(out).map_err(error)?;
    drop(doc);
    if Document::load(out).map_err(error)?.get_pages().len() != count {
        return Err("PDF page verification failed".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample_pdf(path: &Path, pages: usize) {
        use lopdf::{dictionary, Document, Object};
        let mut d = Document::with_version("1.5");
        let tree = d.new_object_id();
        let mut kids = vec![];
        for _ in 0..pages {
            kids.push(Object::Reference(d.add_object(dictionary! {
                "Type"=>"Page", "Parent"=>tree,
                "MediaBox"=>vec![0.into(),0.into(),100.into(),100.into()],
                "Resources"=>dictionary!{}
            })));
        }
        d.objects.insert(
            tree,
            Object::Dictionary(dictionary! {"Type"=>"Pages","Count"=>pages as i64,"Kids"=>kids}),
        );
        let root = d.add_object(dictionary! {"Type"=>"Catalog","Pages"=>tree});
        d.trailer.set("Root", root);
        d.save(path).unwrap();
    }
    #[test]
    fn pdf_size_and_actual_page_count_limits_refuse_before_publication() {
        let t = tempfile::tempdir().unwrap();
        let in_file = t.path().join("input.pdf");
        let out = t.path().join("out");
        let mut job_total = SplitBudget::default();
        sample_pdf(&in_file, SPLIT_PAGES + 1);
        let err = split(
            &in_file,
            &out,
            || false,
            |_, _, _| panic!("must not publish"),
            &mut job_total,
        )
        .unwrap_err();
        assert!(err.contains("500-page"));
        assert!(!out.exists());
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(&in_file)
            .unwrap();
        f.set_len(PDF_CAP + 1).unwrap();
        let err = split(
            &in_file,
            &out,
            || false,
            |_, _, _| panic!("must not publish"),
            &mut job_total,
        )
        .unwrap_err();
        assert!(err.contains("150 MiB"));
        assert!(!out.exists());
    }
    #[test]
    fn split_cancel_before_start_and_between_pages_retains_committed_receipt() {
        use std::cell::Cell;
        let t = tempfile::tempdir().unwrap();
        let in_file = t.path().join("input.pdf");
        let out = t.path().join("out");
        let mut job_total = SplitBudget::default();
        sample_pdf(&in_file, 3);
        assert!(split(
            &in_file,
            &out,
            || true,
            |_, _, _| panic!("must not publish"),
            &mut job_total
        )
        .is_err());
        assert!(!out.exists());
        let stop = Cell::new(false);
        let mut receipts = vec![];
        let err = split(
            &in_file,
            &out,
            || stop.get(),
            |path, index, total| {
                assert_eq!((index, total), (1, 3));
                receipts.push(path);
                stop.set(true);
                Ok(())
            },
            &mut job_total,
        )
        .unwrap_err();
        assert!(err.contains("cancelled"));
        assert_eq!(receipts.len(), 1);
        assert!(receipts[0].is_file());
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
        assert_eq!(verified_pdf(&in_file, 3).unwrap().get_pages().len(), 3);
    }
    #[test]
    fn split_failure_after_page_keeps_only_committed_receipts() {
        let t = tempfile::tempdir().unwrap();
        let in_file = t.path().join("input.pdf");
        let out = t.path().join("out");
        let mut job_total = SplitBudget::default();
        sample_pdf(&in_file, 3);
        std::fs::create_dir_all(out.join("page-002.pdf")).unwrap();
        let mut receipts = vec![];
        assert!(split(
            &in_file,
            &out,
            || false,
            |path, _, _| {
                receipts.push(path);
                Ok(())
            },
            &mut job_total
        )
        .is_err());
        assert_eq!(receipts.len(), 1);
        assert!(receipts[0].is_file());
        assert!(!out.join("page-003.pdf").exists());
    }
    #[test]
    fn pdf_catalog_and_tree_are_not_magic_header_only() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("test.pdf");
        std::fs::write(&p, b"%PDF-1.7 truncated").unwrap();
        assert!(verified_pdf(&p, 500).is_err());
        sample_pdf(&p, 1);
        assert!(verified_pdf(&p, 500).is_ok());
        let bytes = std::fs::read(&p).unwrap();
        std::fs::write(&p, &bytes[..bytes.len() - 5]).unwrap();
        assert!(verified_pdf(&p, 500).is_err());
        std::fs::write(&p, bytes).unwrap();
        let mut d = lopdf::Document::load(&p).unwrap();
        let tree = d
            .catalog()
            .unwrap()
            .get(b"Pages")
            .unwrap()
            .as_reference()
            .unwrap();
        d.get_dictionary_mut(tree).unwrap().set("Count", 2);
        d.save(&p).unwrap();
        assert!(verified_pdf(&p, 500).is_err());
    }
    #[test]
    fn mixed_roundtrip() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path();
        let img = dir.join("a.png");
        image::RgbImage::new(4, 4).save(&img).unwrap();
        let pdf = dir.join("a.pdf");
        let out = dir.join("b.pdf");
        assert!(merge(&[], &pdf).is_err());
        std::fs::write(&pdf, b"bad").unwrap();
        assert!(merge(&[img.clone(), pdf.clone()], &out).is_err());
        assert_eq!(std::fs::read(&pdf).unwrap(), b"bad");
        let valid = dir.join("valid.pdf");
        merge(&[img.clone(), img.clone()], &valid).unwrap();
        merge(&[img.clone(), valid, img], &out).unwrap();
        let mut count = 0;
        let mut job_total = SplitBudget::default();
        split(
            &out,
            dir,
            || false,
            |p, _, _| {
                assert_eq!(read(&p)?.get_pages().len(), 1);
                count += 1;
                Ok(())
            },
            &mut job_total,
        )
        .unwrap();
        assert_eq!(count, 4);
    }
    #[test]
    fn split_batch_page_cap() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("input.pdf");
        sample_pdf(&p, 2);
        let mut budget = SplitBudget {
            pages: SPLIT_PAGES - 1,
            bytes: 0,
        };
        assert!(split(&p, dir.path(), || false, |_, _, _| panic!(), &mut budget).is_err());
    }
    #[test]
    fn split_job_wide_cap_accumulates_across_inputs() {
        let t = tempfile::tempdir().unwrap();
        let out = t.path().join("split");
        let a = t.path().join("a.pdf");
        let b = t.path().join("b.pdf");
        sample_pdf(&a, 2);
        sample_pdf(&b, 2);
        let mut job_total = SplitBudget {
            bytes: SPLIT_OUTPUT_CAP,
            pages: 0,
        }; // Already at the cap; nothing may be added.
        let mut receipts = 0usize;
        let err = split(
            &a,
            &out,
            || false,
            |_path, _i, _n| {
                receipts += 1;
                Ok(())
            },
            &mut job_total,
        )
        .unwrap_err();
        assert!(err.contains("1 GiB"), "job-wide cap must reject: {err}");
        assert_eq!(receipts, 0, "no page may be published past the job budget");
        assert_eq!(
            std::fs::read_dir(&out).map(|d| d.count()).unwrap_or(0),
            0,
            "no page may be staged when the job cap is hit up front"
        );
    }
}
