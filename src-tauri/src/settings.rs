//! Step 5–8.2 settings migrate per field. Geometry uses CSS/monitor-local units.
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
};

macro_rules! options {
    ($name:ident: $default:ident $(, $other:ident)*) => {
        #[derive(Debug,Clone,Copy,PartialEq,Eq,Serialize,Deserialize,Default)]
        #[serde(rename_all="snake_case")] pub enum $name { #[default] $default, $($other),* }
    }
}
options!(ClickMode: Interactive,PassthroughHover,PassthroughLocked);
options!(Shape: Notch,Island);
options!(Placement: Center,Left,Right,Custom);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Content {
    #[default]
    #[serde(alias = "cat")] // Step 7: an unqualified sleeping cat becomes the default pet.
    Pet,
    Clock,
    Date,
    Dot,
    Stealth,
}
options!(PetType: Cat,Dog,Fox,Bunny,Bot);
options!(PetBehavior: Auto,Sleep,Walk,Sit,Eat);
options!(DockSkin: IconOrb,Pet,ChromaSphere,PulseRing,MinimalCore,Omnitrix,Pokeball);
options!(Corner: Balanced,Soft,Pill);
options!(Theme: Obsidian,Oled,Slate,Chroma,ChromaBlack,Rose,Lavender,Peach,Sakura,Candy,CustomSkin,LiveVideo);
options!(Accent: IceBlue,Cyan,Indigo,Emerald,Violet,Rose,Coral,Amber,Lime,Teal,Lavender,White);
options!(Speed: Normal,Relaxed,Quick);
options!(Profile: Fluid,Balanced,Battery);
options!(Reduce: System,Off,On);

fn bounded<'de, D: Deserializer<'de>, const LO: u32, const HI: u32>(d: D) -> Result<u32, D::Error> {
    let n = serde_json::Value::deserialize(d)?;
    if let Some(i) = n.as_i64() {
        Ok(i.clamp(LO as i64, HI as i64) as u32)
    } else if let Some(u) = n.as_u64() {
        Ok(u.clamp(LO as u64, HI as u64) as u32)
    } else {
        Err(serde::de::Error::custom("expected an integer"))
    }
}
macro_rules! bound {
    ($name:ident,$lo:literal,$hi:literal) => {
        fn $name<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
            bounded::<D, $lo, $hi>(d)
        }
    };
}
fn fraction<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Ok(Option::<f64>::deserialize(d)?
        .filter(|v| v.is_finite())
        .map(|v| v.clamp(0., 1.)))
}
bound!(read_bar_edge_margin_px, 0, 64);
bound!(read_island_top_offset_px, 0, 24);
bound!(read_resting_scale_pct, 80, 130);
bound!(read_open_scale_pct, 85, 130);
bound!(read_rim_intensity_pct, 0, 100);
bound!(read_hover_expand_delay_ms, 0, 2000);
bound!(read_auto_collapse_delay_ms, 0, 5000);
bound!(read_dock_orb_size_px, 44, 68);
bound!(read_dock_idle_opacity_pct, 40, 100);
bound!(read_dock_hover_scale_pct, 100, 115);

