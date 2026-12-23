import { browserPreview } from "./tauri";
import { call, sub } from "./studio101";

export type ActiveSkinSurface = "notch" | "dock" | "settings" | "wallpaper" | "widgets" | "taskbar";
export type SkinSurface = ActiveSkinSurface;

export interface SkinSlots {
  notch: string;
  dock: string;
  settings: string;
  wallpaper: string;
  widgets: string;
  taskbar: string;
}

export interface SkinSettings {
  skin_slots: SkinSlots;
}

export const defaultSkinSlots: SkinSlots = {
  notch: "default",
  dock: "default",
  settings: "default",
  wallpaper: "default",
  widgets: "default",
  taskbar: "default",
};

export const skinDefaults: SkinSettings = {
  skin_slots: { ...defaultSkinSlots },
};

export interface SkinTokens {
  accent: string;
  accent_soft: string;
  surface_bg: string;
  surface_border: string;
  glow: string;
  radius_scale: number;
}

export interface ExportedSkinResult {
  path: string;
  filename: string;
  id: string;
  name: string;
  bytes: number;
}

export interface SkinSummary {
  id: string;
  name: string;
  author: string;
  version: string;
  category: string;
  description: string;
  surfaces: string[];
  builtin: boolean;
  tokens: SkinTokens;
  notch?: {
    mascot_asset?: string;
    mascot_kind?: string;
    backdrop_asset?: string;
    label?: string;
    builtin_mascot?: string;
  } | null;
  dock?: {
    wheel_style?: string;
    rim_accent?: string;
    center_asset?: string;
    backdrop_asset?: string;
    builtin_emblem?: string;
  } | null;
  settings?: {
    backdrop_asset?: string;
    card_tint?: string;
    backdrop_style?: string;
  } | null;
  wallpaper?: {
    media_asset?: string;
    media_kind?: string;
    builtin_preset?: string;
    fit?: string;
    label?: string;
  } | null;
  widgets?: {
    card_bg?: string;
    card_border?: string;
    accent?: string;
    glow?: string;
    clock_style?: string;
    radius_scale?: number;
  } | null;
  taskbar?: {
    tint_hex?: string;
    rim_accent?: string;
    glow?: string;
    drawer_bg?: string;
    drawer_border?: string;
    recommended_style?: string;
    opacity?: number;
  } | null;
}

export interface ResolvedSurfaceSkin {
  surface: string;
  skin_id: string;
  name: string;
  builtin: boolean;
  tokens: SkinTokens;
  mascot_kind?: string | null;
  mascot_data_url?: string | null;
  mascot_lottie?: unknown;
  builtin_mascot?: string | null;
  backdrop_data_url?: string | null;
  label?: string | null;
  wheel_style?: string | null;
  rim_accent?: string | null;
  center_data_url?: string | null;
  builtin_emblem?: string | null;
  card_tint?: string | null;
  backdrop_style?: string | null;
  widgets_card_bg?: string | null;
  widgets_card_border?: string | null;
  widgets_accent?: string | null;
  widgets_glow?: string | null;
  widgets_clock_style?: string | null;
  widgets_radius_scale?: number | null;
  taskbar_tint_hex?: string | null;
  taskbar_rim_accent?: string | null;
  taskbar_glow?: string | null;
  taskbar_drawer_bg?: string | null;
  taskbar_drawer_border?: string | null;
  taskbar_recommended_style?: string | null;
  taskbar_opacity?: number | null;
}

