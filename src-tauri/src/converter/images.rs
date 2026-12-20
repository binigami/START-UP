//! Still-image conversion; orientation is applied to pixels before sizing or encoding.
use image::{
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngEncoder},
    },
    imageops::FilterType as ResizeFilter,
    DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage,
};
use std::{
    fs::{File, OpenOptions},
    io::{BufReader, BufWriter, Write},
    path::Path,
};

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn jpg_quality(preset: &str) -> u8 {
    match preset {
        "compact" => 76,
        "high" => 93,
        _ => 86,
    }
}
fn flatten(im: DynamicImage, matte: [u8; 3]) -> RgbImage {
    if !im.color().has_alpha() {
        return im.into_rgb8();
    }
    let rgba = im.into_rgba8();
    RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let p = rgba.get_pixel(x, y).0;
        let a = u32::from(p[3]);
        Rgb(std::array::from_fn(|i| {
            ((u32::from(p[i]) * a + u32::from(matte[i]) * (255 - a) + 127) / 255) as u8
        }))
    })
}
fn write_tiff(im: DynamicImage, out: &mut BufWriter<File>) -> Result<(), String> {
    use tiff::encoder::{colortype, Compression, DeflateLevel, TiffEncoder};
    let mut t = TiffEncoder::new(out)
        .map_err(err)?
        .with_compression(Compression::Deflate(DeflateLevel::Balanced));
    let (w, h) = (im.width(), im.height());
    match im {
        DynamicImage::ImageLuma8(v) => t.write_image::<colortype::Gray8>(w, h, &v),
        DynamicImage::ImageLuma16(v) => t.write_image::<colortype::Gray16>(w, h, &v),
        DynamicImage::ImageRgb8(v) => t.write_image::<colortype::RGB8>(w, h, &v),
        DynamicImage::ImageRgba8(v) => t.write_image::<colortype::RGBA8>(w, h, &v),
        DynamicImage::ImageRgb16(v) => t.write_image::<colortype::RGB16>(w, h, &v),
        DynamicImage::ImageRgba16(v) => t.write_image::<colortype::RGBA16>(w, h, &v),
        DynamicImage::ImageRgb32F(v) => t.write_image::<colortype::RGB32Float>(w, h, &v),
        DynamicImage::ImageRgba32F(v) => t.write_image::<colortype::RGBA32Float>(w, h, &v),
        DynamicImage::ImageLumaA16(_) => {
            t.write_image::<colortype::RGBA16>(w, h, &im.into_rgba16())
        }
        _ => t.write_image::<colortype::RGBA8>(w, h, &im.into_rgba8()),
    }
    .map_err(err)
}
pub(super) fn encode(
    source: &Path,
    out: &Path,
    target: &str,
    quality: &str,
    matte: [u8; 3],
) -> Result<(), String> {
    let f = File::open(source).map_err(err)?;
    let mut reader = ImageReader::new(BufReader::new(f))
        .with_guessed_format()
        .map_err(err)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(err)?;
    let (w, h) = decoder.dimensions();
    if u64::from(w) * u64::from(h) > 64_000_000 || decoder.total_bytes() > 256 << 20 {
        return Err("Image exceeds the 64 MP / 256 MiB decode limit.".into());
    }
    let orientation = decoder.orientation().map_err(err)?;
    let mut im = DynamicImage::from_decoder(decoder).map_err(err)?;
    im.apply_orientation(orientation);
    let f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(out)
        .map_err(err)?;
    let mut w = BufWriter::new(f);
    match target {
        "jpg" => JpegEncoder::new_with_quality(&mut w, jpg_quality(quality))
            .encode_image(&flatten(im, matte))
            .map_err(err)?,
        "png" => im
            .write_with_encoder(PngEncoder::new_with_quality(
                &mut w,
                if quality == "compact" {
                    CompressionType::Best
                } else {
                    CompressionType::Default
                },
                FilterType::Adaptive,
            ))
            .map_err(err)?,
        "tiff" => write_tiff(im, &mut w)?,
        "ico" => {
            if im.width() > 256 || im.height() > 256 {
                im = im.resize(256, 256, ResizeFilter::Lanczos3)
            }
            // Windows icons use an RGBA PNG subimage. RGB-only inputs otherwise
            // produce an ICO that cannot be decoded by the image engine itself.
            DynamicImage::ImageRgba8(im.into_rgba8())
                .write_to(&mut w, ImageFormat::Ico)
                .map_err(err)?
        }
        "webp" => im.write_to(&mut w, ImageFormat::WebP).map_err(err)?,
        "bmp" => im.write_to(&mut w, ImageFormat::Bmp).map_err(err)?,
        "gif" => im.write_to(&mut w, ImageFormat::Gif).map_err(err)?,
        _ => return Err("Unsupported image target.".into()),
    }
    w.flush().map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{GenericImageView, Rgba, RgbaImage};
    #[test]
    fn real_codec_roundtrips_alpha_size_and_icon_fit() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src.png");
        let im = RgbaImage::from_fn(400, 200, |x, _| {
            if x < 160 {
                Rgba([20, 40, 60, 0])
            } else {
                Rgba([80, 125, 150, 255])
            }
        });
        im.save(&src).unwrap();
        for (target, dims) in [
            ("jpg", (400, 200)),
            ("bmp", (400, 200)),
            ("ico", (256, 128)),
            ("webp", (400, 200)),
        ] {
            let dest = d.path().join(format!("frame.{target}"));
            encode(&src, &dest, target, "compact", [255; 3]).unwrap();
            let got = image::open(&dest).unwrap();
            assert_eq!(got.dimensions(), dims);
            if target == "jpg" {
                let p = got.to_rgb8().get_pixel(8, 8).0;
                assert!(p.iter().all(|v| *v > 245));
                assert!(dest.metadata().unwrap().len() < 10000);
            }
        }
        let jpg = d.path().join("frame.jpg");
        for target in ["png", "tiff", "gif"] {
            let dest = d.path().join(format!("photo.{target}"));
            encode(&jpg, &dest, target, "balanced", [255; 3]).unwrap();
            assert_eq!(image::open(&dest).unwrap().dimensions(), (400, 200));
        }
        assert_eq!(
            [
                jpg_quality("compact"),
                jpg_quality("balanced"),
                jpg_quality("high")
            ],
            [76, 86, 93]
        );
        let got = flatten(
            DynamicImage::ImageRgba8(RgbaImage::from_pixel(1, 1, Rgba([200, 50, 0, 128]))),
            [10, 100, 200],
        );
        assert_eq!(got.get_pixel(0, 0).0, [105, 75, 100]);
    }
    #[test]
    fn jpeg_exif_rotation_applies_to_exported_pixels() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("phone.jpg");
        let dest = d.path().join("upright.png");
        let im = RgbImage::from_fn(32, 16, |x, _| {
            if x < 16 {
                Rgb([240, 20, 10])
            } else {
                Rgb([10, 20, 240])
            }
        });
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 93)
            .encode_image(&im)
            .unwrap();
        let mut exif=b"Exif\0\0II\x2a\x00\x08\x00\x00\x00\x01\x00\x12\x01\x03\x00\x01\x00\x00\x00\x06\x00\x00\x00\x00\x00\x00\x00".to_vec();
        let mut bytes = vec![0xff, 0xd8, 0xff, 0xe1];
        bytes.extend(((exif.len() + 2) as u16).to_be_bytes());
        bytes.append(&mut exif);
        bytes.extend_from_slice(&jpeg[2..]);
        std::fs::write(&src, bytes).unwrap();
        encode(&src, &dest, "png", "high", [255; 3]).unwrap();
        let got = image::open(&dest).unwrap().to_rgb8();
        assert_eq!(got.dimensions(), (16, 32));
        assert!(got.get_pixel(8, 4)[0] > 200 && got.get_pixel(8, 27)[2] > 200);
    }
}

#[cfg(test)]
#[path = "image_matrix_tests.rs"]
mod image_matrix_tests;
