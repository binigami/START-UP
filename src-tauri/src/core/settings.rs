//! Typed settings system with defaults, validation, and migration.
//! Ported from Demo-UI/settings_schema.js + Backup/backend/core/settings_store.py

use crate::core::paths::DataPaths;
use crate::core::errors::SettingsError;
use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

pub const SETTINGS_FILE: &str = "settings.toml";
pub const SETTINGS_VERSION: u32 = 1;

/// Global settings instance
pub static SETTINGS: Lazy<Arc<RwLock<Settings>>> = Lazy::new(|| {
    Arc::new(RwLock::new(Settings::default()))
});

/// Main settings struct — mirrors Demo-UI/settings_schema.js sections
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub language: String,

    // General
    pub launch_at_startup: bool,
    pub slim_on_maximized: bool,
    pub default_open_tab: String,
    pub fullscreen_mode: String,
    pub hide_in_games: bool,
    pub game_always: String,
    pub game_never: String,

    // Accessibility
    pub text_size: String,
    pub higher_contrast: String,
    pub reduce_motion: String,
    pub keep_notices_longer: bool,

    // Appearance
    pub theme: String,
    pub glass_notch: String,
    pub glass_strength: u8,
    pub glass_clear: u8,
    pub glass_fps: u8,
    pub capture_notch: String,
    pub notch_style: String,
    pub slim_notch: bool,
    pub compact: bool,
    pub compact_clock: bool,
    pub ui_scale: u8,
    pub satellite: String,

    // Position
    pub monitor: u32,
    pub notch_pos: i8,
    pub island_x: i32,
    pub island_y: i32,
    pub orb_x: i32,
    pub orb_y: i32,
    pub edge_margin_px: u8,

    // Interaction
    pub hidden_until_hover: bool,
    pub open_delay_ms: u16,
    pub reverse_scroll: bool,
    pub animation_speed: String,
    pub hover_delay: u16,
    pub collapse_delay: u16,
    pub idle_min: u8,
    pub auto_close_enabled: bool,
    pub auto_close_sec: f32,
    pub pinned_tools: Vec<String>,
    pub media_progress_style: String,

    // Live notices
    pub hud_volume: bool,
    pub hud_brightness: bool,
    pub hud_battery: bool,

    // Animation
    pub anim_preset: String,
    pub anim_speed: u8,
    pub bounce: u8,
    pub entrance: bool,
    pub page_anim: String,
    pub anim_off: bool,
    pub set_anim: bool,
    pub set_anim_speed: u8,

    // Tabs
    pub tab_order: String,
    pub tab_hidden: String,
    pub tab_dock: bool,
    pub tab_dock_delay: u16,
    pub tab_dock_leave: u16,
    pub tab_dock_margin: u8,
    pub phone_buttons: String,
    pub power_buttons: String,
    pub sys_buttons: String,

    // Satellite widgets
    pub sat_dday: bool,
    pub sat_weather: bool,
    pub sat_perf_cpu: bool,
    pub sat_perf_mem: bool,
    pub sat_perf_gpu: bool,
    pub sat_perf_net: bool,
    pub sat_phone_batt: bool,
    pub sat_phone_missed: bool,

    // Media & Lyrics
    pub lyrics_on: bool,
    pub word_sync: bool,
    pub lyric_size: u8,
    pub lyric_offset: i16,
    pub lyric_glow: bool,
    pub visualizer: bool,
    pub viz_gain: u8,
    pub art_glow: bool,
    pub glow_strength: u8,
    pub notify_track: bool,
    pub media_keys: bool,
    pub up_next: bool,
    pub up_next_sec: u8,
    pub smtc_on: bool,
    pub media_priority: String,
    pub ext_lyrics: bool,
    pub ext_apple: bool,
    pub ext_netease: bool,
    pub ext_lrclib: bool,

    // Notifications
    pub notify_volume: bool,
    pub notify_brightness: bool,
    pub notify_power: bool,
    pub notify_battery_low: bool,
    pub notify_net: bool,
    pub notify_audio_device: bool,
    pub mic_cam_dot: bool,
    pub mic_cam_hide: String,
    pub notify_caps: bool,
    pub notify_num: bool,
    pub notify_scroll: bool,
    pub notify_insert: bool,
    pub notify_lang: bool,
    pub notify_buds: bool,
    pub notify_buds_low: bool,
    pub notify_buds_alert: bool,
    pub notify_bt_low: bool,
    pub peek_dur: u16,
    pub sound: bool,
    pub sound_type: String,
    pub sound_system: String,
    pub sound_volume: u8,
    pub sound_file: String,
    pub win_notify: bool,
    pub win_notify_ignore: String,

    // Tools
    pub timer_ring: bool,
    pub timer_ringtone: String,
    pub shelf_preset_kb: String,
    pub shelf_auto_copy: bool,
    pub ocr_auto_copy: bool,
    pub pin_default_opacity: u8,
    pub eyedropper_hotkey: String,
    pub snip_hotkey: String,
    pub clipboard_limit: u16,
    pub clipboard_filter_sensitive: bool,
    pub clipboard_on: bool,

    // Calendar
    pub calendar_url: String,
    pub calendar_remind_min: u8,
    pub meeting_join: bool,
    pub agenda_view: String,
    pub week_start: String,

    // D-Day
    pub ddays: Vec<DDayItem>,

    // Weather
    pub weather_locate: bool,
    pub weather_city: String,
    pub weather_lat: f64,
    pub weather_lon: f64,
    pub weather_unit: String,

    // Dalu Link (Phone)
    pub link_on: bool,
    pub link_bt: bool,
    pub presence_lock: bool,
    pub link_relay_on: bool,
    pub link_relay: String,
    pub link_pc_call: bool,
    pub link_pc_call_auto: bool,
    pub pc_call_mic: String,
    pub phone_call_media: String,
    pub link_bt_audio: bool,
    pub phone_notify: bool,
    pub phone_notify_mode: String,
    pub phone_notify_quiet: bool,
    pub phone_notify_off: String,
    pub phone_notify_on: String,
    pub phone_media: bool,
    pub phone_lyric_offset: i16,
    pub btaudio_auto_delay: bool,
    pub link_file_auto: bool,
    pub link_new_photo: bool,
    pub link_clip_push: bool,
    pub link_clip_pull: bool,
    pub link_mirror: bool,
    pub link_mirror_control: bool,

    // Focus / Pomodoro
    pub focus_dnd: bool,
    pub focus_min: u8,
    pub break_min: u8,

    // Water
    pub water_enabled: bool,
    pub goal_ml: u16,
    pub bottle_ml: u16,
    pub interval_min: u16,
    pub start_hour: u8,
    pub end_hour: u8,

    // To-Do
    pub todo_remind: bool,
    pub todo_lead_min: u8,
    pub snooze_min: u8,

    // Buds
    pub buds_watch: bool,
    pub buds_low_pct: u8,
    pub bt_devices: bool,
    pub airpods_scan: bool,

    // Plugins
    pub plugins_enabled: String,

    // Launcher shortcuts
    pub shortcuts: Vec<ShortcutItem>,

    // Update
    pub update_check: bool,
    pub whats_new_notify: bool,

    // Clock
    pub clock_24: bool,
    pub clock_seconds: bool,

    // Performance
    pub perf_enabled: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            language: "ko".into(),

            // General
            launch_at_startup: false,
            slim_on_maximized: true,
            default_open_tab: "Last tab".into(),
            fullscreen_mode: "yield".into(),
            hide_in_games: true,
            game_always: "".into(),
            game_never: "".into(),

            // Accessibility
            text_size: "Same as Windows".into(),
            higher_contrast: "Same as Windows".into(),
            reduce_motion: "Same as Windows".into(),
            keep_notices_longer: false,

            // Appearance
            theme: "black".into(),
            glass_notch: "controls".into(),
            glass_strength: 100,
            glass_clear: 50,
            glass_fps: 60,
            capture_notch: "show".into(),
            notch_style: "normal".into(),
            slim_notch: false,
            compact: false,
            compact_clock: true,
            ui_scale: 100,
            satellite: "full".into(),

            // Position
            monitor: 0,
            notch_pos: 0,
            island_x: 0,
            island_y: 180,
            orb_x: 80,
            orb_y: 180,
            edge_margin_px: 0,

            // Interaction
            hidden_until_hover: false,
            open_delay_ms: 85,
            reverse_scroll: false,
            animation_speed: "Normal".into(),
            hover_delay: 0,
            collapse_delay: 850,
            idle_min: 2,
            auto_close_enabled: true,
            auto_close_sec: 3.0,
            pinned_tools: vec!["Shelf".into(), "Media".into(), "Focus".into(), "Notes".into()],
            media_progress_style: "Wave Bar".into(),

            // Live notices
            hud_volume: true,
            hud_brightness: true,
            hud_battery: true,

            // Animation
            anim_preset: "normal".into(),
            anim_speed: 100,
            bounce: 100,
            entrance: true,
            page_anim: "slide".into(),
            anim_off: false,
            set_anim: true,
            set_anim_speed: 100,

            // Tabs
            tab_order: "music,pomo,timer,water,shelf,todo,clip,agenda,launcher,sys,power,perf,weather,phone,plugins,buds".into(),
            tab_hidden: "".into(),
            tab_dock: true,
            tab_dock_delay: 130,
            tab_dock_leave: 260,
            tab_dock_margin: 10,
            phone_buttons: "".into(),
            power_buttons: "".into(),
            sys_buttons: "".into(),

            // Satellite widgets
            sat_dday: false,
            sat_weather: false,
            sat_perf_cpu: false,
            sat_perf_mem: false,
            sat_perf_gpu: false,
            sat_perf_net: false,
            sat_phone_batt: false,
            sat_phone_missed: false,

            // Media & Lyrics
            lyrics_on: true,
            word_sync: true,
            lyric_size: 100,
            lyric_offset: 0,
            lyric_glow: true,
            visualizer: true,
            viz_gain: 100,
            art_glow: true,
            glow_strength: 100,
            notify_track: true,
            media_keys: true,
            up_next: true,
            up_next_sec: 12,
            smtc_on: true,
            media_priority: "auto".into(),
            ext_lyrics: true,
            ext_apple: true,
            ext_netease: true,
            ext_lrclib: true,

            // Notifications
            notify_volume: true,
            notify_brightness: true,
            notify_power: true,
            notify_battery_low: true,
            notify_net: true,
            notify_audio_device: true,
            mic_cam_dot: true,
            mic_cam_hide: "".into(),
            notify_caps: true,
            notify_num: true,
            notify_scroll: true,
            notify_insert: true,
            notify_lang: true,
            notify_buds: true,
            notify_buds_low: true,
            notify_buds_alert: true,
            notify_bt_low: true,
            peek_dur: 3200,
            sound: true,
            sound_type: "system".into(),
            sound_system: "Windows Proximity Notification.wav".into(),
            sound_volume: 80,
            sound_file: "".into(),
            win_notify: false,
            win_notify_ignore: "".into(),

            // Tools
            timer_ring: true,
            timer_ringtone: "builtin".into(),
            shelf_preset_kb: "2 MB".into(),
            shelf_auto_copy: true,
            ocr_auto_copy: true,
            pin_default_opacity: 95,
            eyedropper_hotkey: "Alt+Shift+E".into(),
            snip_hotkey: "Alt+Shift+A".into(),
            clipboard_limit: 50,
            clipboard_filter_sensitive: true,
            clipboard_on: false,

            // Calendar
            calendar_url: "".into(),
            calendar_remind_min: 10,
            meeting_join: true,
            agenda_view: "list".into(),
            week_start: "sun".into(),

            // D-Day
            ddays: vec![],

            // Weather
            weather_locate: true,
            weather_city: "".into(),
            weather_lat: 0.0,
            weather_lon: 0.0,
            weather_unit: "c".into(),

            // Dalu Link (Phone)
            link_on: false,
            link_bt: true,
            presence_lock: false,
            link_relay_on: false,
            link_relay: "".into(),
            link_pc_call: false,
            link_pc_call_auto: true,
            pc_call_mic: "".into(),
            phone_call_media: "duck".into(),
            link_bt_audio: false,
            phone_notify: true,
            phone_notify_mode: "all".into(),
            phone_notify_quiet: false,
            phone_notify_off: "".into(),
            phone_notify_on: "".into(),
            phone_media: false,
            phone_lyric_offset: 0,
            btaudio_auto_delay: true,
            link_file_auto: true,
            link_new_photo: true,
            link_clip_push: true,
            link_clip_pull: true,
            link_mirror: false,
            link_mirror_control: false,

            // Focus / Pomodoro
            focus_dnd: true,
            focus_min: 25,
            break_min: 5,

            // Water
            water_enabled: true,
            goal_ml: 2000,
            bottle_ml: 250,
            interval_min: 60,
            start_hour: 9,
            end_hour: 21,

            // To-Do
            todo_remind: true,
            todo_lead_min: 0,
            snooze_min: 10,

            // Buds
            buds_watch: true,
            buds_low_pct: 20,
            bt_devices: true,
            airpods_scan: false,

            // Plugins
            plugins_enabled: "".into(),

            // Launcher shortcuts
            shortcuts: vec![],

            // Update
            update_check: true,
            whats_new_notify: true,

            // Clock
            clock_24: true,
            clock_seconds: false,

            // Performance
            perf_enabled: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DDayItem {
    pub id: String,
    pub name: String,
    pub date: String, // YYYY-MM-DD
    pub is_done: bool,
    pub from_calendar: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutItem {
    pub id: String,
    pub name: String,
    pub target: String,
    pub args: String,
    pub icon: String,
}

impl Settings {
    /// Load settings from disk, migrating if needed
    pub fn load(paths: &DataPaths) -> Result<Self, SettingsError> {
        let file = paths.settings_file();
        if file.exists() {
            let content = std::fs::read_to_string(&file)?;
            let mut settings: Settings = toml::from_str(&content)?;
            settings.migrate();
            Ok(settings)
        } else {
            Ok(Self::default())
        }
    }

    /// Save settings to disk
    pub fn save(&self, paths: &DataPaths) -> Result<(), SettingsError> {
        let file = paths.settings_file();
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(self)?;
        std::fs::write(file, content)?;
        Ok(())
    }

    /// Apply migrations from older versions
    fn migrate(&mut self) {
        if self.version < SETTINGS_VERSION {
            // Future migrations go here
            self.version = SETTINGS_VERSION;
        }
    }

    /// Get a setting by path (dot notation)
    pub fn get(&self, path: &str) -> Option<serde_json::Value> {
        let value = serde_json::to_value(self).ok()?;
        get_json_path(&value, path)
    }

    /// Set a setting by path (dot notation)
    pub fn set(&mut self, path: &str, value: serde_json::Value) -> Result<(), SettingsError> {
        let mut map = serde_json::to_value(&*self)
            .map_err(|e| SettingsError::Serialization(e.to_string()))?
            .as_object_mut()
            .ok_or_else(|| SettingsError::InvalidPath(path.into()))?
            .clone();

        set_json_path(&mut map, path, value)?;

        *self = serde_json::from_value(serde_json::Value::Object(map))
            .map_err(|e| SettingsError::Serialization(e.to_string()))?;
        Ok(())
    }

    /// Patch multiple settings at once
    pub fn patch(&mut self, patches: HashMap<String, serde_json::Value>) -> Result<(), SettingsError> {
        for (path, value) in patches {
            self.set(&path, value)?;
        }
        Ok(())
    }

    /// Reset to defaults
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Export settings (excluding sensitive data)
    pub fn export(&self) -> Result<String, SettingsError> {
        let mut export = self.clone();
        // Remove sensitive fields
        export.sound_file = "".into();
        export.calendar_url = "".into();
        export.link_relay = "".into();
        export.timer_ringtone = "builtin".into();
        Ok(toml::to_string_pretty(&export)?)
    }

    /// Import settings (merge with current)
    pub fn import(&mut self, content: &str) -> Result<(), SettingsError> {
        let imported: Settings = toml::from_str(content)?;
        // Merge: keep current values for fields not in import
        let current = serde_json::to_value(&*self)
            .map_err(|e| SettingsError::Serialization(e.to_string()))?;
        let import_val = serde_json::to_value(imported)
            .map_err(|e| SettingsError::Serialization(e.to_string()))?;
        let merged = merge_json(current, import_val);
        *self = serde_json::from_value(merged)
            .map_err(|e| SettingsError::Serialization(e.to_string()))?;
        Ok(())
    }
}

fn get_json_path(value: &serde_json::Value, path: &str) -> Option<serde_json::Value> {
    let parts: Vec<&str> = path.split('.').collect();
    let mut current = value;
    for part in parts {
        current = current.get(part)?;
    }
    Some(current.clone())
}

fn set_json_path(map: &mut serde_json::Map<String, serde_json::Value>, path: &str, value: serde_json::Value) -> Result<(), SettingsError> {
    let parts: Vec<&str> = path.split('.').collect();
    let mut current = map;
    for (i, part) in parts.iter().enumerate() {
        if i == parts.len() - 1 {
            current.insert(part.to_string(), value);
            return Ok(());
        }
        current = current
            .get_mut(*part)
            .and_then(|v| v.as_object_mut())
            .ok_or_else(|| SettingsError::InvalidPath(path.into()))?;
    }
    Ok(())
}

fn merge_json(current: serde_json::Value, import: serde_json::Value) -> serde_json::Value {
    match (current, import) {
        (serde_json::Value::Object(mut cur), serde_json::Value::Object(imp)) => {
            for (k, v) in imp {
                if let Some(cur_v) = cur.get_mut(&k) {
                    *cur_v = merge_json(cur_v.clone(), v);
                } else {
                    cur.insert(k, v);
                }
            }
            serde_json::Value::Object(cur)
        }
        (_, imp) => imp,
    }
}

/// Global settings accessor
pub fn get_settings() -> Arc<RwLock<Settings>> {
    SETTINGS.clone()
}

pub fn init_settings(paths: &DataPaths) -> Result<(), SettingsError> {
    let loaded = Settings::load(paths)?;
    *SETTINGS.write().unwrap() = loaded;
    Ok(())
}