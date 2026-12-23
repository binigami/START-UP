# `.startskin` Package Specification (Schema v1)

A `.startskin` file is a standard ZIP archive containing a **100% declarative** skin pack for Start Up Notch. Skins may style all six desktop surfaces independently (`notch`, `dock`, `settings`, `wallpaper`, `widgets`, and `taskbar`).

## Zero-Executable Security Contract

`.startskin` archives **never** contain executable code, raw CSS stylesheets, HTML, or active SVG markup.

### Hard Archive Limits
| Limit | Value |
|---|---|
| Max compressed `.startskin` size | **64 MiB** |
| Max total uncompressed bytes | **64 MiB** |
| Max archive entries | **48** |
| Max standard asset size (image / Lottie JSON) | **8 MiB** |
| Max wallpaper video asset size (`.mp4` / `.webm`) | **50 MiB** |

### Strict Path & File Allowlist
- **Allowed entries:**
  - `manifest.json` at archive root
  - `assets/<filename>.{png,webp,jpg,jpeg,gif,mp4,webm,json}` (single directory level under `assets/`)
- **Strictly rejected:**
  - Zip-Slip / path traversal (`..`, absolute `/`, backslashes `\`, drive prefixes `:`, null bytes, duplicate case-folded paths)
  - Unix symlinks (`S_IFLNK` mode bits)
  - Any executable or active file extension: `.js`, `.mjs`, `.cjs`, `.html`, `.htm`, `.css`, `.svg`, `.exe`, `.bat`, `.ps1`, `.cmd`, `.dll`, `.vbs`, `.sh`
  - Raster files whose magic bytes do not match their extension (verified via `image::guess_format`)
  - Video files whose container header does not match their extension (`.mp4` ISO BMFF `ftyp`, `.webm` EBML + `webm`)
  - Lottie `.json` files containing JavaScript expression keys (`"x"` strings) or script-like payloads (`<script`, `javascript:`, `foreignObject`)
  - Any pack attempting to overwrite a built-in pack ID (`default`, `apex-gt`, `solar-ki`, `chrono-core`, `neon-cyber`, `nord-frost`)

### Strict CSS Token Sanitizer
All color tokens (`tokens.*`, `dock.rim_accent`, `settings.card_tint`, `widgets.card_bg`, `widgets.card_border`, `widgets.accent`, `widgets.glow`, `taskbar.tint_hex`, `taskbar.rim_accent`, `taskbar.glow`, `taskbar.drawer_bg`, `taskbar.drawer_border`) accept **only**:
- Hex colors: `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`
- Numeric `rgb(r, g, b)` or `rgba(r, g, b, a)` with channels in `0..=255` and finite alpha in `0.0..=1.0`

Any token containing `;`, `{`, `}`, `@`, `url(`, `expression(`, `javascript:`, `data:`, `var(`, quotes, or newlines is rejected at import time. `tokens.radius_scale` must be a finite float clamped to `[0.5, 2.0]`.

## `manifest.json` Format

```json
{
  "schema": 1,
  "id": "neon-pulse",
  "name": "Neon Pulse",
  "author": "Creator Name",
  "version": "1.0.0",
  "category": "Custom",
  "description": "Short description of the pack.",
  "surfaces": ["notch", "dock", "settings", "wallpaper", "widgets", "taskbar"],
  "tokens": {
    "accent": "#00e5ff",
    "accent_soft": "rgba(0, 229, 255, 0.22)",
    "surface_bg": "#0b1018",
    "surface_border": "rgba(0, 229, 255, 0.35)",
    "glow": "rgba(0, 229, 255, 0.45)",
    "radius_scale": 1.0
  },
  "notch": {
    "mascot_asset": "assets/mascot.png",
    "mascot_kind": "image",
    "backdrop_asset": "assets/notch-bg.webp",
    "label": "Neon Mascot"
  },
  "dock": {
    "wheel_style": "neon-ring",
    "rim_accent": "#00e5ff",
    "center_asset": "assets/emblem.png"
  },
  "settings": {
    "card_tint": "rgba(0, 229, 255, 0.08)"
  },
  "wallpaper": {
    "media_asset": "assets/loop.mp4",
    "media_kind": "video",
    "fit": "cover",
    "label": "Neon Horizon"
  },
  "widgets": {
    "card_bg": "rgba(11, 16, 24, 0.84)",
    "card_border": "rgba(0, 229, 255, 0.35)",
    "accent": "#00e5ff",
    "glow": "rgba(0, 229, 255, 0.45)",
    "clock_style": "studio-clean",
    "radius_scale": 1.0
  },
  "taskbar": {
    "tint_hex": "#0b1018",
    "rim_accent": "#00e5ff",
    "glow": "rgba(0, 229, 255, 0.45)",
    "drawer_bg": "rgba(11, 16, 24, 0.90)",
    "drawer_border": "rgba(0, 229, 255, 0.35)",
    "recommended_style": "acrylic",
    "opacity": 0.60
  }
}
```

## Atomic Install & Storage Layout
Validated user packs are staged in a temporary directory inside `<app_data>/skins/`, verified, and atomically renamed to `<app_data>/skins/<safe_id>/`. Built-in packs (`default`, `apex-gt`, `solar-ki`, `chrono-core`, `neon-cyber`, `nord-frost`) are compiled into the app and cannot be overwritten or deleted.

## 1-Click Pack & Mix Export
- **`skins_export_pack(skin_id)`**: Exports any installed built-in or user skin pack to a user-chosen local `.startskin` path (enforced via Win32 `GetSaveFileNameW` + local non-reparse path validation). Built-in packs are exported with a non-colliding `-pack` ID and stripped `builtin_*` fields so every exported archive is 100% importable. Archives are written to a sibling `.tmp` file, self-verified through `archive::validate_archive`, and atomically renamed into place.
- **`skins_export_mix(name, author)`**: Composes the user's current 6-surface `skin_slots` loadout (`notch`, `dock`, `settings`, `wallpaper`, `widgets`, `taskbar`) into one standalone schema-v1 `.startskin` pack with sanitized metadata, collision-free asset merging under `assets/`, and strict `validate_archive` self-check before atomic finalization.
- **Curated Community Packs (`docs/COMMUNITY_SKINS_MANIFEST.json`)**: Reproducible builder (`src-tauri/src/skins/pack_gen.rs`) exports all 5 curated showcase packs (`apex-gt.startskin`, `solar-ki.startskin`, `chrono-core.startskin`, `neon-cyber.startskin`, `nord-frost.startskin`) into `dist-skins/` and records their SHA-256 digests and palette metadata in `docs/COMMUNITY_SKINS_MANIFEST.json`.

## Per-Surface Mix-and-Match
Active assignments are stored in `settings.json` under `skin_slots`:

```json
"skin_slots": {
  "notch": "solar-ki",
  "dock": "chrono-core",
  "settings": "apex-gt",
  "wallpaper": "default",
  "widgets": "default",
  "taskbar": "default"
}
```

When a user skin is deleted, any slot referencing it automatically reverts to `"default"`.
