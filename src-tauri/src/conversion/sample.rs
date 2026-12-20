//! First-run samples are tiny, wholly local and never overwrite another file.
use super::{pickers, settings_only, AppHandle, Manager, WebviewWindow};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
fn pdf() -> Vec<u8> {
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut positions = Vec::new();
    let stream = |lines: &str| {
        format!(
            "<< /Length {} >>\nstream\n{}\nendstream",
            lines.len(),
            lines
        )
    };
    let objects=["<< /Type /Catalog /Pages 2 0 R >>".to_owned(),"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".into(),
       "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 260] /Resources << /Font << /F1 7 0 R >> >> /Contents 4 0 R >>".into(),
       stream("BT /F1 22 Tf 30 190 Td (START-UP Sample Notes) Tj 0 -42 Td /F1 13 Tf (Page 1: Drop this file onto your desktop shell.) Tj ET"),
       "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 260] /Resources << /Font << /F1 7 0 R >> >> /Contents 6 0 R >>".into(),
       stream("BT /F1 22 Tf 30 190 Td (A second page) Tj 0 -42 Td /F1 13 Tf (Page 2: Your original stays exactly where it is.) Tj ET"),
       "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into()];
    for (i, o) in objects.iter().enumerate() {
        positions.push(out.len());
        write!(out, "{} 0 obj\n{}\nendobj\n", i + 1, o).expect("Vec write");
    }
    let x = out.len();
    out.extend_from_slice(b"xref\n0 8\n0000000000 65535 f \n");
    for p in positions {
        writeln!(out, "{p:010} 00000 n ").expect("Vec write");
    }
    write!(
        out,
        "trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n"
    )
    .expect("Vec write");
    out
}
fn bytes(format: &str) -> Result<(&'static str, Vec<u8>), String> {
    match format {
        "pdf" => Ok(("sample-notes.pdf", pdf())),
        "png" => {
            let im = image::RgbaImage::from_fn(160, 96, |x, y| {
                let a = if !(8..=151).contains(&x) && !(8..=87).contains(&y) {
                    0
                } else {
                    255
                };
                let c = if (18..63).contains(&x) && (20..69).contains(&y) {
                    [111, 196, 200]
                } else if (76..142).contains(&x) && ((31..38).contains(&y) || (47..51).contains(&y))
                {
                    [217, 228, 232]
                } else {
                    [23 + (y / 5) as u8, 27 + (x / 12) as u8, 48]
                };
                image::Rgba([c[0], c[1], c[2], a])
            });
            let mut b = Cursor::new(Vec::new());
            im.write_to(&mut b, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            Ok(("sample-card.png", b.into_inner()))
        }
        _ => Err("Choose the PNG or PDF sample.".into()),
    }
}
fn generate(dir: &Path, format: &str) -> Result<PathBuf, String> {
    let (name, bytes) = bytes(format)?;
    pickers::local_path(dir)?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    pickers::local_path(dir)?;
    let p = dir.join(name);
    pickers::local_path(&p)?;
    let same = || {
        fs::symlink_metadata(&p).is_ok_and(|m| m.is_file() && m.len() == bytes.len() as u64)
            && fs::read(&p).is_ok_and(|b| b == bytes)
    };
    if same() {
        return Ok(p);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    tmp.write_all(&bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    match tmp.persist_noclobber(&p) {
        Ok(_) => Ok(p),
        Err(_) if same() => Ok(p),
        Err(e) => Err(format!(
            "Couldn't create the sample without replacing a file: {}",
            e.error
        )),
    }
}
#[tauri::command]
pub async fn conversion_sample(
    window: WebviewWindow,
    app: AppHandle,
    format: String,
) -> Result<String, String> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let dir = app
            .path()
            .app_cache_dir()
            .map_err(|e| e.to_string())?
            .join("conversion-samples");
        let p = generate(&dir, &format)?;
        let reveal_path = p.clone();
        crate::preferences::on_main(&app, move |_| pickers::reveal(&reveal_path)).map_err(|e| {
            format!(
                "Sample saved at {}. Explorer could not open: {e}",
                p.display()
            )
        })?;
        Ok(p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn samples_are_valid_tiny_and_never_clobber() {
        let d = tempfile::tempdir().unwrap();
        let p = generate(d.path(), "png").unwrap();
        assert_eq!(p, generate(d.path(), "png").unwrap());
        assert!(p.metadata().unwrap().len() < 50_000);
        assert_eq!(image::open(&p).unwrap().width(), 160);
        let pdf = generate(d.path(), "pdf").unwrap();
        let s = fs::read_to_string(&pdf).unwrap();
        assert!(s.len() < 50_000);
        assert!(s.contains("/Count 2"));
        let x: usize = s
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(s[x..].starts_with("xref\n"));
        for (i, row) in s[x..].lines().skip(3).take(7).enumerate() {
            let off: usize = row[..10].parse().unwrap();
            assert!(s[off..].starts_with(&format!("{} 0 obj", i + 1)))
        }
        fs::write(&p, b"Edited elsewhere").unwrap();
        assert!(generate(d.path(), "png").is_err());
        assert_eq!(fs::read(p).unwrap(), b"Edited elsewhere");
        assert!(generate(d.path(), "garbage").is_err());
    }
}
