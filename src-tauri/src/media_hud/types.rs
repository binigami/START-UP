use serde::{Deserialize, Serialize};
#[derive(Default, Serialize, Clone)]
pub struct Track {
    pub id: usize,
    #[serde(skip_serializing)]
    pub app_id: String,
    pub source: String,
    pub title: String,
    pub artist: String,
    pub art: Option<String>,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub last_updated_ms: i64,
    pub playback_rate: f64,
    pub repeat: Repeat,
    pub shuffle: Shuffle,
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub can_seek: bool,
}
#[derive(Default, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}
#[derive(Default, Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Shuffle {
    #[default]
    Off,
    On,
}
#[derive(Serialize)]
pub struct Output {
    pub id: String,
    pub name: String,
    pub icon: &'static str,
    pub active: bool,
}
#[derive(Serialize, Default)]
pub struct Volume {
    pub level: u32,
    pub muted: bool,
}
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioMixerSession {
    pub session_id: String,
    pub pid: u32,
    pub name: String,
    pub volume: f32,
    pub muted: bool,
    pub active: bool,
}
#[derive(Deserialize)]
#[serde(tag = "action", content = "value", rename_all = "snake_case")]
pub enum Action {
    Refresh,
    Select(usize),
    Play,
    Next,
    Prev,
    Seek(i64),
    Loop,
    Shuffle,
    Up,
    Down,
    Mute,
    Volume(u8),
    Switch(String),
    Sound,
}
pub trait Audio {
    fn outputs(&self) -> Result<Vec<Output>, String>;
    fn switch(&self, id: &str, all: bool) -> Result<(), String>;
    fn volume(&mut self, change: Option<i32>) -> Result<Volume, String>;
    fn set_volume(&mut self, level: u8) -> Result<Volume, String>;
}
