//! Conversion history is output metadata created by the converter. The settings
//! patch API cannot supply or replace these paths.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Serialize, Deserialize)]
pub struct Entry {
    #[serde(default = "default_operation")]
    operation: String,
    source_name: String,
    output_path: PathBuf,
    format: String,
    source_bytes: u64,
    output_bytes: u64,
    created_at: u64,
}
fn default_operation() -> String {
    "convert".into()
}
fn file(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("recent_conversions.json"))
}
fn read_at(path: &Path) -> Result<Vec<Entry>, String> {
    let md = match fs::symlink_metadata(path) {
        Ok(v) => v,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.to_string()),
    };
    if !md.is_file() || md.len() > 512 * 1024 {
        return Err("Conversion history is invalid.".into());
    }
    let mut v: Vec<Entry> = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Read conversion history: {e}"))?;
    v.truncate(20);
    Ok(v)
}
fn write_at(path: &Path, rows: &[Entry]) -> Result<(), String> {
    let dir = path.parent().ok_or("No history directory")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut tmp, rows).map_err(|e| e.to_string())?;
    tmp.flush()
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    tmp.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
fn append_at(file: &Path, row: Entry) -> Result<(), String> {
    let mut rows = read_at(file)?;
    rows.insert(0, row);
    rows.truncate(20);
    write_at(file, &rows)
}
pub(super) fn append(
    app: &AppHandle,
    source_name: &str,
    fmt: &str,
    operation: &str,
    output_path: &Path,
    source_bytes: u64,
    output_bytes: u64,
) -> Result<(), String> {
    let p = file(app)?;
    {
        let rt = app.state::<Runtime>();
        let _guard = lock(&rt.history_lock);
        append_at(
            &p,
            Entry {
                operation: operation.into(),
                source_name: source_name.into(),
                output_path: output_path.to_owned(),
                format: fmt.to_ascii_uppercase(),
                source_bytes,
                output_bytes,
                created_at: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            },
        )?
    }
    app.emit_to("settings", "conversion:history", ())
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn conversion_history(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Vec<Entry>, String> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let rt = app.state::<Runtime>();
        let _guard = lock(&rt.history_lock);
        let mut rows = read_at(&file(&app)?)?;
        for row in &mut rows {
            row.output_path = converter::paths::presentation_path(&row.output_path).into_owned();
        }
        Ok(rows)
    })
    .await
    .map_err(|e| e.to_string())?
}
fn regular_output(path: &Path, fmt: &str) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    pickers::local_path(path).is_ok()
        && path.is_absolute()
        && ext.eq_ignore_ascii_case(fmt)
        && matches!(
            ext.as_str(),
            "jpg"
                | "zip"
                | "jpeg"
                | "tif"
                | "png"
                | "bmp"
                | "gif"
                | "tiff"
                | "ico"
                | "webp"
                | "pdf"
                | "docx"
                | "pptx"
                | "xlsx"
                | "txt"
                | "mp4"
                | "mov"
                | "mkv"
                | "webm"
                | "avi"
                | "m4v"
                | "wav"
                | "flac"
                | "m4a"
                | "ogg"
                | "aac"
                | "mp3"
        )
        && fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}