mod clipboard_fields;
mod conv;
mod focus_fields;
mod media_fields;
mod menu;
pub mod phone_fields;
pub mod screen_tools_fields;
mod shelf_fields;
mod skin_fields;
pub mod taskbar_fields;
pub mod wallpaper_fields;
pub mod widget_fields;
pub use menu::{
    BarAnimSpeed, BarMenuLayout, BarOpenTrigger, BarTabTransition, MenuSlot, WheelAnimSpeed,
    WheelAtmosphere, WheelLabelMode, WheelOpenStyle, WheelShape, WheelSizePreset, WheelTrigger,
};
pub use skin_fields::SkinSlots;
pub use taskbar_fields::PinnedApp;
pub use widget_fields::{PinnedSnippet, WidgetPlacement};
macro_rules! bound16 {
    ($name:ident, $lo:literal, $hi:literal) => {
        fn $name<'de, D: Deserializer<'de>>(d: D) -> Result<u16, D::Error> {
            bounded::<D, $lo, $hi>(d).map(|value| value as u16)
        }
    };
}
bound16!(read_bar_corner_radius, 8, 36);
bound16!(read_bar_expanded_width, 300, 620);
bound16!(read_bar_expanded_height, 96, 260);
bound16!(read_bar_side_padding, 8, 32);
bound16!(read_wheel_radius, 92, 190);
bound16!(read_wheel_inner_radius, 28, 72);
bound16!(read_wheel_safe_padding, 0, 32);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    #[serde(deserialize_with = "focus_fields::focus_enabled")]
    pub focus_enabled: bool,
    #[serde(deserialize_with = "focus_fields::focus_chime_enabled")]
    pub focus_chime_enabled: bool,
    #[serde(deserialize_with = "phone_fields::phone_bridge_enabled")]
    pub phone_bridge_enabled: bool,
    #[serde(deserialize_with = "phone_fields::phone_clipboard_hotkeys_enabled")]
    pub phone_clipboard_hotkeys_enabled: bool,
    #[serde(deserialize_with = "phone_fields::phone_auto_clipboard")]
    pub phone_auto_clipboard: bool,
    #[serde(deserialize_with = "phone_fields::phone_notifications_enabled")]
    pub phone_notifications_enabled: bool,
    #[serde(deserialize_with = "phone_fields::pc_notifications_enabled")]
    pub pc_notifications_enabled: bool,
    #[serde(deserialize_with = "phone_fields::phone_call_autopause")]
    pub phone_call_autopause: bool,
    #[serde(deserialize_with = "phone_fields::phone_auto_open_links")]
    pub phone_auto_open_links: bool,
    #[serde(deserialize_with = "phone_fields::phone_save_to_folder_enabled")]
    pub phone_save_to_folder_enabled: bool,
    #[serde(deserialize_with = "phone_fields::phone_save_folder_path")]
    pub phone_save_folder_path: String,
    #[serde(deserialize_with = "skin_fields::skin_slots")]
    pub skin_slots: SkinSlots,
    #[serde(deserialize_with = "wallpaper_fields::bool_default_false")]
    pub wallpaper_enabled: bool,
    #[serde(deserialize_with = "wallpaper_fields::wallpaper_mode")]
    pub wallpaper_mode: String,
    #[serde(deserialize_with = "wallpaper_fields::wallpaper_custom_path")]
    pub wallpaper_custom_path: Option<String>,
    #[serde(deserialize_with = "wallpaper_fields::wallpaper_fit")]
    pub wallpaper_fit: String,
    #[serde(deserialize_with = "wallpaper_fields::bool_default_true")]
    pub wallpaper_pause_fullscreen: bool,
    #[serde(deserialize_with = "wallpaper_fields::bool_default_true")]
    pub wallpaper_pause_maximized: bool,
    #[serde(deserialize_with = "wallpaper_fields::bool_default_true")]
    pub wallpaper_pause_battery: bool,
    #[serde(deserialize_with = "wallpaper_fields::wallpaper_dim")]
    pub wallpaper_dim: f32,
    #[serde(deserialize_with = "wallpaper_fields::bool_default_true")]
    pub wallpaper_muted: bool,
    #[serde(deserialize_with = "wallpaper_fields::wallpaper_monitor")]
    pub wallpaper_monitor: String,
    #[serde(deserialize_with = "widget_fields::bool_default_false")]
    pub widgets_enabled: bool,
    #[serde(deserialize_with = "widget_fields::bool_default_false")]
    pub widgets_locked: bool,
    #[serde(deserialize_with = "widget_fields::widgets_snap_grid")]
    pub widgets_snap_grid: u16,
    #[serde(deserialize_with = "widget_fields::widgets_opacity")]
    pub widgets_opacity: f32,
    #[serde(deserialize_with = "widget_fields::widgets_monitor")]
    pub widgets_monitor: String,
    #[serde(deserialize_with = "widget_fields::widgets_items")]
    pub widgets_items: Vec<WidgetPlacement>,
    #[serde(deserialize_with = "widget_fields::scratchpad_text")]
    pub scratchpad_text: String,
    #[serde(deserialize_with = "widget_fields::pinned_snippets")]
    pub pinned_snippets: Vec<PinnedSnippet>,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub taskbar_enabled: bool,
    pub living: taskbar_fields::Living,
    #[serde(deserialize_with = "taskbar_fields::taskbar_integration")]
    pub taskbar_integration: String,
    #[serde(deserialize_with = "taskbar_fields::taskbar_mode")]
    pub taskbar_mode: String,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub taskbar_auto_slim: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub taskbar_slim_indicator_visible: bool,
    #[serde(deserialize_with = "taskbar_fields::taskbar_notification_action")]
    pub taskbar_notification_action: String,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub taskbar_reclaim_work_area: bool,
    #[serde(deserialize_with = "taskbar_fields::taskbar_icon_style")]
    pub taskbar_icon_style: String,
    #[serde(deserialize_with = "taskbar_fields::taskbar_shape")]
    pub taskbar_shape: String,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub taskbar_hide_native: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub taskbar_wave_effect: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub taskbar_show_media: bool,
    #[serde(deserialize_with = "taskbar_fields::taskbar_style")]
    pub taskbar_style: String,
    #[serde(deserialize_with = "taskbar_fields::taskbar_opacity")]
    pub taskbar_opacity: f32,
    #[serde(deserialize_with = "taskbar_fields::taskbar_tint_hex")]
    pub taskbar_tint_hex: String,
    #[serde(deserialize_with = "taskbar_fields::bool_default_true")]
    pub taskbar_use_skin_tint: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_true")]
    pub taskbar_dynamic_maximized: bool,
    #[serde(deserialize_with = "taskbar_fields::taskbar_maximized_style")]
    pub taskbar_maximized_style: String,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub start_drawer_enabled: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub start_menu_win_key: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub start_menu_alt_space: bool,
    #[serde(deserialize_with = "taskbar_fields::start_drawer_pinned")]
    pub start_drawer_pinned: Vec<PinnedApp>,
    #[serde(deserialize_with = "screen_tools_fields::bool_default_false")]
    pub screen_tools_hotkeys_enabled: bool,
    #[serde(deserialize_with = "screen_tools_fields::bool_default_false")]
    pub screen_ocr_hotkey_enabled: bool,
    #[serde(deserialize_with = "screen_tools_fields::bool_default_false")]
    pub screen_pin_hotkey_enabled: bool,
    #[serde(deserialize_with = "screen_tools_fields::bool_default_false")]
    pub screen_ocr_fix_line_breaks: bool,
    #[serde(deserialize_with = "screen_tools_fields::opacity")]
    pub screen_pin_opacity_pct: u8,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub mic_hotkey: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub pin_hotkey: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_false")]
    pub plain_paste_hotkey: bool,
    #[serde(default)]
    pub push_selection_hotkey: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_true")]
    pub caps_hud: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_true")]
    pub clean_tracking_links: bool,
    #[serde(deserialize_with = "taskbar_fields::bool_default_true")]
    pub media_unplug_autopause: bool,
    pub battery_alerts_enabled: bool,
    pub battery_low_alert_pct: u8,
    pub battery_high_alert_pct: u8,
    #[serde(deserialize_with = "crate::power_tools::deadline")]
    pub awake_until: u64,
    #[serde(deserialize_with = "screen_tools_fields::recent_color_swatches")]
    pub recent_color_swatches: Vec<String>,
    #[serde(deserialize_with = "shelf_fields::shelf_enabled")]
    pub shelf_enabled: bool,
    #[serde(deserialize_with = "shelf_fields::shelf_watch_downloads")]
    pub shelf_watch_downloads: bool,
    #[serde(deserialize_with = "shelf_fields::shelf_downloads_path")]
    pub shelf_downloads_path: String,
    #[serde(deserialize_with = "shelf_fields::shelf_auto_open_on_output")]
    pub shelf_auto_open_on_output: bool,
    #[serde(deserialize_with = "shelf_fields::shelf_auto_close_ms")]
    pub shelf_auto_close_ms: u16,
    #[serde(deserialize_with = "shelf_fields::shelf_max_items")]
    pub shelf_max_items: u16,
    #[serde(deserialize_with = "shelf_fields::bool_default_true")]
    pub shelf_show_thumbnails: bool,
    #[serde(deserialize_with = "shelf_fields::bool_default_true")]
    pub shelf_show_downloads_tab: bool,
    #[serde(deserialize_with = "clipboard_fields::clipboard_enabled")]
    pub clipboard_enabled: bool,
    #[serde(deserialize_with = "clipboard_fields::clipboard_capture_images")]
    pub clipboard_capture_images: bool,
    #[serde(deserialize_with = "clipboard_fields::clipboard_capture_files")]
    pub clipboard_capture_files: bool,
    #[serde(deserialize_with = "clipboard_fields::clipboard_max_items")]
    pub clipboard_max_items: u16,
    #[serde(deserialize_with = "clipboard_fields::clipboard_filter_sensitive")]
    pub clipboard_filter_sensitive: bool,
    #[serde(deserialize_with = "clipboard_fields::clipboard_deduplicate")]
    pub clipboard_deduplicate: bool,
    #[serde(deserialize_with = "media_fields::media_surface_finish")]
    pub media_surface_finish: String,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_enabled: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_progress_wave_animate: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_progress_seekable: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_progress_show_thumb: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_show_album_art: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_show_app_badge: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_notch_mini_indicator: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_auto_switch_session: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_key_fallback: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_smart_loop_fallback: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_output_switcher_enabled: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_switch_all_roles: bool,
    #[serde(deserialize_with = "media_fields::yes")]
    pub media_hotkey_enabled: bool,
    #[serde(deserialize_with = "media_fields::progress_style")]
    pub media_progress_style: String,
    #[serde(deserialize_with = "media_fields::dock_ring_thickness")]
    pub media_dock_ring_thickness: u8,
    #[serde(deserialize_with = "media_fields::dock_center_mode")]
    pub media_dock_center_mode: String,
    #[serde(deserialize_with = "media_fields::timestamp_format")]
    pub media_timestamp_format: String,
    #[serde(deserialize_with = "media_fields::excluded_apps")]
    pub media_excluded_apps: Vec<String>,
    #[serde(deserialize_with = "media_fields::volume_step")]
    pub media_volume_step: u8,
    #[serde(deserialize_with = "media_fields::hotkey")]
    pub media_hotkey: String,
    #[serde(deserialize_with = "conv::engines_dir")]
    pub engines_dir: String,
    pub conversion_engine_autopopup: bool,
    pub conversion_auto_resume: bool,
    pub conversion_ready_only: bool,
    pub destroy_settings_on_close: bool,
    #[serde(deserialize_with = "start_with_windows_field")]
    pub start_with_windows: bool,
    #[serde(default)]
    pub onboarding_dismissed: bool,
    #[serde(deserialize_with = "conv::performance_tier")]
    pub performance_tier: String,
    #[serde(deserialize_with = "conv::shell_preset")]
    pub bar_shell_preset: Option<String>,
    #[serde(deserialize_with = "conv::shell_preset")]
    pub dock_shell_preset: Option<String>,
    #[serde(deserialize_with = "conv::crossfade_ms")]
    pub surface_crossfade_ms: u16,
    pub telemetry_enabled: bool,
    pub telemetry_cpu: bool,
    pub telemetry_ram: bool,
    pub telemetry_gpu: bool,
    pub telemetry_net: bool,
    #[serde(deserialize_with = "conv::telemetry_detail")]
    pub telemetry_detail: String,
    #[serde(deserialize_with = "read_wheel_safe_padding")]
    pub wheel_safe_padding_px: u16,
    #[serde(deserialize_with = "conv::path_string")]
    pub compression_output_dir: String,
    pub compression_save_duplicates: bool,
    #[serde(deserialize_with = "conv::compression_mode")]
    pub compression_mode: String,
    pub compression_allow_aggressive: bool,
    pub compression_custom_target_bytes: u64,
    pub compression_notify_optimized: bool,
    pub conversion_enabled: bool,
    pub conversion_allow_on_bar: bool,
    pub conversion_allow_on_dock: bool,
    #[serde(deserialize_with = "conv::conversion_output_dir")]
    pub conversion_output_dir: String,
    pub conversion_save_duplicates: bool,
    #[serde(deserialize_with = "conv::conversion_quality_preset")]
    pub conversion_quality_preset: String,
    pub conversion_open_folder_after: bool,
    pub conversion_show_size_delta: bool,
    #[serde(deserialize_with = "conv::conversion_ffmpeg_path")]
    pub conversion_ffmpeg_path: String,
    #[serde(deserialize_with = "conv::conversion_soffice_path")]
    pub conversion_soffice_path: String,
    #[serde(deserialize_with = "conv::conversion_jpg_matte")]
    pub conversion_jpg_matte: String,
    pub conversion_show_placeholders: bool,
    #[serde(deserialize_with = "conv::wheel_close_animation")]
    pub wheel_close_animation: String,
    #[serde(deserialize_with = "conv::wheel_edge_behavior")]
    pub wheel_edge_behavior: String,
    #[serde(deserialize_with = "conv::chrome_intensity")]
    pub chrome_intensity: String,

    pub bar_menu_layout: BarMenuLayout,
    pub bar_open_trigger: BarOpenTrigger,
    pub bar_pin_open: bool,
    pub bar_open_on_launch: bool,
    pub bar_anim_speed: BarAnimSpeed,
    pub bar_tab_transition: BarTabTransition,
    #[serde(deserialize_with = "read_bar_corner_radius")]
    pub bar_corner_radius: u16,
    #[serde(deserialize_with = "read_bar_expanded_width")]
    pub bar_expanded_width: u16,
    #[serde(deserialize_with = "read_bar_expanded_height")]
    pub bar_expanded_height: u16,
    #[serde(deserialize_with = "read_bar_side_padding")]
    pub bar_side_padding: u16,
    pub bar_show_labels: bool,
    pub bar_default_slot: String,
    #[serde(deserialize_with = "menu::read_bar_slots")]
    pub bar_slots: Vec<MenuSlot>,
    pub wheel_shape: WheelShape,
    pub wheel_size_preset: WheelSizePreset,
    #[serde(deserialize_with = "read_wheel_radius")]
    pub wheel_radius: u16,
    #[serde(deserialize_with = "read_wheel_inner_radius")]
    pub wheel_inner_radius: u16,
    #[serde(deserialize_with = "menu::read_sector_count")]
    pub wheel_sector_count: u8,
    pub wheel_trigger: WheelTrigger,
    pub wheel_release_to_select: bool,
    pub wheel_anim_speed: WheelAnimSpeed,
    pub wheel_open_style: WheelOpenStyle,
    pub wheel_label_mode: WheelLabelMode,
    pub wheel_show_center_readout: bool,
    pub wheel_accent_hover: bool,
    pub wheel_atmosphere: WheelAtmosphere,
    pub wheel_omnitrix_green_ring: bool,
    #[serde(deserialize_with = "menu::read_wheel_slots")]
    pub wheel_slots: Vec<MenuSlot>,
    pub bar_enabled: bool,
    pub bar_shape: Shape,
    pub bar_monitor: String,
    pub bar_position: Placement,
    #[serde(deserialize_with = "read_bar_edge_margin_px")]
    pub bar_edge_margin_px: u32,
    #[serde(deserialize_with = "read_island_top_offset_px")]
    pub island_top_offset_px: u32,
    #[serde(deserialize_with = "fraction")]
    pub island_custom_x: Option<f64>,
    #[serde(deserialize_with = "fraction")]
    pub island_custom_y: Option<f64>,
    pub resting_content: Content,
    pub pet_type: PetType,
    pub pet_behavior: PetBehavior,
    #[serde(deserialize_with = "read_resting_scale_pct")]
    pub resting_scale_pct: u32,
    #[serde(deserialize_with = "read_open_scale_pct")]
    pub open_scale_pct: u32,
    pub corner_roundness: Corner,
    pub glass_theme: Theme,
    // User-facing origin; never opened from JSON. Playback reads only the imported snapshot.
    #[serde(deserialize_with = "optional_video_string")]
    pub live_video_path: Option<String>,
    #[serde(deserialize_with = "optional_video_string")]
    pub live_video_cache_key: Option<String>,
    pub accent_color: Accent,
    #[serde(deserialize_with = "read_rim_intensity_pct")]
    pub rim_intensity_pct: u32,
    pub collapsed_click_through: ClickMode,
    #[serde(deserialize_with = "read_hover_expand_delay_ms")]
    pub hover_expand_delay_ms: u32,
    #[serde(deserialize_with = "read_auto_collapse_delay_ms")]
    pub auto_collapse_delay_ms: u32,
    pub hidden_until_hover: bool,
    pub slim_on_maximized: bool,
    pub animation_speed: Speed,
    pub motion_profile: Profile,
    pub reduce_motion_mode: Reduce,
    pub dock_enabled: bool,
    pub dock_skin: DockSkin,
    pub dock_pet_follows_bar: bool,
    pub dock_pet_type: PetType,
    #[serde(deserialize_with = "read_dock_orb_size_px")]
    pub dock_orb_size_px: u32,
    #[serde(deserialize_with = "read_dock_idle_opacity_pct")]
    pub dock_idle_opacity_pct: u32,
    #[serde(deserialize_with = "read_dock_hover_scale_pct")]
    pub dock_hover_scale_pct: u32,
    pub dock_snap_edges: bool,
    pub dock_match_bar_theme: bool,
    pub dock_glass_theme: Theme,
    pub dock_accent_color: Accent,
    pub dock_idle_pulse: bool,
    #[serde(deserialize_with = "fraction")]
    pub dock_x: Option<f64>,
    #[serde(deserialize_with = "fraction")]
    pub dock_y: Option<f64>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            focus_enabled: true,
            focus_chime_enabled: true,
            phone_bridge_enabled: true,
            phone_clipboard_hotkeys_enabled: true,
            phone_auto_clipboard: false,
            phone_notifications_enabled: true,
            pc_notifications_enabled: true,
            phone_call_autopause: true,
            phone_auto_open_links: false,
            phone_save_to_folder_enabled: false,
            phone_save_folder_path: String::new(),
            skin_slots: SkinSlots::default(),
            wallpaper_enabled: false,
            wallpaper_mode: "skin".into(),
            wallpaper_custom_path: None,
            wallpaper_fit: "cover".into(),
            wallpaper_pause_fullscreen: true,
            wallpaper_pause_maximized: true,
            wallpaper_pause_battery: true,
            wallpaper_dim: 0.0,
            wallpaper_muted: true,
            wallpaper_monitor: "primary".into(),
            widgets_enabled: false,
            widgets_locked: false,
            widgets_snap_grid: widget_fields::DEFAULT_WIDGET_SNAP_GRID,
            widgets_opacity: widget_fields::DEFAULT_WIDGET_OPACITY,
            widgets_monitor: "primary".into(),
            widgets_items: widget_fields::default_widget_items(),
            scratchpad_text: String::new(),
            pinned_snippets: widget_fields::default_pinned_snippets(),
            taskbar_enabled: false,
            living: Default::default(),
            taskbar_integration: taskbar_fields::DEFAULT_TASKBAR_INTEGRATION.into(),
            taskbar_mode: taskbar_fields::DEFAULT_TASKBAR_MODE.into(),
            taskbar_auto_slim: false,
            taskbar_slim_indicator_visible: false,
            taskbar_notification_action: taskbar_fields::DEFAULT_TASKBAR_NOTIFICATION_ACTION.into(),
            taskbar_reclaim_work_area: false,
            taskbar_icon_style: taskbar_fields::DEFAULT_TASKBAR_ICON_STYLE.into(),
            taskbar_shape: taskbar_fields::DEFAULT_TASKBAR_SHAPE.into(),
            taskbar_hide_native: false,
            taskbar_wave_effect: false,
            taskbar_show_media: false,
            taskbar_style: taskbar_fields::DEFAULT_TASKBAR_STYLE.into(),
            taskbar_opacity: taskbar_fields::DEFAULT_TASKBAR_OPACITY,
            taskbar_tint_hex: taskbar_fields::DEFAULT_TASKBAR_TINT_HEX.into(),
            taskbar_use_skin_tint: true,
            taskbar_dynamic_maximized: true,
            taskbar_maximized_style: taskbar_fields::DEFAULT_TASKBAR_MAXIMIZED_STYLE.into(),
            start_drawer_enabled: false,
            start_menu_win_key: false,
            start_menu_alt_space: false,
            start_drawer_pinned: Vec::new(),
            screen_tools_hotkeys_enabled: false,
            screen_ocr_hotkey_enabled: false,
            screen_pin_hotkey_enabled: false,
            screen_ocr_fix_line_breaks: false,
            screen_pin_opacity_pct: 100,

            mic_hotkey: false,
            pin_hotkey: false,
            plain_paste_hotkey: false,
            push_selection_hotkey: false,
            caps_hud: true,
            clean_tracking_links: true,
            media_unplug_autopause: true,
            battery_alerts_enabled: true,
            battery_low_alert_pct: 15,
            battery_high_alert_pct: 85,
            awake_until: 0,
            recent_color_swatches: Vec::new(),
            shelf_enabled: true,
            shelf_watch_downloads: true,
            shelf_downloads_path: "".into(),
            shelf_auto_open_on_output: true,
            shelf_auto_close_ms: 2500,
            shelf_max_items: 100,
            shelf_show_thumbnails: true,
            shelf_show_downloads_tab: true,
            clipboard_enabled: false,
            clipboard_capture_images: true,
            clipboard_capture_files: true,
            clipboard_max_items: 100,
            clipboard_filter_sensitive: true,
            clipboard_deduplicate: true,
            media_surface_finish: "adaptive".into(),
            media_enabled: true,
            media_progress_wave_animate: true,
            media_progress_seekable: true,
            media_progress_show_thumb: true,
            media_show_album_art: true,
            media_show_app_badge: true,
            media_notch_mini_indicator: true,
            media_auto_switch_session: true,
            media_key_fallback: true,
            media_smart_loop_fallback: true,
            media_output_switcher_enabled: true,
            media_switch_all_roles: true,
            media_hotkey_enabled: true,
            media_progress_style: "wave".into(),
            media_dock_ring_thickness: 4,
            media_dock_center_mode: "art_and_time".into(),
            media_timestamp_format: "elapsed_total".into(),
            media_excluded_apps: vec![],
            media_volume_step: 5,
            media_hotkey: "Alt+M".into(),
            engines_dir: String::new(),
            conversion_engine_autopopup: true,
            conversion_auto_resume: true,
            conversion_ready_only: false,
            destroy_settings_on_close: true,
            start_with_windows: false,
            onboarding_dismissed: false,
            performance_tier: "auto".into(),
            bar_shell_preset: None,
            dock_shell_preset: None,
            surface_crossfade_ms: 300,
            telemetry_enabled: false,
            telemetry_cpu: true,
            telemetry_ram: true,
            telemetry_gpu: true,
            telemetry_net: true,
            telemetry_detail: "compact".into(),
            wheel_safe_padding_px: 8,
            compression_output_dir: String::new(),
            compression_save_duplicates: false,
            compression_mode: "safe_recommended".into(),
            compression_allow_aggressive: false,
            compression_custom_target_bytes: 1_000_000,
            compression_notify_optimized: true,
            conversion_enabled: true,
            conversion_allow_on_bar: true,
            conversion_allow_on_dock: true,
            conversion_output_dir: "".into(),
            conversion_save_duplicates: false,
            conversion_quality_preset: "balanced".into(),
            conversion_open_folder_after: false,
            conversion_show_size_delta: true,
            conversion_ffmpeg_path: "".into(),
            conversion_soffice_path: "".into(),
            conversion_jpg_matte: "white".into(),
            conversion_show_placeholders: true,
            wheel_close_animation: "smooth_reverse".into(),
            wheel_edge_behavior: "glide".into(),
            chrome_intensity: "minimal".into(),
            bar_menu_layout: BarMenuLayout::CompactRow,
            bar_open_trigger: BarOpenTrigger::Both,
            bar_pin_open: false,
            bar_open_on_launch: false,
            bar_anim_speed: BarAnimSpeed::Standard,
            bar_tab_transition: BarTabTransition::Morph,
            bar_corner_radius: 22,
            bar_expanded_width: 420,
            bar_expanded_height: 156,
            bar_side_padding: 16,
            bar_show_labels: true,
            bar_default_slot: "last_used".into(),
            bar_slots: menu::default_bar_slots(),
            wheel_shape: WheelShape::SegmentedRing,
            wheel_size_preset: WheelSizePreset::Medium,
            wheel_radius: 136,
            wheel_inner_radius: 46,
            wheel_sector_count: 6,
            wheel_trigger: WheelTrigger::Click,
            wheel_release_to_select: false,
            wheel_anim_speed: WheelAnimSpeed::Normal,
            wheel_open_style: WheelOpenStyle::IrisExpand,
            wheel_label_mode: WheelLabelMode::BelowIcon,
            wheel_show_center_readout: true,
            wheel_accent_hover: true,
            wheel_atmosphere: WheelAtmosphere::Subtle,
            wheel_omnitrix_green_ring: true,
            wheel_slots: menu::default_wheel_slots(6),
            bar_enabled: true,
            bar_shape: Shape::Notch,
            bar_monitor: "primary".into(),
            bar_position: Placement::Center,
            bar_edge_margin_px: 16,
            island_top_offset_px: 10,
            island_custom_x: None,
            island_custom_y: None,
            resting_content: Content::Pet,
            pet_type: PetType::Cat,
            pet_behavior: PetBehavior::Auto,
            resting_scale_pct: 100,
            open_scale_pct: 100,
            corner_roundness: Corner::Balanced,
            glass_theme: Theme::Obsidian,
            live_video_path: None,
            live_video_cache_key: None,
            accent_color: Accent::IceBlue,
            rim_intensity_pct: 100,
            collapsed_click_through: ClickMode::Interactive,
            hover_expand_delay_ms: 0,
            auto_collapse_delay_ms: 350,
            hidden_until_hover: false,
            slim_on_maximized: false,
            animation_speed: Speed::Normal,
            motion_profile: Profile::Fluid,
            reduce_motion_mode: Reduce::System,
            dock_enabled: false,
            dock_skin: DockSkin::IconOrb,
            dock_pet_follows_bar: true,
            dock_pet_type: PetType::Cat,
            dock_orb_size_px: 54,
            dock_idle_opacity_pct: 88,
            dock_hover_scale_pct: 106,
            dock_snap_edges: true,
            dock_match_bar_theme: true,
            dock_glass_theme: Theme::Obsidian,
            dock_accent_color: Accent::Cyan,
            dock_idle_pulse: true,
            dock_x: None,
            dock_y: None,
        }
    }
}
fn start_with_windows_field<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}
fn optional_video_string<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    // A damaged optional media field should not erase unrelated Step 8 preferences.
    Ok(serde_json::Value::deserialize(d)?
        .as_str()
        .map(str::to_owned))
}
impl Settings {
    pub fn effective_wheel_radius(&self) -> u16 {
        match self.wheel_size_preset {
            WheelSizePreset::Small => 108,
            WheelSizePreset::Medium => 136,
            WheelSizePreset::Large => 166,
            WheelSizePreset::Custom => self.wheel_radius,
        }
    }
    pub fn normalize(mut self) -> Self {
        self.battery_low_alert_pct = self.battery_low_alert_pct.clamp(1, 49);
        self.battery_high_alert_pct = self.battery_high_alert_pct.clamp(51, 100);
        if menu::legacy_bar(&self.bar_slots) {
            self.bar_slots = menu::default_bar_slots();
        }
        self.wheel_slots = menu::resize_wheel(self.wheel_slots, self.wheel_sector_count);
        if self.bar_default_slot != "last_used"
            && !self
                .bar_slots
                .iter()
                .any(|row| row.enabled && row.id == self.bar_default_slot)
        {
            self.bar_default_slot = "last_used".into();
        }
        self.compression_custom_target_bytes = self
            .compression_custom_target_bytes
            .clamp(1, 1_000_000_000_000);
        self.live_video_path = self
            .live_video_path
            .filter(|v| crate::media::valid_origin(v));
        self.live_video_cache_key = self
            .live_video_cache_key
            .filter(|v| self.live_video_path.is_some() && crate::media::valid_key(v));
        self.wallpaper_custom_path = self
            .wallpaper_custom_path
            .filter(|v| wallpaper_fields::valid_wallpaper_path(v));
        self.wallpaper_dim = wallpaper_fields::clamp_wallpaper_dim(self.wallpaper_dim);
        if !matches!(self.wallpaper_mode.as_str(), "skin" | "custom") {
            self.wallpaper_mode = "skin".into();
        }
        if !matches!(self.wallpaper_fit.as_str(), "cover" | "contain" | "fill") {
            self.wallpaper_fit = "cover".into();
        }
        if self.wallpaper_monitor.trim().is_empty() || self.wallpaper_monitor.len() > 256 {
            self.wallpaper_monitor = "primary".into();
        }
        self.widgets_snap_grid = widget_fields::clamp_snap_grid(self.widgets_snap_grid);
        self.widgets_opacity = widget_fields::clamp_widget_opacity(self.widgets_opacity);
        if self.widgets_monitor.trim().is_empty() || self.widgets_monitor.len() > 256 {
            self.widgets_monitor = "primary".into();
        }
        self.widgets_items = widget_fields::normalize_widget_items(self.widgets_items);
        self.scratchpad_text = widget_fields::clamp_scratchpad_text(&self.scratchpad_text);
        self.pinned_snippets = widget_fields::sanitize_pinned_snippets(self.pinned_snippets);
        self.taskbar_integration = taskbar_fields::normalize_taskbar_integration(&self.taskbar_integration);
        // Old replacement controls are accepted on disk but cannot resurrect native hiding or keyboard interception.
        self.taskbar_auto_slim = false;
        self.taskbar_slim_indicator_visible = false;
        self.taskbar_reclaim_work_area = false;
        self.taskbar_hide_native = false;
        self.living.normalize();
        if self.living.enabled {
            self.taskbar_opacity=self.taskbar_opacity.max(0.15);
            if self.taskbar_style=="normal"{self.taskbar_style="acrylic".into()}
            if self.taskbar_maximized_style=="blur"{self.taskbar_maximized_style="opaque".into()}
        }
        self.taskbar_wave_effect = false;
        self.taskbar_show_media = false;
        self.start_drawer_enabled = false;
        self.start_menu_win_key = false;
        self.start_menu_alt_space = false;
        self.taskbar_mode = taskbar_fields::normalize_taskbar_mode(&self.taskbar_mode);
        self.taskbar_notification_action = taskbar_fields::normalize_taskbar_notification_action(
            &self.taskbar_notification_action,
        );
        self.taskbar_icon_style =
            taskbar_fields::normalize_taskbar_icon_style(&self.taskbar_icon_style);
        self.taskbar_shape = taskbar_fields::normalize_taskbar_shape(&self.taskbar_shape);
        self.taskbar_style = taskbar_fields::normalize_taskbar_style(&self.taskbar_style);
        self.taskbar_opacity = taskbar_fields::clamp_taskbar_opacity(self.taskbar_opacity);
        self.taskbar_tint_hex = taskbar_fields::normalize_hex_tint(&self.taskbar_tint_hex);
        self.taskbar_maximized_style =
            taskbar_fields::normalize_maximized_style(&self.taskbar_maximized_style);
        self.start_drawer_pinned = taskbar_fields::sanitize_pinned_apps(self.start_drawer_pinned);
        self.recent_color_swatches =
            screen_tools_fields::sanitize_recent_swatches(self.recent_color_swatches);
        if self.bar_monitor.trim().is_empty() || self.bar_monitor.len() > 256 {
            self.bar_monitor = "primary".into();
        }
        if self.bar_shape == Shape::Notch && self.bar_position == Placement::Custom {
            self.bar_position = Placement::Center;
        }
        self
    }
    pub fn patch(&self, patch: serde_json::Value) -> Result<Self, String> {
        let mut v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        let change = patch.as_object().ok_or("expected a settings object")?;
        let obj = v.as_object_mut().ok_or("settings serialization error")?;
        for (k, x) in change {
            if matches!(
                k.as_str(),
                "live_video_path"
                    | "live_video_cache_key"
                    | "wallpaper_custom_path"
                    | "phone_save_folder_path"
            ) {
                if obj.get(k) != Some(x) {
                    return Err("Use the local media picker to replace or clear a file.".into());
                }
                continue;
            }
            if matches!(
                k.as_str(),
                "conversion_ffmpeg_path"
                    | "conversion_soffice_path"
                    | "conversion_output_dir"
                    | "compression_output_dir"
                    | "engines_dir"
            ) {
                return Err("Change conversion locations using the native picker.".into());
            }
            if !obj.contains_key(k) {
                return Err(format!("unknown preference: {k}"));
            }
            obj.insert(k.clone(), x.clone());
        }
        serde_json::from_value::<Self>(v)
            .map(Self::normalize)
            .map_err(|e| e.to_string())
    }
}
#[derive(Debug)]
pub enum Recovery {
    BackedUp(String),
    OriginalInPlace,
}
impl Recovery {
    pub fn notice(&self) -> String {
        match self {
            Self::BackedUp(file) => format!("Defaults loaded because settings.json was damaged. The original is saved as {file}."),
            Self::OriginalInPlace => "Defaults loaded because settings.json was damaged. The original is protected; saving will retry the backup first.".into(),
        }
    }
}

