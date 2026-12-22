//! Application configuration constants
//! Ported from Backup/backend/core/config.py

pub const APP_NAME: &str = "Start Up Notch";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const APP_IDENTIFIER: &str = "com.startup.notch";

// Window dimensions
pub const CANVAS_W: f64 = 520.0;
pub const CANVAS_H: f64 = 190.0;
pub const EXPANDED_WIDTH: f64 = 1040.0;
pub const EXPANDED_HEIGHT: f64 = 360.0;
pub const NOTCH_WIDTH: f64 = 300.0;
pub const NOTCH_HEIGHT: f64 = 32.0;

// Polling intervals
pub const POLL_INTERVAL_MS: u64 = 250;
pub const POLL_BOOST_INTERVAL_MS: u64 = 60;
pub const BOOST_SECONDS: f64 = 2.0;
pub const MISS_LIMIT: u32 = 3;

// Lyrics
pub const LYRICS_RETRY_DELAYS: &[f64] = &[0.0, 0.5, 1.0, 2.0, 3.0, 5.0, 8.0, 10.0];
pub const LYRICS_SHOW_NONE_AFTER: u32 = 5;
pub const LYRICS_SLOW_DELAY: u64 = 20;
pub const LYRICS_SLOW_RETRIES: u32 = 6;
pub const LYRICS_SLOW_RETRIES_NF: u32 = 2;
pub const LYRICS_PEEK_SEC: f64 = 1.0;

// External lyrics
pub const EXTERNAL_LYRICS_DELAYS: &[f64] = &[0.0, 3.0, 10.0];

// Presence
pub const PRESENCE_AWAY_SEC: u64 = 30;
pub const PRESENCE_LOCK_SEC: u64 = 10;

// Meeting lead time
pub const MEETING_LEAD_SEC: u64 = 180;

// Call media
pub const CALL_DUCK_FACTOR: f32 = 0.2;
pub const CALL_DUCK_SKIP: &[&str] = &[
    "discord", "kakao", "zoom", "teams", "slack", "telegram",
    "skype", "line", "pythonw", "dalu", "yourphone", "phone link", "msedgewebview2"
];

// File limits
pub const THUMB_MAX_SOURCE: u64 = 300 * 1024 * 1024; // 300 MB
pub const DATA_MAX_BYTES: u64 = 2 * 1024 * 1024; // 2 MB
pub const LOG_MAX_BYTES: u64 = 1024 * 1024; // 1 MB

// First run hidden tabs
pub const FIRST_RUN_HIDDEN_TABS: &str = "pomo,water,todo,clip,agenda,launcher,perf,plugins,buds";

// Event queue
pub const EVENT_QUEUE_MAX: usize = 100;

// Thumbnail extensions
pub const THUMB_EXTS: &[&str] = &[".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp"];

// Notch states (matching Demo-UI)
pub const NOTCH_STATES: &[(&str, f64, f64, f64)] = &[
    ("slim", 92.0, 6.0, 3.0),
    ("idle", 150.0, 30.0, 10.0),
    ("mini", 300.0, 32.0, 10.0),
    ("compact", 190.0, 30.0, 10.0),
    ("peek_track", 340.0, 62.0, 13.0),
    ("peek_info", 310.0, 60.0, 13.0),
    ("peek_msg", 240.0, 40.0, 12.0),
    ("meet", 400.0, 66.0, 13.0),
    ("music", 420.0, 140.0, 22.0),
    ("pomo", 420.0, 140.0, 22.0),
    ("water", 420.0, 140.0, 22.0),
    ("shelf", 560.0, 172.0, 24.0),
    ("todo", 420.0, 140.0, 22.0),
    ("timer", 420.0, 140.0, 22.0),
    ("launcher", 420.0, 140.0, 22.0),
    ("sys", 420.0, 140.0, 22.0),
    ("power", 420.0, 140.0, 22.0),
    ("perf", 420.0, 140.0, 22.0),
    ("weather", 420.0, 140.0, 22.0),
    ("phone", 420.0, 140.0, 22.0),
    ("plugins", 420.0, 140.0, 22.0),
    ("clip", 420.0, 140.0, 22.0),
    ("agenda", 420.0, 140.0, 22.0),
    ("buds", 420.0, 140.0, 22.0),
    ("lyrics", 520.0, 140.0, 22.0),
];

