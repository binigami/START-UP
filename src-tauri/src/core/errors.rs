//! Error types for the application

use thiserror::Error;

#[derive(Error, Debug)]
pub enum SettingsError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML serialization error: {0}")]
    TomlSerialize(#[from] toml::ser::Error),
    #[error("TOML deserialization error: {0}")]
    TomlDeserialize(#[from] toml::de::Error),
    #[error("JSON serialization error: {0}")]
    Serialization(String),
    #[error("Invalid settings path: {0}")]
    InvalidPath(String),
    #[error("Setting not found: {0}")]
    NotFound(String),
    #[error("Invalid value for setting: {0}")]
    InvalidValue(String),
}

#[derive(Error, Debug)]
pub enum MediaError {
    #[error("Cider not running")]
    CiderNotRunning,
    #[error("Cider API error: {0}")]
    CiderApi(String),
    #[error("No media session found")]
    NoSession,
    #[error("SMTC error: {0}")]
    Smtc(String),
    #[error("Lyrics not found")]
    LyricsNotFound,
    #[error("Lyrics provider error: {0}")]
    LyricsProvider(String),
    #[error("Visualizer error: {0}")]
    Visualizer(String),
}

#[derive(Error, Debug)]
pub enum ShelfError {
    #[error("File not found: {0}")]
    FileNotFound(String),
    #[error("Invalid file type: {0}")]
    InvalidFileType(String),
    #[error("Compression failed: {0}")]
    CompressionFailed(String),
    #[error("Conversion failed: {0}")]
    ConversionFailed(String),
    #[error("Worker process error: {0}")]
    WorkerError(String),
}

#[derive(Error, Debug)]
pub enum PhoneError {
    #[error("Phone not connected")]
    NotConnected,
    #[error("Bluetooth error: {0}")]
    Bluetooth(String),
    #[error("Link server error: {0}")]
    LinkServer(String),
    #[error("Mirror error: {0}")]
    Mirror(String),
    #[error("Call error: {0}")]
    Call(String),
    #[error("Audio error: {0}")]
    Audio(String),
    #[error("File transfer error: {0}")]
    FileTransfer(String),
    #[error("Notification error: {0}")]
    Notification(String),
}

#[derive(Error, Debug)]
pub enum SystemError {
    #[error("Audio endpoint error: {0}")]
    AudioEndpoint(String),
    #[error("Brightness error: {0}")]
    Brightness(String),
    #[error("WiFi error: {0}")]
    WiFi(String),
    #[error("Bluetooth error: {0}")]
    Bluetooth(String),
    #[error("Power action failed: {0}")]
    PowerAction(String),
    #[error("Performance counter error: {0}")]
    PerfCounter(String),
}

#[derive(Error, Debug)]
pub enum FocusError {
    #[error("Timer not running")]
    NotRunning,
    #[error("Invalid preset: {0}")]
    InvalidPreset(String),
    #[error("Ringtone error: {0}")]
    Ringtone(String),
}

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Settings error: {0}")]
    Settings(#[from] SettingsError),
    #[error("Media error: {0}")]
    Media(#[from] MediaError),
    #[error("Shelf error: {0}")]
    Shelf(#[from] ShelfError),
    #[error("Phone error: {0}")]
    Phone(#[from] PhoneError),
    #[error("System error: {0}")]
    System(#[from] SystemError),
    #[error("Focus error: {0}")]
    Focus(#[from] FocusError),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Tauri error: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("Database error: {0}")]
    Database(#[from] sled::Error),
    #[error("Database serialization error: {0}")]
    DatabaseSerialization(#[from] Box<bincode::ErrorKind>),
    #[error("UTF-8 error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
    #[error("Anyhow: {0}")]
    Anyhow(#[from] anyhow::Error),
}

impl serde::Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, AppError>;