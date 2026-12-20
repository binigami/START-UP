//! Exercise the same inspection, naming, and publication paths as an Explorer drop.
use super::super::{convert_one, inspect, Engines, Options, Outcome};
use image::{GenericImageView, Rgba, RgbaImage};
use std::{fs, path::Path};

const FORMATS: [&str; 7] = ["png", "jpg", "webp", "bmp", "gif", "tiff", "ico"];

fn options(dir: &Path) -> Options {
    Options {
        output_dir: dir.to_owned(),
        save_duplicates: false,
        quality: "balanced".to_owned(),
        matte: [255; 3],
    }
}

#[test]
fn all_42_directed_builtin_image_routes_produce_decodable_files() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("swatch.png");
    RgbaImage::from_fn(21, 16, |x, y| {
        if x < 4 {
            Rgba([119, 5, 23, 0])
        } else {
            Rgba([17 + x as u8, (y * 8) as u8, 178, 255])
        }
    })
    .save(&src)
    .unwrap();
    let engines = Engines::default();
    let mut count = 0;
    for from in FORMATS {
        let input = tmp.path().join(format!("swatch.{from}"));
        if from != "png" {
            super::encode(&src, &input, from, "balanced", [255; 3]).unwrap();
        }
        let targets = inspect(std::slice::from_ref(&input), &engines, false).unwrap();
        assert!(!targets.iter().any(|t| t.id == from));
        for to in FORMATS.into_iter().filter(|t| *t != from) {
            let tgt = targets
                .iter()
                .find(|t| t.id == to && t.enabled && !t.placeholder)
                .unwrap_or_else(|| panic!("missing {from} to {to}"));
            if from == "jpg" && matches!(to, "png" | "tiff") {
                assert!(tgt.hint.to_lowercase().contains("lossless"));
            }
            let result = convert_one(&input, to, &options(&tmp.path().join(from)), &engines)
                .unwrap_or_else(|e| panic!("{from} to {to}: {e}"));
            let Outcome::Saved {
                path,
                source_bytes,
                output_bytes,
            } = result
            else {
                panic!("unexpected duplicate")
            };
            assert_eq!(path.extension().and_then(|e| e.to_str()), Some(to));
            assert_eq!(source_bytes, fs::metadata(&input).unwrap().len());
            assert_eq!(output_bytes, fs::metadata(&path).unwrap().len());
            assert!(output_bytes > 0);
            assert_eq!(
                image::open(path).unwrap().dimensions(),
                (21, 16),
                "{from} to {to}"
            );
            count += 1;
        }
    }
    assert_eq!(count, 42);
}

#[test]
fn toggling_duplicates_mid_session_keeps_real_files_and_distinct_formats() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("hi.png");
    RgbaImage::from_pixel(5, 3, Rgba([39, 83, 29, 255]))
        .save(&src)
        .unwrap();
    let dir = tmp.path().join("missing").join("results");
    let e = Engines::default();
    let mut o = options(&dir);
    o.save_duplicates = true;
    for expect in ["hi.jpg", "hi-1.jpg", "hi-2.jpg"] {
        assert!(
            matches!(convert_one(&src, "jpg", &o, &e), Ok(Outcome::Saved {path,..}) if path.ends_with(expect))
        );
    }
    let original = fs::read(dir.join("hi.jpg")).unwrap();
    o.save_duplicates = false;
    assert!(
        matches!(convert_one(&src, "jpg", &o, &e), Ok(Outcome::Skipped {path}) if path.ends_with("hi.jpg"))
    );
    assert!(
        matches!(convert_one(&src, "webp", &o, &e), Ok(Outcome::Saved {path,..}) if path.ends_with("hi.webp"))
    );
    assert_eq!(fs::read(dir.join("hi.jpg")).unwrap(), original);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 4);
}

#[test]
fn unicode_long_names_and_bad_inputs_never_leave_partial_outputs() {
    let tmp = tempfile::tempdir().unwrap();
    let o = options(&tmp.path().join("converted"));
    let e = Engines::default();
    let src = tmp
        .path()
        .join(format!("گرمی کی چھٹیاں {}.png", "x".repeat(140)));
    RgbaImage::from_pixel(12, 7, Rgba([5, 4, 3, 255]))
        .save(&src)
        .unwrap();
    let Outcome::Saved { path, .. } = convert_one(&src, "webp", &o, &e).unwrap() else {
        panic!()
    };
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(name.starts_with("گرمی کی چھٹیاں ") && name.ends_with(".webp"));
    assert!(name.encode_utf16().count() <= 131);
    let bad = tmp.path().join("bad.png");
    for bytes in [&b""[..], &b"not a png"[..], &b"\x89PNG\r\n\x1a\n\x00"[..]] {
        fs::write(&bad, bytes).unwrap();
        assert!(convert_one(&bad, "jpg", &o, &e).is_err());
        assert_eq!(fs::read_dir(&o.output_dir).unwrap().count(), 1);
    }
}
