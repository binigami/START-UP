import {shelfDefaults,type ShelfSettings} from "../../services/shelf";
import {clipboardDefaults,type ClipboardSettings} from "../../services/clipboard";
import {mediaDefaults,type MediaSettings} from "../../services/media";
import {focusDefaults,type FocusSettings} from "../../services/focus";
import {phoneDefaults,type PhoneSettings} from "../../services/phone";
import {skinDefaults,type SkinSettings} from "../../services/skins";
import {wallpaperDefaults,type WallpaperSettings} from "../../services/wallpaper";
import {widgetsDefaults,type WidgetSettings} from "../../services/widgets";
import {taskbarDefaults,type TaskbarSettings} from "../../services/taskbar";
import {screenToolsDefaults,type ScreenToolsSettings} from "../../services/screenTools";
import { menuDefaults, type MenuSettings } from "./menuSettings";
export * from "./menuSettings";
// Mirrors the serialized Rust schema. Coordinates are fractions of available monitor travel.
export type Mode = "interactive" | "passthrough_hover" | "passthrough_locked";
export const surfaces = {
  obsidian: "Obsidian",
  oled: "Pure Black",
  slate: "Graphite",
  chroma: "Chroma",
  chroma_black: "Chroma Black",
  rose: "Rosé",
  lavender: "Lavender",
  peach: "Peach",
  sakura: "Sakura",
  candy: "Candy Glass",
  custom_skin: "Custom Skin",
  live_video: "Live Video",
} as const;
export type Theme = keyof typeof surfaces;
export const pets = {
  cat: "Cat",
  dog: "Dog",
  fox: "Fox",
  bunny: "Bunny",
  bot: "Bot",
} as const;
export type PetType = keyof typeof pets;
export const behaviors = {
  auto: "Auto Cycle",
  sleep: "Sleep",
  walk: "Walk",
  sit: "Sit & Blink",
  eat: "Eat",
} as const;
export type PetBehavior = keyof typeof behaviors;
export const skins = {
  icon_orb: "Icon Orb",
  pet: "Pet in Orb",
  chroma_sphere: "Chroma Sphere",
  pulse_ring: "Pulse Ring",
  minimal_core: "Minimal Core",
  omnitrix: "Omnitrix",
  pokeball: "Poké Orb",
} as const;
export type DockSkin = keyof typeof skins;
export const accentNames = {
  ice_blue: "Ice Blue",
  cyan: "Cyan",
  indigo: "Indigo",
  emerald: "Emerald",
  violet: "Violet",
  rose: "Rose",
  coral: "Coral",
  amber: "Amber",
  lime: "Lime",
  teal: "Teal",
  lavender: "Lavender",
  white: "White",
} as const;
export type Accent = keyof typeof accentNames;
export type Tab = "bar" | "bar_menu" | "dock" | "wheel" | "skins" | "wallpaper" | "widgets" | "taskbar" | "system" | "about" | "shortcuts" | "features";
export type ShellPreset = "clr"|"pil"|"spl"|"shf"|"prm";
export interface Settings extends MenuSettings,ShelfSettings,ClipboardSettings,MediaSettings,FocusSettings,PhoneSettings,SkinSettings,WallpaperSettings,WidgetSettings,TaskbarSettings,ScreenToolsSettings {
  mic_hotkey:boolean; pin_hotkey:boolean; push_selection_hotkey:boolean; plain_paste_hotkey:boolean; caps_hud:boolean; clean_tracking_links:boolean; media_unplug_autopause:boolean; battery_alerts_enabled:boolean; battery_low_alert_pct:number; battery_high_alert_pct:number; awake_until:number;
  bar_shell_preset:ShellPreset|null;
  dock_shell_preset:ShellPreset|null;
  surface_crossfade_ms:number;
  telemetry_enabled:boolean;
  telemetry_cpu:boolean;
  telemetry_ram:boolean;
  telemetry_gpu:boolean;
  telemetry_net:boolean;
  telemetry_detail:"compact"|"detailed";
  performance_tier:"auto"|"modern"|"standard"|"legacy";
  destroy_settings_on_close:boolean;
  onboarding_dismissed:boolean; start_with_windows:boolean;
  conversion_engine_autopopup:boolean;
  conversion_auto_resume:boolean;
  conversion_ready_only:boolean;
  engines_dir:string;
  wheel_safe_padding_px:number;
  compression_output_dir:string; compression_save_duplicates:boolean;
  compression_mode:"safe_recommended"|"lossless_first"|"custom_target";
  compression_allow_aggressive:boolean; compression_custom_target_bytes:number; compression_notify_optimized:boolean;
  conversion_enabled: boolean;
  conversion_allow_on_bar: boolean;
  conversion_allow_on_dock: boolean;
  conversion_output_dir: string;
  conversion_save_duplicates: boolean;
  conversion_quality_preset: "compact" | "balanced" | "high";
  conversion_open_folder_after: boolean;
  conversion_show_size_delta: boolean;
  conversion_ffmpeg_path: string;
  conversion_soffice_path: string;
  conversion_jpg_matte: string;
  conversion_show_placeholders: boolean;
  wheel_close_animation: "smooth_reverse" | "quick_fade";
  wheel_edge_behavior: "glide" | "instant";
  chrome_intensity: "minimal" | "crisp" | "off";

