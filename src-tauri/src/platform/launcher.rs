//! A slot is an identifier, never a command line. Only the Settings window
//! can change custom destinations, and only through a user-operated picker.
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use tauri::{AppHandle, Manager, WebviewWindow};
#[derive(Clone, serde::Deserialize, serde::Serialize)]
struct Pick {
    path: PathBuf,
    folder: bool,
}
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn checked(p: &Path, folder: bool) -> Result<PathBuf, String> {
    if !p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Choose an absolute, local path.".into());
    }
    #[cfg(windows)]
    os::local_drive(p)?;
    let mut walk = PathBuf::new();
    for c in p.components() {
        walk.push(c);
        if let Component::Normal(name) = c {
            if name.to_string_lossy().contains(':') {
                return Err("Alternate streams are not supported.".into());
            }
            let m = fs::symlink_metadata(&walk).map_err(|_| {
                "This shortcut no longer exists. Locate it again in Settings.".to_string()
            })?;
            if crate::platform::storage::linked(&m) {
                return Err("Choose a local item, not a junction or link.".into());
            }
        }
    }
    let m = fs::metadata(p).map_err(err)?;
    if !(if folder {
        m.is_dir()
    } else {
        m.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
    }) {
        return Err("Choose an existing folder or Windows .exe application.".into());
    }
    fs::canonicalize(p).map_err(err)
}
fn map_path(a: &AppHandle) -> Result<PathBuf, String> {
    Ok(a.path()
        .app_config_dir()
        .map_err(err)?
        .join("launcher-folders-and-apps.json"))
}
fn stored(p: &Path) -> Result<BTreeMap<String, Pick>, String> {
    match fs::metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Ok(m) if m.is_file() && m.len() <= 524288 => {
            serde_json::from_slice(&fs::read(p).map_err(err)?)
                .map_err(|_| "Saved shortcuts cannot be read.".into())
        }
        _ => Err("Cannot read saved shortcuts.".into()),
    }
}
fn lookup(
    s: &crate::settings::Settings,
    slot_id: &str,
    enabled: bool,
) -> Result<&'static str, String> {
    s.wheel_slots
        .iter()
        .find(|v| v.id == slot_id && (!enabled || v.enabled))
        .and_then(|v| v.launcher_key())
        .ok_or("That slot is disabled or is not a launcher.".into())
}
pub(crate) fn pick_custom(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
    folder: bool,
) -> Result<Option<String>, String> {
    crate::preferences::settings_only(&window)?;
    crate::preferences::on_main(&app, move |a| {
        let store = a.state::<crate::settings::Store>();
        if lookup(&*store.current.lock().map_err(err)?, &id, false)? != "custom" {
            return Err("First choose Custom app/folder for this slot.".into());
        }
        let Some(p) = os::pick(&window, folder)? else {
            return Ok(None);
        };
        let dest = checked(&p, folder)?;
        let path = map_path(a)?;
        let dir = path.parent().ok_or("Missing shortcut directory.")?;
        fs::create_dir_all(dir).map_err(err)?;
        let mut saved = stored(&path)?;
        saved.insert(id, Pick { path: dest, folder });
        let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
        tmp.write_all(&serde_json::to_vec(&saved).map_err(err)?)
            .map_err(err)?;
        tmp.as_file().sync_all().map_err(err)?;
        tmp.persist(&path).map_err(err)?;
        Ok(Some(p.display().to_string()))
    })
}
pub(crate) fn launch(app: AppHandle, window: WebviewWindow, id: String) -> Result<(), String> {
    if window.label() != "dock" {
        return Err("Dock launcher required.".into());
    }
    let store = app.state::<crate::settings::Store>();
    let s = store.current.lock().map_err(err)?.clone();
    if !s.dock_enabled {
        return Err("Dock disabled.".into());
    }
    let action = lookup(&s, &id, true)?;
    match action {
        "downloads" | "conversions" => {
            let p = if action == "downloads" {
                app.path().download_dir().map_err(err)?
            } else if s.conversion_output_dir.is_empty() {
                app.path()
                    .document_dir()
                    .map_err(err)?
                    .join("START-UP")
                    .join("Conversions")
            } else {
                PathBuf::from(&s.conversion_output_dir)
            };
            let dir = checked(&p, true).map_err(|e| {
                if action == "conversions" {
                    format!("{e} The default folder is created on your first conversion.")
                } else {
                    e
                }
            })?;
            os::open(&dir, true)
        }
        "custom" => {
            let picked = stored(&map_path(&app)?)?
                .remove(&id)
                .ok_or("Locate an app or folder for this slot in Settings.")?;
            os::open(&checked(&picked.path, picked.folder)?, picked.folder)
        }
        _ => os::builtin(action),
    }
}

/// Safely opens a strictly validated `http://` or `https://` URL in the user's default browser.
pub(crate) fn open_url(url: &str) -> Result<(), String> {
    let valid = crate::phone_bridge::continuity::validate_handoff_url(url)
        .map_err(|r| format!("Blocked unsafe URL ({r})"))?;
    os::open_url(&valid)
}

#[cfg(not(windows))]
mod os {
    use super::*;
    pub fn pick(_: &WebviewWindow, _: bool) -> Result<Option<PathBuf>, String> {
        Err("The native picker requires Windows.".into())
    }
    pub fn open(_: &Path, _: bool) -> Result<(), String> {
        Err("This launcher requires Windows.".into())
    }
    pub fn builtin(_: &str) -> Result<(), String> {
        Err("This launcher requires Windows.".into())
    }
    pub fn open_url(_: &str) -> Result<(), String> {
        Err("Opening links requires Windows.".into())
    }
}
#[cfg(windows)]
#[path = "windows/launcher.rs"]
mod os;
#[cfg(windows)]
pub(crate) use os::downloads_dir;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_real_local_folders_or_program_files() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("اردو app.exe");
        fs::write(&exe, b"test").unwrap();
        assert!(checked(&exe, false).is_ok());
        assert!(checked(d.path(), true).is_ok());
        assert!(checked(d.path(), false).is_err());
        assert!(checked(Path::new("../bad.exe"), false).is_err());
        assert!(checked(&d.path().join("missing.exe"), false).is_err());
        let bad = d.path().join("not-a-program.cmd");
        fs::write(&bad, b"").unwrap();
        assert!(checked(&bad, false).is_err());
        #[cfg(unix)]
        {
            let link = d.path().join("alias.exe");
            std::os::unix::fs::symlink(&exe, &link).unwrap();
            assert!(checked(&link, false).is_err());
        }
    }
    #[test]
    fn launcher_has_no_conversion_or_placeholder_namespace() {
        let mut s = crate::settings::Settings::default();
        assert_eq!(lookup(&s, "placeholder_1", true).unwrap(), "this_pc");
        assert!(lookup(&s, "mp3", true).is_err());
        assert!(lookup(&s, "more", true).is_err());
        s.wheel_slots[0].enabled = false;
        assert!(lookup(&s, "placeholder_1", true).is_err());
    }
}
