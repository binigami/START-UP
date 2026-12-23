import { browserPreview } from "./tauri";
import { call, sub } from "./studio101";
import type { SkinTokens } from "./skins";

export type TaskbarMode = "floating" | "docked";
export type TaskbarIconStyle = "original" | "monochrome";
export type TaskbarShape = "island" | "compact" | "docked";
export type TaskbarStyle = "clear" | "blur" | "acrylic" | "opaque" | "normal";
export type TaskbarMaximizedStyle = "acrylic" | "opaque" | "blur";
export type TaskbarAlignment = "center" | "left";
export type TaskbarNotificationAction = "windows" | "notch";

export interface PinnedApp {
  name: string;
  target: string;
  icon_data_url?: string | null;
}

export interface TaskbarSettings {
  taskbar_enabled: boolean;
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
  taskbar_enabled: false,
  taskbar_mode: "floating",
  taskbar_auto_slim: true,
  taskbar_slim_indicator_visible: true,
  taskbar_notification_action: "windows",
  taskbar_reclaim_work_area: true,
  taskbar_icon_style: "original",
  taskbar_shape: "island",
  taskbar_hide_native: true,
  taskbar_wave_effect: true,
  taskbar_show_media: true,
  taskbar_style: "acrylic",
  taskbar_opacity: 0.55,
  taskbar_tint_hex: "#0d1016",
  taskbar_use_skin_tint: true,
  taskbar_dynamic_maximized: true,
  taskbar_maximized_style: "opaque",
  start_drawer_enabled: false,
  start_menu_win_key: true,
  start_menu_alt_space: true,
  start_drawer_pinned: [],
};

export interface TaskbarState {
  enabled: boolean;
  mode: TaskbarMode;
  auto_slim: boolean;
  slim_indicator_visible: boolean;
  notification_action: TaskbarNotificationAction;
  reclaim_work_area: boolean;
  icon_style: TaskbarIconStyle;
  shape: TaskbarShape;
  hide_native: boolean;
  native_hidden: boolean;
  wave_effect: boolean;
  show_media: boolean;
  style: TaskbarStyle;
  effective_style: TaskbarStyle;
  opacity: number;
  tint_hex: string;
  effective_tint_hex: string;
  use_skin_tint: boolean;
  dynamic_maximized: boolean;
  maximized_style: TaskbarMaximizedStyle;
  any_maximized: boolean;
  alignment: TaskbarAlignment;
  start_drawer_enabled: boolean;
  start_menu_win_key: boolean;
  start_menu_alt_space: boolean;
  start_drawer_open: boolean;
  start_drawer_pinned: PinnedApp[];
  reduce_motion: boolean;
  skin_id: string;
  skin_name: string;
  tokens: SkinTokens;
  rim_accent: string;
  glow: string;
  drawer_bg: string;
  drawer_border: string;
  user_name: string;
  pc_name: string;
}

export const taskbarApi = {
  async state(): Promise<TaskbarState | null> {
    if (browserPreview) return null;
    try {
      return await call<TaskbarState>("taskbar_state");
    } catch {
      return null;
    }
  },
  async setAlignment(alignment: TaskbarAlignment): Promise<TaskbarAlignment> {
    if (browserPreview) return alignment;
    return call<TaskbarAlignment>("taskbar_set_alignment", { alignment });
  },
  async revertNow<T = unknown>(): Promise<T | null> {
    if (browserPreview) return null;
    return call<T>("taskbar_revert_now");
  },
  async trayAction(
    action: "overflow" | "quick_settings" | "calendar" | "settings" | "restore" | "quit"
  ): Promise<void> {
    if (!browserPreview) await call<void>("taskbar_tray_action", { action });
  },
  async toggleStartDrawer(open?: boolean): Promise<boolean> {
    if (browserPreview) return Boolean(open);
    return call<boolean>("start_drawer_toggle", open === undefined ? {} : { open });
  },
  subscribeUpdated(cb: (state: TaskbarState) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<TaskbarState>("taskbar:updated", cb);
  },
};