  bar_enabled: boolean;
  bar_shape: "notch" | "island";
  bar_monitor: string;
  bar_position: "left" | "center" | "right" | "custom";
  bar_edge_margin_px: number;
  island_top_offset_px: number;
  island_custom_x: number | null;
  island_custom_y: number | null;
  pet_type: PetType;
  pet_behavior: PetBehavior;
  resting_content: "pet" | "date" | "clock" | "dot" | "stealth";
  resting_scale_pct: number;
  open_scale_pct: number;
  corner_roundness: "soft" | "balanced" | "pill";
  glass_theme: Theme;
  live_video_path: string | null;
  live_video_cache_key?: string | null;
  accent_color: Accent;
  rim_intensity_pct: number;
  collapsed_click_through: Mode;
  hover_expand_delay_ms: number;
  auto_collapse_delay_ms: number;
  hidden_until_hover: boolean;
  slim_on_maximized: boolean;
  animation_speed: "relaxed" | "normal" | "quick";
  motion_profile: "fluid" | "balanced" | "battery";
  reduce_motion_mode: "system" | "off" | "on";
  dock_skin: DockSkin;
  dock_pet_type: PetType;
  dock_pet_follows_bar: boolean;
  dock_enabled: boolean;
  dock_orb_size_px: number;
  dock_idle_opacity_pct: number;
  dock_hover_scale_pct: number;
  dock_snap_edges: boolean;
  dock_match_bar_theme: boolean;
  dock_glass_theme: Theme;
  dock_accent_color: Accent;
  dock_idle_pulse: boolean;
  dock_x: number | null;
  dock_y: number | null;
}
export interface Display {
  id: string;
  label: string;
  primary: boolean;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
}
export const defaults: Settings = {
  mic_hotkey:false, pin_hotkey:false, push_selection_hotkey:false, plain_paste_hotkey:false, caps_hud:true, clean_tracking_links:true, media_unplug_autopause:true, battery_alerts_enabled:true, battery_low_alert_pct:15, battery_high_alert_pct:85, awake_until:0,
  ...mediaDefaults,...shelfDefaults,...clipboardDefaults,...focusDefaults,...phoneDefaults,...skinDefaults,...wallpaperDefaults,...widgetsDefaults,...taskbarDefaults,...screenToolsDefaults,
  ...menuDefaults,
  bar_shell_preset:null,dock_shell_preset:null,surface_crossfade_ms:300,
  telemetry_enabled:false,telemetry_cpu:true,telemetry_ram:true,telemetry_gpu:true,telemetry_net:true,telemetry_detail:"compact",
  performance_tier:"auto",destroy_settings_on_close:true,onboarding_dismissed:false,start_with_windows:false,conversion_engine_autopopup:true,
  conversion_auto_resume:true,conversion_ready_only:false,engines_dir:"",wheel_safe_padding_px:8,
  compression_output_dir:"",compression_save_duplicates:false,compression_mode:"safe_recommended",
  compression_allow_aggressive:false,compression_custom_target_bytes:1_000_000,compression_notify_optimized:true,
  conversion_enabled: true,
  conversion_allow_on_bar: true,
  conversion_allow_on_dock: true,
  conversion_output_dir: "",
  conversion_save_duplicates: false,
  conversion_quality_preset: "balanced",
  conversion_open_folder_after: false,
  conversion_show_size_delta: true,
  conversion_ffmpeg_path: "",
  conversion_soffice_path: "",
  conversion_jpg_matte: "white",
  conversion_show_placeholders: true,
  wheel_close_animation: "smooth_reverse",
  wheel_edge_behavior: "glide",
  chrome_intensity: "minimal",

  bar_enabled: true,
  bar_shape: "notch",
  bar_monitor: "primary",
  bar_position: "center",
  bar_edge_margin_px: 16,
  island_top_offset_px: 10,
  island_custom_x: null,
  island_custom_y: null,
  resting_content: "pet",
  pet_type: "cat",
  pet_behavior: "auto",
  resting_scale_pct: 100,
  open_scale_pct: 100,
  corner_roundness: "balanced",
  glass_theme: "obsidian",
  live_video_path: null,
  live_video_cache_key: null,
  accent_color: "ice_blue",
  rim_intensity_pct: 100,
  collapsed_click_through: "interactive",
  hover_expand_delay_ms: 0,
  auto_collapse_delay_ms: 350,
  hidden_until_hover: false,
  slim_on_maximized: false,
  animation_speed: "normal",
  motion_profile: "fluid",
  reduce_motion_mode: "system",
  dock_enabled: false,
  dock_skin: "icon_orb",
  dock_pet_type: "cat",
  dock_pet_follows_bar: true,
  dock_orb_size_px: 54,
  dock_idle_opacity_pct: 88,
  dock_hover_scale_pct: 106,
  dock_snap_edges: true,
  dock_match_bar_theme: true,
  dock_glass_theme: "obsidian",
  dock_accent_color: "cyan",
  dock_idle_pulse: true,
  dock_x: null,
  dock_y: null,
};
export const colors: Record<Accent, string> = {
  ice_blue: "#96afff",
  cyan: "#5cdced",
  indigo: "#7e8eff",
  emerald: "#67ddad",
  violet: "#c299ff",
  rose: "#f39aaa",
  coral: "#ff947d",
  amber: "#f5bf66",
  lime: "#b7dc71",
  teal: "#55d1bf",
  lavender: "#d2bbff",
  white: "#edf3ff",
};
export const modes = [
  {
    id: "interactive",
    title: "Interactive",
    hint: "The pill captures clicks.",
    icon: "pointer",
  },
  {
    id: "passthrough_hover",
    title: "Hover + Pass-through",
    hint: "Pass clicks until it opens.",
    icon: "layers",
  },
  {
    id: "passthrough_locked",
    title: "Always Pass-through",
    hint: "Stay folded; pass every click.",
    icon: "lock",
  },
] as const;
export const formName = (s: Settings) =>
  s.bar_shape === "island" ? "Island" : "Notch";
export const shellStatus = (s: Settings) =>
  s.bar_enabled
    ? formName(s) + (s.dock_enabled ? " + Dock Active" : " Only")
    : s.dock_enabled
      ? "Dock Only"
      : "Tray Only";
export type Patch = (value: Partial<Settings>, continuous?: boolean) => void;
export type Action =
  | "reset_bar_position"
  | "reset_dock_position"
  | "pulse_dock_preview"
  | "settings_reset"
  | "pick_live_video"
  | "clear_live_video";
