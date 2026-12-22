//! Embedded database using Sled (key-value store)
//! Ported from Backup/backend/core/database.py

use crate::core::errors::AppError;
use crate::core::paths::DataPaths;
use serde::{Deserialize, Serialize};
use sled::{Db, Tree};

/// Database wrapper
pub struct Database {
    db: Db,
    settings_tree: Tree,
    shelf_tree: Tree,
    clipboard_tree: Tree,
    history_tree: Tree,
    pinboard_tree: Tree,
    todo_tree: Tree,
    water_tree: Tree,
    dday_tree: Tree,
    agenda_tree: Tree,
    shortcuts_tree: Tree,
    plugins_tree: Tree,
    lyrics_cache_tree: Tree,
    phone_apps_tree: Tree,
    snooze_tree: Tree,
    call_media_tree: Tree,
    mic_muted_tree: Tree,
}

impl Database {
    pub fn new(paths: &DataPaths) -> Result<Self, AppError> {
        let db_path = paths.db_dir();
        std::fs::create_dir_all(&db_path)?;

        let db = sled::open(&db_path)?;

        let settings_tree = db.open_tree("settings")?;
        let shelf_tree = db.open_tree("shelf")?;
        let clipboard_tree = db.open_tree("clipboard")?;
        let history_tree = db.open_tree("history")?;
        let pinboard_tree = db.open_tree("pinboard")?;
        let todo_tree = db.open_tree("todo")?;
        let water_tree = db.open_tree("water")?;
        let dday_tree = db.open_tree("dday")?;
        let agenda_tree = db.open_tree("agenda")?;
        let shortcuts_tree = db.open_tree("shortcuts")?;
        let plugins_tree = db.open_tree("plugins")?;
        let lyrics_cache_tree = db.open_tree("lyrics_cache")?;
        let phone_apps_tree = db.open_tree("phone_apps")?;
        let snooze_tree = db.open_tree("snooze")?;
        let call_media_tree = db.open_tree("call_media")?;
        let mic_muted_tree = db.open_tree("mic_muted")?;

        Ok(Self {
            db,
            settings_tree,
            shelf_tree,
            clipboard_tree,
            history_tree,
            pinboard_tree,
            todo_tree,
            water_tree,
            dday_tree,
            agenda_tree,
            shortcuts_tree,
            plugins_tree,
            lyrics_cache_tree,
            phone_apps_tree,
            snooze_tree,
            call_media_tree,
            mic_muted_tree,
        })
    }

    pub fn flush(&self) -> Result<(), AppError> {
        self.db.flush()?;
        Ok(())
    }

