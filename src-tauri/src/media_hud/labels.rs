use base64::{engine::general_purpose::STANDARD, Engine};
pub fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(512).collect()
}
pub fn label(s: &str) -> String {
    let lower = s.to_lowercase();
    for (key, name) in [
        ("msedge", "Microsoft Edge"),
        ("chrome", "Google Chrome"),
        ("firefox", "Firefox"),
        ("spotify", "Spotify"),
        ("vlc", "VLC"),
        ("music.ui", "Media Player"),
        ("zunemusic", "Media Player"),
        ("brave", "Brave"),
        ("itunes", "iTunes"),
    ] {
        if lower.contains(key) {
            return name.into();
        }
    }
    clean(
        s.rsplit(['!', '\\', '/'])
            .next()
            .unwrap_or(s)
            .trim_end_matches(".exe"),
    )
}
pub fn icon(s: &str) -> &'static str {
    let s = s.to_lowercase();
    for (key, name) in [
        ("virtual", "virtual"),
        ("cable", "virtual"),
        ("bluetooth", "bluetooth"),
        ("buds", "bluetooth"),
        ("headset", "headset"),
        ("headphone", "headphones"),
        ("usb", "usb"),
        ("hdmi", "monitor"),
        ("monitor", "monitor"),
        ("display", "monitor"),
    ] {
        if s.contains(key) {
            return name;
        }
    }
    "speaker"
}
pub const LIMIT: usize = 4 * 1024 * 1024;
pub fn thumbnail(b: &[u8]) -> Option<String> {
    if b.is_empty() || b.len() > LIMIT {
        return None;
    }
    let mut r = image::ImageReader::new(std::io::Cursor::new(b))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        r.format(),
        Some(image::ImageFormat::Png | image::ImageFormat::Jpeg)
    ) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(48 << 20);
    r.limits(limits);
    let img = r.decode().ok()?.thumbnail(160, 160).to_rgb8();
    let mut out = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82)
        .encode_image(&img)
        .ok()?;
    (out.len() <= 65536).then(|| format!("data:image/jpeg;base64,{}", STANDARD.encode(out)))
}
#[test]
fn metadata() {
    assert_eq!(label("MSEdge.ABC"), "Microsoft Edge");
    assert_eq!(label("Chrome.exe"), "Google Chrome");
    assert_eq!(clean(&"م🙂".repeat(250)).chars().count(), 500);
    assert_eq!(icon("USB DAC"), "usb");
    assert_eq!(icon("Bluetooth headset"), "bluetooth");
}
#[test]
fn bounds() {
    assert!(thumbnail(b"junk").is_none());
    assert!(thumbnail(&vec![0; LIMIT + 1]).is_none());
    let mut b = std::io::Cursor::new(vec![]);
    image::RgbImage::new(640, 320)
        .write_to(&mut b, image::ImageFormat::Png)
        .unwrap();
    let uri = thumbnail(b.get_ref()).unwrap();
    let img =
        image::load_from_memory(&STANDARD.decode(uri.split_once(',').unwrap().1).unwrap()).unwrap();
    assert_eq!((img.width(), img.height()), (160, 80));
}
