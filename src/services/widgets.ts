import { browserPreview } from "./tauri";
import { call, sub } from "./studio101";
import type { SkinTokens } from "./skins";

export type WidgetKind = "clock" | "system" | "media" | "scratchpad" | "focus";

export interface WidgetPlacement {
  id: string;
  kind: WidgetKind | string;
  enabled: boolean;
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface PinnedSnippet {
  id: string;
  label: string;
  value: string;
}

export interface WidgetSettings {
  widgets_enabled: boolean;
  widgets_locked: boolean;
  widgets_snap_grid: number;
  widgets_opacity: number;
  widgets_monitor: string;
  widgets_items: WidgetPlacement[];
  scratchpad_text: string;
  pinned_snippets: PinnedSnippet[];
}

export const defaultWidgetItems: WidgetPlacement[] = [
  { id: "clock", kind: "clock", enabled: true, x: 36, y: 48, w: 288, h: 156 },
  { id: "system", kind: "system", enabled: true, x: 36, y: 216, w: 288, h: 156 },
  { id: "media", kind: "media", enabled: true, x: 36, y: 384, w: 288, h: 144 },
  { id: "scratchpad", kind: "scratchpad", enabled: true, x: 336, y: 48, w: 312, h: 240 },
  { id: "focus", kind: "focus", enabled: true, x: 336, y: 300, w: 312, h: 168 },
];

export const widgetsDefaults: WidgetSettings = {
  widgets_enabled: false,
  widgets_locked: false,
  widgets_snap_grid: 12,
  widgets_opacity: 0.92,
  widgets_monitor: "primary",
  widgets_items: defaultWidgetItems.map((it) => ({ ...it })),
  scratchpad_text: "",
  pinned_snippets: [],
};

export interface WidgetsPowerState {
  occluded: boolean;
  reason: string;
}

export interface WidgetsState {
  enabled: boolean;
  locked: boolean;
  snap_grid: number;
  opacity: number;
  monitor: string;
  edit_mode: boolean;
  occluded: boolean;
  reduce_motion: boolean;
  items: WidgetPlacement[];
  scratchpad_text: string;
  pinned_snippets: PinnedSnippet[];
  skin_id: string;
  skin_name: string;
  tokens: SkinTokens;
  card_bg: string;
  card_border: string;
  accent: string;
  glow: string;
  clock_style: string;
  radius_scale: number;
  power_state: WidgetsPowerState;
}

export interface SystemGlance {
  cpu_pct: number;
  ram_pct: number;
  ram_used_mb: number;
  ram_total_mb: number;
  battery_pct: number | null;
  battery_charging: boolean;
  on_battery: boolean;
}

export const widgetsApi = {
  async state(): Promise<WidgetsState | null> {
    if (browserPreview) return null;
    try {
      return await call<WidgetsState>("widgets_state");
    } catch {
      return null;
    }
  },
  async updateLayout<T = unknown>(items: WidgetPlacement[]): Promise<T | null> {
    if (browserPreview) return null;
    return call<T>("widgets_update_layout", { items });
  },
  async saveScratchpad<T = unknown>(
    text?: string,
    snippets?: PinnedSnippet[],
  ): Promise<T | null> {
    if (browserPreview) return null;
    return call<T>("widgets_scratchpad_save", { text, snippets });
  },
  async copySnippet(value: string): Promise<void> {
    if (browserPreview) {
      try {
        await navigator.clipboard?.writeText(value);
      } catch {
        /* ignore in preview */
      }
      return;
    }
    await call<void>("widgets_copy_snippet", { value });
  },
  async setEditMode(editMode: boolean): Promise<boolean> {
    if (browserPreview) return editMode;
    return call<boolean>("widgets_set_edit_mode", { editMode });
  },
  subscribeUpdated(cb: (state: WidgetsState) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<WidgetsState>("widgets:updated", cb);
  },
  subscribePowerState(cb: (state: WidgetsPowerState) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<WidgetsPowerState>("widgets:power_state", cb);
  },
};