pub struct Store {
    pub path: PathBuf,
    pub current: Mutex<Settings>,
    pub recovery: Mutex<Option<Recovery>>,
}
impl Store {
    pub fn save(&self, value: Settings) -> io::Result<()> {
        let mut recovery = self
            .recovery
            .lock()
            .map_err(|_| io::Error::other("settings recovery lock unavailable"))?;
        if matches!(*recovery, Some(Recovery::OriginalInPlace)) {
            *recovery = Some(Recovery::BackedUp(backup_corrupt(&self.path)?));
        }
        persist(&self.path, value)
    }
}
pub struct Loaded {
    pub settings: Settings,
    pub recovery: Option<Recovery>,
    pub allow_cache_sweep: bool,
}
// Reserve a new name before moving; even a second launch cannot overwrite another backup.
// Rename keeps exactly the original bytes. If it fails the source is never overwritten.
fn backup_corrupt(path: &Path) -> io::Result<String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    loop {
        let name = format!(
            "settings.corrupt-{stamp}-{}-{}.json",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let backup = path.with_file_name(&name);
        match fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&backup)
        {
            Ok(f) => drop(f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
        if let Err(e) = fs::rename(path, &backup) {
            let _ = fs::remove_file(backup); // Our empty reservation only.
            return Err(e);
        }
        return Ok(name);
    }
}
fn decode_disk(object: serde_json::Map<String, serde_json::Value>) -> Settings {
    // Keep strict serde on writes/IPC. Reuse its per-field type checks, aliases and
    // bounds for disk migration, then normalize once with the entire valid object.
    let mut good = serde_json::Map::new();
    for (key, value) in object {
        if serde_json::from_value::<Settings>(serde_json::json!({(&key): &value})).is_ok() {
            good.insert(key, value);
        }
    }
    serde_json::from_value::<Settings>(good.into())
        .expect("individually validated settings")
        .normalize()
}
pub fn load(path: &Path) -> io::Result<Loaded> {
    let data = match fs::read(path) {
        Ok(data) => data,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Loaded {
                settings: Settings::default(),
                recovery: None,
                allow_cache_sweep: false,
            });
        }
        Err(e) => return Err(e),
    };
    if let Ok(serde_json::Value::Object(object)) = serde_json::from_slice(&data) {
        let named = object
            .get("live_video_cache_key")
            .and_then(|v| v.as_str())
            .map(str::to_owned);
        // An existing settings file predates onboarding. Only new installs start undismissed.
        let legacy = !object.contains_key("onboarding_dismissed");
        let mut settings = decode_disk(object);
        settings.onboarding_dismissed |= legacy;
        // A stored, valid cache key may still be recoverable even if its companion
        // origin is damaged. Never prune a snapshot we cannot classify confidently.
        let allow_cache_sweep = named.as_deref().is_none_or(|k| {
            !crate::media::valid_key(k) || Some(k) == settings.live_video_cache_key.as_deref()
        });
        return Ok(Loaded {
            settings,
            recovery: None,
            allow_cache_sweep,
        });
    }
    let recovery = match backup_corrupt(path) {
        Ok(file) => Recovery::BackedUp(file),
        Err(e) => {
            eprintln!("[notch] could not back up damaged settings: {e}");
            Recovery::OriginalInPlace
        }
    };
    Ok(Loaded {
        settings: Settings::default(),
        recovery: Some(recovery),
        allow_cache_sweep: false,
    })
}
pub fn persist(path: &Path, settings: Settings) -> io::Result<()> {
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("missing config directory"))?;
    fs::create_dir_all(dir)?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut file) = loop {
        let tmp = dir.join(format!(
            ".notch-settings.{}.{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => break (tmp, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        file.write_all(&serde_json::to_vec_pretty(&settings)?)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn default_json_covers_the_step101_contract_and_migrates_step9() {
        assert_eq!(Settings::default().performance_tier, "auto");
        // Parse a JSON literal so this checks every externally visible key and value.
        let mut expected:serde_json::Value=serde_json::from_str(r#"{
          "bar_enabled":true,"bar_shape":"notch","bar_monitor":"primary","bar_position":"center",
          "bar_edge_margin_px":16,"island_top_offset_px":10,"island_custom_x":null,"island_custom_y":null,
          "pet_type":"cat","pet_behavior":"auto","dock_skin":"icon_orb","dock_pet_follows_bar":true,"dock_pet_type":"cat",
          "resting_content":"pet","resting_scale_pct":100,"open_scale_pct":100,"corner_roundness":"balanced",
          "glass_theme":"obsidian","live_video_path":null,"live_video_cache_key":null,"accent_color":"ice_blue","rim_intensity_pct":100,
          "collapsed_click_through":"interactive","hover_expand_delay_ms":0,"auto_collapse_delay_ms":350,
          "hidden_until_hover":false,"slim_on_maximized":false,"animation_speed":"normal",
          "motion_profile":"fluid","reduce_motion_mode":"system","dock_enabled":false,
          "dock_orb_size_px":54,"dock_idle_opacity_pct":88,"dock_hover_scale_pct":106,"dock_snap_edges":true,
          "dock_match_bar_theme":true,"dock_glass_theme":"obsidian","dock_accent_color":"cyan",
          "dock_idle_pulse":true,"dock_x":null,"dock_y":null}"#).unwrap();
        // This literal is the complete Step 8.2 payload: missing new keys must migrate.
        assert_eq!(
            decode_disk(expected.as_object().unwrap().clone()),
            Settings::default()
        );
        let new_fields:serde_json::Value=serde_json::from_str(r#"{
          "focus_enabled": true,
          "focus_chime_enabled": true,
          "phone_bridge_enabled": true,
          "phone_clipboard_hotkeys_enabled":true,
          "phone_auto_clipboard": false,
          "phone_notifications_enabled": true,
          "pc_notifications_enabled": true,
          "bar_menu_layout": "compact_row",
          "bar_open_trigger": "both",
          "bar_pin_open": false,
          "bar_open_on_launch": false,
          "bar_anim_speed": "standard",
          "bar_tab_transition": "morph",
          "bar_corner_radius": 22,
          "bar_expanded_width": 420,
          "bar_expanded_height": 156,
          "bar_side_padding": 16,
          "bar_show_labels": true,
          "bar_default_slot": "last_used",
          "bar_slots": [
            {"id":"placeholder_2","label":"Shelf","icon":"diamond","kind":"shelf","enabled":true},
            {"id":"placeholder_3","label":"Clipboard","icon":"circle","kind":"clipboard","enabled":true},
            {"id":"placeholder_4","label":"Media","icon":"circle","kind":"media","enabled":true},
            {"id":"focus","label":"Focus","icon":"circle","kind":"focus","enabled":true},
            {"id":"phone","label":"Phone","icon":"circle","kind":"phone","enabled":true},
            {"id":"settings","label":"Settings","icon":"settings","kind":"settings","enabled":true}
          ],
          "wheel_shape": "segmented_ring",
          "wheel_size_preset": "medium",
          "wheel_radius": 136,
          "wheel_inner_radius": 46,
          "wheel_sector_count": 6,
          "wheel_trigger": "click",
          "wheel_release_to_select": false,
          "wheel_anim_speed": "normal",
          "wheel_open_style": "iris_expand",
          "wheel_label_mode": "below_icon",
          "wheel_show_center_readout": true,
          "wheel_accent_hover": true,
          "wheel_atmosphere": "subtle",
          "wheel_omnitrix_green_ring": true,
          "wheel_slots": [
            {"id":"placeholder_1","label":"Placeholder 1","icon":"square","kind":"placeholder","enabled":true},
            {"id":"placeholder_2","label":"Placeholder 2","icon":"diamond","kind":"placeholder","enabled":true},
            {"id":"placeholder_3","label":"Placeholder 3","icon":"circle","kind":"placeholder","enabled":true},
            {"id":"placeholder_4","label":"Placeholder 4","icon":"triangle","kind":"placeholder","enabled":true},
            {"id":"more","label":"More","icon":"more","kind":"more","enabled":true},
            {"id":"settings","label":"Settings","icon":"settings","kind":"settings","enabled":true}
          ]
        }"#).unwrap();
        expected
            .as_object_mut()
            .unwrap()
            .extend(new_fields.as_object().unwrap().clone());
        // Missing Step 10 fields load their defaults on the original Step 9 payload.
        assert_eq!(
            decode_disk(expected.as_object().unwrap().clone()),
            Settings::default()
        );
        let conversion_defaults = json!({
          "compression_output_dir":"", "compression_save_duplicates":false, "compression_mode":"safe_recommended",
          "compression_allow_aggressive":false, "compression_custom_target_bytes":1_000_000, "compression_notify_optimized":true,
          "conversion_enabled": true,
          "conversion_allow_on_bar": true,
          "conversion_allow_on_dock": true,
          "conversion_output_dir": "",
          "conversion_save_duplicates": false,
          "conversion_quality_preset": "balanced",
          "conversion_open_folder_after": false,
          "conversion_show_size_delta": true,
          "conversion_ffmpeg_path": "",
          "conversion_soffice_path": "",
          "conversion_jpg_matte": "white",
          "conversion_show_placeholders": true,
          "wheel_close_animation": "smooth_reverse",
          "wheel_edge_behavior": "glide",
          "chrome_intensity": "minimal"
        });
        expected
            .as_object_mut()
            .unwrap()
            .extend(conversion_defaults.as_object().unwrap().clone());
        // IDs and order remain stable; only the untouched starter wheel gains real actions.
        for (row, (label, kind)) in expected["wheel_slots"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .zip([
                ("This PC", "this_pc"),
                ("Shelf", "shelf"),
                ("Clipboard", "clipboard"),
                ("Media", "media"),
            ])
        {
            row["kind"] = json!(kind);
            row["label"] = json!(label);
        }
        let studio_defaults = json!({
            "engines_dir":"","conversion_engine_autopopup":true,"conversion_auto_resume":true,
            "conversion_ready_only":false,"destroy_settings_on_close":true,"performance_tier":"auto",
            "bar_shell_preset":null,"dock_shell_preset":null,"surface_crossfade_ms":300,
            "telemetry_enabled":false,"telemetry_cpu":true,"telemetry_ram":true,
            "telemetry_gpu":true,"telemetry_net":true,"telemetry_detail":"compact",
            "wheel_safe_padding_px":8
        });
        expected
            .as_object_mut()
            .unwrap()
            .extend(studio_defaults.as_object().unwrap().clone());
        let media = json!({
          "media_enabled": true,
          "media_progress_wave_animate": true,
          "media_progress_seekable": true,
          "media_progress_show_thumb": true,
          "media_show_album_art": true,
          "media_show_app_badge": true,
          "media_notch_mini_indicator": true,
          "media_auto_switch_session": true,
          "media_key_fallback": true,
          "media_smart_loop_fallback": true,
          "media_output_switcher_enabled": true,
          "media_switch_all_roles": true,
          "media_hotkey_enabled": true,
          "media_progress_style": "wave",
          "media_dock_ring_thickness": 4,
          "media_dock_center_mode": "art_and_time",
          "media_timestamp_format": "elapsed_total",
          "media_excluded_apps": [],
          "media_volume_step": 5,
          "media_hotkey": "Alt+M"
        });
        expected
            .as_object_mut()
            .unwrap()
            .extend(media.as_object().unwrap().clone());
        let mut added = json!({"shelf_enabled":true,"shelf_watch_downloads":true,"shelf_downloads_path":"","shelf_auto_open_on_output":true,"shelf_auto_close_ms":2500,"shelf_max_items":100,"shelf_show_thumbnails":true,"clipboard_enabled":false,"clipboard_capture_images":true,"clipboard_capture_files":true,"clipboard_max_items":100,"clipboard_filter_sensitive":true,"clipboard_deduplicate":true,"media_surface_finish":"adaptive","phone_call_autopause":true,"phone_auto_open_links":false,"phone_save_to_folder_enabled":false,"phone_save_folder_path":"","onboarding_dismissed":false,"start_with_windows":false,"skin_slots":{"notch":"default","dock":"default","settings":"default","wallpaper":"default","widgets":"default","taskbar":"default"},"wallpaper_enabled":false,"wallpaper_mode":"skin","wallpaper_custom_path":null,"wallpaper_fit":"cover","wallpaper_pause_fullscreen":true,"wallpaper_pause_maximized":true,"wallpaper_pause_battery":true,"wallpaper_dim":0.0,"wallpaper_muted":true,"wallpaper_monitor":"primary","widgets_enabled":false,"widgets_locked":false,"widgets_snap_grid":12,"widgets_opacity":0.9200000166893005,"widgets_monitor":"primary","widgets_items":widget_fields::default_widget_items(),"scratchpad_text":"","pinned_snippets":[]});
        let added_taskbar = json!({"living":taskbar_fields::Living::default(),"taskbar_enabled":false,"taskbar_integration":"native_styled","taskbar_mode":"floating","taskbar_auto_slim":false,"taskbar_slim_indicator_visible":false,"taskbar_notification_action":"windows","taskbar_reclaim_work_area":false,"taskbar_icon_style":"original","taskbar_shape":"island","taskbar_hide_native":false,"taskbar_wave_effect":false,"taskbar_show_media":false,"taskbar_style":"acrylic","taskbar_opacity":taskbar_fields::DEFAULT_TASKBAR_OPACITY,"taskbar_tint_hex":"#0d1016","taskbar_use_skin_tint":true,"taskbar_dynamic_maximized":true,"taskbar_maximized_style":"opaque","start_drawer_enabled":false,"start_menu_win_key":false,"start_menu_alt_space":false,"start_drawer_pinned":[],"screen_tools_hotkeys_enabled":false,"screen_ocr_hotkey_enabled":false,"screen_pin_hotkey_enabled":false,"screen_ocr_fix_line_breaks":false,"screen_pin_opacity_pct":100,"shelf_show_downloads_tab":true,"recent_color_swatches":[],"mic_hotkey":false,"pin_hotkey":false,"push_selection_hotkey":false,"plain_paste_hotkey":false,"caps_hud":true,"clean_tracking_links":true,"media_unplug_autopause":true,"battery_alerts_enabled":true,"battery_low_alert_pct":15,"battery_high_alert_pct":85,"awake_until":0});
        added
            .as_object_mut()
            .unwrap()
            .extend(added_taskbar.as_object().unwrap().clone());
        expected
            .as_object_mut()
            .unwrap()
            .extend(added.as_object().unwrap().clone());
        for key in added.as_object().unwrap().keys() {
            let recovered = decode_disk(
                json!({(key):{},"bar_enabled":false,"media_volume_step":9})
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            assert!(!recovered.bar_enabled);
            assert_eq!(recovered.media_volume_step, 9);
            assert_eq!(serde_json::to_value(recovered).unwrap()[key], expected[key]);
        }
        assert_eq!(serde_json::to_value(Settings::default()).unwrap(), expected);
    }
    #[test]
    fn screen_and_download_preferences_round_trip() {
        let mut data = serde_json::to_value(Settings::default()).unwrap();
        for key in [
            "screen_ocr_hotkey_enabled",
            "screen_pin_hotkey_enabled",
            "screen_ocr_fix_line_breaks",
        ] {
            data[key] = json!(true);
        }
        data["screen_pin_opacity_pct"] = json!(56);
        data["shelf_show_downloads_tab"] = json!(false);
        let saved: Settings = serde_json::from_value(data.clone()).unwrap();
        assert_eq!(serde_json::to_value(saved).unwrap(), data);
    }
    #[test]
    fn start_with_windows_defaults_false_and_deserializes_leniently() {
        assert!(!Settings::default().start_with_windows);
        let from_missing = decode_disk(serde_json::Map::new());
        assert!(!from_missing.start_with_windows);

        let from_true = decode_disk(
            json!({ "start_with_windows": true })
                .as_object()
                .unwrap()
                .clone(),
        );
        assert!(from_true.start_with_windows);

        for bad in [json!("yes"), json!(1), json!(null), json!({})] {
            let recovered = decode_disk(
                json!({ "start_with_windows": bad, "bar_enabled": false })
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            assert!(!recovered.start_with_windows);
            assert!(!recovered.bar_enabled);
        }

        let patched = Settings::default()
            .patch(json!({ "start_with_windows": true }))
            .unwrap();
        assert!(patched.start_with_windows);
    }
    #[test]
    fn phone_save_folder_settings_contract() {
        let def = Settings::default();
        assert!(!def.phone_save_to_folder_enabled);
        assert!(def.phone_save_folder_path.is_empty());

        let patched = def
            .patch(json!({ "phone_save_to_folder_enabled": true }))
            .unwrap();
        assert!(patched.phone_save_to_folder_enabled);

        // Renderer patch cannot directly mutate phone_save_folder_path (native picker only).
        assert!(def
            .patch(json!({ "phone_save_folder_path": r"D:\FromPhone" }))
            .is_err());

        // Malformed disk fields degrade cleanly without erasing sibling settings.
        let recovered = decode_disk(
            json!({
                "phone_save_to_folder_enabled": "yes",
                "phone_save_folder_path": 12345,
                "bar_enabled": false
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        assert!(!recovered.phone_save_to_folder_enabled);
        assert!(recovered.phone_save_folder_path.is_empty());
        assert!(!recovered.bar_enabled);
    }
    #[test]
    fn skin_slots_mix_and_match_and_lenient_deserialization() {
        let def = Settings::default();
        assert_eq!(def.skin_slots.notch, "default");
        assert_eq!(def.skin_slots.dock, "default");
        assert_eq!(def.skin_slots.settings, "default");

        let mixed = decode_disk(
            json!({
                "skin_slots": {
                    "notch": "solar-ki",
                    "dock": "chrono-core",
                    "settings": "apex-gt"
                }
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        assert_eq!(mixed.skin_slots.notch, "solar-ki");
        assert_eq!(mixed.skin_slots.dock, "chrono-core");
        assert_eq!(mixed.skin_slots.settings, "apex-gt");
        assert_eq!(mixed.skin_slots.wallpaper, "default");
        assert_eq!(mixed.skin_slots.widgets, "default");
        assert_eq!(mixed.skin_slots.taskbar, "default");

        let recovered = decode_disk(
            json!({
                "skin_slots": { "notch": "../evil", "dock": "apex-gt" },
                "bar_enabled": false
            })
            .as_object()
            .unwrap()
            .clone(),
        );
        assert!(!recovered.bar_enabled);
        assert_eq!(recovered.skin_slots.notch, "default");
        assert_eq!(recovered.skin_slots.dock, "apex-gt");
    }
    #[test]
    fn conversion_disk_fields_fail_independently_and_renderer_cannot_replace_engine_paths() {
        let fields = json!({"conversion_jpg_matte":"red", "conversion_allow_on_dock":false,"conversion_quality_preset":"future",
            "wheel_close_animation":"quick_fade","conversion_show_size_delta":false,"bar_expanded_width":460,
            "chrome_intensity":"neon","conversion_output_dir":"/tmp/Conversions","wheel_edge_behavior":"future"});
        let s = decode_disk(fields.as_object().unwrap().clone());
        assert_eq!(s.conversion_jpg_matte, "white");
        assert_eq!(s.conversion_quality_preset, "balanced");
        assert!(!s.conversion_allow_on_dock && !s.conversion_show_size_delta);
        assert_eq!(s.bar_expanded_width, 460);
        assert_eq!(s.wheel_close_animation, "quick_fade");
        assert_eq!(s.chrome_intensity, "minimal");
        assert_eq!(s.wheel_edge_behavior, "glide");
        assert_eq!(s.conversion_output_dir, "/tmp/Conversions");
        for k in [
            "compression_output_dir",
            "conversion_output_dir",
            "conversion_soffice_path",
            "conversion_ffmpeg_path",
        ] {
            assert!(s.patch(json!({(k):"/tmp/unapproved"})).is_err());
        }
        let live = s
            .patch(
                json!({"conversion_jpg_matte":"#FFaaCC","conversion_quality_preset":"high",
            "chrome_intensity":"off","wheel_edge_behavior":"instant"}),
            )
            .unwrap();
        assert_eq!(live.conversion_jpg_matte, "#ffaacc");
        assert_eq!(live.conversion_quality_preset, "high");
        assert_eq!(
            serde_json::from_value::<Settings>(serde_json::to_value(&live).unwrap()).unwrap(),
            live
        );
    }
    #[test]
    fn legacy_migration_defaults() {
        let s: Settings = serde_json::from_value(
            json!({"collapsed_click_through":"passthrough_hover","hover_expand_delay_ms":444}),
        )
        .unwrap();
        assert_eq!(
            s,
            Settings {
                collapsed_click_through: ClickMode::PassthroughHover,
                hover_expand_delay_ms: 444,
                ..Settings::default()
            }
        );
        assert!(!Settings::default().dock_enabled);
        assert!(Settings::default().bar_enabled);
    }
    #[test]
    fn step7_cat_migrates_without_discarding_nondefault_preferences() {
        let mut old = serde_json::to_value(Settings::default()).unwrap();
        for k in [
            "pet_type",
            "pet_behavior",
            "dock_skin",
            "dock_pet_follows_bar",
            "dock_pet_type",
        ] {
            old.as_object_mut().unwrap().remove(k);
        }
        old["resting_content"] = json!("cat");
        old["glass_theme"] = json!("obsidian");
        old["accent_color"] = json!("ice_blue");
        old["bar_shape"] = json!("island");
        old["hover_expand_delay_ms"] = json!(420);
        old["dock_enabled"] = json!(true);
        let s: Settings = serde_json::from_value(old).unwrap();
        assert_eq!(
            s,
            Settings {
                bar_shape: Shape::Island,
                hover_expand_delay_ms: 420,
                dock_enabled: true,
                ..Settings::default()
            }
        );
        assert_eq!(serde_json::to_value(s).unwrap()["resting_content"], "pet");
    }
    #[test]
    fn new_options_round_trip_through_validated_live_patches() {
        let defaults = Settings::default();
        let assert_enum = |key: &str, values: &[&str]| {
            for value in values {
                let changed = defaults.patch(json!({(key): value})).unwrap();
                let encoded = serde_json::to_value(&changed).unwrap();
                assert_eq!(encoded[key], *value);
                assert_eq!(
                    serde_json::from_value::<Settings>(encoded).unwrap(),
                    changed
                );
            }
            assert!(defaults.patch(json!({(key): "not_a_mode"})).is_err());
        };
        assert_enum(
            "bar_menu_layout",
            &["compact_row", "grid_cards", "split_panel"],
        );
        assert_enum("bar_open_trigger", &["both", "hover", "click"]);
        assert_enum("bar_anim_speed", &["standard", "instant", "fast", "slow"]);
        assert_enum("bar_tab_transition", &["morph", "slide", "fade"]);
        assert_enum("wheel_shape", &["segmented_ring", "circle", "squircle"]);
        assert_enum("wheel_size_preset", &["medium", "small", "large", "custom"]);
        assert_enum("wheel_trigger", &["click", "hover", "both"]);
        assert_enum("wheel_anim_speed", &["normal", "instant", "fast", "slow"]);
        assert_enum("wheel_open_style", &["iris_expand", "pop", "spin_sweep"]);
        assert_enum("wheel_label_mode", &["below_icon", "always", "center_only"]);
        assert_enum("wheel_atmosphere", &["subtle", "off", "deep"]);
        for k in ["glass_theme", "dock_glass_theme"] {
            assert_enum(
                k,
                &[
                    "obsidian",
                    "oled",
                    "slate",
                    "chroma",
                    "chroma_black",
                    "rose",
                    "lavender",
                    "peach",
                    "sakura",
                    "candy",
                ],
            );
        }
        for k in ["accent_color", "dock_accent_color"] {
            assert_enum(
                k,
                &[
                    "ice_blue", "cyan", "indigo", "emerald", "violet", "rose", "coral", "amber",
                    "lime", "teal", "lavender", "white",
                ],
            );
        }
        for k in ["pet_type", "dock_pet_type"] {
            assert_enum(k, &["cat", "dog", "fox", "bunny", "bot"]);
        }
        assert_enum(
            "resting_content",
            &["pet", "clock", "date", "dot", "stealth"],
        );
        assert_enum("pet_behavior", &["auto", "sleep", "walk", "sit", "eat"]);
        assert_enum(
            "dock_skin",
            &[
                "icon_orb",
                "pet",
                "chroma_sphere",
                "pulse_ring",
                "minimal_core",
            ],
        );
        assert!(
            !defaults
                .patch(json!({"dock_pet_follows_bar":false}))
                .unwrap()
                .dock_pet_follows_bar
        );
    }
    #[test]
    fn all_numeric_ranges() {
        fn check(k: &str, lo: u32, hi: u32) {
            let s = Settings::default();
            for (v, want) in [(json!(-400), lo), (json!(u64::MAX), hi)] {
                assert_eq!(
                    serde_json::to_value(s.patch(json!({(k):v})).unwrap()).unwrap()[k],
                    want
                );
            }
            assert!(s.patch(json!({(k):"abc"})).is_err());
        }
        check("bar_corner_radius", 8, 36);
        check("bar_expanded_width", 300, 620);
        check("bar_expanded_height", 96, 260);
        check("bar_side_padding", 8, 32);
        check("wheel_radius", 92, 190);
        check("wheel_inner_radius", 28, 72);
        check("bar_edge_margin_px", 0, 64);
        check("island_top_offset_px", 0, 24);
        check("resting_scale_pct", 80, 130);
        check("open_scale_pct", 85, 130);
        check("rim_intensity_pct", 0, 100);
        check("hover_expand_delay_ms", 0, 2000);
        check("auto_collapse_delay_ms", 0, 5000);
        check("dock_orb_size_px", 44, 68);
        check("dock_idle_opacity_pct", 40, 100);
        check("dock_hover_scale_pct", 100, 115);
    }
    #[test]
    fn shells_independent_and_mutually_exclusive() {
        for b in [false, true] {
            for d in [false, true] {
                let v = Settings::default()
                    .patch(json!({"bar_enabled":b,"dock_enabled":d}))
                    .unwrap();
                assert_eq!((v.bar_enabled, v.dock_enabled), (b, d));
            }
        }
        let custom=Settings::default().patch(json!({"bar_shape":"island","bar_position":"custom","island_custom_x":-1.0,"island_custom_y":1.75})).unwrap();
        assert_eq!(
            (custom.island_custom_x, custom.island_custom_y),
            (Some(0.), Some(1.))
        );
        assert_eq!(
            custom
                .patch(json!({"bar_shape":"notch"}))
                .unwrap()
                .bar_position,
            Placement::Center
        );
        assert!(custom.patch(json!({"bar_shape":"both"})).is_err());
        assert!(custom.patch(json!({"bogus":1})).is_err());
    }
    #[test]
    fn disk_migration_preserves_the_selected_clip_and_valid_sibling_fields() {
        let key = "clip-0000000000000000000000000000001f.webm";
        let object = json!({
            "unknown_future": {"v": 3},
            "bar_enabled": false, "dock_enabled": true,
            "dock_skin": "future_skin", "bar_shape": false, "glass_theme": "live_video",
            "live_video_path": "D:/Movies/night.webm", "live_video_cache_key": key,
            "hover_expand_delay_ms": 9000, "pet_type": "fox", "resting_content": "cat"
        });
        let saved = decode_disk(object.as_object().unwrap().clone());
        assert!(!saved.bar_enabled && saved.dock_enabled);
        assert_eq!(
            (saved.dock_skin, saved.bar_shape),
            (DockSkin::IconOrb, Shape::Notch)
        );
        assert_eq!(saved.hover_expand_delay_ms, 2000);
        assert_eq!(
            (saved.pet_type, saved.resting_content),
            (PetType::Fox, Content::Pet)
        );
        assert_eq!(saved.glass_theme, Theme::LiveVideo);
        assert_eq!(saved.live_video_cache_key.as_deref(), Some(key));
        assert_eq!(
            saved.live_video_path.as_deref(),
            Some("D:/Movies/night.webm")
        );
        // A live invalid patch must still reject instead of resetting a field.
        assert!(saved.patch(json!({"dock_skin":"future_skin"})).is_err());
    }

    #[test]
    fn step9_invalid_fields_are_isolated_on_disk_but_invalid_ipc_is_rejected() {
        let bad = json!({"wheel_slots":[{"id":"malformed"}],"bar_slots":true,
            "wheel_trigger":"later","wheel_shape":"circle","bar_open_trigger":"hover",
            "wheel_radius":-100,"bar_expanded_height":99999,"dock_skin":"omnitrix","bar_pin_open":true,
            "bar_default_slot":"missing","bar_anim_speed":"slow","wheel_sector_count":5});
        let s = decode_disk(bad.as_object().unwrap().clone());
        // Damage to one collection must not reset edits in the other collection.
        for (broken, intact) in [("bar_slots", "wheel_slots"), ("wheel_slots", "bar_slots")] {
            let mut rows = serde_json::to_value(menu::default_bar_slots()).unwrap();
            rows[0]["label"] = json!("Saved custom");
            let migrated = decode_disk(
                json!({(broken): 5,(intact):rows})
                    .as_object()
                    .unwrap()
                    .clone(),
            );
            let out = serde_json::to_value(migrated).unwrap();
            assert_eq!(out[intact][0]["label"], "Saved custom");
            assert_eq!(
                out[broken][0]["label"],
                if broken == "wheel_slots" {
                    "This PC"
                } else {
                    "Shelf"
                }
            );
        }
        assert_eq!(s.wheel_slots, menu::default_wheel_slots(6));
        assert_eq!(s.bar_slots, menu::default_bar_slots());
        assert_eq!(s.wheel_trigger, WheelTrigger::Click);
        assert_eq!(s.wheel_shape, WheelShape::Circle);
        assert_eq!(s.bar_open_trigger, BarOpenTrigger::Hover);
        assert_eq!(s.bar_anim_speed, BarAnimSpeed::Slow);
        assert_eq!(s.wheel_radius, 92);
        assert_eq!(s.bar_expanded_height, 260);
        assert_eq!(s.dock_skin, DockSkin::Omnitrix);
        assert!(s.bar_pin_open);
        assert_eq!(s.wheel_sector_count, 6);
        assert_eq!(s.bar_default_slot, "last_used");
        assert!(s.patch(json!({"wheel_sector_count":5})).is_err());
        assert!(s.patch(json!({"bar_pin_open":"false"})).is_err());
        assert!(s.patch(json!({"bar_slots":[{"id":"broken"}]})).is_err());
    }

    #[test]
    fn slot_limits_sanitization_stable_ids_and_default_focus() {
        let cfg = Settings::default();
        let mut rows = serde_json::to_value(&cfg.bar_slots).unwrap();
        rows[0]["label"] = json!("   Hello  <x>\n\u{202e}🙂  ");
        rows[1]["label"] = json!("文".repeat(50));
        rows[2]["icon"] = json!("not_an_icon");
        let s = cfg
            .patch(json!({"bar_slots":rows,"bar_default_slot":"placeholder_2"}))
            .unwrap();
        assert_eq!(s.bar_slots[0].label, "Hello x 🙂");
        assert_eq!(s.bar_slots[1].label.chars().count(), 32);
        assert_eq!(s.bar_slots[2].icon, "circle");
        assert_eq!(s.bar_default_slot, "placeholder_2");
        let mut rows = serde_json::to_value(&s.bar_slots).unwrap();
        rows[0]["enabled"] = json!(false);
        let s = s.patch(json!({"bar_slots":rows})).unwrap();
        assert_eq!(s.bar_default_slot, "last_used");
        let mut invalid = serde_json::to_value(&s.bar_slots).unwrap();
        invalid[1]["id"] = json!("placeholder_2");
        assert!(s.patch(json!({"bar_slots":invalid})).is_err());
        let hide = json!({"id":"hide_dock","kind":"hide_dock","label":"Hide Dock","icon":"hide","enabled":true});
        assert!(s.patch(json!({"bar_slots":[hide]})).is_err());
        let rows:Vec<_>=(1..=15).map(|i|json!({"id":format!("p_{i}"),"kind":"placeholder","label":"My slot","icon":"circle","enabled":true})).collect();
        assert_eq!(
            s.patch(json!({"bar_slots":rows})).unwrap().bar_slots.len(),
            8
        );
    }

    #[test]
    fn wheel_canonical_sizes_and_authored_order_are_preserved() {
        let s = Settings::default();
        for n in [4u8, 6, 8] {
            let v = s.patch(json!({"wheel_sector_count":n})).unwrap();
            assert_eq!(v.wheel_slots, menu::default_wheel_slots(n));
            assert_eq!(v.wheel_slots.len(), n as usize);
        }
        let mut rows = serde_json::to_value(&s.wheel_slots).unwrap();
        rows[0]["label"] = json!("My field");
        rows.as_array_mut().unwrap().swap(0, 1);
        let custom = s
            .patch(json!({"wheel_slots":rows,"wheel_sector_count":4}))
            .unwrap();
        assert_eq!(
            custom
                .wheel_slots
                .iter()
                .map(|x| x.id.as_str())
                .collect::<Vec<_>>(),
            ["placeholder_2", "placeholder_1", "more", "settings"]
        );
        let grown = custom.patch(json!({"wheel_sector_count":8})).unwrap();
        assert_eq!(grown.wheel_slots.len(), 8);
        assert_eq!(grown.wheel_slots[1].label, "My field");
        assert_eq!(&grown.wheel_slots[..4], &custom.wheel_slots);
        for (preset, want) in [
            ("small", 108),
            ("medium", 136),
            ("large", 166),
            ("custom", 180),
        ] {
            let cfg = s
                .patch(json!({"wheel_size_preset":preset,"wheel_radius":180}))
                .unwrap();
            assert_eq!(cfg.effective_wheel_radius(), want);
        }
    }

    #[test]
    fn missing_corrupt_and_replacement() {
        let dir = std::env::temp_dir().join(format!(
            "startup-config-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let path = dir.join("settings.json");
        assert_eq!(load(&path).unwrap().settings, Settings::default());
        fs::create_dir_all(&dir).unwrap();
        fs::write(&path, b"broken").unwrap();
        let recovered = load(&path).unwrap();
        assert_eq!(recovered.settings, Settings::default());
        assert!(!recovered.allow_cache_sweep);
        let Some(Recovery::BackedUp(file)) = recovered.recovery else {
            panic!("original was not backed up")
        };
        let backup = dir.join(file);
        assert_eq!(fs::read(&backup).unwrap(), b"broken");
        let saved = Settings {
            hover_expand_delay_ms: 724,
            collapsed_click_through: ClickMode::PassthroughHover,
            ..Settings::default()
        };
        persist(&path, saved.clone()).unwrap();
        assert_eq!(saved, load(&path).unwrap().settings);
        persist(&path, Settings::default()).unwrap();
        assert_eq!(load(&path).unwrap().settings, Settings::default());
        assert_eq!(fs::read(&backup).unwrap(), b"broken");
        fs::write(&path, br#"{"new_field":42,"dock_skin":"unknown","dock_enabled":true,"hover_expand_delay_ms":9001,"bar_shape":3,"resting_content":"cat","live_video_path":null,"live_video_cache_key":"clip-00000000000000000000000000000001.webm"}"#).unwrap();
        let loaded = load(&path).unwrap();
        assert!(loaded.recovery.is_none());
        assert!(!loaded.allow_cache_sweep);
        assert_eq!(
            loaded.settings,
            Settings {
                onboarding_dismissed: true,
                dock_enabled: true,
                hover_expand_delay_ms: 2000,
                ..Settings::default()
            }
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

#[cfg(test)]
mod step101_preferences {
    use super::*;
    use serde_json::json;

    #[test]
    fn migrating_step10_preserves_old_fields_and_ignores_damaged_new_fields() {
        let old = json!({
            "conversion_enabled":false,"motion_profile":"battery","glass_theme":"live_video",
            "accent_color":"teal","dock_skin":"pokeball","bar_shell_preset":"future_style",
            "surface_crossfade_ms":-10,"wheel_safe_padding_px":114,
            "engines_dir":123,"telemetry_enabled":true,"performance_tier":"legacy",
            "future_setting":"ignored"
        });
        let settings = decode_disk(old.as_object().unwrap().clone());
        assert!(!settings.conversion_enabled);
        assert_eq!(settings.motion_profile, Profile::Battery);
        assert_eq!(settings.glass_theme, Theme::LiveVideo);
        assert_eq!(settings.accent_color, Accent::Teal);
        assert_eq!(settings.dock_skin, DockSkin::Pokeball);
        assert!(settings.bar_shell_preset.is_none());
        assert_eq!(settings.surface_crossfade_ms, 300);
        assert_eq!(settings.wheel_safe_padding_px, 32);
        assert!(settings.engines_dir.is_empty());
        assert!(settings.telemetry_enabled);
        assert_eq!(settings.performance_tier, "legacy");
        assert!(settings.destroy_settings_on_close && settings.conversion_auto_resume);
    }

    #[test]
    fn all_step101_controls_roundtrip_and_native_path_requires_picker() {
        let path = tempfile::tempdir().unwrap();
        let file = path.path().join("settings.json");
        let settings = Settings::default().patch(json!({
            "bar_shell_preset":"clr","dock_shell_preset":"shf","surface_crossfade_ms":1000,
            "performance_tier":"standard","destroy_settings_on_close":false,"telemetry_enabled":true,
            "telemetry_cpu":false,"telemetry_net":false,"telemetry_gpu":false,"telemetry_ram":true,
            "telemetry_detail":"detailed","wheel_safe_padding_px":26,"conversion_ready_only":true,
            "conversion_engine_autopopup":false,"conversion_auto_resume":false
        })).unwrap();
        assert!(settings
            .patch(json!({"engines_dir":"D:\\untrusted"}))
            .is_err());
        persist(&file, settings.clone()).unwrap();
        assert_eq!(settings, load(&file).unwrap().settings);
    }
}

#[cfg(test)]
mod step11_preferences {
    use super::*;
    #[test]
    fn compression_preferences_roundtrip_isolate_bad_disk_values_and_protect_paths() {
        let s=Settings::default().patch(serde_json::json!({"compression_mode":"custom_target","compression_custom_target_bytes":234_000,"compression_save_duplicates":true,"compression_allow_aggressive":true,"compression_notify_optimized":false})).unwrap();
        let mut data = serde_json::to_value(&s).unwrap();
        data["compression_output_dir"] = serde_json::json!("/chosen");
        let good = decode_disk(data.as_object().unwrap().clone());
        assert_eq!(good.compression_custom_target_bytes, 234_000);
        assert_eq!(good.compression_mode, "custom_target");
        assert!(
            good.compression_save_duplicates
                && good.compression_allow_aggressive
                && !good.compression_notify_optimized
        );
        data["compression_mode"] = serde_json::json!("future");
        data["compression_custom_target_bytes"] = serde_json::json!("damaged");
        let recovered = decode_disk(data.as_object().unwrap().clone());
        assert_eq!(recovered.compression_mode, "safe_recommended");
        assert_eq!(recovered.compression_custom_target_bytes, 1_000_000);
        assert!(
            recovered.compression_allow_aggressive && recovered.compression_output_dir == "/chosen"
        );
        assert!(s
            .patch(serde_json::json!({"compression_output_dir":"/forged"}))
            .is_err());
    }
}

#[cfg(test)]
mod step15_focus_preferences {
    use super::*;

    #[test]
    fn focus_settings_defaults_patch_and_lenient_recovery() {
        let def = Settings::default();
        assert!(def.focus_enabled);
        assert!(def.focus_chime_enabled);

        let patched = def
            .patch(serde_json::json!({"focus_enabled": false, "focus_chime_enabled": false}))
            .unwrap();
        assert!(!patched.focus_enabled);
        assert!(!patched.focus_chime_enabled);

        let bad = serde_json::json!({"focus_enabled": "yes", "focus_chime_enabled": 123});
        let recovered = decode_disk(bad.as_object().unwrap().clone());
        assert!(recovered.focus_enabled);
        assert!(recovered.focus_chime_enabled);
        assert!(!recovered.phone_auto_clipboard);
        assert!(recovered.pc_notifications_enabled);
    }
    #[test]
    fn settings_living_preview_is_opt_in() {
        let default = Settings::default();
        assert!(!default.living.enabled && !default.living.replace);
        for layout in ["split_widgets","island","docked"] {
            let v:Settings=serde_json::from_value(serde_json::json!({"living":{"enabled":true,"layout":layout}})).unwrap();
            assert!(v.living.enabled && !v.living.replace);
            assert_eq!(serde_json::to_value(v.living).unwrap()["layout"],layout);
        }
    }

    #[test]
    fn migrated_taskbar_cannot_reenable_legacy_shells() {
        let s = decode_disk(serde_json::json!({
            "taskbar_enabled": true, "taskbar_integration": "island_experimental",
            "taskbar_hide_native": true, "taskbar_reclaim_work_area": true,
            "start_drawer_enabled": true, "start_menu_win_key": true, "start_menu_alt_space": true
        }).as_object().unwrap().clone());
        assert!(s.taskbar_enabled);
        assert_eq!(s.taskbar_integration, "native_styled");
        assert!(!s.taskbar_hide_native && !s.taskbar_reclaim_work_area);
        assert!(!s.start_drawer_enabled && !s.start_menu_win_key && !s.start_menu_alt_space);
    }
}


#[test]
fn fresh_optional_shortcuts_do_not_collide_with_media() {
    let s = Settings::default();
    assert!(!s.mic_hotkey && !s.pin_hotkey && !s.plain_paste_hotkey && !s.push_selection_hotkey);
    assert!(s.media_hotkey_enabled && s.media_hotkey == "Alt+M");
    let explicit: Settings = serde_json::from_str(r#"{"mic_hotkey":true}"#).unwrap();
    assert!(explicit.mic_hotkey);
}