    // Settings
    pub fn set_setting(&self, key: &str, value: &[u8]) -> Result<(), AppError> {
        self.settings_tree.insert(key, value)?;
        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> Result<Option<Vec<u8>>, AppError> {
        Ok(self.settings_tree.get(key)?.map(|v| v.to_vec()))
    }

    // Shelf
    pub fn add_shelf_item(&self, item: &ShelfItem) -> Result<(), AppError> {
        let key = item.id.as_bytes();
        let value = bincode::serialize(item)?;
        self.shelf_tree.insert(key, value)?;
        Ok(())
    }

    pub fn get_shelf_item(&self, id: &str) -> Result<Option<ShelfItem>, AppError> {
        Ok(self.shelf_tree.get(id)?.map(|v| bincode::deserialize(&v)).transpose()?)
    }

    pub fn remove_shelf_item(&self, id: &str) -> Result<(), AppError> {
        self.shelf_tree.remove(id)?;
        Ok(())
    }

    pub fn clear_shelf(&self) -> Result<Vec<String>, AppError> {
        let mut removed = Vec::new();
        for entry in self.shelf_tree.iter() {
            let (key, _) = entry?;
            if let Ok(item) = bincode::deserialize::<ShelfItem>(&key) {
                if !item.pinned {
                    removed.push(item.id);
                }
            }
        }
        for id in &removed {
            self.shelf_tree.remove(id)?;
        }
        Ok(removed)
    }

    pub fn list_shelf(&self) -> Result<Vec<ShelfItem>, AppError> {
        let mut items = Vec::new();
        for entry in self.shelf_tree.iter() {
            let (_, value) = entry?;
            if let Ok(item) = bincode::deserialize::<ShelfItem>(&value) {
                items.push(item);
            }
        }
        Ok(items)
    }

    pub fn pin_shelf_item(&self, id: &str, pinned: bool) -> Result<(), AppError> {
        if let Some(mut item) = self.get_shelf_item(id)? {
            item.pinned = pinned;
            self.add_shelf_item(&item)?;
        }
        Ok(())
    }

    // Clipboard History
    pub fn add_history_item(&self, item: &HistoryItem) -> Result<(), AppError> {
        let key = item.id.as_bytes();
        let value = bincode::serialize(item)?;
        self.history_tree.insert(key, value)?;
        Ok(())
    }

    pub fn get_history_item(&self, id: &str) -> Result<Option<HistoryItem>, AppError> {
        Ok(self.history_tree.get(id)?.map(|v| bincode::deserialize(&v)).transpose()?)
    }

    pub fn list_history(&self, limit: usize) -> Result<Vec<HistoryItem>, AppError> {
        let mut items = Vec::new();
        for entry in self.history_tree.iter().rev() {
            if items.len() >= limit {
                break;
            }
            let (_, value) = entry?;
            if let Ok(item) = bincode::deserialize::<HistoryItem>(&value) {
                items.push(item);
            }
        }
        Ok(items)
    }

    pub fn clear_history(&self) -> Result<(), AppError> {
        self.history_tree.clear()?;
        Ok(())
    }

    pub fn remove_history_item(&self, id: &str) -> Result<(), AppError> {
        self.history_tree.remove(id)?;
        Ok(())
    }

    pub fn pin_history_item(&self, id: &str, pinned: bool) -> Result<(), AppError> {
        if let Some(mut item) = self.get_history_item(id)? {
            item.pinned = pinned;
            self.add_history_item(&item)?;
        }
        Ok(())
    }

    // Pinboard (for explicit pins like OCR hold)
    pub fn add_pinboard_item(&self, item: &PinboardItem) -> Result<(), AppError> {
        let key = item.id.as_bytes();
        let value = bincode::serialize(item)?;
        self.pinboard_tree.insert(key, value)?;
        Ok(())
    }

    pub fn list_pinboard(&self) -> Result<Vec<PinboardItem>, AppError> {
        let mut items = Vec::new();
        for entry in self.pinboard_tree.iter() {
            let (_, value) = entry?;
            if let Ok(item) = bincode::deserialize::<PinboardItem>(&value) {
                items.push(item);
            }
        }
        Ok(items)
    }

    pub fn clear_pinboard(&self) -> Result<(), AppError> {
        self.pinboard_tree.clear()?;
        Ok(())
    }

    // Todo
    pub fn add_todo(&self, item: &TodoItem) -> Result<(), AppError> {
        let key = item.id.as_bytes();
        let value = bincode::serialize(item)?;
        self.todo_tree.insert(key, value)?;
        Ok(())
    }

    pub fn update_todo(&self, item: &TodoItem) -> Result<(), AppError> {
        self.add_todo(item)
    }

    pub fn remove_todo(&self, id: &str) -> Result<(), AppError> {
        self.todo_tree.remove(id)?;
        Ok(())
    }

    pub fn list_todos(&self) -> Result<Vec<TodoItem>, AppError> {
        let mut items = Vec::new();
        for entry in self.todo_tree.iter() {
            let (_, value) = entry?;
            if let Ok(item) = bincode::deserialize::<TodoItem>(&value) {
                items.push(item);
            }
        }
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(items)
    }

    // Water
    pub fn set_water_state(&self, state: &WaterState) -> Result<(), AppError> {
        let value = bincode::serialize(state)?;
        self.water_tree.insert("state", value)?;
        Ok(())
    }

    pub fn get_water_state(&self) -> Result<Option<WaterState>, AppError> {
        Ok(self.water_tree.get("state")?.map(|v| bincode::deserialize(&v)).transpose()?)
    }

    // D-Day
    pub fn add_dday(&self, item: &DDayItem) -> Result<(), AppError> {
        let key = item.id.as_bytes();
        let value = bincode::serialize(item)?;
        self.dday_tree.insert(key, value)?;
        Ok(())
    }

    pub fn update_dday(&self, item: &DDayItem) -> Result<(), AppError> {
        self.add_dday(item)
    }

    pub fn remove_dday(&self, id: &str) -> Result<(), AppError> {
        self.dday_tree.remove(id)?;
        Ok(())
    }

    pub fn list_ddays(&self) -> Result<Vec<DDayItem>, AppError> {
        let mut items = Vec::new();
        for entry in self.dday_tree.iter() {
            let (_, value) = entry?;
            if let Ok(item) = bincode::deserialize::<DDayItem>(&value) {
                items.push(item);
            }
        }
        items.sort_by(|a, b| a.date.cmp(&b.date));
        Ok(items)
    }

    // Agenda
    pub fn set_agenda_events(&self, events: &[CalendarEvent]) -> Result<(), AppError> {
        let mut batch = sled::Batch::default();
        for event in events {
            let key = event.id.as_bytes();
            let value = bincode::serialize(event)?;
            batch.insert(key, value);
        }
        self.agenda_tree.apply_batch(batch)?;
        Ok(())
    }

    pub fn list_agenda_events(&self) -> Result<Vec<CalendarEvent>, AppError> {
        let mut items = Vec::new();
        for entry in self.agenda_tree.iter() {
            let (_, value) = entry?;
            if let Ok(item) = bincode::deserialize::<CalendarEvent>(&value) {
                items.push(item);
            }
        }
        items.sort_by(|a, b| a.start.cmp(&b.start));
        Ok(items)
    }

    // Shortcuts
    pub fn add_shortcut(&self, item: &ShortcutItem) -> Result<(), AppError> {
        let key = item.id.as_bytes();
        let value = bincode::serialize(item)?;
        self.shortcuts_tree.insert(key, value)?;
        Ok(())
    }

    pub fn update_shortcut(&self, item: &ShortcutItem) -> Result<(), AppError> {
        self.add_shortcut(item)
    }

    pub fn remove_shortcut(&self, id: &str) -> Result<(), AppError> {
        self.shortcuts_tree.remove(id)?;
        Ok(())
    }

    pub fn list_shortcuts(&self) -> Result<Vec<ShortcutItem>, AppError> {
        let mut items = Vec::new();
        for entry in self.shortcuts_tree.iter() {
            let (_, value) = entry?;
            if let Ok(item) = bincode::deserialize::<ShortcutItem>(&value) {
                items.push(item);
            }
        }
        Ok(items)
    }

    // Plugins
    pub fn set_plugin_enabled(&self, id: &str, enabled: bool) -> Result<(), AppError> {
        let key = id.as_bytes();
        let value = bincode::serialize(&enabled)?;
        self.plugins_tree.insert(key, value)?;
        Ok(())
    }

    pub fn get_plugin_enabled(&self, id: &str) -> Result<bool, AppError> {
        Ok(self.plugins_tree.get(id)?.map(|v| bincode::deserialize(&v)).transpose()?.unwrap_or(false))
    }

    pub fn list_enabled_plugins(&self) -> Result<Vec<String>, AppError> {
        let mut items = Vec::new();
        for entry in self.plugins_tree.iter() {
            let (key, value) = entry?;
            if let Ok(enabled) = bincode::deserialize::<bool>(&value) {
                if enabled {
                    if let Ok(id) = String::from_utf8(key.to_vec()) {
                        items.push(id);
                    }
                }
            }
        }
        Ok(items)
    }

    // Lyrics Cache
    pub fn cache_lyrics(&self, key: &str, lyrics: &LyricsData) -> Result<(), AppError> {
        let value = bincode::serialize(lyrics)?;
        self.lyrics_cache_tree.insert(key, value)?;
        Ok(())
    }

    pub fn get_cached_lyrics(&self, key: &str) -> Result<Option<LyricsData>, AppError> {
        Ok(self.lyrics_cache_tree.get(key)?.map(|v| bincode::deserialize(&v)).transpose()?)
    }

    // Phone Apps
    pub fn set_phone_app(&self, pkg: &str, app: &PhoneApp) -> Result<(), AppError> {
        let value = bincode::serialize(app)?;
        self.phone_apps_tree.insert(pkg, value)?;
        Ok(())
    }

    pub fn get_phone_app(&self, pkg: &str) -> Result<Option<PhoneApp>, AppError> {
        Ok(self.phone_apps_tree.get(pkg)?.map(|v| bincode::deserialize(&v)).transpose()?)
    }

    pub fn list_phone_apps(&self) -> Result<Vec<PhoneApp>, AppError> {
        let mut items = Vec::new();
        for entry in self.phone_apps_tree.iter() {
            let (_, value) = entry?;
            if let Ok(item) = bincode::deserialize::<PhoneApp>(&value) {
                items.push(item);
            }
        }
        Ok(items)
    }

    // Snooze
    pub fn set_snooze(&self, pkg: &str, until: u64) -> Result<(), AppError> {
        let value = bincode::serialize(&until)?;
        self.snooze_tree.insert(pkg, value)?;
        Ok(())
    }

    pub fn get_snooze(&self, pkg: &str) -> Result<Option<u64>, AppError> {
        Ok(self.snooze_tree.get(pkg)?.map(|v| bincode::deserialize(&v)).transpose()?)
    }

    pub fn remove_snooze(&self, pkg: &str) -> Result<(), AppError> {
        self.snooze_tree.remove(pkg)?;
        Ok(())
    }

    pub fn clear_expired_snoozes(&self, now: u64) -> Result<(), AppError> {
        let mut to_remove = Vec::new();
        for entry in self.snooze_tree.iter() {
            let (key, value) = entry?;
            if let Ok(until) = bincode::deserialize::<u64>(&value) {
                if until <= now {
                    to_remove.push(String::from_utf8(key.to_vec())?);
                }
            }
        }
        for pkg in to_remove {
            self.snooze_tree.remove(pkg)?;
        }
        Ok(())
    }

    // Call Media (volume ducking during calls)
    pub fn set_call_media(&self, key: &str, value: &CallMediaState) -> Result<(), AppError> {
        let val = bincode::serialize(value)?;
        self.call_media_tree.insert(key, val)?;
        Ok(())
    }

    pub fn get_call_media(&self, key: &str) -> Result<Option<CallMediaState>, AppError> {
        Ok(self.call_media_tree.get(key)?.map(|v| bincode::deserialize(&v)).transpose()?)
    }

    // Mic Muted
    pub fn set_mic_muted(&self, app: &str, muted: bool) -> Result<(), AppError> {
        let value = bincode::serialize(&muted)?;
        self.mic_muted_tree.insert(app, value)?;
        Ok(())
    }

    pub fn get_mic_muted(&self, app: &str) -> Result<bool, AppError> {
        Ok(self.mic_muted_tree.get(app)?.map(|v| bincode::deserialize(&v)).transpose()?.unwrap_or(false))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShelfItem {
    pub id: String,
    pub kind: String, // "file" | "text"
    pub text: String,
    pub source: String,
    pub pinned: bool,
    pub created_at: u64,
    pub thumbnail: Option<String>,
    pub size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryItem {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub source: String,
    pub created_at: u64,
    pub pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinboardItem {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub source: String,
    pub created_at: u64,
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
pub struct WaterState {
    pub enabled: bool,
    pub today_ml: u16,
    pub goal_ml: u16,
    pub bottle_ml: u16,
    pub last_drink: u64,
    pub next_reminder: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DDayItem {
    pub id: String,
    pub name: String,
    pub date: String,
    pub is_done: bool,
    pub from_calendar: bool,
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
pub struct ShortcutItem {
    pub id: String,
    pub name: String,
    pub target: String,
    pub args: String,
    pub icon: String,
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
pub struct PhoneApp {
    pub pkg: String,
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CallMediaState {
    pub app: String,
    pub volume: f32,
    pub muted: bool,
    pub original_volume: f32,
}