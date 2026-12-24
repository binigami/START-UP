//! On-demand snapshot. IPC accepts only tokens that still match a recent file.
use crate::{phone_bridge, platform, shelf};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use tauri::{AppHandle, WebviewWindow};

#[derive(Serialize)]
struct Download {
    name: String,
    size_bytes: u64,
    modified_ms: u64,
    #[serde(skip)]
    modified: std::time::Duration,
    extension: String,
    token: String,
    #[serde(skip)]
    path: PathBuf,
}

fn entry(path: PathBuf) -> Option<Download> {
    let meta = shelf::download_metadata(&path)?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let mut hash = Sha256::new();
    hash.update(path.as_os_str().as_encoded_bytes());
    hash.update(meta.len().to_le_bytes());
    hash.update(modified.as_nanos().to_le_bytes());
    Some(Download {
        name: path.file_name()?.to_string_lossy().into_owned(),
        extension: path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase(),
        size_bytes: meta.len(),
        modified,
        modified_ms: modified.as_millis() as u64,
        token: URL_SAFE_NO_PAD.encode(hash.finalize()),
        path,
    })
}

fn recent(dir: &Path) -> Result<Vec<Download>, String> {
    crate::conversion::pickers::local_path(dir)?;
    let mut rows = Vec::new();
    for item in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let Some(row) = entry(item.map_err(|e| e.to_string())?.path()) else {
            continue;
        };
        let pos = rows.partition_point(|other: &Download| {
            other.modified > row.modified
                || (other.modified == row.modified && other.name < row.name)
        });
        if pos < 12 {
            rows.insert(pos, row);
            rows.truncate(12);
        }
    }
    Ok(rows)
}

#[tauri::command]
pub async fn downloads_action(
    app: AppHandle,
    window: WebviewWindow,
    action: String,
    token: Option<String>,
) -> Result<serde_json::Value, String> {
    let settings = shelf::config(&app);
    if window.label() != "notch" || !settings.shelf_enabled || !settings.shelf_show_downloads_tab {
        return Err("Downloads tab unavailable".into());
    }
    tauri::async_runtime::spawn_blocking(move || dispatch(&app, &action, token.as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

fn dispatch(
    app: &AppHandle,
    action: &str,
    token: Option<&str>,
) -> Result<serde_json::Value, String> {
    #[cfg(windows)]
    let dir = platform::launcher::downloads_dir()?;
    #[cfg(not(windows))]
    let dir = {
        use tauri::Manager;
        app.path().download_dir().map_err(|e| e.to_string())?
    };
    let rows = recent(&dir)?;
    if action == "list" {
        let connected = phone_bridge::connected_phone_info(app).is_some();
        return Ok(serde_json::json!({"files":rows,"connected":connected}));
    }
    let path = resolve(rows, token.ok_or("Missing download token")?)?;
    match action {
        "stage" => {
            if let shelf::StageOutcome::Skipped(reason) =
                shelf::stage(app, &[path], "downloads_tab", 0, false)?
            {
                return Err(reason);
            }
        }
        "phone" => phone_bridge::enqueue_file_beams(app, vec![path])?,
        "reveal" => platform::dialog::reveal(&path)?,
        _ => return Err("Unknown download action".into()),
    }
    Ok(serde_json::Value::Null)
}

fn resolve(rows: Vec<Download>, token: &str) -> Result<PathBuf, String> {
    const STALE: &str = "Download changed. Refresh the list.";
    let path = rows
        .into_iter()
        .find(|row| row.token == token)
        .ok_or(STALE)?
        .path;
    crate::conversion::pickers::local_path(&path)?;
    Ok(entry(path)
        .filter(|row| row.token == token)
        .ok_or(STALE)?
        .path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn most_recent_twelve() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..15 {
            fs::File::create(dir.path().join(format!("{n}.pdf")))
                .unwrap()
                .set_modified(UNIX_EPOCH + std::time::Duration::from_secs(1700000000 + n))
                .unwrap();
        }
        let rows = recent(dir.path()).unwrap();
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[0].name, "14.pdf");
        assert_eq!(rows[11].name, "3.pdf");
        assert!(!serde_json::to_value(&rows[0])
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("path"));
    }
    #[test]
    #[cfg(windows)]
    fn rejects_hidden_attributes_and_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        platform::windows::storage::test_download_entries(dir.path());
    }
    #[test]
    fn skips_hidden_temp_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        for name in [
            "a.CRDOWNLOAD",
            "b.part",
            "c.tmp",
            ".hidden",
            "~$a",
            "keep.txt",
        ] {
            fs::write(dir.path().join(name), "ok").unwrap();
        }
        fs::create_dir(dir.path().join("folder")).unwrap();
        let rows = recent(dir.path()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "keep.txt");
        let token = rows[0].token.clone();
        assert!(resolve(recent(dir.path()).unwrap(), "../keep.txt").is_err());
        assert_eq!(
            resolve(recent(dir.path()).unwrap(), &token).unwrap(),
            rows[0].path
        );
        fs::write(&rows[0].path, "updated").unwrap();
        assert_ne!(recent(dir.path()).unwrap()[0].token, rows[0].token);
        assert!(resolve(rows, &token).is_err());
    }
}
