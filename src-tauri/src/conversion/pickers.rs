//! The only way to choose a conversion output/engine path is an owned,
//! user-visible native picker. Nothing installs or downloads a program.
use super::*;
pub(super) use crate::platform::dialog::reveal;
use crate::platform::dialog::{pick, shell_open, Kind};
// Validate a local shell path before even probing metadata: probing a UNC path
// can contact a remote computer. Reject reparse points throughout the path.
pub(crate) fn local_path(p: &Path) -> Result<(), String> {
    use std::{fs, path::Component};
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Choose a local absolute path.".into());
    }
    #[cfg(windows)]
    crate::platform::storage::local_drive(p)?;
    let mut partial = PathBuf::new();
    for c in p.components() {
        partial.push(c);
        if let Component::Normal(n) = c {
            #[cfg(windows)]
            if n.to_string_lossy().contains(':') {
                return Err("Alternate streams are not allowed.".into());
            }
            #[cfg(not(windows))]
            let _ = n;
            if let Ok(m) = fs::symlink_metadata(&partial) {
                if crate::platform::storage::linked(&m) {
                    return Err(
                        "Choose a locally stored item, not a link or cloud placeholder.".into(),
                    );
                }
            }
        }
    }
    Ok(())
}
impl Kind {
    fn parse(s: &str) -> Result<(Self, bool), String> {
        let (s, reset) = s.strip_prefix("reset_").map_or((s, false), |v| (v, true));
        match s {
            "output" => Ok((Self::Output, reset)),
            "ffmpeg" => Ok((Self::Ffmpeg, reset)),
            "soffice" => Ok((Self::Soffice, reset)),
            _ => Err("Invalid picker kind.".into()),
        }
    }
}
#[tauri::command]
pub async fn conversion_pick(
    app: AppHandle,
    window: WebviewWindow,
    kind: String,
) -> Result<Option<String>, String> {
    settings_only(&window)?;
    let compression = matches!(
        kind.as_str(),
        "compression_output" | "reset_compression_output"
    );
    let (k, reset) = if compression {
        (Kind::Output, kind.starts_with("reset_"))
    } else {
        Kind::parse(&kind)?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let manager = app.state::<super::engines::EngineManager>();
        let _lane = if matches!(k, Kind::Ffmpeg | Kind::Soffice) {
            Some(manager.begin("advanced")?)
        } else {
            None
        };
        let selected = if reset {
            String::new()
        } else {
            let p = crate::preferences::on_main(&app, move |_| pick(&window, k))?;
            let Some(p) = p else { return Ok(None) };
            local_path(&p)?;
            if !p.is_absolute() || p.to_str().is_none() {
                return Err("Choose a local absolute path.".into());
            }
            if !matches!(k, Kind::Output) {
                let expected = if matches!(k, Kind::Ffmpeg) {
                    "ffmpeg.exe"
                } else {
                    "soffice.exe"
                };
                if !p.is_file()
                    || !p
                        .file_name()
                        .is_some_and(|s| s.eq_ignore_ascii_case(expected))
                {
                    return Err(format!("Choose {expected}."));
                }
            } else if !p.is_dir() {
                return Err("Choose an existing output folder.".into());
            }
            p.to_str().unwrap_or_default().to_string()
        };
        let value = selected.clone();
        crate::preferences::change(
            &app,
            move |s| {
                let mut n = s.clone();
                match k {
                    Kind::Output if compression => n.compression_output_dir = value,
                    Kind::Output | Kind::PhoneSaveFolder => n.conversion_output_dir = value,
                    Kind::Ffmpeg => n.conversion_ffmpeg_path = value,
                    Kind::Soffice => n.conversion_soffice_path = value,
                };
                Ok(n)
            },
            None,
        )?;
        if !reset {
            match k {
                Kind::Ffmpeg => engine_available(&app, "ffmpeg"),
                Kind::Soffice => engine_available(&app, "soffice"),
                Kind::Output | Kind::PhoneSaveFolder => {}
            }
        }
        Ok(Some(selected))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn conversion_open_folder(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    settings_only(&window)?;
    open_dir(&output(&app, &config(&app))?)
}
pub(super) fn open_dir(p: &Path) -> Result<(), String> {
    local_path(p)?;
    if !p.is_absolute() || !p.is_dir() {
        return Err(
            "The output folder does not exist yet. It is created on your first conversion.".into(),
        );
    }
    shell_open(p)
}
pub(super) fn open_file(p: &Path) -> Result<(), String> {
    shell_open(p)
}
