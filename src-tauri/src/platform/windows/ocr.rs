//! Offline recognition on a blocking worker, never the WebView thread.
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED},
};

pub fn fix_line_breaks(text: &str) -> String {
    let mut result = String::new();
    let mut paragraph = false;
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            paragraph = true;
            continue;
        }
        if !result.is_empty() {
            result.push_str(if paragraph { "\r\n\r\n" } else { " " });
        }
        result.push_str(line);
        paragraph = false;
    }
    result
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub fn recognize_rgba_text(mut rgba: Vec<u8>, width: u32, height: u32) -> Result<String, String> {
    if width == 0
        || height == 0
        || width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(4))
            .map(|n| n as usize)
            != Some(rgba.len())
    {
        return Err("Invalid capture dimensions".into());
    }
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }.map_err(|e| e.to_string())?;
    let _apartment = Apartment;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|_| "Install a Windows OCR language pack")?;
    let max = OcrEngine::MaxImageDimension().map_err(|e| e.to_string())?;
    if width.max(height) > max {
        return Err(format!("Select a smaller region (max {max} px)"));
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let read = || -> windows::core::Result<String> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(&rgba)?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Bgra8,
            width as i32,
            height as i32,
        )?;
        let lines = engine.RecognizeAsync(&bitmap)?.join()?.Lines()?;
        let mut output = Vec::new();
        let mut previous = None;
        for i in 0..lines.Size()? {
            let line = lines.GetAt(i)?;
            // OCR omits blank lines. Restore large vertical gaps before reflow.
            let words = line.Words()?;
            let mut top = f32::MAX;
            let mut bottom = 0f32;
            for j in 0..words.Size()? {
                let rect = words.GetAt(j)?.BoundingRect()?;
                top = top.min(rect.Y);
                bottom = bottom.max(rect.Y + rect.Height);
            }
            if bottom > top {
                if previous.is_some_and(|end: f32| top - end > bottom - top) {
                    output.push(String::new());
                }
                previous = Some(bottom);
            }
            output.push(line.Text()?.to_string());
        }
        Ok(output.join("\r\n").trim().to_owned())
    };
    read().map_err(|e| format!("Windows OCR failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wrapped_paragraphs() {
        assert_eq!(
            fix_line_breaks(" A\r\nB \r\n \n\n C\nD\n"),
            "A B\r\n\r\nC D"
        );
        assert_eq!(fix_line_breaks("  \n"), "");
    }
    #[test]
    fn blank_bitmap_or_missing_language_pack() {
        match recognize_rgba_text(vec![255; 128 * 64 * 4], 128, 64) {
            Ok(text) => assert!(text.is_empty()),
            Err(error) => assert_eq!(error, "Install a Windows OCR language pack"),
        }
    }

    #[test]
    fn invalid_pixels() {
        for (w, h) in [(0, 1), (1, 0), (1, 1), (u32::MAX, u32::MAX)] {
            assert!(recognize_rgba_text(vec![], w, h).is_err());
        }
    }
}
