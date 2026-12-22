//! Application state - holds shared resources

use crate::core::database::Database;
use crate::core::event_bus::EventBus;
use crate::core::paths::DataPaths;
use std::sync::Arc;

/// Application state that gets managed by Tauri
#[derive(Clone)]
pub struct AppState {
    pub database: Arc<Database>,
    pub event_bus: Arc<EventBus>,
    pub paths: DataPaths,
}

impl AppState {
    /// Create new app state from managed resources
    pub fn new(db: Database, paths: DataPaths) -> Self {
        Self {
            database: Arc::new(db),
            event_bus: Arc::new(EventBus::new()),
            paths,
        }
    }
}