// Page dots order
pub const PAGE_ORDER: &[&str] = &[
    "music", "pomo", "timer", "water", "shelf", "todo", "clip",
    "agenda", "launcher", "sys", "power", "perf", "weather",
    "phone", "plugins", "buds"
];

// Satellite widget keys
pub const SAT_KEYS: &[&str] = &[
    "sat_dday", "sat_weather", "sat_perf_cpu", "sat_perf_mem",
    "sat_perf_gpu", "sat_perf_net", "sat_phone_batt", "sat_phone_missed"
];
pub const SAT_MAX: usize = 3;

// Animation presets
pub const ANIM_PRESETS: &[(&str, &[(&str, u8)])] = &[
    ("off", &[]),
    ("minimal", &[("anim_speed", 100), ("bounce", 0), ("entrance", 0)]),
    ("normal", &[("anim_speed", 100), ("bounce", 100), ("entrance", 1)]),
    ("lively", &[("anim_speed", 120), ("bounce", 150), ("entrance", 1)]),
];

// Hotkey choices
pub const HOTKEY_CHOICES_EYEDROPPER: &[&str] = &[
    "Alt+Shift+E", "Alt+Shift+D", "Alt+Shift+R", "Ctrl+Alt+E", "Ctrl+Alt+D", "Ctrl+Alt+R"
];
pub const HOTKEY_CHOICES_SNIP: &[&str] = &[
    "Alt+Shift+A", "Alt+Shift+S", "Alt+Shift+X", "Ctrl+Alt+A", "Ctrl+Alt+S", "Ctrl+Alt+X"
];

// Global shortcuts (from Demo-UI)
pub const GLOBAL_SHORTCUTS: &[(&str, &str)] = &[
    ("Ctrl+Alt+Shift+P", "Show or hide island"),
    ("Alt+O", "Grab text"),
    ("Alt+P", "Pin screen"),
    ("Alt+M", "Media"),
    ("Alt+T", "Focus"),
    ("Alt+N", "Notes"),
    ("Alt+Shift+E", "Eyedropper"),
    ("Alt+Shift+A", "Markup snip"),
];

// Theme options
pub const THEME_OPTIONS: &[(&str, &str, &str)] = &[
    ("black", "black", "Black"),
    ("glass", "glass", "Glass"),
    ("tint", "tint", "Album tint"),
];

// Glass notch options
pub const GLASS_NOTCH_OPTIONS: &[(&str, &str, &str)] = &[
    ("off", "gl-off", "Off"),
    ("controls", "gl-ctrl", "Controls"),
    ("full", "gl-full", "Full"),
];

// Notch style options
pub const NOTCH_STYLE_OPTIONS: &[(&str, &str, &str)] = &[
    ("normal", "ns-normal", "Normal"),
    ("compact", "ns-compact", "Compact"),
    ("slim", "ns-slim", "Slim"),
];

// Satellite options
pub const SATELLITE_OPTIONS: &[(&str, &str, &str)] = &[
    ("off", "sat-off", "Off"),
    ("timer", "sat-timer", "Timer only"),
    ("full", "sat-full", "Timer + clock"),
];

// Animation preset options
pub const ANIM_PRESET_OPTIONS: &[(&str, &str)] = &[
    ("off", "Off"),
    ("minimal", "Minimal"),
    ("normal", "Normal"),
    ("lively", "Lively"),
    ("custom", "Custom"),
];

// Page anim options
pub const PAGE_ANIM_OPTIONS: &[(&str, &str, &str)] = &[
    ("slide", "pg-slide", "Slide"),
    ("fade", "pg-fade", "Fade"),
];

// Animation speed options
pub const ANIM_SPEED_OPTIONS: &[(&str, &str)] = &[
    ("Relaxed", "Relaxed"),
    ("Normal", "Normal"),
    ("Quick", "Quick"),
];

// Motion mode options
pub const MOTION_MODE_OPTIONS: &[(&str, &str)] = &[
    ("Fluid", "Fluid"),
    ("Balanced", "Balanced"),
    ("Battery saver", "Battery saver"),
];

// Visualizer options
pub const VISUALIZER_OPTIONS: &[(&str, &str)] = &[
    ("Pixels", "Pixels"),
    ("Bars", "Bars"),
];