export const BUILTIN_SKINS: SkinSummary[] = [
  {
    id: "default",
    name: "Obsidian Studio",
    author: "Start Up Studio",
    version: "1.0.0",
    category: "Studio",
    description: "Signature dark living glass with the original sleeping cat mascot.",
    surfaces: ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"],
    builtin: true,
    tokens: {
      accent: "#96afff",
      accent_soft: "rgba(150, 175, 255, 0.20)",
      surface_bg: "#0b0d14",
      surface_border: "rgba(255, 255, 255, 0.14)",
      glow: "rgba(150, 175, 255, 0.36)",
      radius_scale: 1.0,
    },
    notch: { label: "Sleeping Cat" },
    dock: { wheel_style: "studio-glass", rim_accent: "#96afff" },
    settings: { card_tint: "rgba(150, 175, 255, 0.06)", backdrop_style: "obsidian-studio" },
    wallpaper: { media_kind: "css", builtin_preset: "default", fit: "cover", label: "Obsidian Horizon" },
    widgets: { card_bg: "rgba(11, 13, 20, 0.82)", card_border: "rgba(255, 255, 255, 0.14)", accent: "#96afff", glow: "rgba(150, 175, 255, 0.36)", clock_style: "studio-clean", radius_scale: 1.0 },
    taskbar: { tint_hex: "#0d1016", rim_accent: "#96afff", glow: "rgba(150, 175, 255, 0.34)", drawer_bg: "rgba(11, 13, 20, 0.88)", drawer_border: "rgba(255, 255, 255, 0.14)", recommended_style: "acrylic", opacity: 0.55 },
  },
  {
    id: "apex-gt",
    name: "Apex GT",
    author: "Start Up Studio",
    version: "1.0.0",
    category: "Motorsport",
    description: "Carbon-crimson tachometer notch, alloy-spoke caliper wheel, and dark cockpit glass.",
    surfaces: ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"],
    builtin: true,
    tokens: {
      accent: "#ff3b4e",
      accent_soft: "rgba(255, 59, 78, 0.22)",
      surface_bg: "#121015",
      surface_border: "rgba(255, 72, 92, 0.36)",
      glow: "rgba(255, 59, 78, 0.48)",
      radius_scale: 0.92,
    },
    notch: { label: "RPM Tachometer", builtin_mascot: "apex-gt" },
    dock: { wheel_style: "alloy-caliper", rim_accent: "#ff3b4e", builtin_emblem: "apex-gt" },
    settings: { card_tint: "rgba(255, 59, 78, 0.08)", backdrop_style: "carbon-cockpit" },
    wallpaper: { media_kind: "css", builtin_preset: "apex-gt", fit: "cover", label: "Carbon Horizon Grid" },
    widgets: { card_bg: "rgba(18, 16, 21, 0.86)", card_border: "rgba(255, 72, 92, 0.36)", accent: "#ff3b4e", glow: "rgba(255, 59, 78, 0.48)", clock_style: "cockpit-mono", radius_scale: 0.92 },
    taskbar: { tint_hex: "#1c0c12", rim_accent: "#ff3b4e", glow: "rgba(255, 59, 78, 0.48)", drawer_bg: "rgba(18, 12, 16, 0.90)", drawer_border: "rgba(255, 72, 92, 0.38)", recommended_style: "acrylic", opacity: 0.62 },
  },
  {
    id: "solar-ki",
    name: "Solar Ki",
    author: "Start Up Studio",
    version: "1.0.0",
    category: "Anime Energy",
    description: "Radiant amber-gold Ki energy orb, luminous star-core radial wheel, and twilight aura.",
    surfaces: ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"],
    builtin: true,
    tokens: {
      accent: "#ffb326",
      accent_soft: "rgba(255, 179, 38, 0.24)",
      surface_bg: "#131022",
      surface_border: "rgba(255, 190, 64, 0.38)",
      glow: "rgba(255, 146, 24, 0.52)",
      radius_scale: 1.05,
    },
    notch: { label: "Ki Energy Orb", builtin_mascot: "solar-ki" },
    dock: { wheel_style: "star-core", rim_accent: "#ffb326", builtin_emblem: "solar-ki" },
    settings: { card_tint: "rgba(255, 179, 38, 0.09)", backdrop_style: "twilight-aura" },
    wallpaper: { media_kind: "css", builtin_preset: "solar-ki", fit: "cover", label: "Twilight Ki Aura" },
    widgets: { card_bg: "rgba(19, 16, 34, 0.84)", card_border: "rgba(255, 190, 64, 0.38)", accent: "#ffb326", glow: "rgba(255, 146, 24, 0.52)", clock_style: "aura-radiant", radius_scale: 1.08 },
    taskbar: { tint_hex: "#1c1528", rim_accent: "#ffb326", glow: "rgba(255, 146, 24, 0.52)", drawer_bg: "rgba(19, 16, 34, 0.88)", drawer_border: "rgba(255, 190, 64, 0.40)", recommended_style: "acrylic", opacity: 0.58 },
  },
  {
    id: "chrono-core",
    name: "Chrono Core",
    author: "Start Up Studio",
    version: "1.0.0",
    category: "Sci-Fi Dial",
    description: "Emerald-core reactor emblem, sci-fi chronometer radial dial, and laboratory glass.",
    surfaces: ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"],
    builtin: true,
    tokens: {
      accent: "#3df58a",
      accent_soft: "rgba(61, 245, 138, 0.22)",
      surface_bg: "#08140e",
      surface_border: "rgba(74, 248, 148, 0.36)",
      glow: "rgba(61, 245, 138, 0.48)",
      radius_scale: 1.0,
    },
    notch: { label: "Reactor Core", builtin_mascot: "chrono-core" },
    dock: { wheel_style: "chrono-dial", rim_accent: "#3df58a", builtin_emblem: "chrono-core" },
    settings: { card_tint: "rgba(61, 245, 138, 0.08)", backdrop_style: "emerald-lab" },
    wallpaper: { media_kind: "css", builtin_preset: "chrono-core", fit: "cover", label: "Emerald Reactor Grid" },
    widgets: { card_bg: "rgba(8, 20, 14, 0.85)", card_border: "rgba(74, 248, 148, 0.36)", accent: "#3df58a", glow: "rgba(61, 245, 138, 0.48)", clock_style: "chrono-dial", radius_scale: 1.0 },
    taskbar: { tint_hex: "#081911", rim_accent: "#3df58a", glow: "rgba(61, 245, 138, 0.48)", drawer_bg: "rgba(8, 20, 14, 0.89)", drawer_border: "rgba(74, 248, 148, 0.38)", recommended_style: "acrylic", opacity: 0.60 },
  },
  {
    id: "neon-cyber",
    name: "Neon Cyber",
    author: "Start Up Studio",
    version: "1.0.0",
    category: "Synthwave",
    description: "Electric cyan and hot magenta synthwave glass, neon horizon grid, and geometric cyber-visor notch.",
    surfaces: ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"],
    builtin: true,
    tokens: {
      accent: "#00f0ff",
      accent_soft: "rgba(0, 240, 255, 0.24)",
      surface_bg: "#0b0818",
      surface_border: "rgba(255, 43, 214, 0.42)",
      glow: "rgba(0, 240, 255, 0.52)",
      radius_scale: 0.96,
    },
    notch: { label: "Cyber Visor", builtin_mascot: "neon-cyber" },
    dock: { wheel_style: "synth-grid", rim_accent: "#ff2bd6", builtin_emblem: "neon-cyber" },
    settings: { card_tint: "rgba(255, 43, 214, 0.08)", backdrop_style: "neon-synthwave" },
    wallpaper: { media_kind: "css", builtin_preset: "neon-cyber", fit: "cover", label: "Neon Synthwave Grid" },
    widgets: { card_bg: "rgba(11, 8, 24, 0.86)", card_border: "rgba(0, 240, 255, 0.40)", accent: "#00f0ff", glow: "rgba(255, 43, 214, 0.48)", clock_style: "cyber-hud", radius_scale: 0.96 },
    taskbar: { tint_hex: "#120a24", rim_accent: "#00f0ff", glow: "rgba(255, 43, 214, 0.50)", drawer_bg: "rgba(11, 8, 24, 0.90)", drawer_border: "rgba(0, 240, 255, 0.42)", recommended_style: "acrylic", opacity: 0.62 },
  },
  {
    id: "nord-frost",
    name: "Nord Frost",
    author: "Start Up Studio",
    version: "1.0.0",
    category: "Arctic Minimal",
    description: "Minimalist arctic studio glass in frost-ice blue and slate-obsidian with aurora mist and crystalline diamond notch.",
    surfaces: ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"],
    builtin: true,
    tokens: {
      accent: "#88c0d0",
      accent_soft: "rgba(136, 192, 208, 0.22)",
      surface_bg: "#141923",
      surface_border: "rgba(136, 192, 208, 0.34)",
      glow: "rgba(129, 161, 193, 0.42)",
      radius_scale: 1.04,
    },
    notch: { label: "Frost Crystal", builtin_mascot: "nord-frost" },
    dock: { wheel_style: "arctic-ring", rim_accent: "#88c0d0", builtin_emblem: "nord-frost" },
    settings: { card_tint: "rgba(136, 192, 208, 0.07)", backdrop_style: "arctic-studio" },
    wallpaper: { media_kind: "css", builtin_preset: "nord-frost", fit: "cover", label: "Arctic Aurora Mist" },
    widgets: { card_bg: "rgba(20, 25, 35, 0.84)", card_border: "rgba(136, 192, 208, 0.34)", accent: "#88c0d0", glow: "rgba(129, 161, 193, 0.42)", clock_style: "arctic-minimal", radius_scale: 1.04 },
    taskbar: { tint_hex: "#161c26", rim_accent: "#88c0d0", glow: "rgba(136, 192, 208, 0.38)", drawer_bg: "rgba(20, 25, 35, 0.88)", drawer_border: "rgba(136, 192, 208, 0.34)", recommended_style: "acrylic", opacity: 0.56 },
  },
];

