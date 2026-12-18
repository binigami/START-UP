import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  defaults,
  type Settings,
  type Action,
  type Display,
} from "../features/settings/types";
export const browserPreview = !isTauri();
let preview: Settings = { ...defaults };
export const settingsApi = {
  load: () =>
    browserPreview
      ? Promise.resolve({ ...preview })
      : invoke<Settings>("settings_get"),
  patch: (patch: Partial<Settings>) =>
    browserPreview
      ? Promise.resolve((preview = { ...preview, ...patch }))
      : invoke<Settings>("settings_patch", { patch }),
  subscribe: (cb: (s: Settings) => void) =>
    browserPreview
      ? Promise.resolve(() => {})
      : listen<Settings>("settings:updated", (e) => cb(e.payload)),
  monitors: () =>
    browserPreview
      ? Promise.resolve<Display[]>([])
      : invoke<Display[]>("list_monitors"),
  path: () =>
    browserPreview
      ? Promise.resolve("Browser preview · in memory only")
      : invoke<string>("settings_path"),
  action: async (a: Action): Promise<Settings | undefined | null> => {
    if (!browserPreview) return invoke<Settings | undefined | null>(a);
    if (a === "pick_live_video" || a === "clear_live_video")
      throw new Error(
        "Use the desktop Settings window to select a local video.",
      );
    if (a === "settings_reset") preview = { ...defaults };
    else if (a === "reset_bar_position")
      preview = {
        ...preview,
        bar_position: "center",
        bar_monitor: "primary",
        bar_edge_margin_px: defaults.bar_edge_margin_px,
        island_top_offset_px: defaults.island_top_offset_px,
        island_custom_x: null,
        island_custom_y: null,
      };
    else if (a === "reset_dock_position")
      preview = { ...preview, dock_x: null, dock_y: null };
    return a === "pulse_dock_preview" ? undefined : { ...preview };
  },
};
