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
pub(crate) fn split(
    p: &Path,
    dir: &Path,
    mut saved: impl FnMut(PathBuf, usize, usize) -> Result<(), String>,
) -> Result<(), String> {
    let original = read(p)?;
    let n = original.get_pages().len();
    for i in 1..=n {
        let Resolution::Reserved(res) =
            resolve_output_path(dir, &format!("page-{i:03}"), "pdf", true)?
        else {
            return Err("Page exists".into());
        };
        let Commit::Saved(path, _) = res.write(|out| {
            let mut d = original.clone();
            d.delete_pages(
                &(1..=n as u32)
                    .filter(|j| *j != i as u32)
                    .collect::<Vec<_>>(),
            );
            d.prune_objects();
            d.save(out).map_err(error)?;
            if lopdf::Document::load(out).map_err(error)?.get_pages().len() != 1 {
                return Err("Page verification failed".into());
            }
            Ok(())
        })?
        else {
            return Err("Page already exists".into());
        };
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
            total+=p.metadata().map_err(error)?.len() as usize;
            if total>128<<20{return Err("Selected files exceed the PDF size limit".into())}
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
        split(&out, dir, |p, _, _| {
            assert_eq!(read(&p)?.get_pages().len(), 1);
            count += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 4);
    }
}
