//! In-process event bus + Tauri event emission
//! Ported from Backup/backend/core/event_bus.py

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex};
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast;

/// Typed events that flow through the system
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum AppEvent {
    // Notch UI
    NotchStateChanged { state: String },
    NotchPageChanged { page: String },
    NotchHover { entered: bool },

    // Media
    MediaStateChanged { state: MediaState },
    MediaTrackChanged { track: TrackInfo },
    MediaLyricsChanged { lyrics: LyricsData },

    // Focus
    FocusStateChanged { state: FocusState },
    FocusCompleted { phase: String, label: String },

    // Shelf
    ShelfItemAdded { item: ShelfItem },
    ShelfItemRemoved { id: String },
    ShelfCleared,
    ShelfItemPinned { id: String, pinned: bool },

    // Clipboard
    ClipboardChanged { item: ClipboardItem },
    ClipboardCleared,

    // Todo
    TodoAdded { item: TodoItem },
    TodoUpdated { item: TodoItem },
    TodoRemoved { id: String },
    TodoToggled { id: String, done: bool },

    // Timer
    TimerStateChanged { state: TimerState },
    TimerCompleted { is_timer: bool },

    // Water
    WaterStateChanged { state: WaterState },
    WaterReminder { amount_ml: u16 },

    // System
    VolumeChanged { volume: u8, muted: bool },
    BrightnessChanged { brightness: u8 },
    BatteryChanged { percent: u8, charging: bool },
    PowerChanged { plugged: bool },
    NetworkChanged { connected: bool },
    AudioDeviceChanged { device: String },
    MicCamChanged { mic: Vec<String>, cam: Vec<String> },

    // Notifications
    NotificationPeek { card: NotificationCard },
    NotificationCleared { id: String },

    // Phone Link
    PhoneConnected { name: String, battery: u8 },
    PhoneDisconnected,
    PhoneNotification { app: String, title: String, body: String },
    PhoneCallIncoming { number: String, name: String },
    PhoneCallStateChanged { state: String },
    PhoneBatteryChanged { percent: u8, charging: bool },
    PhoneAudioStateChanged { connected: bool, device: String },

    // Buds
    BudsStateChanged { state: BudsState },
    BudsBatteryChanged { left: u8, right: u8, case: u8 },
    BudsModeChanged { mode: String },

    // Weather
    WeatherUpdated { data: WeatherData },

    // Agenda
    AgendaUpdated { events: Vec<CalendarEvent> },
    MeetingReminder { title: String, url: String },

    // D-Day
    DDayUpdated { items: Vec<DDayItem> },

    // Settings
    SettingsChanged { key: String, value: serde_json::Value },

    // Update
    UpdateAvailable { version: String, url: String },

    // Generic
    Toast { message: String, duration: u32 },
    Error { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaState {
    pub source: String,
    pub app_name: String,
    pub is_playing: bool,
    pub state: String,
    pub current_time: f64,
    pub duration: f64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub artwork_url: String,
    pub track_id: String,
    pub repeat: String,
    pub shuffle: bool,
    pub can_mode: bool,
    pub next: Option<TrackInfo>,
    pub sources: Vec<MediaSource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackInfo {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub artwork_url: String,
    pub track_id: String,
    pub duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaSource {
    pub id: String,
    pub name: String,
    pub playing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricsData {
    pub lines: Vec<LyricLine>,
    pub synced: bool,
    pub offset_ms: i16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricLine {
    pub time: f64,
    pub text: String,
    pub words: Option<Vec<LyricWord>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LyricWord {
    pub time: f64,
    pub text: String,
    pub duration: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FocusState {
    pub phase: String,
    pub label: String,
    pub status: String,
    pub remaining: u32,
    pub total: u32,
    pub ring_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShelfItem {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub source: String,
    pub pinned: bool,
    pub created_at: u64,
    pub thumbnail: Option<String>,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub source: String,
    pub created_at: u64,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    pub id: String,
    pub text: String,
    pub done: bool,
    pub due_date: Option<String>,
    pub due_time: Option<String>,
    pub created_at: u64,
    pub notified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimerState {
    pub mode: String,
    pub running: bool,
    pub remaining: u32,
    pub total: u32,
    pub laps: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterState {
    pub enabled: bool,
    pub today_ml: u16,
    pub goal_ml: u16,
    pub bottle_ml: u16,
    pub next_reminder: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationCard {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub actions: Vec<NotificationAction>,
    pub priority: u8,
    pub ttl_ms: u32,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationAction {
    pub label: String,
    pub topic: String,
    pub payload: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudsState {
    pub connected: bool,
    pub name: String,
    pub control: bool,
    pub mode: String,
    pub battery: BudsBattery,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudsBattery {
    pub left: Option<u8>,
    pub right: Option<u8>,
    pub case: Option<u8>,
    pub charging: Option<BudsCharging>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BudsCharging {
    pub left: bool,
    pub right: bool,
    pub case: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherData {
    pub city: String,
    pub temperature: f32,
    pub condition: String,
    pub feels_like: f32,
    pub high: f32,
    pub low: f32,
    pub humidity: u8,
    pub wind_speed: f32,
    pub air_quality: Option<AirQuality>,
    pub forecast: Vec<WeatherForecast>,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AirQuality {
    pub pm25: f32,
    pub pm10: f32,
    pub grade: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeatherForecast {
    pub date: String,
    pub high: f32,
    pub low: f32,
    pub condition: String,
    pub precipitation: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub id: String,
    pub title: String,
    pub start: String,
    pub end: String,
    pub all_day: bool,
    pub location: String,
    pub description: String,
    pub meeting_url: Option<String>,
    pub calendar: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DDayItem {
    pub id: String,
    pub name: String,
    pub date: String,
    pub is_done: bool,
    pub from_calendar: bool,
}

/// Event bus for in-process communication
pub struct EventBus {
    tx: broadcast::Sender<AppEvent>,
    subscribers: Mutex<HashMap<String, Vec<Box<dyn Fn(&AppEvent) + Send + Sync>>>>,
}

impl EventBus {
    pub fn new() -> Self {
        let (tx, _rx) = broadcast::channel(1000);
        Self {
            tx,
            subscribers: Mutex::new(HashMap::new()),
        }
    }

    /// Subscribe to events (in-process)
    pub fn subscribe<F>(&self, event_type: &str, callback: F) -> usize
    where
        F: Fn(&AppEvent) + Send + Sync + 'static,
    {
        let mut subs = self.subscribers.lock().unwrap();
        let vec = subs.entry(event_type.to_string()).or_default();
        let id = vec.len();
        vec.push(Box::new(callback));
        id
    }

    /// Unsubscribe
    pub fn unsubscribe(&self, event_type: &str, id: usize) {
        let mut subs = self.subscribers.lock().unwrap();
        if let Some(vec) = subs.get_mut(event_type) {
            if id < vec.len() {
                vec[id] = Box::new(|_| {});
            }
        }
    }

    /// Emit event to in-process subscribers
    pub fn emit(&self, event: AppEvent) {
        let event_type = event_type_name(&event);

        // Broadcast to tokio subscribers
        let _ = self.tx.send(event.clone());

        // Call in-process callbacks
        if let Ok(subs) = self.subscribers.lock() {
            if let Some(callbacks) = subs.get(&event_type) {
                for cb in callbacks {
                    cb(&event);
                }
            }
        }
    }

    /// Emit event to both in-process and Tauri frontend
    pub fn emit_to_all(&self, app: &AppHandle, event: AppEvent) {
        self.emit(event.clone());
        let event_name = event_type_name(&event);
        let _ = app.emit(&event_name, &event);
    }

    /// Get a broadcast receiver for async consumption
    pub fn receiver(&self) -> broadcast::Receiver<AppEvent> {
        self.tx.subscribe()
    }
}

fn event_type_name(event: &AppEvent) -> String {
    match event {
        AppEvent::NotchStateChanged { .. } => "notch_state_changed",
        AppEvent::NotchPageChanged { .. } => "notch_page_changed",
        AppEvent::NotchHover { .. } => "notch_hover",
        AppEvent::MediaStateChanged { .. } => "media_state_changed",
        AppEvent::MediaTrackChanged { .. } => "media_track_changed",
        AppEvent::MediaLyricsChanged { .. } => "media_lyrics_changed",
        AppEvent::FocusStateChanged { .. } => "focus_state_changed",
        AppEvent::FocusCompleted { .. } => "focus_completed",
        AppEvent::ShelfItemAdded { .. } => "shelf_item_added",
        AppEvent::ShelfItemRemoved { .. } => "shelf_item_removed",
        AppEvent::ShelfCleared { .. } => "shelf_cleared",
        AppEvent::ShelfItemPinned { .. } => "shelf_item_pinned",
        AppEvent::ClipboardChanged { .. } => "clipboard_changed",
        AppEvent::ClipboardCleared { .. } => "clipboard_cleared",
        AppEvent::TodoAdded { .. } => "todo_added",
        AppEvent::TodoUpdated { .. } => "todo_updated",
        AppEvent::TodoRemoved { .. } => "todo_removed",
        AppEvent::TodoToggled { .. } => "todo_toggled",
        AppEvent::TimerStateChanged { .. } => "timer_state_changed",
        AppEvent::TimerCompleted { .. } => "timer_completed",
        AppEvent::WaterStateChanged { .. } => "water_state_changed",
        AppEvent::WaterReminder { .. } => "water_reminder",
        AppEvent::VolumeChanged { .. } => "volume_changed",
        AppEvent::BrightnessChanged { .. } => "brightness_changed",
        AppEvent::BatteryChanged { .. } => "battery_changed",
        AppEvent::PowerChanged { .. } => "power_changed",
        AppEvent::NetworkChanged { .. } => "network_changed",
        AppEvent::AudioDeviceChanged { .. } => "audio_device_changed",
        AppEvent::MicCamChanged { .. } => "mic_cam_changed",
        AppEvent::NotificationPeek { .. } => "notification_peek",
        AppEvent::NotificationCleared { .. } => "notification_cleared",
        AppEvent::PhoneConnected { .. } => "phone_connected",
        AppEvent::PhoneDisconnected { .. } => "phone_disconnected",
        AppEvent::PhoneNotification { .. } => "phone_notification",
        AppEvent::PhoneCallIncoming { .. } => "phone_call_incoming",
        AppEvent::PhoneCallStateChanged { .. } => "phone_call_state_changed",
        AppEvent::PhoneBatteryChanged { .. } => "phone_battery_changed",
        AppEvent::PhoneAudioStateChanged { .. } => "phone_audio_state_changed",
        AppEvent::BudsStateChanged { .. } => "buds_state_changed",
        AppEvent::BudsBatteryChanged { .. } => "buds_battery_changed",
        AppEvent::BudsModeChanged { .. } => "buds_mode_changed",
        AppEvent::WeatherUpdated { .. } => "weather_updated",
        AppEvent::AgendaUpdated { .. } => "agenda_updated",
        AppEvent::MeetingReminder { .. } => "meeting_reminder",
        AppEvent::DDayUpdated { .. } => "dday_updated",
        AppEvent::SettingsChanged { .. } => "settings_changed",
        AppEvent::UpdateAvailable { .. } => "update_available",
        AppEvent::Toast { .. } => "toast",
        AppEvent::Error { .. } => "error",
    }.to_string()
}

/// Global event bus instance
use once_cell::sync::Lazy;
pub static EVENT_BUS: Lazy<EventBus> = Lazy::new(EventBus::new);

/// Convenience function to emit events
pub fn emit_event(event: AppEvent) {
    EVENT_BUS.emit(event);
}

pub fn emit_event_to_all(app: &AppHandle, event: AppEvent) {
    EVENT_BUS.emit_to_all(app, event);
}