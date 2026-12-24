//! Platform-neutral interface to user-visible pickers and shell open/reveal.
#[cfg(windows)]
pub(crate) use super::windows::dialog::{
    pick, pick_startskin, pick_wallpaper_media, reveal, save_startskin, select_file, shell_open,
};
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Output,
    PhoneSaveFolder,
    Ffmpeg,
    Soffice,
}
#[cfg(not(windows))]
mod fallback {
    use super::Kind;
    use std::path::{Path, PathBuf};
    pub(crate) fn pick(_: &tauri::WebviewWindow, _: Kind) -> Result<Option<PathBuf>, String> {
        Err("The desktop file and folder pickers are available on Windows.".into())
    }
    pub(crate) fn select_file(_: &tauri::WebviewWindow) -> Result<Option<PathBuf>, String> {
        Err("The native video picker is available on Windows.".into())
    }
    pub(crate) fn pick_startskin(_: &tauri::WebviewWindow) -> Result<Option<PathBuf>, String> {
        Err("The native .startskin picker is available on Windows.".into())
    }
    pub(crate) fn save_startskin(
        _: &tauri::WebviewWindow,
        _: &str,
    ) -> Result<Option<PathBuf>, String> {
        Err("The native .startskin save picker is available on Windows.".into())
    }
    pub(crate) fn pick_wallpaper_media(
        _: &tauri::WebviewWindow,
    ) -> Result<Option<PathBuf>, String> {
        Err("The native wallpaper media picker is available on Windows.".into())
    }
    pub(crate) fn shell_open(_: &Path) -> Result<(), String> {
        Err("Opening results is available on Windows.".into())
    }
    pub(crate) fn reveal(_: &Path) -> Result<(), String> {
        Err("Showing results in Explorer is available on Windows.".into())
    }
}
#[cfg(not(windows))]
pub(crate) use fallback::{
    pick, pick_startskin, pick_wallpaper_media, reveal, save_startskin, select_file, shell_open,
};
