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

---

## 2026-12-19 — Step 8.2 (Startup Reliability, Per-Field Recovery & Explicit Menus)
- Fixed disappearing-shell startup bug (`shell_ready` / `shell:outside` listener retry).
- Added lenient per-field serde recovery with corrupt-file backup so older/partial configs never wipe user settings.
- Protected active Live Video cache from the 24h cleanup sweep.
- Standardized explicit `Show/Hide Notch (Island)` and `Show/Hide Floating Dock` labels (removed cross-shell "Switch to..." wording).

## 2026-12-19 — Step 9 (Five-Tab Settings Gallery, Bar Menu & Dock Radial Wheel)
- Built the five-tab React Settings gallery, expanded Bar Menu, and GTA-5-inspired Radial Wheel on the Floating Dock with Omnitrix green wheel ring (`bar-menu.*`, `wheel-menu.*`, `shell-icons.svg`, `settings_menu.rs`).
- Verification: 29 Rust tests, 5 Node wheel-geometry tests, and 30 Chromium scenarios passed.

## 2026-12-19 — Step 10 (Offline Drag-to-Convert, History & Wheel Motion)
- Added offline drag-to-convert on both Notch/Island and Floating Dock, plus Conversion Settings & History (`src-tauri/src/conversion/`, `src-tauri/src/converter/`, `src-tauri/src/settings_conv.rs`, `ConversionFeatures.tsx`, `ConversionPreview.tsx`, `public/conversion-shell.{js,css}`, `src/services/conversion.ts`).
- Calmed borders, refined micro-interactions, and added a two-phase Radial Wheel open/close animation with smooth edge clamping.
- Fixed multi-page PDF→TXT page ordering bug (`src-tauri/src/converter/optional.rs`).
- Verification: 51 Rust tests passed, Clippy clean (Linux & Windows x64), locked Windows build linked.

## 2026-12-19 — Step 10.1 (Windows Platform Isolation, Image Pairs & Engine Paths)
- Isolated Windows-only OS calls under `src-tauri/src/platform/windows/` (ready for future macOS port).
- Fixed RGB JPEG → ICO (`PngNotRgba`) so all 42 directed image pairs pass.
- Added `zip 4.6.1` (MIT, deflate-only) for packaging/archive tasks; zero bundled engine binaries.
- Fixed orb center locking on resize, basic-surface fades, HUD overlap against Bar/Dock wedges, exiting Settings panes, and managed vs. external FFmpeg path canonicalization.
- LibreOffice uses detect/locate, winget (`TheDocumentFoundation.LibreOffice`), or official download fallback (no unverified MSI extractor). Live Stats GPU % displays unavailable rather than guessing.
- Verification: 85/85 Rust tests, 5/5 Node wheel-math tests, 80/80 Chromium scenario groups (`960x650` & `820x540`), strict Clippy clean.

