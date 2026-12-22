now when i open the 
 notch make the sytem controls and also Demo
 se this notch when it expands bottom there are dots type i hover hon them they shoe me icon o phone files clipborad etc add same to sam e that and aslo apply that in the sytem setting in my rust sytem and evrythign should work and smoth as fuck adn ui Demo-UI
 from here tyr and aniamtiosn aslo work now and they should contorll what are they made for an dwork on evrythign latpot# Implementation Plan: Start Up Notch Tauri Project

## Executive Summary

This plan details the migration of feature parity from the Python backend (Backup/backend) to the Rust/Tauri implementation (src-tauri/) and the alignment of the UI (public/) with the Demo-UI reference implementation.

## Current State Analysis

### Rust/Tauri Backend - Implemented
- **Core structure**: Basic Tauri 2 app with settings, database (Sled), event bus
- **Notch window**: Fixed transparent canvas with Win32 region clipping
- **Settings**: Full settings system with defaults, validation, migration
- **Database types**: ShelfItem, HistoryItem, TodoItem, WaterState, DDayItem, CalendarEvent, ShortcutItem

### Rust/Tauri Backend - Partially Implemented (TODO comments)
- Media commands (audio_mixer, media_hud)
- Focus timer
- Shelf memory
- Clipboard history
- File transformer
- Timer
- Todo
- Water
- System monitoring
- Phone link
- Buds
- Weather
- Agenda
- Launcher
- Performance
- Notifications

### Python Reference (Backup/backend/modules/) - Complete Implementation
1. **media_hud.py** - Audio control, playback, lyrics (420 lines)
2. **focus_timer.py** - Pomodoro timer with system glance (190 lines)
3. **shelf_memory.py** - Clipboard history and file holding (108 lines)
4. **clipboard_history.py** - Record and copy clipboard items (40 lines)
5. **file_transformer.py** - PDF/image compress/convert (130 lines)
6. **scratchpad.py** - Draft notes with snippets (138 lines)
7. **audio_mixer.py** - Per-app volume mixer (183 lines)

## Implementation Roadmap

### Phase 1: Core Event Bus & Types (Estimated: 2-3 days)

**Files to modify/create:**
- `src-tauri/src/core/event_bus.rs` - Already has typed events, needs sync with Python events
- `src-tauri/src/core/database.rs` - Already has database types
- `src-tauri/src/features/mod.rs` - Add new feature modules

**Dependencies: None**

**Tasks:**
1. Extend EventBus types to match Python events (scratchpad, file.transform, etc.)
2. Add database operations for scratchpad_notes and pinned_snippets tables
3. Create feature module registry pattern

### Phase 2: Media Features (Estimated: 4-5 days)

**Files to create:**
- `src-tauri/src/features/media.rs` - Media HUD module
- `src-tauri/src/features/audio.rs` - Audio mixer module
- `src-tauri/src/services/media_worker.rs` - Media session monitoring

**Files to modify:**
- `src-tauri/src/commands/audio.rs` - Implement audio mixer commands
- `src-tauri/src/commands/media.rs` - Implement media HUD commands
- `src-tauri/src/lib.rs` - Register new commands

**Dependencies:** Phase 1, Windows Audio APIs

**Key Implementation Patterns from Demo:**
- Media session state with playback position, duration, seek
- Volume slider with mute toggle
- Ambient effects for playing media
- Lyrics timeline with synced and unsynced modes
- Source switching (Spotify, YouTube, etc.)

### Phase 3: Focus Timer (Estimated: 2 days)

**Files to create:**
- `src-tauri/src/features/focus.rs` - Focus timer module

**Files to modify:**
- `src-tauri/src/events.rs` - Add focus timer events (if needed)

**Dependencies:** Phase 1

**Key Features:**
- Pomodoro timer (25 min focus, 5 min break)
- System glance (battery, RAM, CPU, network)
- Desktop notification on completion
- Configurable duration presets

### Phase 4: Shelf & Clipboard (Estimated: 3 days)

**Files to create:**
- `src-tauri/src/features/shelf.rs` - Shelf memory module
- `src-tauri/src/features/clipboard.rs` - Clipboard history module
- `src-tauri/src/core/clipboard.rs` - Windows clipboard access

**Files to modify:**
- `src-tauri/src/database.rs` - Add scratchpad tables

**Dependencies:** Phase 1

**Key Features:**
- Clipboard history with pin/copy commands
- File holding in staging directory
- Shelf management (add, remove, pin, clear)
- Drag-and-drop file handling

