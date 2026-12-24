use crate::shelf::error;
use std::{path::Path, sync::Mutex};
use tauri::{AppHandle, Manager,Emitter};
static LOCK: Mutex<()> = Mutex::new(());
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    week: u64,
    counts: [u64; 6],
}
pub enum Metric {
    Converted,
    Beamed,
    Links,
    Ocr,
    Paused,
    Stripped,
}
fn update(dir: &Path, change: Option<(Metric, u64)>, reset: bool) -> Result<[u64; 6], String> {
    let _guard = LOCK.lock().map_err(error)?;
    let path = dir.join("weekly-counts.json");
    let week = (crate::power_tools::now() / 86400 + 3) / 7;
    let mut data: Receipt = if reset || !path.exists() {
        Receipt::default()
    } else {
        serde_json::from_slice(&std::fs::read(&path).map_err(error)?).map_err(error)?
    };
    if data.week != week {
        data = Receipt {
            week,
            ..Default::default()
        }
    }
    let write = change.is_some() || reset;
    if let Some((metric, n)) = change {
        let v = &mut data.counts[metric as usize];
        *v = v.saturating_add(n)
    }
    if write {
        std::fs::create_dir_all(dir).map_err(error)?;
        let tmp = tempfile::NamedTempFile::new_in(dir).map_err(error)?;
        serde_json::to_writer(tmp.as_file(), &data).map_err(error)?;
        tmp.persist(path).map_err(error)?;
    }
    Ok(data.counts)
}
pub fn add(app: &AppHandle, metric: Metric, n: u64) {
    if let Ok(dir) = app.path().app_config_dir() {
        if let Ok(counts)=update(&dir,Some((metric,n)),false){
            let _=app.emit_to("settings","receipt:changed",counts);
        }
    }
}
#[tauri::command]
pub fn activity_receipt(window: tauri::WebviewWindow, reset: bool) -> Result<[u64; 6], String> {
    if window.label() != "settings" {
        return Err("Settings required".into());
    }
    update(&window.path().app_config_dir().map_err(error)?, None, reset)
}
#[test]
fn anonymous_atomic() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path();
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| update(p, Some((Metric::Converted, 1)), false).unwrap());
        }
    });
    assert_eq!(update(p, None, false).unwrap()[0], 8);
    let json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(p.join("weekly-counts.json")).unwrap()).unwrap();
    assert_eq!(json.as_object().unwrap().len(), 2);
    assert!(json["counts"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v.is_u64()));
    assert_eq!(update(p, None, true).unwrap(), [0; 6]);
    assert_eq!(update(p, None, false).unwrap(), [0; 6]);
}