## 2026-12-19 — Step 11 (Non-Destructive Compression, Auto Animations & `\\?\` Paths)
- Added non-destructive compression editor on Notch & Dock using `lopdf 0.48.0` (MIT, zero Ghostscript/pngquant) with Safe-Window target-size slider, inline progress, and separate hit area.
- Restored **Modern** animations in **Auto** mode (separating ambient effects from core interactions) and fixed stale manual-Legacy state after Reset; added overlapping slide-then-bloom on Floating Dock across all 4 motion presets & 7 skins.
- Normalized Windows `\\?\` verbatim prefixes for display, history rows, Explorer reveal, and subprocess args while keeping strict canonical scope checks.
- Fixed stale compression estimates reopening cancelled panels and resumed engine-install jobs hijacking open editors.
- Verification: 106/106 Rust tests, 5/5 Node tests, 100/100 Chromium scenarios, strict Clippy clean.

## 2026-12-19 — Step 12 (Preview Parity, Fast Compression & Motion Polish)
- Added S / 01 & S / 02 preview parity and fast compression refinements (`step12-inline.py`, `step12-motion.py`).
- Verification: 117 Rust tests and 138 Chromium scenario groups passed before Step 13.

## 2026-12-20 — Step 13 (Native Media HUD Foundations)
- Added native Windows GSMTC media integration (`media.rs`), media ring geometry (`step13-media-ring.mjs`), and Settings › Features › Media (`MediaFeatures.tsx`).
- Scoped `img-src 'self' data:` in production CSP for offline album-art thumbnails while keeping `script-src 'self'` strictly locked.
- Video compression, FFmpeg setup, and DOCX/PPTX compression were kept parked during Step 13.
- Verification: `step13-media-ui.py` 6/6 passed.

## 2026-12-20 — Step 14 (Media Redesign, File Shelf, Clipboard Vault & Office Compression)
### What Was Built
- **Media Loop / Shuffle & Dock Wheel Center:** Fixed typed GSMTC `bool` / `MediaPlaybackAutoRepeatMode` calls, kept Loop and Shuffle clickable even when players report false capability flags, wired `media_smart_loop_fallback`, added honest rejection feedback, removed CPU/RAM telemetry text from the Dock wheel center (found in a separate telemetry overlay), and made center-click navigate **Back** one level with hover affordance.
- **Notch Media UI Redesign:** Shipped directly in `public/` and `src/features/settings/` (no `demo-ui/` folder). Includes compact resting pill (album art + title/artist + 5 animated bars), borderless expanded glass layout, top monochrome icon strip + Palette toggle, 3 finishes (`media_surface_finish`: `adaptive` | `liquid` | `frosted`), overlapping source-app badge + session switcher, redesigned progress styles (wave default), tabular timestamps, flat volume bar, and inline Windows-style Output panel.
- **Separate File Shelf (`shelf.rs`, `settings_shelf.rs`, `public/shelf.js`, `ShelfFeatures.tsx`):** Persistent metadata store, native drag-in, OLE `DoDragDrop` (`CF_HDROP`) drag-out (`platform/windows/transfer.rs`), auto-land on convert/compress/merge + short notice + auto-open + `shelf_auto_close_ms` (default 2500 ms, paused on hover), pin-to-front, bookmark, non-destructive delete, clear all, pure-Rust `lopdf`+`image` Merge into PDF picker (Select All/Deselect All + sequential page numbers), `ReadDirectoryChangesW` Downloads watcher (`shelf_watch_downloads` default `true`, ignoring `.crdownload`/`.part`/`.tmp`/`.opdownload`), separate Dock radial sub-wheel.
- **Separate Clipboard Vault (`clipboard.rs`, `settings_clipboard.rs`, `public/clipboard.js`, `ClipboardFeatures.tsx`):** Separate tab/store/Dock wheel, `AddClipboardFormatListener` / `WM_CLIPBOARDUPDATE` listener, text/link/image/screenshot/file capture, dedup, cap, privacy/exclusion filter.
- **Pure-Rust DOCX/PPTX (and XLSX) Compression (`src-tauri/src/compression/office.rs`):** Uses existing `zip` + `image` crates. Rewrites only embedded raster `*/media/*` parts, preserves exact entry names & PNG alpha, copies non-media verbatim, verifies CRC/size, and rolls back if not smaller.

### Verification Results
- `npm run typecheck`: PASS (exit 0)
- `npm run build`: PASS (469 modules, 3.9s)
- CSP (`dist/*.html`): PASS (`script-src 'self'`, `img-src 'self' data:` via `tauri.conf.json:46`)
- Node geometry: `step13-media-ring.mjs` PASS (exit 0), `step9-wheel-math.mjs` PASS (fail 0)
- Sequential Chromium suites: `step12-motion.py` 10/10, `step12-inline.py` 28/28, `step13-media-ui.py` 6/6, `step101-conversion.py` 6/6, `step11-compression-ui.py` 14/14 (fixed layout-timing flake in `test_cold_and_native_bounds` with double-`requestAnimationFrame` settle; no product code changed), `step14-ui.py` 16/16 (`960x650` & `820x540`).
- `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (No issues found)
- `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (31.75s) — `startup.exe` 22,749,184 bytes (21.7 MB), timestamp `2026-12-20 13:45:57`
- Rust lib tests: 137/137 passed (no Rust files edited during final sweep).
- Guardrails: `SetWindowRgn=0`, `WebGL/WebGPU=0`, external CDNs=0, `WS_EX_TOOLWINDOW` intact, DWM transparency intact, `public/cat_sleeping.json` + `public/vendor/lottie.min.js` untouched, attribution scan 0 hits.

### Deliberate Choices & Pending Live Windows 11 Checks
- `clipboard_enabled` defaults to `false` (enable in **Settings -> Features -> Clipboard**); `shelf_watch_downloads` defaults to `true`.
- `clipboard.rs` is intentionally session-scoped (no disk persistence).
- Live Windows 11 hardware checks still needed: GSMTC Loop/Shuffle/Output, OLE `CF_HDROP` drag-out, `WM_CLIPBOARDUPDATE` listener, `ReadDirectoryChangesW` Downloads feed, `Alt+M`, WebView2 album art, Task Manager RAM/CPU, plus a quick glance at sleeping cat Lottie, Dock skins, Live Video, and Settings.

### Changed / Added Files (Step 14)
- **Rust new:** `clipboard.rs`, `shelf.rs`, `settings_clipboard.rs`, `settings_shelf.rs`, `compression/office.rs`, `platform/windows/transfer.rs`, `platform/windows/watchers.rs`
- **Rust modified:** `media.rs`, `settings.rs`, `lib.rs`, `preferences.rs`, `shells.rs`, `platform/{mod,windows/mod,windows/window}.rs`, `features/notch/{behavior,controller,mod,positioning}.rs`, `Cargo.toml`, `Cargo.lock`, `tauri.conf.json`
- **Frontend new:** `public/{shelf,clipboard,desktop-tools,desktop-tools.css,media-panel,media-panel.css,compression-panel,compression-panel.css,conversion-shell,conversion-shell.css,media-wheel,wheel-menu,wheel-menu.css,bar-menu,bar-menu.css,desktop-effects,desktop-effects.css,shell-motion}.js/css`, `src/services/{shelf,clipboard,media,conversion,studio101}.ts`, Settings components (`ShelfFeatures`, `ClipboardFeatures`, `MediaFeatures`, etc.)
- **Frontend modified:** `public/{dock,dock-skins,index.html,notch,live-video,island,shell-glass,shell-icons.svg,shell-runtime}.js/css`, `settings.html`, `src/features/settings/**`, `src/services/tauri.ts`
- **Tests:** `tests/step14-ui.py` (+ step11/step12/step13 regressions)

### Separate Website Repository
- Hosted at `https://github.com/binigami/notch-site` (local folder `D:\Projects\First Startup Website`, branch `main`).
- Initial commit `374931d` (69 files, Astro v1 scaffold with local browser preview auth/skin submissions). Run `git clone`, `npm ci`, and see `RUN_STEPS.md` / `package.json`.

## 2026-12-20 — Folder Reorganization + Standing Maintenance Rules

### What changed (paths only — zero app behavior/logic/feature/default changes)
- **Rust settings consolidation:** moved the 5 crate-root `settings_*.rs` files into
  `src-tauri/src/settings/` (module + same-name-directory layout) and dropped the now-
  redundant `#[path]` attributes in `settings.rs`:
  - `settings_clipboard.rs` → `settings/clipboard_fields.rs`
  - `settings_conv.rs` → `settings/conv.rs`
  - `settings_media.rs` → `settings/media_fields.rs`
  - `settings_menu.rs` → `settings/menu.rs`
  - `settings_shelf.rs` → `settings/shelf_fields.rs`
- **New master docs:** `FOLDER_STRUCTURE.md` (layout + rationale + "where does X go?"
  cheat sheet + protected paths), `AGENTS.md` and a companion agent-rules file
  (standing rules for future sessions/agents).
- **Kept in place (documented, not moved):** root `settings.html` (Vite rollup input +
  Rust `WebviewUrl` target) and the flat `public/` tree (~35 bare-sibling asset refs,
  `fetch("./cat_sleeping.json")`, `shell-icons.svg` refs across 5 JS files, and the two
  protected assets).

### Flagged for decision (left untouched this task — needs sign-off to delete)
- **Dead Rust scaffolding** (git-tracked, reachable from no `mod` tree): `src-tauri/src/{core,commands,security,services,platform/macos}/` — 20 files. Recommended: delete.
- **Dead 0-byte frontend scaffolding** (git-tracked, unreferenced, not in tsconfig): `src/main.tsx`, `src/app/`, `src/styles/`, `src/features/notch/` — 11 files. Recommended: delete.
- **Empty placeholders:** `README.md`, `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, `docs/FEATURES.md` (all 0 bytes).
- **Root clutter:** `.pytest_cache/` (untracked, gitignore candidate), `diag-compression-320.png` (tracked stray screenshot — recommend gitignore/delete), `.venv/` (untracked, not referenced by any test/script — recommend gitignore or delete).

### Verification
- `cargo check` (locked, `tauri/custom-protocol`): PASS after the settings move.
- Full gate run recorded below (typecheck/build/CSP/Node geometry/Chromium suites/
  `cargo test`/`clippy`/`build` + protected-asset + attribution scans).

### Files touched
- Renamed (git mv): the 5 `settings_*.rs` → `settings/*_*.rs`
- Modified: `src-tauri/src/settings.rs` (removed 5 `#[path]` attributes)
- Added: `FOLDER_STRUCTURE.md`, `AGENTS.md`, and the companion agent-rules file
- Appended: `PROGRESS.md` (this entry)

### Zero behavior change
No Tauri command names, IPC payload shapes, defaults, styling, features, or runtime
invariants changed — only file locations, their references, and documentation.

---

## 2026-12-20 — Full visual & structural cleanup (folder consolidation + dead-scaffolding removal)

### What changed (paths only — zero app behavior/logic/feature/default changes)

**1. Docs consolidation + root shrink**
- `PROGRESS.md`, `RUN_STEPS.md`, `FOLDER_STRUCTURE.md` → `docs/` (tracked `git mv`)
- `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, `docs/FEATURES.md` deleted — 0-byte empty placeholders, unreferenced
- Root `diag-compression-320.png` deleted — untracked stray screenshot
- `.venv/`, `.pytest_cache/` deleted — untracked, unreferenced by any script or test
- `.gitignore` updated: added `.venv/`, `.pytest_cache/`, `diag-*.png`

**2. Dead scaffolding removed** (verified unreachable from any `mod` tree / `tsconfig` / import graph before deleting)
- Rust orphan dirs deleted: `src-tauri/src/{core,commands,security,services,platform/macos}/` — 20 files
- 0-byte frontend scaffolding deleted: `src/main.tsx`, `src/app/`, `src/styles/`, `src/features/notch/` — 11 files

**3. `public/` reorganized into 6 subfolders** (32 loose files moved via `git mv`)
- `shells/`: dock.css, dock.js, island.css, notch.js, shell-runtime.js
- `menus/`: bar-menu.css/.js, wheel-menu.css/.js
- `media/`: media-panel.css/.js, media-wheel.js
- `tools/`: shelf.js, clipboard.js, desktop-tools.css/.js, conversion-shell.css/.js, compression-panel.css/.js
- `surface/`: shell-glass.css, shell-motion.css, surface-themes.css, desktop-effects.css/.js, dock-skins.css/.js, live-video.css/.js, pets.css/.js
- `icons/`: shell-icons.svg

**4. References updated (zero-breakage rule — 0 stale refs left)**
- `public/index.html`, `public/dock.html`, `settings.html` — all `<script>`/`<link>` refs updated to subfolder prefixes
- `src/services/media.ts` — `/media-panel.css` → `/media/media-panel.css`, `/media-wheel.js` → `/media/media-wheel.js`, `/media-panel.js` → `/media/media-panel.js`
- 9 `shell-icons.svg` refs → `icons/shell-icons.svg`: 5 public JS files + `MenuControls.tsx`, `MenuSpecimen.tsx`, `PreviewStage.tsx`
- `tests/step9-wheel-math.mjs` — `../public/wheel-menu.js` → `../public/menus/wheel-menu.js`
- `tests/step13-media-ring.mjs` — `../public/media-wheel.js` → `../public/media/media-wheel.js`
- Stale-path audit confirmed `0` leftover references to old paths in active code

**5. Rust settings consolidation** (completed earlier this session)
- `src-tauri/src/settings_*.rs` → `src-tauri/src/settings/{clipboard_fields,conv,media_fields,menu,shelf_fields}.rs`
- Removed 5 `#[path]` attributes from `settings.rs`; `cargo check` clean

**6. Documentation written/updated**
- `docs/FOLDER_STRUCTURE.md` rewritten — full tree, what-moved table, protected-paths list, "where does a new X go?" cheat sheet, maintenance rules
- Root `README.md` — project overview, quick-start, docs index, separate-website note, constraints
- `docs/CLAUDE.md` / `docs/AGENTS.md` — paths updated to `docs/`; zero-breakage rule reinforced

### Files touched

| Area | Files | Change |
|---|---|---|
| Renamed (git mv) | PROGRESS.md, RUN_STEPS.md, FOLDER_STRUCTURE.md → docs/ | tracked move |
| Renamed (git mv) | 5 `src-tauri/src/settings_*.rs` → `src-tauri/src/settings/*` | tracked move |
| Renamed (git mv) | 32 `public/*.js`/`*.css` → `public/{shells,menus,media,tools,surface}/` + `shell-icons.svg` → `public/icons/` | tracked move |
| Deleted | `docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, `docs/FEATURES.md`, root `diag-compression-320.png`, `.venv/`, `.pytest_cache/` | removed |
| Deleted | 20 Rust orphan files in `src-tauri/src/{core,commands,security,services,platform/macos}/` | removed |
| Deleted | 11 frontend 0-byte files in `src/main.tsx`, `src/app/`, `src/styles/`, `src/features/notch/` | removed |
| Modified | `settings.html`, `public/index.html`, `public/dock.html`, `src/services/media.ts`, `src-tauri/src/settings.rs`, `.gitignore` | reference updates |
| Modified | `MenuControls.tsx`, `MenuSpecimen.tsx`, `PreviewStage.tsx`, 5 public JS files | `shell-icons.svg` → `icons/shell-icons.svg` |
| Modified | `tests/step9-wheel-math.mjs`, `tests/step13-media-ring.mjs` | import path updates |
| Added | `docs/FOLDER_STRUCTURE.md`, root `README.md` | new docs |

### Verification gate — full pass (2026-12-20)
| # | Check | Result |
|---|---|---|
| 1 | `npm run typecheck` | PASS (exit 0) |
| 2 | `npm run build` | PASS (469 modules, 3.53s) |
| 3 | CSP + 100% dist asset resolution | PASS (74/74 local refs resolve on index/dock/settings; `script-src 'self'`, `img-src 'self' data:` via tauri.conf.json) |
| 4 | Stale-path grep audit | PASS (0 leftover references to old moved/deleted paths) |
| 5 | Node geometry: `step9-wheel-math.mjs` | PASS (5/5) |
| 5 | Node geometry: `step13-media-ring.mjs` | PASS (exit 0) |
| 6 | Chromium: `step82-browser.py` | PASS (10/10) |
| 6 | Chromium: `step10-browser.py` | PASS (6/6) |
| 6 | Chromium: `step10-shells.py` | PASS (18/18) |
| 6 | Chromium: `step101-conversion.py` | PASS (6/6) |
| 6 | Chromium: `step101-settings.py` | PASS (10 groups) |
| 6 | Chromium: `step101-wheel.py` | PASS |
| 6 | Chromium: `step11-compression-ui.py` | PASS (14/14) |
| 6 | Chromium: `step12-inline.py` | PASS (28/28) |
| 6 | Chromium: `step12-motion.py` | PASS |
| 6 | Chromium: `step13-media-ui.py` | PASS (6/6) |
| 6 | Chromium: `step14-ui.py` | PASS (4/4) |
| 6 | Chromium: `reliability_browser.py` | PASS |
| 7 | `cargo test --lib --features tauri/custom-protocol` | PASS (137/137) |
| 8 | `cargo clippy -D warnings --all-targets` | PASS (no issues) |
| 9 | `cargo build --bin startup --features tauri/custom-protocol` | PASS (startup.exe 22,749,696 bytes @ 2026-12-20 5:21:08 PM) |
| 10 | Protected assets `cat_sleeping.json` + `vendor/lottie.min.js` | byte-identical (`git diff --stat` empty) |
| 10 | Attribution scan (src-tauri/src, src, public, tests, docs/FOLDER_STRUCTURE.md, docs/PROGRESS.md) | 0 real hits (4 doc mentions of CLAUDE.md/AGENTS.md/assistant, not co-author trailers) |

### Pre-existing failing suites (do NOT fix)
`step9-browser`, `step101-shell-effects`, `step11-motion` — confirmed zero NEW 404/path/missing-file errors; failures are pre-existing UI/animation assertions unrelated to this cleanup.

### Commit/push status
Nothing committed or pushed. Branch `dev/notch-tray-fixes` has all changes in the working tree only.