### Phase 5: File Transformer (Estimated: 3 days)

**Files to create:**
- `src-tauri/src/features/file_transformer.rs` - File transformer module
- `src-tauri/src/workers/pdf_worker.rs` - PDF processing
- `src-tauri/src/workers/image_worker.rs` - Image conversion

**Files to modify:**
- `src-tauri/Cargo.toml` - Add image processing dependencies

**Dependencies:** Phase 1

**Key Features:**
- PDF compression and merging
- Image format conversion (PNG, JPEG, WebP, etc.)
- Target byte limits (e.g., 500KB for email)
- Auto-copy to clipboard after transform

### Phase 6: Timer & Todo (Estimated: 2 days)

**Files to create:**
- `src-tauri/src/features/timer.rs` - Timer/stopwatch module
- `src-tauri/src/features/todo.rs` - Todo list module

**Dependencies:** Phase 1

### Phase 7: Water Tracker (Estimated: 1 day)

**Files to create:**
- `src-tauri/src/features/water.rs` - Water intake tracker

**Dependencies:** Phase 1

### Phase 8: System Features (Estimated: 3 days)

**Files to create:**
- `src-tauri/src/features/system.rs` - System monitoring
- `src-tauri/src/features/power.rs` - Power management
- `src-tauri/src/features/weather.rs` - Weather data
- `src-tauri/src/features/agenda.rs` - Calendar integration

**Dependencies:** Phase 1

### Phase 9: UI Implementation (Estimated: 5-7 days)

**Files to create/modify:**
- `public/index.html` - Already has structure, needs refinement
- `public/island.css` - Port from Demo-UI
- `public/glass.js` - Lens effect implementation
- `public/main.js` - JavaScript logic

**Key UI Patterns from Demo-UI:**
- CSS animations with spring physics (`--spring`, `--spring-hard`)
- Glass effect with mask-image for notch shape
- Color properties from album art
- Progress rings and animated elements
- Context menu with right-click (openSettings, showToast, etc.)
- Wheel/pointer gestures for navigation
- Page dots navigation
- Double-click pin toggle

**UI Layers (from index.html):**
1. `l-idle` - Clock display
2. `l-player` - Media player controls
3. `l-peek` - Notification peek
4. `l-pomo` - Focus timer
5. `l-water` - Water intake
6. `l-shelf` - Shelf/memory
7. `l-todo` - Todo list
8. `l-timer` - Timer/stopwatch
9. `l-clip` - Clipboard history
10. `l-agenda` - Calendar events
11. `l-launcher` - App launcher
12. `l-sys` - System controls
13. `l-power` - Power options
14. `l-phone` - Phone link
15. `l-perf` - Performance monitor
16. `l-weather` - Weather display
17. `l-plugins` - Plugins panel
18. `l-buds` - Earbuds status
19. `l-notifications` - Notification center

### Phase 10: Context Menu & Interactions (Estimated: 2 days)

**Files to modify:**
- `public/index.html` - Context menu element
- `public/main.js` - Event handlers

**Features:**
- Right-click context menu
- Settings option (menuSettings -> open_settings())
- Click-through toggle
- Slim notch mode toggle
- Tabs configuration
- Exit app

## Detailed Task Breakdown

### Media HUD Module (Rust)

```rust
// src-tauri/src/features/media.rs
pub struct MediaHud {
    state: MediaState,
    sessions: Vec<MediaSession>,
    channel: Option<Sender>,
}

impl MediaHud {
    pub fn get_state(&self) -> MediaState;
    pub fn set_volume(&self, percent: u8);
    pub fn toggle_mute(&self);
    pub fn select_session(&self, app_id: &str);
    pub fn play_pause(&self);
    pub fn next_track(&self);
    pub fn previous_track(&self);
    pub fn seek(&self, position: f64);
    pub fn set_loop(&self, enabled: bool);
    pub fn set_repeat(&self, mode: &str);
    pub fn refresh(&self);
}
```

### Audio Mixer Module (Rust)

```rust
// src-tauri/src/features/audio.rs
pub struct AudioMixer {
    sessions: Vec<AudioSession>,
    devices: Vec<AudioDevice>,
    master_volume: u8,
    master_muted: bool,
}

impl AudioMixer {
    pub fn get_sessions(&self) -> Vec<AudioSession>;
    pub fn set_session_volume(&self, session_id: u32, volume: u8);
    pub fn set_session_mute(&self, session_id: u32, muted: bool);
    pub fn set_master_volume(&self, volume: u8);
    pub fn toggle_master_mute(&self);
    pub fn set_default_device(&self, device_id: &str);
}
```