// Media progress style options
pub const MEDIA_PROGRESS_STYLE_OPTIONS: &[(&str, &str)] = &[
    ("Wave Bar", "Wave Bar"),
    ("Minimal Line", "Minimal Line"),
    ("Segmented", "Segmented"),
];

// Dock progress style options
pub const DOCK_PROGRESS_STYLE_OPTIONS: &[(&str, &str)] = &[
    ("Circular Ring", "Circular Ring"),
    ("Segmented Arc", "Segmented Arc"),
    ("Thick Glow Arc", "Thick Glow Arc"),
];

// Fullscreen mode options
pub const FULLSCREEN_MODE_OPTIONS: &[(&str, &str)] = &[
    ("yield", "Hide the notch"),
    ("show", "Keep it"),
];

// Agenda view options
pub const AGENDA_VIEW_OPTIONS: &[(&str, &str, &str)] = &[
    ("list", "ag-list", "List"),
    ("week", "ag-week", "Week"),
    ("month", "ag-month", "Month"),
];

// Week start options
pub const WEEK_START_OPTIONS: &[(&str, &str)] = &[
    ("sun", "Sunday"),
    ("mon", "Monday"),
];

// Sound type options
pub const SOUND_TYPE_OPTIONS: &[(&str, &str)] = &[
    ("system", "Windows sound"),
    ("custom", "My file"),
];

// Phone notify mode options
pub const PHONE_NOTIFY_MODE_OPTIONS: &[(&str, &str)] = &[
    ("all", "All apps"),
    ("picked", "Chosen apps only"),
];

// Phone call media options
pub const PHONE_CALL_MEDIA_OPTIONS: &[(&str, &str)] = &[
    ("off", "Leave it"),
    ("duck", "Lower"),
    ("pause", "Pause"),
];

// Capture notch options
pub const CAPTURE_NOTCH_OPTIONS: &[(&str, &str)] = &[
    ("show", "Shown"),
    ("hide", "Hidden"),
];

// Glass FPS options
pub const GLASS_FPS_OPTIONS: &[(&str, &str)] = &[
    ("60", "60 fps"),
    ("30", "30 fps"),
];

// Temperature unit options
pub const TEMP_UNIT_OPTIONS: &[(&str, &str)] = &[
    ("c", "°C"),
    ("f", "°F"),
];

// Default open tab options
pub const DEFAULT_OPEN_TAB_OPTIONS: &[(&str, &str)] = &[
    ("Last tab", "Last tab"),
    ("Shelf", "Shelf"),
    ("Media", "Media"),
    ("Focus", "Focus"),
];

// Text size options
pub const TEXT_SIZE_OPTIONS: &[(&str, &str)] = &[
    ("Same as Windows", "Same as Windows"),
    ("Default", "Default"),
    ("Large", "Large"),
    ("Extra large", "Extra large"),
];

// Contrast options
pub const CONTRAST_OPTIONS: &[(&str, &str)] = &[
    ("Same as Windows", "Same as Windows"),
    ("Off", "Off"),
    ("On", "On"),
];

// Motion options
pub const MOTION_OPTIONS: &[(&str, &str)] = &[
    ("Same as Windows", "Same as Windows"),
    ("Off", "Off"),
    ("On", "On"),
];

// Position options
pub const POSITION_OPTIONS: &[(&str, &str)] = &[
    ("Left", "Left"),
    ("Center", "Center"),
    ("Right", "Right"),
    ("Custom", "Custom"),
];

// Monitor options
pub const MONITOR_OPTIONS: &[(&str, &str)] = &[
    ("Main display", "Main display"),
    ("Every screen", "Every screen"),
];

// Clipboard limit options
pub const CLIPBOARD_LIMIT_OPTIONS: &[u16] = &[50, 100];

// Shelf preset KB options
pub const SHELF_PRESET_KB_OPTIONS: &[&str] = &["500 KB", "1 MB", "2 MB"];

// Pin opacity default
pub const PIN_DEFAULT_OPACITY: u8 = 95;

// Timer ringtone default
pub const TIMER_RINGTONE_DEFAULT: &str = "builtin";

// Weather default city
pub const WEATHER_DEFAULT_CITY: &str = "";

// Update check default
pub const UPDATE_CHECK_DEFAULT: bool = true;