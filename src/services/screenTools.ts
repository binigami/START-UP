import { invoke } from "@tauri-apps/api/core";
import { browserPreview } from "./tauri";

export type ScreenToolMode = "eyedropper" | "ruler" | "snip";

export interface ScreenToolsSettings {
  screen_tools_hotkeys_enabled: boolean;
  recent_color_swatches: string[];
}

export const screenToolsDefaults: ScreenToolsSettings = {
  screen_tools_hotkeys_enabled: false,
  recent_color_swatches: [],
};

export const screenToolsApi = {
  open: (mode: ScreenToolMode): Promise<void> =>
    browserPreview
      ? Promise.resolve()
      : invoke<void>("screen_tools_open", { mode }),
  commitColor: (hex: string, formatted: string): Promise<string[]> =>
    browserPreview
      ? Promise.resolve([hex])
      : invoke<string[]>("screen_tools_commit_color", { hex, formatted }),
};
