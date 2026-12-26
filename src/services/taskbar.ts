import { browserPreview } from "./tauri";
import { call } from "./studio101";

export type TaskbarMode = "floating" | "docked";
export type TaskbarIconStyle = "original" | "monochrome";
export type TaskbarShape = "island" | "compact" | "docked";
export type TaskbarStyle = "clear" | "translucent" | "blur" | "acrylic" | "opaque" | "normal";
export type TaskbarMaximizedStyle = "acrylic" | "opaque" | "blur" | "auto_hide";
export type TaskbarAlignment = "center" | "left";
export type TaskbarNotificationAction = "windows" | "notch";

export interface PinnedApp {
  name: string;
  target: string;
  icon_data_url?: string | null;
}

export type Living = {
  density:"compact"|"standard"|"comfortable"; margin:number;
  rim:boolean; telemetry:boolean; cpu:boolean; ram:boolean; media:boolean; hour24:boolean; date:boolean; bounce:boolean; tray:boolean; start:boolean; solo:boolean; timer:boolean; clipboard:boolean; thumbnails:boolean;
  enabled: boolean;
  layout: "split_widgets" | "island" | "docked";
  replace: boolean;
  manual: boolean;
  seconds: boolean;
  switcher: boolean;
  quiet: boolean;
};
export interface TaskbarSettings {
  living: Living;
  taskbar_enabled: boolean;
  taskbar_integration: "native_styled";
  taskbar_mode: TaskbarMode;
  taskbar_auto_slim: boolean;
  taskbar_slim_indicator_visible: boolean;
  taskbar_notification_action: TaskbarNotificationAction;
  taskbar_reclaim_work_area: boolean;
  taskbar_icon_style: TaskbarIconStyle;
  taskbar_shape: TaskbarShape;
  taskbar_hide_native: boolean;
  taskbar_wave_effect: boolean;
  taskbar_show_media: boolean;
  taskbar_style: TaskbarStyle;
  taskbar_opacity: number;
  taskbar_tint_hex: string;
  taskbar_use_skin_tint: boolean;
  taskbar_dynamic_maximized: boolean;
  taskbar_maximized_style: TaskbarMaximizedStyle;
  start_drawer_enabled: boolean;
  start_menu_win_key: boolean;
  start_menu_alt_space: boolean;
  start_drawer_pinned: PinnedApp[];
}

export const taskbarDefaults: TaskbarSettings = {
  living: {density:"standard",margin:9,rim:true,telemetry:true,cpu:true,ram:true,media:true,hour24:false,date:true,bounce:true,tray:true,start:true,solo:false,timer:true,clipboard:true,thumbnails:true,enabled:false, layout:"split_widgets", replace:false, manual:false, seconds:false, switcher:false, quiet:false},
  taskbar_enabled: false,
  taskbar_integration: "native_styled",
  taskbar_mode: "floating",
  taskbar_auto_slim: false,
  taskbar_slim_indicator_visible: false,
  taskbar_notification_action: "windows",
  taskbar_reclaim_work_area: false,
  taskbar_icon_style: "original",
  taskbar_shape: "island",
  taskbar_hide_native: false,
  taskbar_wave_effect: false,
  taskbar_show_media: false,
  taskbar_style: "acrylic",
  taskbar_opacity: 0.55,
  taskbar_tint_hex: "#0d1016",
  taskbar_use_skin_tint: true,
  taskbar_dynamic_maximized: true,
  taskbar_maximized_style: "opaque",
  start_drawer_enabled: false,
  start_menu_win_key: false,
  start_menu_alt_space: false,
  start_drawer_pinned: [],
};

export type NativePreference = "alignment" | "auto_hide";
export type NativePreferences = Record<NativePreference, number | null> & { warnings: string[] };

export interface TaskbarState {
  enabled: boolean;
  style: TaskbarStyle;
  alignment: TaskbarAlignment;
  native: NativePreferences;
  error: string | null;
}

export const taskbarApi = {
  living(action: string, value: unknown = null) {
    return call<unknown>("living_action", {action, value});
  },
  reset<T>() {return call<T>("taskbar_reset");},
  async state(): Promise<TaskbarState | null> {
    if (browserPreview) return null;
    return call<TaskbarState>("taskbar_state");
  },
  async setNative(key: NativePreference, value: number): Promise<void> {
    if (!browserPreview) await call<void>("taskbar_set_native", { key, value });
  },
  async revertNow<T = unknown>(): Promise<T | null> {
    if (browserPreview) return null;
    return call<T>("taskbar_revert_now");
  },
};