#[tauri::command]
pub async fn conversion_history_action(
    app: AppHandle,
    window: WebviewWindow,
    index: usize,
    action: String,
    expected_path: Option<String>,
) -> Result<(), String> {
    settings_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let p = file(&app)?;
        let row = {
            let rt = app.state::<Runtime>();
            let _guard = lock(&rt.history_lock);
            if action == "clear" {
                write_at(&p, &[])?;
                drop(_guard);
                return app
                    .emit_to("settings", "conversion:history", ())
                    .map_err(|e| e.to_string());
            }
            read_at(&p)?
                .get(index)
                .cloned()
                .ok_or("History has changed. Refresh and try again.")?
        };
        if expected_path.as_deref()
            != converter::paths::presentation_path(&row.output_path).to_str()
        {
            return Err("History has changed. Refresh and try again.".into());
        }
        if !regular_output(&row.output_path, &row.format) {
            return Err("This result is missing or is no longer a converted file.".into());
        }
        match action.as_str() {
            "open" => pickers::open_file(&row.output_path),
            "reveal" => {
                crate::preferences::on_main(&app, move |_| pickers::reveal(&row.output_path))
            }
            _ => Err("Unknown history action.".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn conversion_open_result(
    app: AppHandle,
    window: WebviewWindow,
    token: String,
    action: Option<String>,
) -> Result<(), String> {
    let k = Shell::from_label(window.label())?;
    let rt = app.state::<Runtime>();
    let p = lock(&rt.results)[k.idx()]
        .as_ref()
        .filter(|(t, _)| *t == token)
        .map(|(_, p)| p.clone())
        .ok_or("No result for this drop.")?;
    // A renderer can name an action, never a path. The file is the last
    // native result for this exact shell and drop; revalidate before opening.
    let action = action.as_deref();
    if action.is_none() {
        return pickers::open_dir(p.parent().ok_or("No result folder.")?);
    }
    if !regular_output(
        &p,
        p.extension().and_then(|v| v.to_str()).unwrap_or_default(),
    ) {
        return Err("This result is missing or is no longer a local output file.".into());
    }
    match action {
        Some("open") => pickers::open_file(&p),
        Some("reveal") => crate::preferences::on_main(&app, move |_| pickers::reveal(&p)),
        _ => Err("Unknown result action.".into()),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_is_atomic_bounded_and_cannot_open_arbitrary_programs() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("recent.json");
        assert!(read_at(&p).unwrap().is_empty());
        let rows = (0..24)
            .map(|i| Entry {
                operation: default_operation(),
                source_name: "x.png".into(),
                output_path: d.path().join("x.jpg"),
                format: "JPG".into(),
                source_bytes: 2,
                output_bytes: 4,
                created_at: i,
            })
            .collect::<Vec<_>>();
        write_at(&p, &rows).unwrap();
        assert_eq!(read_at(&p).unwrap().len(), 20);
        let exe = d.path().join("x.exe");
        fs::write(&exe, b"x").unwrap();
        assert!(!regular_output(&exe, "EXE"));
        write_at(&p, &[]).unwrap();
        assert!(read_at(&p).unwrap().is_empty());
    }

    #[test]
    fn duplicate_toggle_and_format_switch_preserve_real_output_history() {
        let d = tempfile::tempdir().unwrap();
        let input = d.path().join("hi.png");
        image::RgbImage::from_pixel(12, 12, image::Rgb([8, 25, 126]))
            .save(&input)
            .unwrap();
        let out = d.path().join("files");
        let history = d.path().join("history.json");
        let engines = Engines::default();
        let mut opt = Options {
            output_dir: out.clone(),
            save_duplicates: true,
            quality: "balanced".into(),
            matte: [255; 3],
        };
        for (format, dups) in [
            ("jpg", true),
            ("jpg", true),
            ("jpg", false),
            ("webp", false),
        ] {
            opt.save_duplicates = dups;
            if let Outcome::Saved {
                path,
                source_bytes,
                output_bytes,
            } = converter::convert_one(&input, format, &opt, &engines).unwrap()
            {
                append_at(
                    &history,
                    Entry {
                        operation: default_operation(),
                        source_name: "hi.png".into(),
                        output_path: path,
                        format: format.to_uppercase(),
                        source_bytes,
                        output_bytes,
                        created_at: 0,
                    },
                )
                .unwrap()
            }
        }
        let rows = read_at(&history).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(out.read_dir().unwrap().count(), 3);
        for (row, name) in rows.iter().zip(["hi.webp", "hi-1.jpg", "hi.jpg"]) {
            assert_eq!(row.output_path, out.join(name));
            assert_eq!(row.output_path.metadata().unwrap().len(), row.output_bytes);
            assert_eq!(input.metadata().unwrap().len(), row.source_bytes);
        }
    }

    #[test]
    fn regular_output_allows_compressed_xlsx_workbooks() {
        let dir = tempfile::tempdir().unwrap();
        let xlsx = dir.path().join("budget.xlsx");
        fs::write(&xlsx, b"PK\x03\x04dummy-xlsx").unwrap();
        assert!(regular_output(&xlsx, "xlsx"));
        assert!(regular_output(&xlsx, "XLSX"));
        assert!(!regular_output(&xlsx, "exe"));
    }
}
