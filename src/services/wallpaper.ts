import { browserPreview } from "./tauri";
import { call, sub } from "./studio101";
import type { SkinTokens } from "./skins";

export type WallpaperMode = "skin" | "custom";
export type WallpaperFit = "cover" | "contain" | "fill";
export type WallpaperPauseReason =
  | "fullscreen"
  | "maximized"
  | "battery"
  | "manual"
  | "active";

export interface WallpaperPowerState {
  paused: boolean;
  reason: WallpaperPauseReason | string;
}

export interface WallpaperSettings {
  wallpaper_enabled: boolean;
  wallpaper_mode: WallpaperMode;
  wallpaper_custom_path: string | null;
  wallpaper_fit: WallpaperFit;
  wallpaper_pause_fullscreen: boolean;
  wallpaper_pause_maximized: boolean;
  wallpaper_pause_battery: boolean;
  wallpaper_dim: number;
  wallpaper_muted: boolean;
  wallpaper_monitor: string;
}

export const wallpaperDefaults: WallpaperSettings = {
  wallpaper_enabled: false,
  wallpaper_mode: "skin",
  wallpaper_custom_path: null,
  wallpaper_fit: "cover",
  wallpaper_pause_fullscreen: true,
  wallpaper_pause_maximized: true,
  wallpaper_pause_battery: true,
  wallpaper_dim: 0,
  wallpaper_muted: true,
  wallpaper_monitor: "primary",
};

export interface WallpaperState {
  enabled: boolean;
  mode: WallpaperMode;
  fit: WallpaperFit;
  dim: number;
  muted: boolean;
  monitor: string;
  pause_fullscreen: boolean;
  pause_maximized: boolean;
  pause_battery: boolean;
  power_state: WallpaperPowerState;
  source_kind: "css" | "video" | "image";
  skin_id: string;
  skin_name: string;
  preset: string;
  custom_path: string | null;
  custom_filename: string | null;
  media_path: string | null;
  image_data_url: string | null;
  playback_error?: string | null;
  tokens: SkinTokens;
}

export function formatWallpaperStatus(
  enabled: boolean,
  power?: WallpaperPowerState | null,
): string {
  if (!enabled) return "Off";
  if (power?.paused) {
    switch (power.reason) {
      case "fullscreen":
        return "Paused (Fullscreen)";
      case "maximized":
        return "Paused (Maximized)";
      case "battery":
        return "Paused (Battery)";
      case "manual":
        return "Paused (Manual)";
      default:
        return "Paused";
    }
  }
  return "Active";
}

export const wallpaperApi = {
  async state(): Promise<WallpaperState | null> {
    if (browserPreview) return null;
    try {
      return await call<WallpaperState>("wallpaper_state");
    } catch {
      return null;
    }
  },
  async pickMedia<T = unknown>(): Promise<T | null> {
    if (browserPreview) {
      throw new Error("Picking local wallpaper media is available in the desktop app.");
    }
    return call<T | null>("wallpaper_pick_media");
  },
  async clearMedia<T = unknown>(): Promise<T> {
    if (browserPreview) {
      return {} as T;
    }
    return call<T>("wallpaper_clear_media");
  },
  async setPaused(paused: boolean): Promise<WallpaperPowerState> {
    if (browserPreview) {
      return { paused, reason: paused ? "manual" : "active" };
    }
    return call<WallpaperPowerState>("wallpaper_set_paused", { paused });
  },
  subscribeUpdated(cb: (state: WallpaperState) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<WallpaperState>("wallpaper:updated", cb);
  },
  subscribePowerState(cb: (state: WallpaperPowerState) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<WallpaperPowerState>("wallpaper:power_state", cb);
  },
  subscribeError(cb: (error: string | null) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<string | null>("wallpaper:error", cb);
  },
};