export function resolveBuiltinSurface(surface: ActiveSkinSurface, skinId: string): ResolvedSurfaceSkin {
  const pack = BUILTIN_SKINS.find((p) => p.id === skinId) ?? BUILTIN_SKINS[0];
  return {
    surface,
    skin_id: pack.id,
    name: pack.name,
    builtin: pack.builtin,
    tokens: pack.tokens,
    builtin_mascot: pack.notch?.builtin_mascot ?? null,
    label: pack.notch?.label ?? null,
    wheel_style: pack.dock?.wheel_style ?? null,
    rim_accent: pack.dock?.rim_accent ?? null,
    builtin_emblem: pack.dock?.builtin_emblem ?? null,
    card_tint: pack.settings?.card_tint ?? null,
    backdrop_style: pack.settings?.backdrop_style ?? null,
    widgets_card_bg: pack.widgets?.card_bg ?? null,
    widgets_card_border: pack.widgets?.card_border ?? null,
    widgets_accent: pack.widgets?.accent ?? null,
    widgets_glow: pack.widgets?.glow ?? null,
    widgets_clock_style: pack.widgets?.clock_style ?? null,
    widgets_radius_scale: pack.widgets?.radius_scale ?? null,
    taskbar_tint_hex: pack.taskbar?.tint_hex ?? null,
    taskbar_rim_accent: pack.taskbar?.rim_accent ?? null,
    taskbar_glow: pack.taskbar?.glow ?? null,
    taskbar_drawer_bg: pack.taskbar?.drawer_bg ?? null,
    taskbar_drawer_border: pack.taskbar?.drawer_border ?? null,
    taskbar_recommended_style: pack.taskbar?.recommended_style ?? null,
    taskbar_opacity: pack.taskbar?.opacity ?? null,
  };
}

