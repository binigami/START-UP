//! Path management for data directories
//! Ported from Backup/backend/core/paths.py

use crate::core::errors::AppError;
use dirs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct DataPaths {
    pub data_dir: PathBuf,
    pub db_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub temp_dir: PathBuf,
    pub staging_dir: PathBuf,
    pub compressed_dir: PathBuf,
    pub converted_dir: PathBuf,
    pub scans_dir: PathBuf,
    pub shots_dir: PathBuf,
    pub certs_dir: PathBuf,
    pub plugins_dir: PathBuf,
    pub thumbs_dir: PathBuf,
    pub update_dir: PathBuf,
}

impl DataPaths {
    pub fn new(_app_handle: &tauri::AppHandle) -> Result<Self, AppError> {
        let base = Self::base_dir()?;

        Ok(Self {
            data_dir: base.join("data"),
            db_dir: base.join("db"),
            logs_dir: base.join("logs"),
            cache_dir: base.join("cache"),
            temp_dir: base.join("temp"),
            staging_dir: base.join("staging"),
            compressed_dir: base.join("workspace").join("Compressed"),
            converted_dir: base.join("workspace").join("Converted"),
            scans_dir: base.join("workspace").join("Scans"),
            shots_dir: base.join("workspace").join("Shots"),
            certs_dir: base.join("certs"),
            plugins_dir: base.join("plugins"),
            thumbs_dir: base.join("thumbs"),
            update_dir: base.join("update"),
        })
    }

    fn base_dir() -> Result<PathBuf, AppError> {
        // Use APPDATA on Windows, ~/.config on Linux/macOS
        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = dirs::data_dir() {
                return Ok(appdata.join("StartUpNotch"));
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if let Some(config) = dirs::config_dir() {
                return Ok(config.join("StartUpNotch"));
            }
        }

        // Fallback
        Ok(dirs::home_dir()
            .ok_or_else(|| AppError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound, "Home directory not found")))?
            .join(".startup-notch"))
    }

    pub fn settings_file(&self) -> PathBuf {
        self.data_dir.join("settings.toml")
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn db_dir(&self) -> &Path {
        &self.db_dir
    }

    pub fn log_dir(&self) -> &Path {
        &self.logs_dir
    }

    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    pub fn temp_dir(&self) -> &Path {
        &self.temp_dir
    }

    pub fn staging_dir(&self) -> &Path {
        &self.staging_dir
    }

    pub fn compressed_dir(&self) -> &Path {
        &self.compressed_dir
    }

    pub fn converted_dir(&self) -> &Path {
        &self.converted_dir
    }

    pub fn scans_dir(&self) -> &Path {
        &self.scans_dir
    }

    pub fn shots_dir(&self) -> &Path {
        &self.shots_dir
    }

    pub fn certs_dir(&self) -> &Path {
        &self.certs_dir
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    pub fn thumbs_dir(&self) -> &Path {
        &self.thumbs_dir
    }

    pub fn update_dir(&self) -> &Path {
        &self.update_dir
    }

    pub fn ensure_all_dirs(&self) -> Result<(), AppError> {
        for dir in [
            &self.data_dir, &self.db_dir, &self.logs_dir, &self.cache_dir,
            &self.temp_dir, &self.staging_dir, &self.compressed_dir,
            &self.converted_dir, &self.scans_dir, &self.shots_dir,
            &self.certs_dir, &self.plugins_dir, &self.thumbs_dir, &self.update_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }
}