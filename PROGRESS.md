# Progress Log

## 2026-12-19 — Step 8.1: Dock Skins, Live Video, Custom Skin Placeholder

### Summary

This step adds three feature groups to the existing dual-shell notch/dock:

1. **Omnitrix & Pokéball Dock skins.** Two new SVG faceplate skins (no image assets)
   rendered through `public/dock-skins.js`. The `faceplate(flavor)` factory emits a
   100×100 inline SVG with gradient fills, decorative geometry, and an inert wheel
   hint ring for Omnitrix. The registry already contains `icon_orb`, `pet`,
   `chroma_sphere`, `pulse_ring`, and `minimal_core`; `omnitrix` and `pokeball`
   are the two new entries. Settings exposes both in the `Dock Skin` picker.

2. **Custom Skin marketplace placeholder.** `SurfaceOptions.tsx` and
   `types.ts` add `custom_skin` to the glass-theme enum. When selected,
   Settings shows a clearly-disabled "Coming soon" card with import disabled,
   and the shell falls back to the dark Chroma surface immediately. No
   network or file import is wired up.

3. **Live Video surface (MP4/WebM).** `public/live-video.js` +
   `public/live-video.css` implement the client-side renderer:
   - **Dominant-color extraction** via a 24×16 canvas sample of the
     `<video>` element (quantized 3-bit-per-channel bins weighted by
     saturation). The top bin becomes `--lv-rgb`; a secondary bin at
     distance > 80 becomes `--lv-edge-rgb`. On collapse, the last sampled
     palette persists as the rim tint. If no bin is found the CSS fallback
     is `rgb(115 147 206)`.
   - **Cross-shell palette sharing** through `BroadcastChannel('startup:local-video-palette:v1')`.
     The dock WebView receives the bar's sampled colors without running its own
     decoder. On `live-video:changed` Tauri event the memo is invalidated.
   - **State machine**: `loading → sample → palette | frame → playing | parked`.
     In "sample" mode a never-displayed `<video>` element seeks to 18% of
     duration and samples once (max 8 s timeout). In "play" mode the expanded
     bar loops muted video behind the clock. Reduced-motion pauses at the
     sampled frame. Hidden tab parks playback.

   **Native Rust side** (`src-tauri/src/media.rs`):
   - `pick_live_video`: settings-window-only native Win32 `GetOpenFileNameW`
     picker → validates the path is on a local fixed/removable/optical/RAM
     drive (`GetDriveTypeW`, rejecting mapped UNC/network drives) → copies
     the file to `%LOCALAPPDATA%\com.startup.notch\live-video\clip-<32hex>.mp4|webm`
     with a 512 MiB cap and container-header sniff (`ftyp` / EBML magic) →
     stores `live_video_path` (original) and `live_video_cache_key`
     (snapshot name) in settings. If the desktop event fails after a
     successful save, the new snapshot is deleted to avoid orphans.
   - `clear_live_video`: revokes the asset-protocol grant, clears both
     settings fields, and attempts to delete the old snapshot (deferred if
     still held by a live WebView).
   - `live_video_source` (Rust command): called by JS via
     `convertFileSrc(path, 'asset')` to produce the `asset://` URL for the
     scoped file. Only windows labelled `notch`, `dock`, or `settings`
     are permitted to call it.
   - `on_start` sweep: removes snapshots > 1 day old that are not the
     current selection.
   - **Cargo.toml**: enables `tauri` feature `protocol-asset` (pulls in
     `http-range v0.1.7` for HTTP range-request support in the asset
     protocol) and adds `Win32_UI_Controls_Dialogs`, `Win32_Storage_FileSystem`
     to `windows-sys` for the native picker.
   - **settings.rs**: `live_video_path: Option<String>`,
     `live_video_cache_key: Option<String>` added to `Settings`. Both are
     `#[serde(default)]` so legacy JSON without these fields still deserialises.
     The path field accepts values only on first deserialise; live JSON
     patches cannot set it (guarded in `patch`).

### Files touched

| Area | File | What changed |
|---|---|---|
| Frontend (new) | `public/live-video.js` | Renderer + palette + BroadcastChannel wiring |
| Frontend (new) | `public/live-video.css` | CSS vars, film element, fallback styles |
| Frontend (new) | `public/dock-skins.js` | `faceplate("omnitrix"|"pokeball")` SVG factory; registry entries |
| Frontend (new) | `public/dock-skins.css` | skin class styles for both new faceplates |
| Settings | `src/features/settings/components/SurfaceOptions.tsx` | `custom_skin` and `live_video` options in picker grid |
| Settings | `src/features/settings/components/VideoPreviewLayer.tsx` | Live-video preview panel with `LiveVideoSurface.mount` |
| Settings | `src/features/settings/components/PickerGrids.tsx` | New skin/theme cards |
| Settings | `src/features/settings/components/PointerControls.tsx` | Updated picker labels |
| Settings | `src/features/settings/components/PreviewStage.tsx` | Tint/edge CSS var passthrough |
| Settings | `src/features/settings/studio.css` | New card styles |
| Settings | `src/features/settings/types.ts` | `live_video` / `custom_skin` enum values |
| Settings | `src/services/tauri.ts` | `live_video_source`, `pick_live_video`, `clear_live_video` wrappers |
| Rust (new) | `src-tauri/src/media.rs` | All native media logic + 3 unit tests |
| Rust | `src-tauri/src/lib.rs` | Registered `media` module; wired `on_start` / `after_commit` callbacks |
| Rust | `src-tauri/src/settings.rs` | Two new optional fields; JSON patch guard; 3 new tests |
| Rust | `src-tauri/src/preferences.rs` | `settings_only` / `on_main` guards reused by media |
| Cargo | `src-tauri/Cargo.toml` | `protocol-asset` feature + new windows-sys features |
| Cargo | `src-tauri/Cargo.lock` | `http-range v0.1.7` added (pinned, no other new deps) |
| Tauri | `src-tauri/tauri.conf.json` | Asset-protocol config updated |
| Notch | `public/notch.js`, `public/index.html`, `public/island.css` | Live-video host element + `LiveVideoSurface` mount in notch/dock |
| Dock | `public/dock.js`, `public/dock.html` | Dock-side skin + live-video integration |
| Tray | `src-tauri/src/tray.rs` | No changes in this step (context only) |

