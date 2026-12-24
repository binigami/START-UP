import { invoke } from "@tauri-apps/api/core";
import { browserPreview } from "./tauri";

export type ScreenToolMode = "eyedropper" | "ruler" | "snip" | "ocr" | "pin";

export interface ScreenToolsSettings {
  screen_tools_hotkeys_enabled: boolean;
  screen_ocr_hotkey_enabled: boolean;
  screen_pin_hotkey_enabled: boolean;
  screen_ocr_fix_line_breaks: boolean;
  screen_pin_opacity_pct: number;
  recent_color_swatches: string[];
}

export const screenToolsDefaults: ScreenToolsSettings = {
  screen_tools_hotkeys_enabled: false,
  screen_ocr_hotkey_enabled: false,
  screen_pin_hotkey_enabled: false,
  screen_ocr_fix_line_breaks: false,
  screen_pin_opacity_pct: 100,
  recent_color_swatches: [],
};

export const screenToolsApi = {
  hotkeys: () => browserPreview ? Promise.resolve("Preview only") : invoke<string>("screen_hotkeys"),
  open: (mode: ScreenToolMode): Promise<void> =>
    browserPreview
      ? Promise.resolve()
      : invoke<void>("screen_tools_open", { mode }),
  commitColor: (hex: string, formatted: string): Promise<string[]> =>
    browserPreview
      ? Promise.resolve([hex])
      : invoke<string[]>("screen_tools_commit_color", { hex, formatted }),
};