export const skinsApi = {
  async list(): Promise<SkinSummary[]> {
    if (browserPreview) return BUILTIN_SKINS;
    try {
      const rows = await call<SkinSummary[]>("skins_list");
      return Array.isArray(rows) && rows.length > 0 ? rows : BUILTIN_SKINS;
    } catch {
      return BUILTIN_SKINS;
    }
  },
  async importPick(): Promise<SkinSummary | null> {
    if (browserPreview) {
      throw new Error("Importing .startskin archives is available in the desktop app.");
    }
    return call<SkinSummary | null>("skins_import_pick");
  },
  async exportPack(skinId: string): Promise<ExportedSkinResult | null> {
    if (browserPreview) {
      throw new Error("Exporting .startskin archives is available in the desktop app.");
    }
    return call<ExportedSkinResult | null>("skins_export_pack", { skinId });
  },
  async exportMix(name: string, author: string): Promise<ExportedSkinResult | null> {
    if (browserPreview) {
      throw new Error("Exporting mixed .startskin packs is available in the desktop app.");
    }
    return call<ExportedSkinResult | null>("skins_export_mix", { name, author });
  },
  async remove(id: string): Promise<SkinSlots> {
    if (browserPreview) return { ...defaultSkinSlots };
    return call<SkinSlots>("skins_delete", { id });
  },
  async applySlot(surface: ActiveSkinSurface, skinId: string): Promise<SkinSlots> {
    if (browserPreview) return { ...defaultSkinSlots, [surface]: skinId };
    return call<SkinSlots>("skins_apply_slot", { surface, skinId });
  },
  async applyPack(skinId: string): Promise<SkinSlots> {
    if (browserPreview) {
      return skinId === "default"
        ? { ...defaultSkinSlots }
        : { ...defaultSkinSlots, notch: skinId, dock: skinId, settings: skinId, wallpaper: skinId, widgets: skinId, taskbar: skinId };
    }
    return call<SkinSlots>("skins_apply_pack", { skinId });
  },
  async resolvedSurface(surface: ActiveSkinSurface, fallbackId = "default"): Promise<ResolvedSurfaceSkin> {
    if (browserPreview) return resolveBuiltinSurface(surface, fallbackId);
    try {
      return await call<ResolvedSurfaceSkin>("skins_resolved_surface", { surface });
    } catch {
      return resolveBuiltinSurface(surface, fallbackId);
    }
  },
  subscribe(cb: (slots: SkinSlots) => void): Promise<() => void> {
    if (browserPreview) return Promise.resolve(() => {});
    return sub<SkinSlots>("skins:updated", cb);
  },
};