### How it works — key mechanisms

**Offline asset handling.** The `asset://` protocol registered via
`protocol-asset` serves the locally-copied clip to the WebView. No CDN,
no fetch. `convertFileSrc(path, 'asset')` on the JS side turns the
Rust-returned `PathBuf` into a scoped asset URL. Windows WebView2 uses
`http://asset.localhost`, a separate asset origin allowed by
`media-src`; other targets can use the `asset:` scheme.

**Canvas colour sampling.** A 24×16 canvas is drawn from the current
video frame. Each pixel is quantised to 3 bits per channel and binned;
the weighted-popularity winner (weight = 1 + 0.9×saturation) gives the
main RGB; a secondary bin at L1 distance > 80 gives the edge RGB. The
sample runs at most once per 3.5 s while playing, and once at seek time
when collapsed. On failure (decoder unavailable / all-black frame) the
static fallback colour is used.

**Settings schema / serde.** `Settings` gained two `Option<String>`
fields with `#[serde(default)]`. Legacy JSON without the fields
deserialises to `None` without error. The `patch` method rejects any
JSON patch that sets `live_video_path` or `live_video_cache_key`,
preventing JS-originated path injection. `normalize` validates path
shape (drive prefix, no `..`, no control chars, ≤ 4096 chars,
`.mp4`/`.webm` extension).

**Tauri / CSP guardrails.** Production CSP remains `script-src 'self'`,
`style-src 'self'` — no `unsafe-inline` or `unsafe-eval` was added.
The BroadcastChannel shares the palette between app-origin WebViews.
The video element uses `crossOrigin='anonymous'` for media from the
separately allowed asset origin, so the renderer can sample the canvas
without broadening file access or the CSP.

### Problems / bugs encountered and fixed

- **`http-range` dependency not in lockfile.**
  Root cause: `protocol-asset` feature of Tauri requires the `http-range`
  crate at runtime, but the previous `Cargo.lock` was generated without
  that feature enabled. Fix: `Cargo.toml` now enables `protocol-asset`;
  `Cargo.lock` was updated in-patch (single new entry, no version
  bumps to other crates).
- **Mapped network drive paths passed the string validator.**
  Root cause: `valid_origin` rejects UNC syntax but a path like
  `Z:\video.mp4` (a drive-letter mapped network drive) looks local.
  Fix: `local_drive()` calls `GetDriveTypeW` and accepts only drive
  types 2 (fixed), 3 (removable), 5 (optical), and 6 (RAM). Mapped
  network drives (type 4) are rejected.
- **Old snapshot not cleaned up if the desktop event after save fails.**
  Root cause: `after_commit` only fires on successful save. If the
  Tauri event emission fails, the new clip file remains in the cache
  directory with no matching settings key.
  Fix: In `pick_live_video`, after `change(...)` returns an error,
  the code checks whether the persisted store actually recorded the new
  key; if not, the snapshot file is deleted explicitly.

### Verification results (this session, 2026-12-19)

| Check | Result |
|---|---|
| `npm run typecheck` | clean (exit 0) |
| `npm run build` | clean, 450 modules, 2.9 s |
| dist: `index.html` | ✓ |
| dist: `settings.html` | ✓ |
| dist: `dock.html` | ✓ |
| dist: `dock-skins.js` | ✓ |
| dist: `dock-skins.css` | ✓ |
| dist: `live-video.js` | ✓ |
| dist: `live-video.css` | ✓ |
| dist: `cat_sleeping.json` | ✓ |
| `cargo test --locked --features tauri/custom-protocol --lib` | **19 passed, 0 failed** |
| `cargo build --locked --features tauri/custom-protocol --bin startup` | clean, no warnings |

**19 vs. 18 expected:** The partner's cloud check ran on a Linux host and
reported 18 tests. The 19th test on this machine is
`platform::windows::window::shell_tests::preserves_unrelated_bits`,
gated behind `#[cfg(windows)]` and absent from the Linux test binary.
All 18 Linux-host tests pass on this Windows build as well.

### Windows 11 manual smoke checks still required

- Desktop `GetOpenFileNameW` picker (cannot be exercised in Chromium)
- `asset://` URL transport through actual WebView2 file loading
- Video loop / mute / collapse-tint on a real Windows 11 desktop
- DWM composition / Alt+Tab / Win+Tab absence of notch and dock
- Live-video tint shared between bar and dock via BroadcastChannel
- Reduced-motion and Battery saver interactions with video state
- Omnitrrix / Pokéball skin hover and click on the desktop dock