### Focus Timer Module (Rust)

```rust
// src-tauri/src/features/focus.rs
pub struct FocusTimer {
    phase: TimerPhase,
    remaining: u32,
    total: u32,
    status: TimerStatus,
    deadline: Option<Instant>,
}

#[derive(Clone, Copy)]
pub enum TimerPhase {
    Focus,
    Break,
    LongBreak,
}

#[derive(Clone, Copy)]
pub enum TimerStatus {
    Idle,
    Running,
    Paused,
    Completed,
}
```

### Shelf Memory Module (Rust)

```rust
// src-tauri/src/features/shelf.rs
pub struct ShelfMemory {
    items: Vec<ShelfItem>,
    clipboard_sequence: u64,
}

impl ShelfMemory {
    pub fn hold(&mut self, paths: Vec<PathBuf>) -> Vec<ShelfItem>;
    pub fn copy(&self, item: &ShelfItem) -> bool;
    pub fn pin(&mut self, id: &str);
    pub fn remove(&mut self, id: &str);
    pub fn clear_unpinned(&mut self);
}
```

## Estimated Total Effort

| Phase | Duration | Lines of Code (Rust) |
|-------|----------|---------------------|
| Phase 1 | 3 days | 200+ |
| Phase 2 | 5 days | 500+ |
| Phase 3 | 2 days | 200+ |
| Phase 4 | 3 days | 300+ |
| Phase 5 | 3 days | 350+ |
| Phase 6 | 2 days | 150+ |
| Phase 7 | 1 day | 100+ |
| Phase 8 | 3 days | 300+ |
| Phase 9 | 7 days | 2000+ (UI) |
| Phase 10 | 2 days | 300+ |
| **Total** | **31 days** | **~4500 Rust + 2000 UI** |

## Key Implementation Patterns

### 1. Event-Driven Architecture
```rust
// Pattern: Event -> Handler -> Database -> Event Bus -> UI
EVENT_BUS.publish("media.state_changed", media_state);
EVENT_BUS.subscribe("focus.timer.start", |payload| { ... });
```

### 2. Module Capabilities
```rust
// Pattern: Module declares what events it handles
struct ModuleCapabilities {
    name: String,
    topics: Vec<String>,
    accepts_drops: bool,
    accepted_extensions: HashSet<String>,
}
```

### 3. Spring Physics Animation
```css
/* From island.css */
:root {
  --spring: cubic-bezier(0.34, 1.32, 0.5, 1);
  --spring-hard: cubic-bezier(0.34, 1.56, 0.64, 1);
}
```

### 4. Glass Effect
```css
/* From glass.js pattern */
.backdrop-filter: blur(1.2px) url(#filter) saturate(1.5);
-webkit-backdrop-filter: blur(1.2px) url(#filter) saturate(1.5);
```

### 5. Notch Shape Mask
```css
/* From island.css */
-webkit-mask-image:
  linear-gradient(#000 0 0),
  radial-gradient(circle at 0 0, #000 ..., transparent ...),
  /* ... more radial gradients for ears */
```

## Priority Order for MVP

1. **Notch + Clock** (Already implemented)
2. **Media HUD** - Core functionality
3. **Focus Timer** - Pomodoro pattern
4. **Shelf/Memory** - File holding
5. **Clipboard History** - Record and manage
6. **Context Menu** - UI interaction
7. **Page Navigation** - Dots, wheel

## Testing Strategy

1. **Unit Tests**: Each module's state transitions
2. **Integration Tests**: Event flow through bus
3. **UI Tests**: Hover expand, double-click pin
4. **Performance Tests**: Memory usage < 65MB idle

## Risk Mitigation

1. **Windows API Stability**: Use tauri::invoke for all system calls
2. **Clipboard Access**: Use Tauri built-in clipboard-manager feature
3. **Audio Sessions**: Use Windows Core Audio APIs via windows crate
4. **PDF Processing**: Use lopdf for pure Rust, pdfium-render for advanced features
5. **OCR**: Use tesseract crate with proper error handling

## Next Actions

1. Create feature module templates in `src-tauri/src/features/`
2. Implement missing database tables for scratchpad
3. Create media worker subprocess for media session monitoring
4. Port CSS animations from Demo-UI to public/island.css
5. Implement context menu event handlers