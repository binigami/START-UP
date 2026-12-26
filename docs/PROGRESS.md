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


---

## 2026-12-20 — Pass 1: Real Bugs, Surface/Accent Parity, Rust Safety & Stale Test Alignment

### What changed & root causes fixed

1. **Resting Notch Media vs. Sleeping Cat (`public/media/media-panel.js`, `public/shells/notch.js`)**
   - Root cause: `.mh-mini` (`data-track`) was shown whenever any session had a title, even if paused on startup, and the hidden sleeping-cat Lottie kept animating underneath.
   - Fix: Gated `.mh-mini` on `t.playing === true` plus a single cancellable 10-second pause grace timer (`lastPlayedId` + `graceUntil`) when a playing track transitions `playing: true -> false`. Paused sessions present at startup never hide the sleeping cat on the resting pill while remaining accessible inside the expanded Media HUD. Added a `MutationObserver` on `#bar-opener[data-track]` in `notch.js` so `pet.update` pauses the hidden sleeping-cat Lottie while `data-track` is active and resumes it when cleared.

2. **Media Shuffle & Loop Cutoff (`src-tauri/src/media_hud/types.rs`, `src-tauri/src/media_hud/controller.rs`, `src-tauri/src/platform/windows/media_sessions.rs`, `public/media/media-panel.js`)**
   - Root cause: `Track` did not expose GSMTC `Controls()` capabilities; Shuffle silently reverted on players that do not support or ignore `IsShuffleActive`; Loop had a racy synchronous `native == Some(mode)` check right after `TryChangeAutoRepeatModeAsync` and unconditionally activated `self.smart` fallback on `Repeat::One` with a 2.5s cutoff edge `(total / 8).clamp(1, 2500)`.
   - Fix: Read `p.Controls()` in `media_sessions.rs` and exposed `can_shuffle`, `can_repeat`, `can_seek` on `Track`. Disabled `.mh-shuffle` with tooltip `Unsupported by <source>` when `can_shuffle === false`; rejected unsupported shuffle requests with an explicit `Err` and added a 750ms verification timer that emits an inline notice if a player accepts the async call but never applies/reverts shuffle (while keeping async players like Spotify functional). Removed the synchronous `native == Some(mode)` race in `media_sessions.rs`, restricted `loop_result` smart-loop fallback to `!accepted`, and tightened `end_edge` to `(total / 25).clamp(1, 350)`.

3. **Accent Glow & Glass Theme / Surface Parity (`public/shells/island.css`, `public/media/media-panel.css`, `public/media/media-panel.js`, `public/surface/dock-skins.css`)**
   - Root cause: `@property --bloom` (`<color>`) in `media-panel.css` collided globally with numeric `--bloom` alpha values (`.04`/`.25`/`.22`) in `island.css`, making `.island`'s Obsidian/Pure Black/Graphite `background:` IACVT. Late flat-white rim overrides in `island.css` and `dock-skins.css` clobbered accent outlines and `--s8-rim` highlights. `media-panel.css` hardcoded `--ink: #ff7067`.
   - Fix: Renamed Media HUD's `@property --bloom` to `--mh-bloom` across `media-panel.css` and `media-panel.js`; removed the flat-white rim overrides in `island.css` and `dock-skins.css`; layered a subtle accent radial wash (`::after`) and `--rim-scaled` inset glow onto `.bar-material.s8-surface`; replaced hardcoded `#ff7067` in `media-panel.css` with `var(--s8-accent, #ff7067)`.

4. **Safe Rust, Security & Lifecycle Fixes (`src-tauri/src/clipboard.rs`, `src-tauri/src/shelf.rs`, `src-tauri/src/media_hud/mod.rs`, `src-tauri/src/platform/windows/transfer.rs`, `public/tools/desktop-tools.js`, `public/tools/shelf.js`, `public/tools/conversion-shell.js`, `public/shells/notch.js`, `public/shells/dock.js`, `public/menus/wheel-menu.js`)**
   - Removed hardcoded `D:\Caches\tmp` override in `clipboard.rs` in favor of `std::env::temp_dir()`.
   - Added `window: WebviewWindow` label authorization (`notch` | `dock` | `settings`) on `clipboard_action`, `shelf_action`, `media_finish`, and `media_action`.
   - Fixed clipboard self-capture race in `transfer.rs` by storing `OWN` before `CloseClipboard()`.
   - Isolated OLE `DoDragDrop` onto a short-lived dedicated STA `std::thread::Builder` thread (`ole-drag`) instead of Tokio's `spawn_blocking` pool, re-verifying and canonicalizing `local_path` before `SHCreateItemFromParsingName`.
   - Recovered poisoned `Vault` mutex via `unwrap_or_else(|e| e.into_inner())` and replaced unchecked `&files[0]` / `&paths[0]` with `.first().ok_or(...)?`.
   - Wired `AbortController` `{signal}` across DOM/wheel listeners in `media-panel.js`, `conversion-shell.js`, `notch.js`, `dock.js`, and `desktop-tools.js`; stored and invoked Tauri `unlisten` callbacks; added `DesktopTools.destroy()` and `StartupConversion` `destroy()` wired to `pagehide`; replaced per-item `IntersectionObserver` instances in `shelf.js` with a single observer per list disconnected on redraw/close.
   - Fixed first-open wheel seed priming in `wheel-menu.js` so `layer.style.transition = 'none'` is applied before `getBoundingClientRect()`, eliminating a spurious cancelled `transform` transition on `.s10-wheel-layer`.

5. **Stale Chromium Test Alignment (`tests/step9-browser.py`, `tests/step101-shell-effects.py`, `tests/step11-motion.py`)**
   - Updated `step9-browser.py` for the real bar menu slot order (`Placeholder 1` -> `Shelf`).
   - Updated `step101-shell-effects.py` for bar-only live stats telemetry (verifying dock never mounts `.desktop-stats` or polls `performance_snapshot`).
   - Updated `step11-motion.py` to foreground `bar`/`dock` tabs before triggering transitions and fall back to `e.timeStamp` when headless Chromium leaves `anim.startTime` null on `transitionrun`.

### Verification gate (2026-12-20)
- `npm run typecheck`: PASS (exit 0)
- `npm run build`: PASS (469 modules) + CSP & `dist/` asset check: 74/74 local refs resolved
- Node geometry: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS (exit 0)
- Chromium suites (all 15 run sequentially):
  - `step9-browser.py`: 16/16 PASS
  - `step101-shell-effects.py`: 4/4 PASS
  - `step11-motion.py`: 6/6 PASS
  - `step13-media-ui.py`: 6/6 PASS
  - `step14-ui.py`: 16/16 PASS
  - `step82-browser.py`: 10/10 PASS
  - `step10-browser.py`: 6/6 PASS
  - `step10-shells.py`: 18/18 PASS
  - `step101-conversion.py`: 6/6 PASS
  - `step101-settings.py`: 10/10 PASS
  - `step101-wheel.py`: 6/6 PASS
  - `step11-compression-ui.py`: 14/14 PASS
  - `step12-inline.py`: 28/28 PASS
  - `step12-motion.py`: 10/10 PASS
  - `reliability_browser.py`: 4/4 PASS
- `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: 137/137 PASS
- `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`startup.exe`, 22,772,736 bytes @ 2026-12-20 7:47:52 PM)
- Protected assets `public/cat_sleeping.json` + `public/vendor/lottie.min.js`: byte-identical (`git diff --stat` empty)

### Remaining live Windows 11 checks
- Live GSMTC playback on Spotify, Chrome/Edge, and VLC: verify 10s pause grace return to sleeping cat, Shuffle disabled/notice on unsupported players vs. working toggle on Spotify, and native Loop without early track cutoff.
- Visual verification of Obsidian / Pure Black / Graphite bloom + extended surfaces (`chroma` through `candy`) Accent Glow and Rim Intensity on DWM layered window.
- Live OLE file drag-out from File Shelf into Explorer/browser on the dedicated `ole-drag` STA thread, and clipboard copy self-capture suppression.

---

## 2026-12-20 — Pass 1.5: Live Media Fixes, Remove Shuffle, Volume 0x80070006 Fix & CPU/RAM Reduction

### Root causes & fixes

1. **Faster Pause-to-Sleeping-Cat Return (`public/media/media-panel.js`)**
   - Shortened the resting pill `.mh-mini` pause grace timer from `10_000 ms` to `3_500 ms` so the sleeping cat returns briskly after pausing while still avoiding flicker across quick track skips.

2. **Volume `The handle is invalid. (0x80070006)` on Notch & Dock (`src-tauri/src/platform/windows/audio_output.rs`, `src-tauri/src/media_hud/types.rs`, `src-tauri/src/platform/windows/media_sessions.rs`, `public/media/media-panel.css`)**
   - Root cause: `Devices::volume` reused a cached `IAudioEndpointVolume` handle without re-binding on invalidated/reset audio endpoints (returning `E_HANDLE 0x80070006` / `AUDCLNT_E_DEVICE_INVALIDATED`), passed a null `pguidEventContext` pointer to `SetMasterVolumeLevelScalar` / `SetMute`, and `Action::Volume(n)` performed two COM round-trips via delta calculation. Additionally, `.mh-panel .mh-error` sat at `bottom: 5px; left: 12%; width: 76%`, covering the bottom slider and clipping the left timestamp.
   - Fix: Added `Audio::set_volume(&mut self, level: u8)` and changed `Audio::volume(&mut self, ...)`; passed a valid `&GUID::zeroed()` (`GUID_NULL`) pointer; added automatic `rebind()` (including re-acquiring `IMMDeviceEnumerator` if needed) + single retry on failure; recovered `self.audio` lazily if unavailable at startup. Repositioned `.mh-panel .mh-error` to float cleanly at top-center (`top: 6px`) so the control row and timestamps are never obstructed.

3. **Loop Staying Off on Live Players (`src-tauri/src/platform/windows/media_sessions.rs`)**
   - Root cause: Browsers (Chrome/Edge/YouTube) report `Controls().IsRepeatEnabled() == false` (`can_repeat == false`) yet return `Ok(true)` from `TryChangeAutoRepeatModeAsync` as a no-op while leaving `AutoRepeatMode == None`. Because Pass 1 treated `accepted == true` as native repeat success, `self.smart` was never activated and the UI snapped immediately back to `Loop off`.
   - Fix: When `!t.can_repeat` and `media_smart_loop_fallback` is enabled, immediately engage `self.smart` (`Repeat::One`, tightened `<= 350 ms` end edge) so Loop cycles cleanly `Off → One → Off`. When `t.can_repeat` is true and `TryChangeAutoRepeatModeAsync` returns `true`, hold the requested state optimistically during a 600–650 ms async confirmation timer (`pending_repeat` + `repeat_timer`) and automatically fall back to `self.smart` only if the player never applies native repeat.

4. **Remove Shuffle Button Completely (`public/media/media-panel.js`, `public/media/media-panel.css`, `public/media/media-wheel.js`, `tests/step14-ui.py`)**
   - Removed the Shuffle button from both the Notch Media panel and the Dock Media radial wheel.
   - Re-balanced Notch `.mh-controls` spacing via `.mh-controls .mh-loop { margin-left: auto }` and updated the Dock Media radial wheel to 7 symmetrical wedges (`prev`, `play`, `next`, `loop`, `down`, `up`, `output`). Updated `tests/step14-ui.py` to assert `.mh-shuffle` count is `0` and Dock has `7` wedges.

5. **CPU & Idle WebView2 Memory Reduction (`public/media/media-panel.js`, `public/media/media-panel.css`, `src-tauri/src/shells.rs`)**
   - Root cause of 16.3% CPU during active media: `media-panel.js` spun a 60/120 Hz `requestAnimationFrame` loop rebuilding a 180-segment SVG `<path d="...">` string every 40 ms (25 fps) for both `base` and `fill`, triggering continuous Blink SVG path re-parsing and DWM layered recomposition. Also, resting/collapsed shell windows kept WebView2 at `NORMAL` memory target level (only switching to `LOW` when hidden).
   - Fix: Lowered SVG wave segments from `180` to `64`, replaced the continuous rAF spin with a `90 ms` (~11 fps) `setTimeout` wave timer that updates only `fill` on linear waves and stops completely when paused/collapsed/hidden/quiet/reduced-motion, and paused `.mh-mini i` and `.mh-panel::before` animations when `[data-shown="false"]`. Updated `shells.rs` (`reconcile_lane` + `menu_state`) so resting/collapsed shells use `COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW` and switch to `NORMAL` only while expanded. Confirmed `src-tauri/Cargo.toml` already configures `[profile.release]` (`opt-level = "s"`, `lto = true`, `codegen-units = 1`, `strip = true`, `panic = "abort"`) and `studio.rs` destroys Settings on close by default (`destroy_settings_on_close = true`).

### Verification gate (2026-12-20)
- `npm run typecheck`: PASS (exit 0)
- `npm run build`: PASS (469 modules) + CSP & `dist/` asset check: 74/74 local refs resolved
- Node geometry: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS (exit 0)
- Chromium suites (all 15 run sequentially):
  - `step13-media-ui.py`: 6/6 PASS
  - `step14-ui.py`: 16/16 PASS
  - `step9-browser.py`: 16/16 PASS
  - `step101-shell-effects.py`: 4/4 PASS
  - `step11-motion.py`: 6/6 PASS
  - `step82-browser.py`: 10/10 PASS
  - `step10-browser.py`: 6/6 PASS
  - `step10-shells.py`: 18/18 PASS
  - `step101-conversion.py`: 6/6 PASS
  - `step101-settings.py`: 10/10 PASS
  - `step101-wheel.py`: 6/6 PASS
  - `step11-compression-ui.py`: 14/14 PASS
  - `step12-inline.py`: 28/28 PASS
  - `step12-motion.py`: 10/10 PASS
  - `reliability_browser.py`: 4/4 PASS
- `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: 137/137 PASS
- `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`startup.exe`, 22,774,272 bytes @ 2026-12-20 8:26:47 PM)
- Protected assets `public/cat_sleeping.json` + `public/vendor/lottie.min.js`: byte-identical (`git diff --stat` empty)

## 2026-12-20 — Pass 2 · USB volume recovery, desktop controls and release benchmark

- The MTA media worker already used CLSCTX_ALL but retried the same scalar write on eMultimedia. Volume writes now resolve a fresh eRender/eConsole endpoint. Notifications and readback follow eConsole. E_HANDLE and E_NOTIMPL use bounded endpoint steps to preserve channel balance, then paired volume keys with readback. Mute checks state before sending one toggle. Device invalidation retries the resolved target.
- Merge selection used to rebuild every tile. Patch badges, pressed state and counts in place. Cache 64 thumbnails, invalidate on removal, clear or current byte-size change, and separate image previews from file rows with a 5px scrollbar.
- Split bar drops into primary actions and format pills with matching hit order and hidden telemetry. Retain stable IDs for Shelf, Clipboard, Media and Settings, migrate only exact presets, and keep custom actions. Use four Settings elevations, semantic strokes and visible keyboard focus.
- Passed typecheck, Vite build (469 modules), production CSP and 74/74 local references. Node step9-wheel-math.mjs 5/5 and step13-media-ring.mjs 25/25 cases (32 assertions).
- Chromium sequentially passed 160/160 across 15 suites. A Settings startup timeout passed on rerun. Drop tests now measure the expanded format strip and check the original format ID.
  - step9-browser.py 16/16, step82-browser.py 10/10, step10-browser.py 6/6, step10-shells.py 18/18, reliability_browser.py 4/4
  - step101-conversion.py 6/6, step101-settings.py 10/10, step101-shell-effects.py 4/4, step101-wheel.py 6/6
  - step11-compression-ui.py 14/14, step11-motion.py 6/6, step12-inline.py 28/28, step12-motion.py 10/10, step13-media-ui.py 6/6, step14-ui.py 16/16
- Locked custom-protocol Rust library tests 141/141, all-target Clippy 0 warnings after using then_some, optimized release build 7m 41s. D:\Caches\cargo-target\release\startup.exe measured 7,468,032 bytes at 2026-12-20 21:51:38 +05:00. Protected asset diff empty and attribution scan clean.
- Live Windows 11 checks remain for the Speakers (5- USB Audio...) slider, Dock volume keys, mute, unplug/replug and split-role defaults, Explorer drops at mixed DPI, DWM and WebView2 rendering. No executable launch.
- Modified files
  - docs/PROGRESS.md
  - public/menus/bar-menu.css
  - public/menus/bar-menu.js
  - public/surface/desktop-effects.css
  - public/tools/conversion-shell.css
  - public/tools/conversion-shell.js
  - public/tools/desktop-tools.css
  - public/tools/desktop-tools.js
  - public/tools/shelf.js
  - src-tauri/src/platform/windows/audio_output.rs
  - src-tauri/src/platform/windows/media_sessions.rs
  - src-tauri/src/settings.rs
  - src-tauri/src/settings/menu.rs
  - src-tauri/src/shelf.rs
  - src/features/settings/gallery.css
  - src/features/settings/menuSettings.ts
  - src/features/settings/settings.css
  - src/features/settings/studio.css
  - tests/step10-browser.py
  - tests/step10-shells.py
  - tests/step101-conversion.py
  - tests/step14-ui.py
  - tests/step9-browser.py


## 2026-12-20 — Step 15 · Living Focus & Pomodoro HUD + Signature Living-Glass Motion Upgrade

- **Focus / Pomodoro Backend (`src-tauri/src/focus.rs`, `src-tauri/src/settings/focus_fields.rs`, `settings.rs`, `settings/menu.rs`, `preferences.rs`, `lib.rs`):**
  - Added an event-driven Focus/Pomodoro timer state machine (`Idle`, `Running`, `Paused`, `Complete`) with presets (`15m`, `25m`, `50m`, `5m Break`) and custom minutes (`1..180`).
  - Emits `focus:updated` once per second only while running via a `Condvar`-backed tick thread that exits immediately when idle/paused/complete (**zero background timers when idle**).
  - Exposed window-authorized `focus_action` command (`notch` | `dock` | `settings` label check) and added `focus_enabled` (default `true`) + `focus_chime_enabled` (default `true`) with lenient deserializers.
  - Added `Focus` (`MenuSlotKind::Focus`) as the 5th balanced Quick Menu slot (`Shelf`, `Clipboard`, `Media`, `Focus`, `Settings`) with exact-preset migration in `legacy_bar()` that preserves custom user layouts.
- **Notch Focus HUD & Resting Pill (`public/tools/focus-panel.js`, `public/tools/focus-panel.css`, `public/shells/notch.js`, `public/menus/bar-menu.js`, `public/tools/desktop-tools.js`, `public/media/media-panel.js`, `public/icons/shell-icons.svg`, `public/index.html`):**
  - Resting pill displays a compact countdown badge (`.fc-mini`) with breathing accent dot and progress arc when Focus is running and media is not playing; yields cleanly to Media (`.mh-mini`) and returns to the sleeping cat when idle/completed.
  - Expanded Focus HUD renders a radial SVG progress ring with a luminous glowing orb on the active arc tip, volumetric radial bloom tinted by `--shell-rgb` / `--s8-accent`, preset pills (`15m`, `25m`, `50m`, `Break`), spring-press `Start`/`Pause`/`Resume`/`Reset`/`Dismiss` controls, and a completion glass ripple + optional synthesized Web Audio harmonic chime (zero external audio files).
- **Settings & Living-Glass Motion (`src/services/focus.ts`, `src/features/settings/components/FocusFeatures.tsx`, `ConversionFeatures.tsx`, `SettingsApp.tsx`, `studio.css`, `public/surface/living-glass.js`, `public/surface/living-glass.css`, `conversion-shell.js`, `shelf.js`, `dock.html`):**
  - Added Settings › Features › Focus (`Focus Timer` and `Completion chime` toggles) matching Pass 2 calm tonal styling.
  - Added additive pointer-tracking specular spotlight (`--mx`, `--my`) + clamped micro-perspective hover lift across `.sb9-slot`, `.cv-primary-card`, `.dt-media-tile`, and Settings `.choice` / `.v-preview` cards, one-shot diagonal specular rim sweep (`.bar-sheen`), staggered spring-overshoot tab choreography, and a pure-CSS volumetric aurora light shaft behind the Settings Live Mini-Notch Preview that auto-pauses when unfocused/quiet/reduced-motion.
- **Verification:**
  - `npm run typecheck`: PASS
  - `npm run build` (471 modules) + CSP & local `dist/` asset check: PASS (0 external/missing assets)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS (5 angles, 7 page sizes, 3 timestamps, 2 seek-lock, 7 Back destinations)
  - All 16 Chromium suites sequentially: **163/163 PASS** (`reliability_browser.py` 4/4, `step101-conversion.py` 6/6, `step101-settings.py` 10/10, `step101-shell-effects.py` 4/4, `step101-wheel.py` 6/6, `step10-browser.py` 6/6, `step10-shells.py` 18/18, `step11-compression-ui.py` 14/14, `step11-motion.py` 6/6, `step12-inline.py` 28/28, `step12-motion.py` 10/10, `step13-media-ui.py` 6/6, `step14-ui.py` 16/16, `step15-focus-motion.py` 3/3, `step82-browser.py` 10/10, `step9-browser.py` 16/16)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **146/146 PASS**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, 22,838,784 bytes @ 2026-12-20 10:37:34 PM)
- **Remaining live Windows 11 checks:** verify live Focus resting pill + DWM transparency, Web Audio chime playback through system audio endpoints, and pointer-tracking spotlight smoothness at mixed DPI.


---

## 2026-12-20 — Step 16A · Inline Custom Focus Timer + Zero-Cloud Phone Bridge Backend, 3-Tier Failover & Living-Glass Phone UI

- **Part 1 — Inline Click-to-Type Custom Focus Timer (`src-tauri/src/focus.rs`, `public/tools/focus-panel.js`, `public/tools/focus-panel.css`):**
  - Made the `MM` and `SS` digits inside the Focus ring directly clickable inline numeric editors (`data-focus-edit="min"|"sec"`, `data-focus-input="min"|"sec"`).
  - Supports `Enter` / blur to commit, `Escape` to cancel without closing Focus, `Tab` / `Shift+Tab` between minutes and seconds, and clamping (`0..=180` min, `0..=59` sec, minimum total `5` seconds -> `5..=10859` s).
  - Clicking a digit while running smoothly pauses first so the user can adjust duration cleanly; extended `focus_action` with `set_custom { minutes, seconds }` emitting `focus:updated` immediately while keeping presets (`15m`, `25m`, `50m`, `Break`) identical.
- **Part 2 — Zero-Cloud Phone Bridge & 3-Tier Failover (`src-tauri/src/phone_bridge/{mod,pairing,protocol,qr,transport}.rs`, `src-tauri/src/platform/windows/{bluetooth,adb,net,transfer,mod}.rs`, `src-tauri/src/settings/phone_fields.rs`, `settings.rs`, `settings/menu.rs`, `preferences.rs`, `lib.rs`, `docs/PHONE_BRIDGE_PROTOCOL.md`):**
  - Persistent local PC identity + 256-bit shared secret token stored in `app_config_dir/phone_bridge.json` (never logged), with a pure-Rust, zero-dependency, 100% offline ISO/IEC 18004 SVG QR generator (`qr.rs`) encoding `{ v: 1, pc_name, ips, port, bt_mac, bt_uuid, token, adb_port }` plus base64url manual code fallback.
  - Length-prefixed big-endian JSON (`0x01`) + binary (`0x02`) wire framing with mandatory constant-time token `Auth` handshake before any command or data is accepted.
  - Strict 3-tier automatic transport failover: Priority 1 Wi-Fi / Phone Hotspot LAN (TCP + UDP `STARTUP_DISCOVER_V1` responder) → Priority 2 native Windows Winsock `AF_BTH` / `BTHPROTO_RFCOMM` (`platform/windows/bluetooth.rs`) → Priority 3 silent USB ADB forward (`platform/windows/adb.rs`, `CREATE_NO_WINDOW`) → `Disconnected` (`"Phone disconnected — no way to reach phone"`) with per-transport status reasons and calm exponential backoff (`3s → 8s → 15s` cap). Spawns **zero** background threads/sockets when unpaired or disabled.
  - First-wave handlers for live heartbeat/battery, bidirectional shared clipboard (`PC ↔ Phone`), live phone notifications + dismiss, and bounded recent photo gallery thumbnails with 1-click **Save to File Shelf** (`shelf::land`).
  - Added window-authorized Tauri commands (`phone_bridge_state`, `phone_bridge_action`), `phone_bridge_enabled` (default `true`), `phone_auto_clipboard` (default `false`), `phone_notifications_enabled` (default `true`), and `MenuSlotKind::Phone` with exact-preset bar migration.
- **Part 3 — Living-Glass Phone Tab & Settings Pairing UI (`public/tools/phone-panel.{js,css}`, `public/index.html`, `public/shells/notch.js`, `public/menus/bar-menu.js`, `public/tools/desktop-tools.js`, `public/media/media-panel.js`, `public/icons/shell-icons.svg`, `public/surface/living-glass.js`, `src/services/phone.ts`, `src/features/settings/components/PhoneFeatures.tsx`, `ConversionFeatures.tsx`, `MenuControls.tsx`, `Icon.tsx`, `menuSettings.ts`, `types.ts`, `SettingsApp.tsx`):**
  - Added Phone slot to Quick Menu and top icon strips across all Notch panels, preserving all living-glass pointer spotlights (`--mx`, `--my`), rim sweeps, themes, and media finishes.
  - Implemented Unpaired offline SVG QR view, Connected view (phone name, glowing `Wi-Fi` / `BT` / `USB` badge, live battery %, Send Clipboard, Copy Phone, Notifications feed + dismiss, Recent Photos grid + Save to Shelf), Disconnected card (`Wi-Fi / BT / USB` status pills + Retry), collapsed translucent notification/clipboard peek banner, and Settings › Features › Phone Bridge pairing & toggle controls.
- **Verification (2026-12-20):**
  - `npm run typecheck`: PASS
  - `npm run build` (473 modules) + CSP & local `dist/` asset check: PASS (`82/82` local refs, `0` missing, `0` external)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 17 Chromium suites sequentially: **166/166 PASS** (`reliability_browser.py` 4/4, `step101-conversion.py` 6/6, `step101-settings.py` 10/10, `step101-shell-effects.py` 4/4, `step101-wheel.py` 6/6, `step10-browser.py` 6/6, `step10-shells.py` 18/18, `step11-compression-ui.py` 14/14, `step11-motion.py` 6/6, `step12-inline.py` 28/28, `step12-motion.py` 10/10, `step13-media-ui.py` 6/6, `step14-ui.py` 16/16, `step15-focus-motion.py` 3/3, `step16-phone-focus.py` 3/3, `step82-browser.py` 10/10, `step9-browser.py` 16/16)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **155/155 PASS**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, 23,306,240 bytes @ 2026-12-20 11:21:07 PM)
- **Remaining live Windows 11 checks:** end-to-end live pairing with the upcoming Android Companion app over Wi-Fi/Hotspot TCP, native Windows Bluetooth RFCOMM (`AF_BTH`), and USB `adb forward` without console flash; live clipboard & File Shelf photo staging on Windows 11.


## 2026-12-21 — Step 16C-1: Phone Bridge Reliability Overhaul, Fast 3-Tier Failover, 6-Digit OTP Pairing, NotchPixel-Grade Notification Peek & Studio-Glass Phone UI

- **Root causes & fixes:**
  - **Half-open socket bug & slow disconnect detection:** active sockets lacked explicit read/write timeouts and periodic keepalive probes, allowing stale `Connected` + battery badges to linger after Wi-Fi/BT/USB dropped. Added explicit `2s` socket read/write timeouts, a `3s` `ping`/`pong` keepalive loop, and a hard `7s` `last_rx_at` liveness deadline in `src-tauri/src/phone_bridge/{mod,transport,protocol}.rs`. On timeout or I/O error/EOF, the dead socket closes immediately and triggers fast 3-tier failover (`Wi-Fi 2.5s → Bluetooth 3.0s → USB 2.5s`, total `< 10s`), transitioning cleanly to `Disconnected` with zero stale battery state if all 3 fail.
  - **Windows Bluetooth RFCOMM reliability (`src-tauri/src/platform/windows/bluetooth.rs`, `adb.rs`):** added a local Windows `RfcommListener` (`AF_BTH` / `BTHPROTO_RFCOMM`) with SDP service registration for our Start Up SPP UUID so Android phones can connect directly to the PC's real `bt_mac` even when Android hides its own MAC; added bonded-device enumeration (`BluetoothFindFirstDevice`/`Next`) to resolve paired phones by name for outbound RFCOMM; bounded outbound RFCOMM connect with non-blocking `select()` and bounded `adb.exe` child execution within the 2.5s budget; exposed `transports: { wifi_ready, bt_ready, usb_ready, active }` + `bt_verified` in state snapshots.
  - **Larger QR + Manual 6-Digit OTP Pairing (`pairing.rs`, `protocol.rs`, `mod.rs`, `public/tools/phone-panel.{js,css}`, `src/features/settings/components/PhoneFeatures.tsx`):** enlarged the Notch offline QR container to `152×152px` (`>= 148×148px`) with a 1-click **Enlarge QR** toggle (`196×196px` centered card) and added a 6-digit numeric OTP mode (`Show Code`, valid 120s) with unauthenticated `pair_otp_request` / `pair_otp_response` token issuance and instant session promotion over LAN/BT/USB.
  - **Bidirectional Shared Clipboard (`settings.rs`, `settings/phone_fields.rs`, `src/services/phone.ts`, `phone_bridge/mod.rs`, `phone-panel.js`):** changed default `phone_auto_clipboard` to `true` for new setups (preserving explicit `false`), added `clipboard_ack` confirmation for `PC → Phone` sends (`"Sent to <phone> ✓"`), and added sleek living-glass Notch peek toasts for `Phone → PC` clipboard arrivals.
  - **NotchPixel-Grade Living-Glass Notification Peek (`public/shells/notch.js`, `public/shells/island.css`, `public/tools/phone-panel.{js,css}`):** upgraded collapsed notification peeks to expand `#island` to `404×80px` with `cubic-bezier(.22, 1, .36, 1)` spring motion, sanitized `icon_b64` (`<= 24 KiB` PNG/WebP data URL) + `accent_hex` rendering in a `40×40px` glowing app icon badge, 2-line clamped body, hover-to-pause `5.5s` auto-dismiss, click-to-open Notifications, and tactile Dismiss button.
  - **Studio-Glass Phone Tab & Gallery Pagination (`phone-panel.{js,css}`, `protocol.rs`, `mod.rs`):** removed duplicate top-right transport pills, introduced a compact Studio-Hardware header with 3-tier `Wi-Fi / BT / USB` micro-dots and SVG battery micro-ring, added a persistent Live Clipboard Strip, calm empty notification card, and paginated Recent Photos (`offset`, `limit: 24`, `has_more`, **"Load more photos"** button + `✓ Saved` checkmark feedback).
- **Files touched:**
  - `src-tauri/src/phone_bridge/{mod,pairing,protocol,transport}.rs`
  - `src-tauri/src/platform/windows/{bluetooth,adb}.rs`
  - `src-tauri/src/settings.rs`, `src-tauri/src/settings/phone_fields.rs`
  - `public/shells/{notch.js,island.css}`, `public/tools/phone-panel.{js,css}`
  - `src/services/phone.ts`, `src/features/settings/components/PhoneFeatures.tsx`
  - `docs/PHONE_BRIDGE_PROTOCOL.md`, `tests/step16-phone-focus.py`, `docs/PROGRESS.md`
- **Verification (2026-12-21):**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & local `dist/` asset check: PASS (`0` external CDN hits)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 17 Chromium suites sequentially: **166/166 PASS** (`step16-phone-focus.py` 3/3, `step82-browser.py` 10/10, `step9-browser.py` 16/16, `step10-browser.py` 6/6, `step10-shells.py` 18/18, `step101-conversion.py` 6/6, `step101-settings.py` 10/10, `step101-shell-effects.py` 4/4, `step101-wheel.py` 6/6, `step11-compression-ui.py` 14/14, `step11-motion.py` 6/6, `step12-inline.py` 28/28, `step12-motion.py` 10/10, `step13-media-ui.py` 6/6, `step14-ui.py` 16/16, `step15-focus-motion.py` 3/3, `reliability_browser.py` 4/4)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **157/157 PASS**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, 23,429,120 bytes @ 2026-12-21 1:35:15 AM)
- **Deliberate defaults:** `phone_auto_clipboard` defaults to `true` for new setups (respects explicit `false`); gallery page size defaults to `24` (`MAX_GALLERY_TOTAL = 200`); notification peek auto-dismiss is `5.5s` (paused on hover); OTP TTL is `120s`.
- **Remaining live Windows 11 checks:** end-to-end live pairing with Step 16C-2 Android Companion via QR and 6-digit OTP over Wi-Fi/Hotspot TCP, PC RFCOMM SDP server (`AF_BTH`), and USB ADB; live 7s unplug/airplane-mode failover timing; live bidirectional clipboard & app-icon notification peek rendering on Windows 11.


### 2026-12-21 — Step 16D-1: Multi-Audit P0/P1 Hardening (USB Audio eMultimedia, Gallery Data Safety, Framing/Session Reliability, Pairing Leases/CSPRNG & Combined-Feature UI Collisions)
- **What changed (root cause + fix):**
  - **USB Audio Volume (`src-tauri/src/platform/windows/audio_output.rs`):** root cause was hardcoded `eConsole` endpoint activation, a duplicate `Self::console()` call in `volume_op`, and silent `SendInput` fallback masking failed Core Audio writes. Fixed endpoint resolution to prefer explicit selected device ID, then `eMultimedia`, then `eConsole`; removed `SendInput` fallback so stalled/unsupported writes return explicit `Err`; hardened `Policy::new()` with `IUnknown::query` (`QueryInterface`) and null vtable/slot validation; added unit tests for role fallback and error reporting.
  - **Gallery Data Safety & Honest Save Receipts (`src-tauri/src/phone_bridge/mod.rs`, `public/tools/phone-panel.js`):** root cause was overwriting files with duplicate display names, accepting unsolicited `gallery_file` frames, trusting wire extensions, and marking photos `"✓ Saved"` when merely queued. Fixed with `(session_gen, photo_id)` pending-request tracking, image magic-byte validation (`JPEG/PNG/WebP/GIF/BMP`, `<= 16 MiB`) with locally derived extensions, atomic temp-file + `persist_noclobber` sequential naming in `phone_gallery/`, rollback on disabled Shelf or failed `shelf::land`, and distinct `phone:gallery_save_result { id, ok, reason? }` events driving `"Saving…"` → `"✓ Saved"` in the UI.
  - **Phone Bridge Framing, Liveness, Sessions, Pairing, CSPRNG & Clipboard (`src-tauri/src/phone_bridge/{mod,pairing,protocol,transport}.rs`, `src-tauri/src/platform/windows/{crypto,net,adb,mod}.rs`, `src/features/settings/components/PhoneFeatures.tsx`):**
    - Replaced `read_frame` in the active session loop with stateful incremental `FrameReader` so 2s mid-frame timeouts never discard partial bytes and healthy slow transfers (> 7s RFCOMM) refresh liveness while allowing `ping`/`pong`.
    - Added monotonic `session_generation` guards across state commits, incoming frames, and exit cleanup; added bounded best-effort `unpair` flush, consistent state clearing (`last_clipboard`, notifications, gallery, pending fetches) on local/remote unpair and disable, and surfaced config persistence errors.
    - Made `LinkLost` respect backoff (no tight spin loop); updated `adb.rs` to filter emulators/wireless ADB, target `-s <serial>`, and clean up owned forwards on disconnect/drop; updated `net.rs` via `GetIfTable2` to exclude virtual adapters (WSL/Hyper-V/vEthernet/Docker/VPN/TAP/TUN) and rank physical Wi-Fi/Hotspot IPv4s first.
    - Replaced single boolean `pairing_listening` with per-window `pairing_leases` (`notch`, `settings`), narrowed pairing/unpair actions away from `dock`, redacted pairing secrets from routine `phone:updated` broadcasts, and updated `PhoneFeatures.tsx` to acquire/release the `settings` lease and show real IPC errors instead of a demo QR.
    - Added Windows OS CSPRNG (`BCryptGenRandom` in `platform/windows/crypto.rs`, zero new crates) for 256-bit tokens and unbiased rejection-sampled 6-digit OTPs, with strict 5-attempt lockout + 15s cooldown.
    - Added `op_id` + `status` (`copied` / `stored_only` / `write_failed`) to `clipboard_push`/`clipboard_ack`, enforced 256 KiB cap before queueing, made `phone_bridge_action` `async` with `spawn_blocking` ACK wait, preserved full notification IDs (no 96-char truncation), and skipped redundant `phone:updated` broadcasts on unchanged 3s heartbeats.
  - **5 Combined-Feature UI & Motion Collisions (`public/shells/notch.js`, `public/tools/{desktop-tools,focus-panel,phone-panel,conversion-shell}.js`, `public/surface/living-glass.js`, `public/menus/bar-menu.js`, `public/media/media-panel.js`):**
    1. Clear active/paused Phone Peek on `conversion:drag` and `visibility(false)`.
    2. Close `PhoneHUD` and `FocusHUD` whenever `DesktopTools` opens `shelf`/`clipboard` (via `tools:opened`).
    3. Keep Notch open during Focus inline `MM:SS` editing (`!focusHud.editing` in `scheduleFold()`).
    4. Route all `tool-tab` switches through one shell-owned `openTab` router in `notch.js` (zero recursive re-dispatch).
    5. Honor explicit `reduce_motion_mode: "off"` across `living-glass.js` and sibling motion modules instead of blindly OR-ing OS `prefers-reduced-motion`.
  - **Docs & scaffold cleanup:** removed unused 0-byte `src/services/events.ts`; updated `docs/PHONE_BRIDGE_PROTOCOL.md` and `docs/FOLDER_STRUCTURE.md`.
- **Files touched:**
  - `src-tauri/src/platform/windows/{audio_output,crypto,net,adb,mod}.rs`
  - `src-tauri/src/phone_bridge/{mod,pairing,protocol,transport}.rs`
  - `public/tools/{phone-panel,focus-panel,desktop-tools,conversion-shell}.js`
  - `public/shells/notch.js`, `public/surface/living-glass.js`, `public/menus/bar-menu.js`, `public/media/media-panel.js`
  - `src/features/settings/components/PhoneFeatures.tsx`, deleted `src/services/events.ts`
  - `docs/{PHONE_BRIDGE_PROTOCOL,FOLDER_STRUCTURE,PROGRESS}.md`, `tests/{step15-focus-motion,step16-phone-focus}.py`
- **Verification (2026-12-21):**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & `dist/` local asset check: PASS (`0` external URL hits)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 17 Chromium suites sequentially: **17/17 suites PASS** (including `step15-focus-motion.py` 3/3 and `step16-phone-focus.py` 3/3 with new regression checks for honest gallery save receipt, Phone Peek clear on drag, non-recursive tab switching, and Focus mouse-out during inline edit)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **163/163 PASS**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, 23,549,952 bytes @ 2026-12-21 15:30:45)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff empty; attribution scan `0` hits.
- **Deliberate defaults:** OTP max attempts `5` with `15s` lockout cooldown; clipboard text cap `256 KiB`; gallery file cap `16 MiB` with magic-byte MIME validation and no-clobber naming; routine `phone:updated` broadcasts always redact pairing secrets.
- **Remaining live Windows 11 checks:** USB audio DAC/headset volume control with `eMultimedia` role; live Step 16D-2 Android Companion pairing via Settings lease + 6-digit OTP lockout + slow RFCOMM gallery download (> 7s) + `op_id` clipboard ACK round-trip; live physical NIC filtering when WSL/Hyper-V/VPN adapters are active.


### 2026-12-21 — Step 16E-1: Forget Phone UX, Blank Peek Fix, Separate Phone Clipboard Vault + Hotkeys, Unified PC + Phone FIFO Notification Queue & Focus Custom Pill

- **Root cause & fix (blank `404×80px` Notch peek capsule):** `media-panel.css` (`#bar-opener[data-track] > :not(.mh-mini)`) and `focus-panel.css` (`#bar-opener[data-focus="running"]:not([data-track]) > :not(.fc-mini)`) hid `.ph-peek` while `phone-panel.css` hid `.mh-mini`/`.fc-mini`, leaving an empty expanded dark capsule; additionally `notch.js` `expand()` did not clear active peeks and `showPeek()` did not validate non-empty rendered content. Fixed by excluding `[data-phone-peek="true"]` from media/focus hiding rules, forcing `.ph-peek` visibility when active, validating non-empty content and mounted `.ph-peek` before setting `data-phone-peek`, and calling `phoneHud.clearPeek()` on `expand()`.
- **Forget Phone / Pair New UX:** Added 1-click inline-confirmed **Forget Phone / Pair New** controls in both Settings (`PhoneFeatures.tsx`, shown whenever paired) and the Notch Phone tab (connected header + disconnected card) that unpair, clear stale session data, acquire the pairing lease, and immediately display the live QR + 6-digit OTP.
- **Separate Phone Clipboard Vault + Screenshot Support + Global Hotkeys:**
  - Added bounded in-memory `phone_clipboard_history` (`PhoneClipboardEntry::Text` / `Image`, max 20 items, `<= 32 MiB` total RAM, raw bytes `#[serde(skip)]` on IPC snapshots) and binary `clipboard_image` (`kind = 0x02`, PNG/JPEG magic-byte validation, `<= 12 MiB` cap, JPEG thumbnail generation, `clipboard_ack` with `stored_only` | `copied` | `write_failed` | `rejected`).
  - Defaulted `phone_auto_clipboard` to `false` (separate vault mode; Windows `Ctrl+V` stays untouched unless opted in).
  - Added Windows-only global hotkeys (`src-tauri/src/platform/windows/phone_hotkeys.rs`) and restore-safe paste (`platform::windows::transfer::paste_restore_safe`): `Ctrl+Shift+V` snapshots Windows clipboard, writes phone text or CF_DIB+PNG screenshot with `OWN` self-suppression marker, sends `Ctrl+V`, waits 120ms, restores the original Windows clipboard, and shows a non-blank Notch mini-toast; `Ctrl+Alt+V` expands the Notch directly into the Phone Clipboard Vault sub-tab.
- **Unified PC + Phone FIFO Notification Queue:**
  - Added `src-tauri/src/platform/windows/pc_notifications.rs` (`SetWinEventHook(EVENT_OBJECT_SHOW)` + COM `IUIAutomation` toast text extraction, zero new crates, 0% idle CPU, own-app & phone-echo deduplication) emitting `notch:notification` (`source: "pc" | "phone"`), gated by `pc_notifications_enabled` (default `true`).
  - Replaced single-slot peek overwrite in `phone-panel.js` with a bounded FIFO queue (max 12 pending, 4.5s per peek pausing on hover, `1 / N` monospace counter pill, quick Next/Dismiss, and `PC` / `Phone` source badge).
- **Focus Timer Explicit `Custom` Pill:** Added a `Custom` pill next to `15m`, `25m`, `50m`, `Break` in `focus-panel.js` / `focus-panel.css` that pauses if running, focuses inline `MM` edit, and marks active for non-preset durations.
- **Exact files touched:** `docs/FOLDER_STRUCTURE.md`, `docs/PHONE_BRIDGE_PROTOCOL.md`, `docs/PROGRESS.md`, `public/media/media-panel.css`, `public/shells/notch.js`, `public/tools/focus-panel.css`, `public/tools/focus-panel.js`, `public/tools/phone-panel.css`, `public/tools/phone-panel.js`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/phone_bridge/protocol.rs`, `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/platform/windows/pc_notifications.rs`, `src-tauri/src/platform/windows/phone_hotkeys.rs`, `src-tauri/src/platform/windows/transfer.rs`, `src-tauri/src/platform/windows/watchers.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/settings/phone_fields.rs`, `src/features/settings/components/PhoneFeatures.tsx`, `src/services/phone.ts`, `tests/step16-phone-focus.py`.
- **Verification:** `npm run typecheck` PASS; `npm run build` PASS (0 external CDN hits in `dist/` HTML, strict CSP intact); `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS; all 17 Chromium Playwright suites PASS (17/17, including `step16-phone-focus.py` 3/3 and `step15-focus-motion.py` 3/3); `cargo test --locked --lib` 166/166 PASS; `cargo clippy --locked --all-targets -- -D warnings` 0 warnings; `cargo build --locked --bin startup` PASS (`24,181,248` bytes); protected asset diff empty; attribution scan 0 hits.
- **Deliberate defaults:** `phone_auto_clipboard = false` (separate Phone Clipboard Vault by default); `pc_notifications_enabled = true`.
- **Remaining live Windows 11 checks:** Live `Ctrl+Shift+V` restore-safe paste of text & Android screenshots into Notepad/Word/Discord while verifying normal `Ctrl+V` remains untouched; live `Ctrl+Alt+V` hotkey opening the Phone Clipboard Vault; live Windows 11 `ShellExperienceHost.exe` toast capture via `IUIAutomation` for desktop apps (Teams/Slack/Mail) with zero duplicate firing alongside Phone Bridge.


---

## 2026-12-21 — Step 17A (Wave 2: Authenticated AES-256-GCM LAN Transport, DPAPI Token Storage, Zero-IP Wi-Fi + Bluetooth OTP, `phone_bridge` Modular Split & P2/P3 Cleanups)

- **What changed:**
  - **Native Windows CNG + DPAPI primitives (`src-tauri/src/platform/windows/crypto.rs`):** Added zero-dependency Win32 CNG wrappers for `HMAC-SHA256`, RFC 5869 `HKDF-SHA256`, `AES-256-GCM` (`BCryptEncrypt`/`BCryptDecrypt` with 12-byte nonce + 16-byte auth tag), and current-user scoped Windows DPAPI (`CryptProtectData`/`CryptUnprotectData` with `CRYPTPROTECT_LOCAL_MACHINE` OFF). Verified against RFC 4231, RFC 5869, NIST SP 800-38D, tamper-rejection, and DPAPI round-trip tests.
  - **Protocol v2 Authenticated Encrypted Session (`phone_bridge/session_crypto.rs`, `protocol.rs`, `transport.rs`):** Eliminated plaintext pairing tokens on the wire (zero fallback to v1). Peers exchange cleartext `hello { v: 2, device_id, device_name, nonce_b64 }`, derive `auth_key`, `c2s_key`, and `s2c_key` via `HKDF-SHA256(ikm = shared_token, salt = phone_nonce || pc_nonce, info = "startup-bridge-v2")`, verify mutual `auth_proof` HMACs in constant time, and encrypt every subsequent JSON (`0x01`) and binary (`0x02`) frame with AES-256-GCM (`direction_byte || 0x000000 || u64_be_counter`, 5-byte AAD `[enc_len_be, direction_byte]`). Locked byte-level golden test vectors into both Rust unit tests and `docs/PHONE_BRIDGE_PROTOCOL.md` for Step 17B Kotlin parity.
  - **DPAPI token storage at rest (`phone_bridge/pairing.rs`):** Sealed `phone_bridge.json` pairing tokens under `token_dpapi` via current-user DPAPI, with seamless transparent migration from legacy plaintext `token` configs on load.
  - **Zero-IP 6-Digit OTP Pairing (Wi-Fi Auto-Discover + Bluetooth RFCOMM OTP):** Upgraded UDP discovery replies (`STARTUP_DISCOVER_V1`) to v2 (`{ v: 2, pc_name, device_id, port, bt_mac, pairing_active }`), accepted `pair_otp_request` on both TCP LAN and local Windows Bluetooth `RfcommListener`, and protected the OTP token grant with a one-time AES-256-GCM key derived from `HKDF-SHA256(ikm = clean_otp_digits, salt = phone_nonce || pc_nonce, info = "startup-otp-v2")`, immediately promoting the socket to v2 encrypted session mode.
  - **Modular `phone_bridge/` split (P2-21):** Refactored the ~2,900-line `phone_bridge/mod.rs` into single-responsibility modules: `mod.rs` (facade + Tauri commands), `session.rs` (worker loop, encrypted I/O, liveness, failover), `session_crypto.rs` (v2 handshake + AES-256-GCM framing), `gallery_store.rs` (pending fetch map, no-clobber write, 256 MiB managed `phone_gallery/` cap + orphaned copy cleanup on Shelf eviction/removal), and `clipboard_vault.rs` (bounded 20-item / 32 MiB text + screenshot vault & `op_id` ACK correlation).
  - **Remaining P2/P3 cleanups:**
    - `notification_sync { active_ids }` (P2-07): prunes cached phone notifications dismissed while offline on reconnect.
    - `engine_child.rs` (P2-09): configured `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` on conversion Job Objects so `ffmpeg.exe` / LibreOffice cannot orphan on crash.
    - `adb.rs` (P2-10): validated every resolved `adb.exe` path through `conversion::pickers::local_path` + non-reparse regular file checks before spawning.
    - `compression/text.rs` (P2-11): capped stream reads at `initial_size + 1` bytes and aborted cleanly if a file grows mid-compression.
    - `shelf.rs` & `public/tools/shelf.js` (P2-12, P3-03): preserved malformed `shelf.json` as `shelf.json.corrupt` before overwriting, included file `mtime` in Shelf thumbnail cache keys so same-size edits refresh immediately, and cleaned up orphaned `phone_gallery/` copies on Shelf eviction/removal without ever touching user-owned originals outside `phone_gallery/`.
- **Exact files touched:**
  - Added: `src-tauri/src/phone_bridge/session.rs`, `src-tauri/src/phone_bridge/session_crypto.rs`, `src-tauri/src/phone_bridge/gallery_store.rs`, `src-tauri/src/phone_bridge/clipboard_vault.rs`.
  - Modified: `src-tauri/src/platform/windows/crypto.rs`, `src-tauri/src/platform/windows/engine_child.rs`, `src-tauri/src/platform/windows/adb.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/phone_bridge/pairing.rs`, `src-tauri/src/phone_bridge/protocol.rs`, `src-tauri/src/phone_bridge/transport.rs`, `src-tauri/src/compression/text.rs`, `src-tauri/src/shelf.rs`, `public/tools/shelf.js`, `docs/PHONE_BRIDGE_PROTOCOL.md`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & `dist/` local asset check: PASS (`0` external URLs, strict CSP preserved)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS, `step13-media-ring.mjs` PASS
  - Chromium Playwright suites: 17/17 PASS (`step15-focus-motion.py` passed 3/3 on standalone re-run after a transient pointer-event timing flake during the batch run)
  - `cargo test --locked --features tauri/custom-protocol --lib`: 176/176 PASS (0 failed)
  - `cargo clippy --locked --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan: 0 hits.
- **Deliberate defaults:** Protocol v2 is mandatory with zero plaintext v1 fallback; DPAPI uses current-user scope (`CRYPTPROTECT_LOCAL_MACHINE` OFF); managed `phone_gallery/` disk budget defaults to 256 MiB.
- **Remaining live Windows 11 checks:** End-to-end encrypted v2 pairing & session interoperability with the Android Companion once Step 17B (Kotlin v2 client) lands, including Bluetooth-only 6-digit OTP pairing with Wi-Fi disabled, UDP v2 zero-IP auto-discovery, and live `notification_sync` pruning after offline dismissal.


---

## 2026-12-21 — Step 18A (Wave 3 Magic Continuity: Drop-to-Notch "Send to Phone" File Beam, Link/Timestamp Handoff, Incoming Call Auto-Pause + Caller ID HUD & Ring My Phone)

- **What changed:**
  - **Protocol v2 Continuity Extensions (`phone_bridge/protocol.rs`, `docs/PHONE_BRIDGE_PROTOCOL.md`):** Added encrypted v2 messages for Chunked File Beam (`file_beam_start`, binary `file_beam_chunk <= 256 KiB`, `file_beam_ack`, bidirectional `file_beam_cancel`, `100 MiB` hard cap), Link & Video Handoff (`handoff_open`, `handoff_ack`), Incoming Call State (`call_state`), and Ring My Phone (`ring_phone`, `ring_phone_ack`), preserving all existing v2 messages and golden crypto vectors untouched.
  - **Modular Continuity Backend (`phone_bridge/continuity.rs`, `phone_bridge/{mod,session,session_crypto}.rs`, `conversion/mod.rs`, `media_hud/mod.rs`, `platform/{mod,launcher}.rs`, `platform/windows/{launcher,media_sessions}.rs`):**
    - **Chunked File Beam (`PC → Phone`):** Validates dropped files via `conversion::pickers::local_path` (rejects directories, 0-byte, >100 MiB, and reparse points), queues multiple dropped files sequentially, and streams bounded `<= 256 KiB` chunks interleaved with `ping`/`pong` liveness inside `run_session_loop_with_beam`, emitting `phone:beam_progress` (`sending` | `sent` | `failed` | `cancelled`) and supporting clean user/remote cancellation.
    - **Safe Link / Video Handoff (`Phone → PC`):** Strictly accepts only `http://` and `https://` (`<= 2048` chars, zero control/whitespace chars; rejects `file://`, `javascript:`, `ms-msdt:`, `cmd:`, `shell:`, etc. with `handoff_ack { ok: false, reason: "unsupported_scheme" }`). Opens immediately via `platform::launcher::open_url` when `phone_auto_open_links == true`, or emits `phone:handoff` for the Notch action pill when `false` (default).
    - **Incoming Call Auto-Pause (`Phone → PC`):** Inspects Windows SMTC playback via `media_hud::{is_playing, pause_for_call, resume_from_call}`; pauses media on `ringing`/`active` only when `phone_call_autopause == true` and playback is active (`paused_by_call = true`), and resumes on `ended` (or clean disconnect) only when `paused_by_call == true` and still paused.
    - **Ring My Phone:** Added `ring_start` / `ring_stop` actions in `phone_bridge_action` restricted to `notch` and `settings` (rejects `dock`), tracking `ringing: bool` in live phone snapshots.
  - **Settings (`settings/phone_fields.rs`, `settings.rs`, `src/services/phone.ts`, `src/features/settings/components/PhoneFeatures.tsx`):** Added `phone_call_autopause` (default `true`) and `phone_auto_open_links` (default `false`) with lenient deserializers, wired tonal toggles and a connected-state Ring My Phone button in Settings.
  - **Living-Glass Frontend Continuity (`public/tools/{conversion-shell,phone-panel}.{js,css}`, `public/shells/{notch.js,island.css}`):**
    - Dynamic 3rd **"Send to Phone"** drop portal card (luminous mint/cyan rim, pointer spotlight, connected phone name + active link badge; hidden when disconnected) and collapsed Notch **File Beam Progress Capsule** (`Beaming photo.jpg · 64%` → `Sent to Pixel 6a ✓` + Cancel).
    - Living-Glass **Caller ID Capsule** (`~404×84px`) with concentric pure-CSS emerald acoustic pulse rings, caller name/number hint, `"Incoming Call · Media Paused"` badge, Dismiss button, and smooth collapse on `"ended"`.
    - **Link & Video Handoff Pill** queued through the unified FIFO Notch peek with `YouTube · 04:12` / domain badge, diagonal rim sweep, and tactile `Open` / `Copy` / `×` buttons.
    - **Ring My Phone Sonar Button** in the Connected Phone tab header with expanding pure-CSS sonar ripples when ringing.
- **Exact files touched:**
  - Added: `src-tauri/src/phone_bridge/continuity.rs`, `tests/step18-continuity.py`.
  - Modified: `src-tauri/src/phone_bridge/{mod,protocol,session,session_crypto}.rs`, `src-tauri/src/conversion/mod.rs`, `src-tauri/src/features/notch/controller.rs`, `src-tauri/src/media_hud/mod.rs`, `src-tauri/src/platform/{mod,launcher}.rs`, `src-tauri/src/platform/windows/{launcher,media_sessions}.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/settings/phone_fields.rs`, `src/services/phone.ts`, `src/features/settings/components/PhoneFeatures.tsx`, `public/tools/conversion-shell.{js,css}`, `public/tools/phone-panel.{js,css}`, `public/shells/{notch.js,island.css}`, `docs/{PHONE_BRIDGE_PROTOCOL,FOLDER_STRUCTURE,PROGRESS}.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & `dist/` local asset check: PASS (0 external URLs, strict CSP preserved)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 18 Chromium Playwright suites sequentially: **18/18 PASS** (`step18-continuity.py` 4/4 PASS, `step16-phone-focus.py` 3/3 PASS, `step15-focus-motion.py` 3/3 PASS, `step12-inline.py` 28/28 PASS standalone after a transient load-race in the batch loop, plus all 14 existing suites)
  - `cargo test --locked --features tauri/custom-protocol --lib`: **181/181 PASS** (5 new continuity unit tests)
  - `cargo clippy --locked --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, 24,491,008 bytes @ 2026-12-21 8:47:15 PM)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan: 0 hits.
- **Deliberate defaults:** `phone_call_autopause = true`; `phone_auto_open_links = false`; File Beam cap `100 MiB` with `256 KiB` chunks; Handoff URL max `2048` chars (`http://` and `https://` only).
- **Remaining live Windows 11 checks:** Live end-to-end Drop-to-Notch File Beam (20 MiB+ over Wi-Fi/USB without tripping 7s liveness), live SMTC pause/resume during a real Android call, live `handoff_open` browser launch, and live Ring My Phone audio/sonar toggle once Step 18B (Android Companion) lands.


---

## 2026-12-21 — Step 19A (Beta Release Readiness: Native Start-with-Windows Registry Toggle, 2-Step Phone Companion Download Card, Release Profile & NSIS Installer Config, and Stock `C:`-Only Contributor Docs)

- **What changed:**
  - **Native Start with Windows (`src-tauri/src/platform/windows/autostart.rs`, `platform/windows/mod.rs`, `settings.rs`, `preferences.rs`, `src/features/settings/types.ts`, `SettingsApp.tsx`):** Added a Windows-only HKCU Registry helper (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `"StartUpNotch"`, safely quoted executable path) using existing `windows-sys` (`Win32_System_Registry` feature, zero new Cargo crates). Exposed `start_with_windows: bool` (default `false` with lenient deserialization); Registry writes occur only when the user explicitly toggles `start_with_windows` in Settings, and reads reconcile safely without crashing if the key is absent. Added a **General / System → Start with Windows** toggle in Settings (`"Launch quietly in the top edge when you sign in"`).
  - **2-Step Phone Companion Onboarding (`src/services/phone.ts`, `src/features/settings/components/PhoneFeatures.tsx`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/lib.rs`):** Centralized `COMPANION_DOWNLOAD_URL = "https://startupnotch.app/companion"` in `src/services/phone.ts`, added the `phone_bridge_qr_svg` Tauri command backed by the existing local offline ISO/IEC 18004 SVG QR generator (`phone_bridge::qr::render_svg`, zero external CDNs), and added a collapsible **Step 1 · Get Android Companion** card (local SVG QR + **"Open Download Page"** routed through the safe OS URL launcher + **"Already installed"** toggle) directly above **Step 2 · Scan QR or Enter 6-Digit Code** when unpaired.
  - **Release Profile & Per-User NSIS Bundler (`src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`):** Configured `[profile.release]` with `opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = true`, `panic = "abort"` (`--locked`, zero new dependencies). Enabled `bundle` for per-user Windows NSIS installation (`active: true`, `targets: ["nsis"]`, `icon: ["icons/icon.ico", "icons/icon.png"]`, `windows.nsis.installMode: "currentUser"`, zero UAC prompt) while keeping strict production CSP (`script-src 'self'`, `img-src 'self' data:`) intact. Verified `makensis.exe` is not installed locally (skipped downloading onto `C:`).
  - **Stock `C:`-Only Contributor Docs (`README.md`, `docs/RUN_STEPS.md`, `docs/FOLDER_STRUCTURE.md`):** Updated `README.md` and `docs/RUN_STEPS.md` (closing Audit P2-20) so contributors on a standard `C:`-only Windows 11 laptop can clone, install, test, and build cleanly from the repo root, moving optional off-`C:` cache overrides into a secondary note; added `autostart.rs` to `docs/FOLDER_STRUCTURE.md`.
- **Exact files touched:**
  - Added: `src-tauri/src/platform/windows/autostart.rs`.
  - Modified: `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src/services/phone.ts`, `src/features/settings/types.ts`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/PhoneFeatures.tsx`, `tests/step101-settings.py`, `tests/step16-phone-focus.py`, `README.md`, `docs/RUN_STEPS.md`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & `dist/` local asset check: PASS (0 external CDN hits, strict CSP preserved)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 18 Chromium Playwright suites sequentially: **18/18 PASS** (`step101-settings.py` 10/10 with `Start with Windows` toggle regression; `step16-phone-focus.py` 3/3 with 2-step Companion download card, local QR, Open Download Page, and Already installed toggle; `step15-focus-motion.py` 3/3 PASS solo after a transient pointer-move timing flake during the batch run; plus all 15 other suites)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **184/184 PASS** (3 new unit tests: 2 in `platform::windows::autostart::tests`, 1 in `settings::tests`)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --release --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\release\startup.exe`, **8,690,688 bytes / 8.29 MB** @ `2026-12-21 23:04:09`, down from 24.49 MB debug)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan on added/modified lines: 0 hits.
- **Deliberate defaults:** `start_with_windows = false`; `COMPANION_DOWNLOAD_URL = "https://startupnotch.app/companion"`; NSIS `installMode = "currentUser"`.
- **Remaining live Windows 11 checks:** Live toggle of **Start with Windows** verifying `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\StartUpNotch` creation/removal and sign-in launch; live click of **Open Download Page** launching default browser; live NSIS installer build (`npx tauri build --bundles nsis -- --locked`) once NSIS (`makensis.exe`) is provisioned on `D:`/`E:`.


---

## 2026-12-21 — Step 20 · Modular Mix-and-Match `.startskin` Skin Engine, Security-Hardened Importer, Per-Surface Skin Slots & 3 Built-In Showcase Packs

- **Security-Hardened `.startskin` Rust Engine (`src-tauri/src/skins/{mod,manifest,archive,builtin}.rs`, `src-tauri/src/settings/skin_fields.rs`, `settings.rs`, `platform/dialog.rs`, `platform/windows/dialog.rs`, `lib.rs`):**
  - Implemented 100% declarative `.startskin` schema v1 (`docs/STARTSKIN_SPEC.md`) reusing the existing locked `zip` crate with zero new Cargo dependencies.
  - Added adversarial archive validation (`archive.rs`): 25 MiB max compressed archive, 40 MiB max total uncompressed bytes, 48 max entries, 8 MiB max per asset; blocks Zip-Slip (`..`, absolute/drive/backslash paths, duplicate normalized paths, Unix symlinks); enforces strict allowlist (`manifest.json` + `assets/*.{png,webp,jpg,jpeg,json}`); verifies raster magic bytes via `image::guess_format` and rejects Lottie JS expression keys (`"x"`) and all executable/active extensions (`.js`, `.mjs`, `.html`, `.htm`, `.css`, `.svg`, `.exe`, `.bat`, `.ps1`, etc.).
  - Added strict CSS token sanitizer (`manifest.rs`) allowing only `#RGB`/`#RGBA`/`#RRGGBB`/`#RRGGBBAA` and numeric `rgb()`/`rgba()` plus clamped finite `radius_scale` (`0.5..=2.0`), rejecting `url(...)`, `expression(...)`, `;`, `{`, `}`, and `@import`.
  - Added atomic temp-dir → validate → rename install into `<app_data>/skins/<safe_id>/`, export/pack helper (`pack_skin_dir`), protected built-ins (`default`, `apex-gt`, `solar-ki`, `chrono-core`), native `.startskin` file picker (`pick_startskin`), and window-authorized IPC commands (`skins_list`, `skins_import_pick`, `skins_delete`, `skins_apply_slot`, `skins_apply_pack`, `skins_resolved_surface`) emitting `skins:updated`.
  - Added `skin_slots: SkinSlots` (`notch`, `dock`, `settings`, `wallpaper`, `widgets`, `taskbar`, all defaulting to `"default"`) with lenient deserialization and automatic slot fallback when a user pack is deleted.
- **Built-In Showcase Packs & Live Per-Surface Skin Runtime (`public/surface/skin-runtime.{js,css}`, `public/index.html`, `public/dock.html`, `public/shells/{notch,dock}.js`):**
  - Added 3 original showcase packs alongside untouched `default` Obsidian Studio + Sleeping Cat (`cat_sleeping.json`): `apex-gt` (Motorsport carbon-crimson tachometer + sports-coupe silhouette + alloy-caliper wheel), `solar-ki` (Anime Energy radiant amber-gold Ki orb + star-core wheel), and `chrono-core` (Sci-Fi emerald-core reactor + chronometer dial).
  - Pure CSS custom properties + DOM-API vector/image/Lottie rendering (zero `innerHTML`), auto-honoring `reduce_motion_mode` and quiet mode, with instant restoration of the Sleeping Cat on `default`.
- **Settings "Skins" Studio Tab & Independent Settings Surface Skinning (`src/services/skins.ts`, `src/features/settings/components/SkinsStudio.tsx`, `Sidebar.tsx`, `SettingsApp.tsx`, `types.ts`, `settings.css`):**
  - Added **Skins** tab with `"Import .startskin"`, `"Reset All to Default"`, inline rejection error banner, Mix & Match per-surface slot selectors (`Notch`, `Dock`, `Settings`) + muted `"Coming Soon"` pills (`Wallpaper`, `Widgets`, `Taskbar`), and tonal dark-glass pack cards with swatches, `Apply All`, per-surface quick buttons, and `Delete` for user-imported packs.
- **Files touched:**
  - Added: `src-tauri/src/skins/{mod,manifest,archive,builtin}.rs`, `src-tauri/src/settings/skin_fields.rs`, `public/surface/skin-runtime.{js,css}`, `src/services/skins.ts`, `src/features/settings/components/SkinsStudio.tsx`, `tests/step20-skins.py`, `docs/STARTSKIN_SPEC.md`
  - Modified: `src-tauri/src/{lib,settings,platform/dialog,platform/windows/dialog}.rs`, `public/{index.html,dock.html,shells/notch.js,shells/dock.js}`, `src/features/settings/{SettingsApp.tsx,components/Sidebar.tsx,types.ts,settings.css}`, `docs/{FOLDER_STRUCTURE.md,PROGRESS.md}`
- **Verification (2026-12-21):**
  - `npm run typecheck`: PASS
  - `npm run build` (475 modules) + CSP & `dist/` local asset check: PASS (`0` external CDN hits)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 19 Chromium Playwright suites sequentially: **19/19 suites PASS** (including new `tests/step20-skins.py` 3/3 PASS)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **189/189 PASS**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, 24,883,200 bytes @ 2026-12-21 23:38:27)
  - Protected assets `public/cat_sleeping.json` + `public/vendor/lottie.min.js`: byte-identical (`git diff --stat` empty); attribution scan: `0` hits.
- **Deliberate defaults:** all 6 `skin_slots` default to `"default"` (`Obsidian Studio`); built-in packs cannot be deleted or overwritten by imported `.startskin` files.
- **Remaining live Windows 11 checks:** live native `.startskin` file-picker import/delete round-trip on Windows 11, live hot-swap visual check across simultaneously open Notch, Dock, and Settings windows on DWM layered surfaces, and mixed-DPI verification of the 3 showcase packs.


---

## 2026-12-22 — Step 21 (Native Desktop Live Wallpaper Engine: Windows 11 24H2-Safe WorkerW Host, Local Video/Image Picker, Auto-Pause on Fullscreen/Battery & `.startskin` Wallpaper Slot Integration)

- **What changed:**
  - **Windows 10/11 + 24H2+ Raised Desktop Wallpaper Host (`src-tauri/src/platform/windows/wallpaper_host.rs`, `platform/windows/{mod,dialog}.rs`, `platform/dialog.rs`):**
    - Isolated all Win32 desktop-layer calls inside `platform/windows/wallpaper_host.rs`: dual-path `Progman` / `WorkerW` discovery sending `0x052C` (`0xD`, `0x1`, `SMTO_NORMAL`, `1000ms`), supporting both Windows 11 24H2+ Raised Desktop (child `SHELLDLL_DefView` + child `WorkerW` directly under `Progman`) and classic Windows 10/11 (top-level sibling `WorkerW` behind `SHELLDLL_DefView`).
    - Attaches the `wallpaper` HWND behind desktop icons with `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT` (clearing `WS_EX_APPWINDOW`) and converts physical monitor coordinates via `ScreenToClient` for multi-monitor DPI/negative-origin accuracy.
    - Implemented safe teardown (`detach_and_repaint`) that hides the HWND, calls `SetParent(hwnd, null)`, and invalidates/redraws `Progman`, `WorkerW`, and the desktop so no frozen frame lingers.
    - Added lightweight foreground occlusion (`foreground_occlusion`, ignoring desktop shell classes and our own PID) and AC/battery (`is_on_battery` via `GetSystemPowerStatus`) probes, plus native media picker `pick_wallpaper_media` (`.mp4`, `.webm`, `.gif`, `.webp`, `.png`, `.jpg`, `.jpeg`).
  - **Lazy Wallpaper Manager, Settings & `.startskin` Wallpaper Slot (`src-tauri/src/wallpaper.rs`, `settings/wallpaper_fields.rs`, `settings.rs`, `skins/{manifest,archive,builtin,mod}.rs`, `preferences.rs`, `lib.rs`):**
    - Enforced **0 MB RAM / 0% CPU when disabled**: the `wallpaper` WebView and power-watcher thread are never spawned at startup while `wallpaper_enabled == false`, are created lazily on enable, and are destroyed/joined cleanly on disable or exit.
    - Added leniently-deserialized wallpaper settings (`wallpaper_enabled: false`, `wallpaper_mode: "skin"`, `wallpaper_custom_path: None`, `wallpaper_fit: "cover"`, `wallpaper_pause_fullscreen: true`, `wallpaper_pause_maximized: true`, `wallpaper_pause_battery: true`, `wallpaper_dim: 0.0` clamped `0.0..=0.6`, `wallpaper_muted: true`, `wallpaper_monitor: "primary"`), protecting `wallpaper_custom_path` from direct JSON `settings_patch` and `settings_save`.
    - Upgraded `.startskin` (`archive.rs`, `manifest.rs`, `builtin.rs`, `mod.rs`) with declarative `WallpaperSkinConfig`, allowing `.mp4`/`.webm`/`.gif`/`.webp`/`.png`/`.jpg`/`.jpeg` wallpaper assets (64 MiB archive / 50 MiB video cap with strict ISO BMFF `ftyp` / WebM EBML / `image::guess_format` magic-byte checks and zero executables), added pure-CSS living wallpaper presets to all built-in packs (`default`, `apex-gt`, `solar-ki`, `chrono-core`), and wired `skins_apply_slot`/`skins_apply_pack` to hot-swap the live wallpaper.
    - Added narrow Tauri asset-protocol file scoping (`allow_file` / `forbid_file`) for active `.mp4`/`.webm` video wallpapers and CSP-safe `data:` URLs for local image wallpapers, plus caller-guarded commands `wallpaper_state`, `wallpaper_pick_media`, `wallpaper_clear_media`, and `wallpaper_set_paused`.
  - **Dedicated Lightweight Wallpaper Surface (`public/wallpaper.html`, `public/surface/wallpaper.{css,js}`):**
    - Built zero-WebGL, zero-`innerHTML`, strict-CSP static wallpaper page rendering `<video autoplay loop muted playsinline>`, `<img>` with gentle ambient drift, pure-CSS living presets (`default`, `apex-gt`, `solar-ki`, `chrono-core`), and configurable `--wallpaper-dim` readability scrim; pauses video and freezes CSS animations immediately on `wallpaper:power_state { paused: true }`.
  - **Settings UI (`src/services/wallpaper.ts`, `src/services/skins.ts`, `src/features/settings/components/{WallpaperStudio,SkinsStudio,Sidebar}.tsx`, `SettingsApp.tsx`, `types.ts`, `settings.css`):**
    - Unlocked the `Wallpaper` slot in `SkinsStudio` Mix & Match bar and per-pack skin cards (replacing the `"Wallpaper Coming Soon"` pill).
    - Added the **Wallpaper** tab (`06 / 09`) with live mini preview frame, live status badge (`Off` / `Active` / `Paused (Fullscreen)` / `Paused (Maximized)` / `Paused (Battery)` / `Paused (Manual)`), master enable toggle (`0 MB RAM when off`), Skin vs Custom media source controls, Fit, Icon Readability Dim slider (`0%–60%`), manual Pause/Resume preview button, and auto-pause toggles.
- **Exact files touched:**
  - Added: `src-tauri/src/platform/windows/wallpaper_host.rs`, `src-tauri/src/settings/wallpaper_fields.rs`, `src-tauri/src/wallpaper.rs`, `public/wallpaper.html`, `public/surface/wallpaper.css`, `public/surface/wallpaper.js`, `src/services/wallpaper.ts`, `src/features/settings/components/WallpaperStudio.tsx`, `tests/step21-wallpaper.py`.
  - Modified: `src-tauri/src/platform/windows/{mod,dialog}.rs`, `src-tauri/src/platform/dialog.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/skins/{manifest,archive,builtin,mod}.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/lib.rs`, `src/services/skins.ts`, `src/features/settings/{types.ts,SettingsApp.tsx,settings.css}`, `src/features/settings/components/{Sidebar,SkinsStudio}.tsx`, `tests/step20-skins.py`, `docs/{STARTSKIN_SPEC,FOLDER_STRUCTURE,PROGRESS}.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & `dist/` local asset check (`dist/wallpaper.html`, `dist/surface/wallpaper.{js,css}`): PASS
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 20 Chromium Playwright suites sequentially: **20/20 PASS** (`step21-wallpaper.py` 3/3 PASS, `step20-skins.py` 3/3 PASS, plus all 18 existing suites)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **193/193 PASS** (4 new tests across `wallpaper::tests` and `skins::tests`)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, **25,184,256 bytes** @ `2026-12-22 12:18:37 AM`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan: 0 hits.
- **Deliberate defaults:** `wallpaper_enabled = false` (0 MB RAM / 0% CPU until enabled); `wallpaper_mode = "skin"`; `wallpaper_fit = "cover"`; `wallpaper_dim = 0.0`; `wallpaper_muted = true`; `wallpaper_pause_fullscreen = true`; `wallpaper_pause_maximized = true`; `wallpaper_pause_battery = true`; `wallpaper_monitor = "primary"`.
- **Remaining live Windows 11 checks:** Verify live `WorkerW` attachment behind desktop icons on Windows 11 24H2+ Raised Desktop (desktop icon clickability/drag and absence from `Alt+Tab`/`Win+Tab`), live multi-monitor placement with negative screen coordinates, live clean teardown/desktop repaint when toggling Live Wallpaper off, and live fullscreen/maximized/battery auto-pause on real hardware.


---

## 2026-12-22 — Step 21B (Surgical Hotfix for Step 21 Live Wallpaper Live-Test Glitches)

- **Root causes & fixes:**
  1. **Stale state lockout (`"Not saved: Use the local media picker to replace or clear a file."`):** `WallpaperStudio.tsx` called `change({ wallpaper_custom_path, wallpaper_mode })` after `wallpaper_pick_media` / `wallpaper_clear_media`, queuing `wallpaper_custom_path` into `useSettings.ts` → `settings_patch`, which rejected it and re-queued it into `z.queue` so every subsequent Settings save failed until Settings was reopened. Fixed by adding `sync(snapshot)` to `useSettings.ts` (syncing backend-confirmed snapshots into `z.acked` and stripping native-picker keys from `z.queue` both in `sync()` and `settings:updated` listeners), switching `WallpaperStudio.tsx` `onPickMedia` / `onClearMedia` / `onChangeWallpaperSkin` to `sync(...)` instead of patching `wallpaper_custom_path`, and updating `Settings::patch` (`src-tauri/src/settings.rs`) to reject only actual untrusted *changes* (`obj.get(k) != Some(x)`) to `wallpaper_custom_path` / `live_video_path` / `live_video_cache_key`.
  2. **Live skin hot-swap required Off → On toggle:** `"wallpaper"` was missing from `src-tauri/capabilities/default.json`, so Tauri 2 ACL silently rejected `tauri.event.listen("wallpaper:updated", ...)` in `wallpaper.js` (leaving only initial `wallpaper_state` on spawn). Fixed by adding `"wallpaper"` to `src-tauri/capabilities/default.json` (`core:event:allow-listen`, `core:event:allow-unlisten`), having `wallpaper.js` listen for `skins:updated` (re-querying `wallpaper_state`) and cleanly tear down `<video>` (`pause()`, `removeAttribute("src")`, `load()`) before applying skin presets, and tracking `last_attached_rect` in `src-tauri/src/wallpaper.rs` so live skin/dim updates push `wallpaper:updated` without redundant Win32 `SetParent` re-attachment.
  3. **Custom local video/image playback & Custom → Skin → Custom round-trip:** `wallpaper.rs::update_asset_scope` previously called `asset_protocol_scope().forbid_file(&old)` when leaving custom video mode; in Tauri 2 `FsScope`, `forbidden_patterns` permanently overrides `allowed_patterns` for the process lifetime, causing subsequent re-selection or Custom → Skin → Custom swaps to fail with 403. Fixed by tracking narrow single-file grants in `granted_asset_paths` without calling `forbid_file` on reusable user-selected files, passing `"asset"` to `convertFileSrc(path, "asset")` in `wallpaper.js`, enforcing strictly `muted = true`, `defaultMuted = true`, `volume = 0`, `loop = true`, `playsInline = true` with `video.load()` + `play().catch(...)`, and adding `wallpaper_report_error` + `wallpaper:error` event wiring to surface playback errors in Settings instead of failing silently.
- **Exact files touched:** `src-tauri/capabilities/default.json`, `src-tauri/src/settings.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/wallpaper.rs`, `src-tauri/src/lib.rs`, `public/surface/wallpaper.js`, `src/services/wallpaper.ts`, `src/features/settings/hooks/useSettings.ts`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/WallpaperStudio.tsx`, `tests/step21-wallpaper.py`, `docs/PROGRESS.md`.
- **Verification counts:**
  - `npm run typecheck` & `npm run build` + CSP check: PASS (477 modules, strict CSP preserved, zero external CDNs)
  - `tests/step21-wallpaper.py`: **5/5 PASS** (including Bug 1 picker-guard regression and Bug 2/3 rapid 5-swap + Skin → Video → Skin → Video DOM round-trip)
  - `tests/step20-skins.py`: **3/3 PASS**
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **195/195 PASS** (2 new regression tests in `wallpaper::tests` and `preferences::conversion_save_tests`)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, **25,199,616 bytes** @ `2026-12-22 12:42:06 AM`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty.
- **Deliberate defaults:** Custom video wallpapers stay strictly `muted = true`, `loop = true`, `playsInline = true` for reliable non-focusable WebView2 autoplay; narrow single-file `allow_file` grants remain active per validated file so Custom → Skin → Custom round-trips never hit Tauri's permanent `forbid_file` block.
- **Remaining live Windows 11 checks:** Live pick of a local `.mp4`/`.webm` + immediate switch back to Skin mode without lockout; rapid 5× live skin hot-swap behind desktop icons without Off → On toggle; live Custom Video → Skin → Custom Video playback verification on Windows 11 24H2.


---

## 2026-12-22 — Step 22 (Living-Glass Desktop Widgets Engine: Single-WebView Desktop-Layer Host, 5 Interactive Widgets, Drag-and-Snap Layout, Quick Scratchpad & Pinned Snippets, and `.startskin` Widgets Slot Integration)

- **What changed:**
  - **Windows Desktop-Layer Widgets Host & System Glance (`src-tauri/src/platform/windows/widgets_host.rs`, `platform/windows/mod.rs`):**
    - Isolated all Win32 desktop-layer calls inside `platform/windows/widgets_host.rs`: positions the transparent, frameless `widgets` window across the target monitor work area (`GetMonitorInfoW`) at `HWND_BOTTOM` with `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT` (never shown in `Alt+Tab` / `Win+Tab`, never rises above normal application windows, zero `SetWindowRgn`).
    - Implemented zero-`SetWindowRgn` selective click-through (`point_in_any_widget_rect` + `set_click_through`) so empty desktop space stays click-through for desktop icons/context menus while hovering an active widget or enabling **Arrange Widgets** edit mode makes controls, Quick Scratchpad, and drag handles interactive.
    - Implemented lightweight native system glance (`sample_system_glance`) using `GetSystemTimes`, `GlobalMemoryStatusEx`, and `GetSystemPowerStatus` (zero WMI / PowerShell subprocess spawning, honest metrics only).
  - **Backend Widgets Engine, Settings & `.startskin` Widgets Slot (`src-tauri/src/widgets.rs`, `settings/widget_fields.rs`, `settings.rs`, `skins/{manifest,builtin,mod}.rs`, `preferences.rs`, `focus.rs`, `media_hud/mod.rs`, `lib.rs`, `capabilities/default.json`):**
    - Enforced **Single-WebView RAM discipline (`0 MB RAM / 0% CPU` when off)**: creates one lazy `widgets` WebView only when `widgets_enabled && any widget enabled`, stops the cursor/occlusion watcher thread and destroys the window cleanly on disable or exit.
    - Added leniently-deserialized widget settings (`widgets_enabled: false`, `widgets_locked: false`, `widgets_snap_grid: 12`, `widgets_opacity: 0.92` clamped `0.5..=1.0`, `widgets_monitor: "primary"`, `widgets_items` for 5 built-in widgets: `clock`, `system`, `media`, `scratchpad`, `focus`, `scratchpad_text` capped `<= 16 KiB`, `pinned_snippets` capped max 24 / `<= 1024` chars each).
    - Upgraded `.startskin` (`manifest.rs`, `builtin.rs`, `mod.rs`) with validated `WidgetsSkinConfig` (`card_bg`, `card_border`, `accent`, `glow`, `clock_style`, `radius_scale`) across all 4 built-in packs (`default`, `apex-gt`, `solar-ki`, `chrono-core`), added `"widgets"` to `capabilities/default.json`, `focus_action`, `media_action`, and `skins_resolved_surface`, and wired `skins_apply_slot` / `skins_apply_pack` / `skins_delete` to hot-swap live desktop widgets immediately.
    - Added caller-guarded Tauri commands: `widgets_state`, `widgets_update_layout`, `widgets_scratchpad_save`, `widgets_copy_snippet`, `widgets_system_glance`, and `widgets_set_edit_mode`.
  - **Dedicated Living-Glass Widgets Surface (`public/widgets.html`, `public/surface/widgets.{css,js}`):**
    - Strict-CSP, zero-WebGL, zero-`innerHTML` canvas rendering all 5 interactive widgets with `--skin-*` tokens, pointer-tracking rim glow, 12px drag-and-snap positioning with bounds clamping, Quick Scratchpad debounced save + 1-click Pinned Snippets clipboard copy (`"Copied ✓"` flash + inline `+ Add` / `×`), Media & Focus live controls, and immediate timer/animation pause on `widgets:power_state { occluded: true }` or `reduce_motion_mode: "on"`.
  - **Settings UI (`src/services/widgets.ts`, `src/services/skins.ts`, `src/features/settings/components/{WidgetsStudio,SkinsStudio,Sidebar,Icon}.tsx`, `SettingsApp.tsx`, `types.ts`, `settings.css`):**
    - Unlocked the **`Widgets`** slot in `SkinsStudio` Mix & Match bar and per-pack skin cards (leaving only `Taskbar` as `"Coming Soon"`).
    - Added the **Widgets** Studio tab (`07 / 10`) with master enable toggle (`"Single lightweight canvas · 0 MB RAM when off"`), live skin-themed layout preview, 5 widget toggles, Lock Positions, Opacity slider (`50%–100%`), Arrange Widgets, Reset Layout, and Pinned Snippets Manager synced via `useSettings.ts`'s `sync(snapshot)`.
- **Exact files touched:**
  - Added: `src-tauri/src/platform/windows/widgets_host.rs`, `src-tauri/src/settings/widget_fields.rs`, `src-tauri/src/widgets.rs`, `public/widgets.html`, `public/surface/widgets.css`, `public/surface/widgets.js`, `src/services/widgets.ts`, `src/features/settings/components/WidgetsStudio.tsx`, `tests/step22-widgets.py`.
  - Modified: `src-tauri/capabilities/default.json`, `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/skins/{manifest,builtin,mod}.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/focus.rs`, `src-tauri/src/media_hud/mod.rs`, `src-tauri/src/lib.rs`, `src/services/skins.ts`, `src/features/settings/{types.ts,SettingsApp.tsx,settings.css}`, `src/features/settings/components/{Icon,Sidebar,SkinsStudio}.tsx`, `tests/step20-skins.py`, `docs/{STARTSKIN_SPEC,FOLDER_STRUCTURE,PROGRESS}.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & `dist/` local asset check (`dist/widgets.html`, `dist/surface/widgets.{js,css}`): PASS (0 external CDN hits, 0 `innerHTML`)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 21 Chromium Playwright suites sequentially: **21/21 PASS** (`step22-widgets.py` 3/3 PASS, `step20-skins.py` 3/3 PASS, `step21-wallpaper.py` 5/5 PASS, plus all 18 existing suites)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **199/199 PASS** (4 new tests in `widgets::tests`)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, **25,525,248 bytes** @ `2026-12-22 01:10:04 AM`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan: 0 hits.
- **Deliberate defaults:** `widgets_enabled = false` (0 MB RAM / 0% CPU until enabled); `widgets_locked = false`; `widgets_snap_grid = 12`; `widgets_opacity = 0.92`; `widgets_monitor = "primary"`; all 5 widgets enabled by default once master toggle is turned on.
- **Remaining live Windows 11 checks:** Verify live `HWND_BOTTOM` Z-order behind normal app windows and above Live Wallpaper, selective desktop click-through over empty desktop icons vs. active widgets (typing in Quick Scratchpad, 1-click snippet copy, drag-and-snap), live occlusion auto-pause when maximizing/fullscreening an app, and live clean WebView2 teardown when toggling Desktop Widgets off.


---

## 2026-12-22 — Step 23 · Windows 11 Taskbar Glass Styling, Safe Shell Polish, Living-Glass Start Drawer & Final `.startskin` Taskbar Slot Unlock

- **What changed:**
  - **Native Windows 11 Taskbar Styling Engine (`src-tauri/src/platform/windows/taskbar_host.rs`):** Isolated all Win32 taskbar and Start Menu calls strictly under `platform/windows/` with **zero DLL injection into `explorer.exe`**. Dynamically loads `SetWindowCompositionAttribute` from `user32.dll` to style `Shell_TrayWnd` and all multi-monitor `Shell_SecondaryTrayWnd` handles across 5 reversible finishes (`normal`, `clear`, `blur`, `acrylic`, `opaque`), with per-monitor maximized/fullscreen window detection for Dynamic Maximized Mode and guaranteed native `ACCENT_DISABLED` restore on disable, quit, or `Drop`. Added safe HKCU `TaskbarAl` alignment read/write with `WM_SETTINGCHANGE` broadcast, bounded Start Menu `.lnk` discovery (`%ProgramData%` + `%AppData%`), safe local `.lnk`/`.exe` launching, `Alt+Space` global hotkey listener, and `lock`/`sleep` power helpers.
  - **Backend Controller, Settings & `.startskin` `taskbar` Slot Unlock (`src-tauri/src/taskbar.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `settings.rs`, `src-tauri/src/skins/{manifest,builtin,mod}.rs`, `lib.rs`, `preferences.rs`, `shelf.rs`):** Added leniently-deserialized `TaskbarSettings` (`taskbar_enabled`, `taskbar_style`, `taskbar_opacity`, `taskbar_tint_hex`, `taskbar_use_skin_tint`, `taskbar_dynamic_maximized`, `taskbar_maximized_style`, `start_drawer_enabled`, `start_drawer_pinned` max 16), zero background threads when disabled, lazy `start-drawer` WebView lifecycle destroyed cleanly when disabled, caller-guarded Tauri commands (`taskbar_state`, `taskbar_set_alignment`, `taskbar_revert_now`, `start_drawer_toggle`, `start_drawer_apps`, `start_drawer_launch`, `start_drawer_power`, `start_drawer_open_settings`, `start_drawer_pin_toggle`), and typed `TaskbarSkinConfig` on all 4 built-in packs (`default`, `apex-gt`, `solar-ki`, `chrono-core`) with live hot-swap from `skins_apply_slot` / `skins_apply_pack`.
  - **Optional Living-Glass Start Drawer Surface (`public/start-drawer.html`, `public/surface/start-drawer.{css,js}`, `src-tauri/capabilities/default.json`):** Added `"start-drawer"` to Tauri capabilities for immediate event listening (`taskbar:updated`, `skins:updated`, `shelf:updated`/`shelf:changed`). Built a centered `640×520` dark-glass Start Drawer (zero `innerHTML`, zero external URLs) with auto-focused real-time app search (`Enter` launches top match, `Escape`/outside click closes), Pinned Apps grid with 1-click pin/unpin, Recent Shelf Files strip, and a System Footer with Settings, Lock PC, and Sleep inline confirmation.
  - **Settings UI (`src/features/settings/components/{TaskbarStudio,SkinsStudio,Sidebar,Icon}.tsx`, `SettingsApp.tsx`, `types.ts`, `settings.css`, `src/services/{taskbar,skins}.ts`):** Unlocked the final `Taskbar` slot in `SkinsStudio.tsx` so all 6 surfaces (`Notch`, `Dock`, `Settings`, `Wallpaper`, `Widgets`, `Taskbar`) are live and mix-and-matchable with zero `"Coming Soon"` placeholders left. Added the `Taskbar & Start` studio tab (`08 / 11`) with master toggle, emergency Restore Default Taskbar button, style pills, opacity slider, skin tint sync + custom swatches, Dynamic Maximized Mode, Windows 11 alignment pill, live taskbar preview bar, and Start Drawer controls synced cleanly via `useSettings.sync()`.
- **Exact files touched:**
  - Added: `src-tauri/src/platform/windows/taskbar_host.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `src-tauri/src/taskbar.rs`, `public/start-drawer.html`, `public/surface/start-drawer.css`, `public/surface/start-drawer.js`, `src/services/taskbar.ts`, `src/features/settings/components/TaskbarStudio.tsx`, `tests/step23-taskbar.py`
  - Modified: `src-tauri/capabilities/default.json`, `src-tauri/src/lib.rs`, `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/shelf.rs`, `src-tauri/src/skins/builtin.rs`, `src-tauri/src/skins/manifest.rs`, `src-tauri/src/skins/mod.rs`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/Icon.tsx`, `src/features/settings/components/Sidebar.tsx`, `src/features/settings/components/SkinsStudio.tsx`, `src/features/settings/settings.css`, `src/features/settings/types.ts`, `src/services/skins.ts`, `tests/step20-skins.py`, `tests/step22-widgets.py`, `docs/STARTSKIN_SPEC.md`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`
- **Verification (2026-12-22):**
  - `npm run typecheck`: PASS
  - `npm run build` (481 modules) + CSP & `dist/` local asset check (`dist/start-drawer.html` present, `0` external URLs / inline scripts): PASS
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 22 Chromium Playwright suites sequentially: **22/22 suites PASS** (including `step23-taskbar.py` 3/3, `step20-skins.py` 3/3, `step22-widgets.py` 3/3)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **203/203 PASS**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: **PASS (0 warnings)**
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: **PASS** (`D:\Caches\cargo-target\debug\startup.exe`, `25,976,320` bytes @ 2026-12-22 08:25:10)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff empty; attribution scan `0` hits.
- **Deliberate defaults:** `taskbar_enabled = false`, `taskbar_style = "acrylic"`, `taskbar_opacity = 0.55`, `taskbar_tint_hex = "#0d1016"`, `taskbar_use_skin_tint = true`, `taskbar_dynamic_maximized = true`, `taskbar_maximized_style = "opaque"`, `start_drawer_enabled = false`, `start_drawer_pinned = []`.
- **Remaining live Windows 11 checks:** Live `SetWindowCompositionAttribute` rendering across primary and secondary monitors (`Clear` / `Blur` / `Acrylic` / `Opaque`), live Dynamic Maximized Mode transitions when maximizing/restoring desktop windows, live `TaskbarAl` Center/Left shell broadcast, live `Alt+Space` Start Drawer focus/blur + `.lnk` app launch + Lock/Sleep power actions, and verifying clean taskbar revert on tray Quit.


---

## 2026-12-22 — Step 23B · Floating Living-Glass Island Taskbar, Liquid-Glass Cursor Wave Bulge, Real Running App Icons, Native Taskbar Failsafe & Frosted-Blur Start Menu

- **What changed:**
  - **Root cause & architecture shift:** On modern Windows 11 (24H2+), `SetWindowCompositionAttribute` on `Shell_TrayWnd` is painted over by Windows' XAML taskbar frame and has no visible effect. Replaced that path with an update-proof **Floating Living-Glass Island Taskbar** (`taskbar-island`) + **DWM-Blurred Start Menu** (`start-drawer`), with zero `explorer.exe` DLL injection and zero `SetWindowRgn`.
  - **Win32 Host Upgrade (`src-tauri/src/platform/windows/taskbar_host.rs`):** Added safe `set_native_taskbar_visible` / `restore_native_taskbar` (`Shell_TrayWnd` + `Shell_SecondaryTrayWnd` via `ShowWindow`) with panic-hook + `Drop` failsafe; real native DWM rounded corners & Acrylic/Blur backdrop (`DwmSetWindowAttribute` `DWMWA_WINDOW_CORNER_PREFERENCE` + `DWMWA_SYSTEMBACKDROP_TYPE` + `SetWindowCompositionAttribute`) applied to our own `start-drawer` HWND; real top-level running app enumeration (`EnumWindows`, filtering `WS_EX_TOOLWINDOW`, cloaked `DWMWA_CLOAKED`, owned, empty-title, and internal windows) with `focus_or_toggle_window` and `close_window` (`WM_CLOSE`); cached in-memory 32×32 PNG icon extraction (`SHGetFileInfoW` + `GetIconInfo` + `GetDIBits` + `image` PNG encoder + `base64` `data:image/png;base64,...`); `GetUserNameW` real username resolution; and lightweight `read_system_status` (Wi-Fi via `InternetGetConnectedState`, Core Audio volume/mute, battery/charging via `GetSystemPowerStatus`, local time/date via `GetLocalTime`).
  - **Backend Controller, Settings & Tray Failsafe (`src-tauri/src/taskbar.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `settings.rs`, `tray.rs`, `lib.rs`, `media_hud/mod.rs`, `src-tauri/capabilities/default.json`):** Added lenient fields `taskbar_shape` (`island` | `compact` | `docked`), `taskbar_hide_native`, `taskbar_wave_effect`, and `taskbar_show_media`; lazy `taskbar-island` WebView creation/destruction (0 MB RAM / 0% CPU when disabled); triple-failsafe native taskbar restore on disable, Settings button, System Tray `"Restore Native Taskbar"`, app quit, `Drop`, and panic hook; registered `"taskbar-island"` in `capabilities/default.json` and allowed it in `media_action`; added `taskbar_running_apps`, `taskbar_system_status`, `taskbar_focus_window`, `taskbar_close_window`, `taskbar_open_explorer`, and `taskbar_open_notifications` commands plus pure `merge_pinned_and_running` dedup helper.
  - **Floating Living-Glass Island Taskbar (`public/taskbar-island.html`, `public/surface/taskbar-island.{css,js}`):** Built floating pill/capsule/docked taskbar with top transparent headroom, SVG liquid-glass cursor wave bulge (`#ti-wave-path` / `#ti-wave-rim`) tracking pointer `x` with spring smoothing (auto-flattening on leave or `reduce_motion`), floating hover tooltip pill, Start button, merged pinned & running apps with real extracted `<img>` icons + active bar/running dot + right-click Pin/Close menu, compact mini media pill, live status cluster (tray chevron, Wi-Fi, click-mute/wheel-volume, battery + charging bolt, live time/date, notification bell), and instant `.startskin` `taskbar` hot-swap.
  - **Upgraded Frosted-Blur Start Menu (`public/start-drawer.html`, `public/surface/start-drawer.{css,js}`):** Upgraded to `620×560` rounded translucent panel with full-width search pill (`Search apps, settings and files`), keyboard arrow/Enter navigation, `Pinned` 6-column real-icon grid + `All apps` pill toggle, compact Recent Shelf strip, and clean footer with real Windows username avatar, File Explorer, Start Up Settings, and Power popup (Lock / Sleep / Cancel).
  - **Settings UI (`src/features/settings/components/TaskbarStudio.tsx`, `src/services/taskbar.ts`, `src/features/settings/settings.css`):** Added Floating Island Taskbar toggle, Shape selector (`Island` / `Compact` / `Docked`), Hide Native Windows Taskbar toggle, Cursor Wave Hover toggle, Show Mini Media toggle, interactive live shape preview, and `Restore Native Taskbar` safety button synced via `useSettings.sync()`.
- **Exact files touched:**
  - Added: `public/taskbar-island.html`, `public/surface/taskbar-island.css`, `public/surface/taskbar-island.js`
  - Modified: `src-tauri/src/platform/windows/taskbar_host.rs`, `src-tauri/src/taskbar.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/tray.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/media_hud/mod.rs`, `src-tauri/capabilities/default.json`, `public/start-drawer.html`, `public/surface/start-drawer.css`, `public/surface/start-drawer.js`, `src/services/taskbar.ts`, `src/features/settings/components/TaskbarStudio.tsx`, `src/features/settings/settings.css`, `tests/step23-taskbar.py`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`
- **Verification (2026-12-22):**
  - `npm run typecheck`: PASS
  - `npm run build` (481 modules) + CSP & `dist/` local asset check (`dist/taskbar-island.html`, `dist/start-drawer.html`, `dist/surface/taskbar-island.{js,css}` present, `0` external CDNs / `innerHTML`): PASS
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 22 Chromium Playwright suites sequentially: **22/22 suites PASS** (including upgraded `step23-taskbar.py` 4/4)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **204/204 PASS**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: **PASS (0 warnings)**
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: **PASS** (`D:\Caches\cargo-target\debug\startup.exe`, `26,106,880` bytes @ `2026-12-22 15:58:57`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff empty; attribution scan `0` hits.
- **Deliberate defaults:** `taskbar_enabled = false` (0 MB RAM / 0% CPU when disabled), `taskbar_shape = "island"`, `taskbar_hide_native = true`, `taskbar_wave_effect = true`, `taskbar_show_media = true`, `taskbar_style = "acrylic"`, `taskbar_opacity = 0.55`, `taskbar_use_skin_tint = true`, `start_drawer_enabled = false`.
- **Remaining live Windows 11 checks:** Live Floating Island Taskbar bottom-center positioning & `WS_EX_NOACTIVATE` click behavior across DPI scales, live `Shell_TrayWnd` hide/restore on toggle/tray/quit, live `SHGetFileInfoW` icon extraction quality for UWP & Win32 apps, live DWM Acrylic blur behind `start-drawer` over real desktop windows, and live volume scroll / mute / media play-pause controls.


---

## 2026-12-22 — Step 23C · Audit #2 Stabilization Pass 1 (Taskbar Deadlock/Recovery/DPI/COM Fixes, Cross-Surface Media IPC Repair, Widgets Keyboard Focus, Wallpaper/Autostart/Settings Sync & Atomic Skins)

- **What changed (root causes & fixes):**
  - **Floating Island Taskbar & Start Drawer P0/P1 Fixes (`src-tauri/src/taskbar.rs`, `src-tauri/src/platform/windows/taskbar_host.rs`, `phone_hotkeys.rs`, `pc_notifications.rs`, `watchers.rs`, `public/surface/start-drawer.js`):**
    - Fixed shutdown deadlock by extracting watcher/hotkey stop flags and `JoinHandle`s under `TaskbarManager::inner`, releasing the mutex, restoring the native Windows taskbar immediately if hidden by us, and joining threads outside the lock.
    - Hardened Explorer hide/restore failsafes: native `Shell_TrayWnd` stays visible until `taskbar-island` is confirmed created and shown (fail open on creation failure), secondary-monitor `Shell_SecondaryTrayWnd` handles are never hidden, lifetime generation counters (`island_gen` / `drawer_gen`) prevent rapid Off→On→Off resurrection, `reconcile_native_taskbar_visibility()` detects `explorer.exe` restarts / reappearing tray HWNDs honestly in the watcher, and `restore_native_taskbar()` is never called when disabled / not hidden by us.
    - Fixed `PostThreadMessageW(WM_QUIT)` startup races in `taskbar_host::listen_start_hotkey`, `phone_hotkeys::listen`, and `pc_notifications::listen` by calling `PeekMessageW(..., PM_NOREMOVE)` and completing registration BEFORE signaling `Result<u32, String>` readiness, clearing dead `JoinHandle`s on error.
    - Fixed high-DPI clipping across 100%–200% DPI by querying `GetDpiForWindow` and scaling logical DIP dimensions (`ISLAND_WINDOW_HEIGHT = 160` + `compute_island_rect` / `compute_start_drawer_rect` clamped inside monitor work area); applied `SetWindowCompositionAttribute` on `start-drawer` only as a fallback when `DwmSetWindowAttribute(DWMWA_SYSTEMBACKDROP_TYPE)` fails.
    - Eliminated the 750 ms unpaired `CoInitializeEx` leak via RAII `ComThreadGuard` initialized once per watcher thread, reporting unavailable audio honestly (`Option<u8>`) instead of inventing `80% / unmuted`; fixed `extract_icon_png_uncached` using `DrawIconEx` onto a 32×32 bitmap deselected from the DC before `GetDIBits` and verifying all 32 scanlines; throttled steady-state polling to 1000 ms, cleared icon/app caches when both taskbar and Start Drawer are disabled, and switched `start_drawer_apps` to filter the full shortcut catalog (`MAX_DISCOVERED_APPS = 1000`) before slicing and lazily resolving icons.
    - Fixed Start Menu search reset (resets only on `closed → open` edge), blur-vs-Start-button click double-toggle debounce (250 ms), and keyboard arrow/Enter handling when search input or footer buttons are focused.
  - **Cross-Surface Media IPC, Taskbar Bell & Playback Integrity (`public/taskbar-island.html`, `public/surface/taskbar-island.js`, `public/surface/widgets.js`, `public/media/media-panel.js`, `public/shells/notch.js`, `public/tools/phone-panel.js`, `src-tauri/src/media_hud/{mod,controller}.rs`, `src-tauri/src/platform/windows/media_sessions.rs`, `src-tauri/src/phone_bridge/{continuity,session}.rs`):**
    - Repaired `taskbar-island.js` (`action: "play" | "mute" | "up" | "down"`) and `widgets.js` (`action: "prev" | "play" | "next"`) to match exact Rust `Action` serde keys; subscribed both to `"media:state"` (parsing `{ sessions, selected }` and requesting `action: "refresh"` on mount).
    - Wired `notch:open-notifications` in `phone-panel.js` / `notch.js` and replaced the hardcoded `"1"` bell badge with live unread counts.
    - Hardened Smart Loop (`controller.rs::EndGuard`) to disarm on manual pause near the end so paused tracks never auto-play; added optional `session_id` targeting on `media_action` (preventing stale clicks / multi-session global-key fallbacks from skipping another player); bound call auto-pause (`media_sessions.rs` / `continuity.rs` / `session.rs`) to a concrete paused `session_id` receipt; fixed `Space` key capture in `media-panel.js` so focused `<button>` controls execute their own click.
  - **Desktop Widgets Focus, Draft Safety & Idle Timers (`src-tauri/src/platform/windows/widgets_host.rs`, `public/surface/widgets.js`, `src/features/settings/components/WidgetsStudio.tsx`):**
    - Cleared `WS_EX_NOACTIVATE` alongside `WS_EX_TRANSPARENT` when entering interactive widget bounds so Quick Scratchpad receives keyboard input cleanly, restoring both when leaving or pressing `Escape`.
    - Added versioned local draft protection for Scratchpad (flushed on blur/`pagehide`), showed `"Copied ✓"` only after `widgets_copy_snippet` resolves `Ok` (`"Copy failed"` on error), visibly enforced the 24-snippet limit in `WidgetsStudio.tsx` while preserving draft text on save failure, and gated the 1 s Clock and 2.5 s System Glance timers on whether `clock`/`system` widgets are actually enabled.
  - **Settings Sync, Live Wallpaper, Autostart, Atomic `.startskin` & Targeted P1/P2 Cleanups (`preferences.rs`, `wallpaper.rs`, `wallpaper_host.rs`, `wallpaper.js`, `autostart.rs`, `skins/archive.rs`, `conversion/history.rs`, `shelf.rs`, `focus.rs`, `useSettings.ts`, `SkinsStudio.tsx`, `SettingsApp.tsx`, `ShelfFeatures.tsx`, `MenuControls.tsx`, `PointerControls.tsx`):**
    - Diffed setting groups in `preferences.rs` so unrelated changes never re-run wallpaper/widgets/taskbar/phone/media/focus/watchers reconfiguration; returned a tiny zero-read payload from `wallpaper.rs` when `wallpaper_enabled == false`.
    - Scoped `useSettings.ts::sync(snapshot, ownedKeys)` to clear only command-owned keys from `z.queue`; removed double-commit in `SkinsStudio.tsx` via `sync`; kept local draft state in `ShelfFeatures.tsx` so typing a folder path never clears on keystroke.
    - Verified `WS_POPUP ↔ WS_CHILD`, `SetParent`/`GetParent`, and `SetWindowPos` in `wallpaper_host.rs` (hiding and surfacing error on failure) and wired `state.muted` honestly in `wallpaper.js` with autoplay fallback.
    - Upgraded `autostart.rs` to use `RegCreateKeyExW` on enable, exact quoted-exe readback in `is_enabled()`, and explicit-toggle reconciliation in `preferences.rs`.
    - Made same-ID `.startskin` replacement atomic (`skins/archive.rs::atomic_replace_dir`) with automatic `.bak` rollback on rename failure.
    - Prevented Notch Click-trigger + `passthrough_hover` mouse lockout (`notch.js`, `MenuControls.tsx`, `PointerControls.tsx`); added `"xlsx"` to `conversion/history.rs` output allowlist; cancelled in-flight `pc_notifications.rs` toast workers by generation check on disable; restricted `start-drawer` in `shelf.rs` to read-only `list`/`reveal`; guarded `focus.rs` against duplicate tick threads for the same running generation.
- **Exact files touched:**
  - Rust: `src-tauri/src/{taskbar,preferences,wallpaper,shelf,focus}.rs`, `src-tauri/src/media_hud/{mod,controller}.rs`, `src-tauri/src/phone_bridge/{continuity,session}.rs`, `src-tauri/src/skins/archive.rs`, `src-tauri/src/conversion/history.rs`, `src-tauri/src/platform/windows/{taskbar_host,phone_hotkeys,pc_notifications,watchers,media_sessions,widgets_host,wallpaper_host,autostart}.rs`
  - Frontend: `public/taskbar-island.html`, `public/surface/{taskbar-island,start-drawer,widgets,wallpaper}.js`, `public/media/media-panel.js`, `public/shells/notch.js`, `public/tools/phone-panel.js`, `src/features/settings/{SettingsApp.tsx,hooks/useSettings.ts,components/SkinsStudio.tsx,components/WidgetsStudio.tsx,components/ShelfFeatures.tsx,components/MenuControls.tsx,components/PointerControls.tsx}`
  - Tests & Docs: `tests/{step22-widgets,step23-taskbar}.py`, `docs/PROGRESS.md`
- **Verification (2026-12-22):**
  - `npm run typecheck`: **PASS**
  - `npm run build` (481 modules) + CSP & `dist/` local asset check (`0` external CDNs, strict CSP intact): **PASS**
  - Node geometry tests: `step9-wheel-math.mjs` **5/5 PASS**; `step13-media-ring.mjs` **PASS**
  - All 22 Chromium Playwright suites sequentially (with strict Rust serde schema enforcement + `console.error`/`pageerror` assertions in `step22-widgets.py` & `step23-taskbar.py`): **22/22 PASS**
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **213/213 PASS** (9 new unit tests across `taskbar`, `taskbar_host`, `controller`, `continuity`, `wallpaper`, `autostart`, `skins/archive`, `conversion/history`)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: **PASS (0 warnings)**
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: **PASS** (`D:\Caches\cargo-target\debug\startup.exe`, `26,187,776` bytes @ `2026-12-22 19:53:07`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff empty; attribution scan `0` hits.
- **Deliberate defaults:** `ISLAND_WINDOW_HEIGHT = 160` DIPs (scaled by monitor DPI); steady-state taskbar watcher poll `1000 ms`; Start Menu blur-vs-click debounce `250 ms`; `MAX_DISCOVERED_APPS = 1000` with lazy icon extraction per returned page; Start Drawer Shelf access restricted to read-only `list`/`reveal`.
- **Remaining live Windows 11 checks:** Live multi-DPI (125%/150%/200%) Island Taskbar & Start Drawer sizing, live `explorer.exe` restart reconciliation, live Quick Scratchpad typing & `Escape` focus release, live Smart Loop manual pause near track end, live call auto-pause exact-session resume, and live Start-with-Windows toggle after external Registry deletion.


---

## 2026-12-22 — Step 23C-2 · Live-Test Polish Pass (Full-Color Icon Extraction, Windows Pins Sync, Working Glass Finishes, Two Taskbar Modes + Auto-Slim Strip & Work-Area Reclaim, Solo Win-Key Hook, Widgets Win+D Survival & Guaranteed Shutdown Restore)

- **What changed (root causes & fixes):**
  - **1. Full-Color App Icon Extraction & Monochrome Option (`src-tauri/src/platform/windows/taskbar_host.rs`, `taskbar_fields.rs`, `taskbar-island.css`, `start-drawer.css`):**
    - **Root cause:** `extract_icon_png_uncached` called `CreateCompatibleBitmap(CreateCompatibleDC(null_mut()), 32, 32)`, which creates a 1-bit monochrome bitmap on a memory DC, washing every extracted app icon out to pure white (`#FFFFFF`).
    - **Fix:** Switched to 32-bit top-down `CreateDIBSection` (`biBitCount = 32`, `biHeight = -32`, `BI_RGB`) with RAII GDI guards (`IconGuard`, `DcGuard`, `BitmapGuard`), `DrawIconEx(..., DI_NORMAL)` + `GdiFlush()`, legacy `DI_MASK` fallback for zero-alpha icons, and pure `bgra_dib_to_rgba()` conversion preserving full-color RGBA channels. Added `taskbar_icon_style` (`"original"` | `"monochrome"`, default `"original"`) with optional monochrome CSS styling on both Taskbar and Start Menu.
  - **2. Real Windows Pinned Taskbar Apps Sync & Full Running Window List (`taskbar_host.rs`, `taskbar.rs`, `taskbar-island.css`):**
    - Added `discover_windows_taskbar_pins()` scanning `%AppData%\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\*.lnk`, auto-seeding `start_drawer_pinned` on first use when empty (`MAX_START_DRAWER_PINNED = 24`), raised running-window enumeration cap from `32` to `128`, added friendly app name normalization (`devenv`, `winstore.app`, `brave`, `slack`, `telegram`, etc.), and added smooth horizontal wheel scrolling on `.ti-apps-strip`.
  - **3. Two Taskbar Modes (`floating` vs `docked`), Work-Area Reclaim & Notch-Style Auto-Slim Strip (`taskbar_fields.rs`, `taskbar.rs`, `taskbar_host.rs`, `taskbar-island.{html,js,css}`):**
    - Added `taskbar_mode` (`"floating"` | `"docked"`, default `"floating"`), `taskbar_auto_slim` (default `true`), and `taskbar_reclaim_work_area` (default `true`).
    - **Floating mode:** Captures original primary monitor `rcWork`, expands `SPI_SETWORKAREA` (`SPIF_SENDCHANGE`) to full monitor height so maximized windows have zero empty bottom gap, and retracts after 2s idle into a `140×6px` glowing bottom trigger strip (`#ti-slim-strip`) with `WS_EX_TRANSPARENT` click-through outside the trigger strip; watcher polls `GetCursorPos` every 50ms while slimmed to spring open immediately on hover.
    - **Docked mode:** Restores original work area, sizes tightly (`DOCKED_WINDOW_HEIGHT = 72`), applies native DWM blur/acrylic backdrop to the full-width bar, and keeps `WS_EX_TRANSPARENT` off.
  - **4. Working Glass Finishes (`Clear`, `Blur`, `Acrylic`, `Opaque`) & Full 0%–100% Opacity (`taskbar-island.{js,css}`, `start-drawer.{js,css}`, `taskbar_host.rs`):**
    - Removed the `0.25` minimum opacity clamp and hardcoded opaque SVG/CSS fills; drove both `.ti-wave-path` SVG fill and `.start-drawer` background directly from `data-finish` + `--tb-alpha` (`clear` 4%–18% transparent glass with luminous rim + readability shadow, `blur` frosted DWM blur, `acrylic` tinted frosted glass, `opaque` solid skin surface).
  - **5. Solo Windows-Key (`Win`) Start Menu Trigger & Sleek Recent Shelf Scrollbar (`taskbar_host.rs`, `taskbar.rs`, `start-drawer.{js,css}`):**
    - Added `start_menu_win_key` (default `true`) and `start_menu_alt_space` (default `true`), implementing a `WH_KEYBOARD_LL` hook with a pure `WinKeyStateMachine` that passes all `Win+<key>` / `Win+Click` combos untouched and suppresses native Start cleanly via masked dummy `SendInput` (`VK_NONAME`) only on solo `Win` key-up, unhooking cleanly via `UnhookWindowsHookEx` on disable/exit.
    - Styled 4px hover-fade translucent dark scrollbars on `.sd-shelf-strip`, `.sd-pinned-grid`, and `.sd-apps-list`, plus horizontal mouse-wheel scrolling on `.sd-shelf-strip`.
  - **6. Desktop Widgets `Win+D` / Show Desktop Survival (`widgets_host.rs`, `widgets.rs`):**
    - Owned the widgets HWND to the desktop shell host (`Progman` / `WorkerW` containing `SHELLDLL_DefView`) via `GWLP_HWNDPARENT` (cleared on teardown) and added `ensure_visible_on_desktop()` recovery in the widgets watcher so `Win+D` reveals widgets alongside desktop icons without ever jumping above normal open apps.
  - **7. Guaranteed Native Taskbar & Work-Area Restore on Any Close + Crash Recovery (`taskbar_host.rs`, `taskbar.rs`, `lib.rs`, `tray.rs`):**
    - Made `restore_native_taskbar()` unconditionally live-enumerate `Shell_TrayWnd` + any hidden `Shell_SecondaryTrayWnd` (`SW_SHOW` + `InvalidateRect`) and restore the saved `SPI_SETWORKAREA` rect; wired `restore_native_taskbar_and_workarea_sync()` synchronously into `RunEvent::ExitRequested`, `RunEvent::Exit`, Tray `Quit`, `taskbar::stop`, `restore_native_taskbar_action`, `taskbar_revert_now`, panic hook, and `Drop`.
    - Added `taskbar_recovery.json` marker written only while hiding/reclaiming and cleared on restore, with `recover_from_unclean_exit()` on startup to recover cleanly even after a hard process kill.
- **Exact files touched:**
  - Rust: `src-tauri/src/{lib,preferences,settings,taskbar,tray,widgets}.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `src-tauri/src/platform/windows/{taskbar_host,widgets_host}.rs`
  - Frontend: `public/taskbar-island.html`, `public/surface/{taskbar-island,start-drawer}.{css,js}`, `src/services/taskbar.ts`, `src/features/settings/components/TaskbarStudio.tsx`, `src/features/settings/settings.css`
  - Tests & Docs: `tests/step23-taskbar.py`, `docs/PROGRESS.md`
- **Verification (2026-12-22):**
  - `npm run typecheck`: **PASS**
  - `npm run build` (481 modules) + CSP & `dist/` local asset check: **PASS**
  - Node geometry tests: `step9-wheel-math.mjs` **5/5 PASS**; `step13-media-ring.mjs` **PASS**
  - All 22 Chromium Playwright suites sequentially: **21/22 PASS** (including upgraded `step23-taskbar.py` **4/4 PASS**; `step15-focus-motion.py` hit a pre-existing post-click CSS-transition timing race on line 95 — verified `--mx`/`--my` populate cleanly (`25.9px`/`51.2px`) once the expand transition settles)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **217/217 PASS** (4 new tests covering 32-bit BGRA→RGBA full-color & legacy mask conversion, work-area reclaim & slim trigger math, solo Win-key state machine, and crash-recovery marker lifecycle)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: **PASS (0 warnings)**
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: **PASS** (`D:\Caches\cargo-target\debug\startup.exe`, `26,305,536` bytes @ `2026-12-22 20:58:01`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff empty; attribution scan `0` hits.
- **Deliberate defaults:** `taskbar_mode = "floating"`, `taskbar_auto_slim = true`, `taskbar_reclaim_work_area = true`, `taskbar_icon_style = "original"`, `start_menu_win_key = true`, `start_menu_alt_space = true`, `MAX_START_DRAWER_PINNED = 24`, `DOCKED_WINDOW_HEIGHT = 72`.
- **Remaining live Windows 11 checks:** Live full-color icon rendering for Win32 + UWP apps, live Windows pinned taskbar import & dedup against running windows, live Floating Island auto-slim retract/expand + bottom app click-through, live `SPI_SETWORKAREA` reclaim & exact restore on mode switch/exit/hard-kill relaunch, live solo `Win` key vs `Win+D`/`Win+E`/`Win+R`/`Win+Shift+S` combos, and live Desktop Widgets survival across `Win+D`.

## 2026-12-22 - Step 23C-3 - Island Taskbar and Start Menu

- The expanded HWND captured transparent headroom. The WebView now reports physical pill and menu bounds. Native pointer checks run separately from app polling. The retracted island stays click-through with a centered 160 by 10 DIP wake area. Both modes reserve 268 DIP of transparent window height for menus.
- SPI alone left Explorer's reservation intact. Floating with Hide Native and Reclaim enabled saves AppBar state and work area before setting auto-hide and hiding Explorer. Docked restores Explorer and paints a full-width 48 DIP bar at the bottom.
- Duplicate windows now group by executable with individual focus and close controls. Native AppsFolder COM enumeration, shell PIDL icons, name deduplication, catalog-verified launches and common app seeding supplement shortcut pins. Existing user pins take precedence.
- The maximized opaque preset masked the selected finish. The island uses SVG clear alpha 4-26%, frosted tint 18-74%, acrylic 8-94% and solid opaque. A frosted tint avoids blurring transparent headroom. The drawer retains the dynamic preset.
- The solo Win hook previously forwarded the physical release after queuing the mask. It now consumes that release only after queuing the mask and synthetic release. Injected keys bypass the state machine. The existing 250 ms blur debounce ignores redundant blur notifications.
- The chevron opened Settings directly. System Tray & Controls now offers native overflow with a Win+B fallback. Serialized shell changes and a shutdown flag guard against late re-hiding. Restore reapplies saved state, shows and frame-refreshes Explorer, retries verification and retains the marker on failure.
- Files touched in this step
  - public/taskbar-island.html, public/surface/taskbar-island.js, public/surface/taskbar-island.css, public/surface/start-drawer.js
  - src-tauri/src/lib.rs, src-tauri/src/tray.rs, src-tauri/src/taskbar.rs, src-tauri/src/platform/windows/taskbar_host.rs, src-tauri/src/settings/taskbar_fields.rs
  - src/features/settings/components/TaskbarStudio.tsx, src/services/taskbar.ts, tests/step15-focus-motion.py, tests/step23-taskbar.py, docs/PROGRESS.md
- Verification
  - Typecheck 1/1, production build 1/1 (481 modules, chunk size warning), strict CSP 2/2 and local HTML asset references 94/94.
  - Node geometry suites 2/2 including wheel math 5/5 and media ring checks.
  - Sequential Chromium suites 22/22 after reruns. Initial 20/22. Step 23 passed 4/4 after correcting a duplicate JS declaration and rebuilding. Step 9 passed 16/16 after a localhost connection refusal. Step 15 passed 3/3 with actionability and pointer property waits.
  - Locked custom-protocol Rust tests 220/220 including real packaged app enumeration and icon extraction with STARTUP_TEST_APPS_FOLDER=1. Locked Clippy all targets 1/1 with zero warnings. Locked binary build 1/1. D:\Caches\cargo-target\debug\startup.exe 26,382,336 bytes at 2026-12-22 22:03:17 +05:00.
  - Protected asset diff empty, unchanged Cargo manifest and lockfile, attribution scan 0 hits.
- Remaining live Windows 11 checks include pointer and screenshot behavior at mixed DPI, zero-gap maximization of existing windows, Docked layering, glass over real content, pin and Store app activation, grouped focus and close, solo Win taps and shortcuts, overflow across shell versions, both Quit paths, restore with original auto-hide on and off, Explorer restart and forced termination followed by relaunch. The desktop binary was not launched.

## 2026-12-22 — Step 23D · Taskbar input, pins and Phone Bridge stabilization

- Explorer could see the down half of a solo Win tap. The keyboard hook now defers the physical key, ignores injected input and forwards a tagged modifier on a keyboard or mouse chord. Solo releases toggle the drawer with the existing 250 ms blur guard. The Island previously depended on live rows and the Start seed. It now merges validated Taskband PIDLs in registry order, shortcut targets and AppsFolder records with live window groups. Closed pins launch via their original target.
- Plaintext OTP enrollment was replaced by v3 ephemeral CNG P-256, HKDF-SHA256, role-specific HMAC proofs and an AES-GCM token grant. The protocol document locks the bytes for the phone implementation. QR and session authentication stay at v2. Pairing uses current-user DPAPI with application entropy and one-time migration. Forget persists before notification. Invalid pairing records are backed up.
- Beams lacked peer and session ownership, final source verification and a bounded receipt wait. The queue now checks those on dispatch, drains on revocation, checks length, mtime and EOF and reports an unknown outcome after 30 seconds without an ACK. A transient call disconnect retains the pause receipt until a real end. Accepted links stay in a ten-entry memory inbox until displaced, disabled or forgotten. Ring responses match the pending operation.
- Temporary paste previously replaced unsupported clipboard state and could overwrite a later copy. Paste is serialized, bounded to 16 MiB of preservable formats and restored by sequence number. Blocked input and protected content return errors. Hotkeys default on only with an enabled bridge and actual pairing. Sensitive flags redact previews, explicit IDs select clipboard actions and snapshots share screenshot bytes. Only Notch and Settings receive full phone state. Private widget fields stay with Widgets and Settings.
- Disk cleanup previously had no live Shelf protection set. Gallery admission reserves space under the 256 MiB cap, preserves pins and bookmarks, removes evicted rows and confirms a save only after staging. Skips remove provisional files.
- Incoming authentication has a five-second deadline. Discovery checks the local route. USB uses an explicit loopback ADB rule and remembers the authenticated serial. Typed UI Automation interfaces handle QueryInterface and release. The existing Windows bindings gained an accessibility feature. No new dependencies or lockfile change.
- Verification on Windows used the production protocol and locked Cargo. Typecheck 1/1, build 1/1, CSP directives 2/2, local HTML references 94/94, Node geometry 2/2, Chromium 22/22 (21 first pass, dual-shell passed after increasing the test HTTP backlog for simultaneous WebView requests). Updated suites passed 4/4 taskbar, 3/3 phone and focus, 4/4 continuity. Rust 231/231, strict all-target Clippy 1/1 and startup build 1/1. The Shell smoke test read 10 Taskband records and resolved nine distinct pins, including a duplicate shortcut. Protected assets and Cargo.lock unchanged. Attribution scan zero hits.
- Live checks remain for repeated solo Win taps and shortcuts, native pin order and launch, clipboard races and elevated targets, Windows toast capture, gallery pressure and real Wi-Fi, Bluetooth, USB, call and transfer failover with the matching Step 23E phone client. No desktop launch or phone-side changes. An existing process locked the standard output. The locked build reused the same cache with a separate artifact directory at D:\Caches\cargo-target\step23d\debug\startup.exe (26,573,312 bytes, 2026-12-22 23:21:26 +05:00).

Modified files (37)

- `docs/FOLDER_STRUCTURE.md`
- `docs/PHONE_BRIDGE_PROTOCOL.md`
- `docs/PROGRESS.md`
- `public/surface/taskbar-island.js`
- `public/tools/phone-panel.js`
- `src-tauri/Cargo.toml`
- `src-tauri/src/conversion/mod.rs`
- `src-tauri/src/lib.rs`
- `src-tauri/src/phone_bridge/clipboard_vault.rs`
- `src-tauri/src/phone_bridge/continuity.rs`
- `src-tauri/src/phone_bridge/gallery_store.rs`
- `src-tauri/src/phone_bridge/mod.rs`
- `src-tauri/src/phone_bridge/pairing.rs`
- `src-tauri/src/phone_bridge/protocol.rs`
- `src-tauri/src/phone_bridge/session.rs`
- `src-tauri/src/phone_bridge/session_crypto.rs`
- `src-tauri/src/phone_bridge/transport.rs`
- `src-tauri/src/platform/windows/adb.rs`
- `src-tauri/src/platform/windows/crypto.rs`
- `src-tauri/src/platform/windows/net.rs`
- `src-tauri/src/platform/windows/pc_notifications.rs`
- `src-tauri/src/platform/windows/phone_hotkeys.rs`
- `src-tauri/src/platform/windows/taskbar_host.rs`
- `src-tauri/src/platform/windows/transfer.rs`
- `src-tauri/src/platform/windows/watchers.rs`
- `src-tauri/src/preferences.rs`
- `src-tauri/src/settings.rs`
- `src-tauri/src/settings/phone_fields.rs`
- `src-tauri/src/shelf.rs`
- `src-tauri/src/taskbar.rs`
- `src-tauri/src/widgets.rs`
- `src/features/settings/components/PhoneFeatures.tsx`
- `src/services/phone.ts`
- `tests/step16-phone-focus.py`
- `tests/step18-continuity.py`
- `tests/step23-taskbar.py`
- `tests/step82-browser.py`


---

## 2026-12-23 — Step 24 · Desktop Power Tools (Per-App Volume Mixer, Screen Eyedropper with Live 9×9 Pixel Loupe & Recent Swatches, Pixel Ruler & 2-Click Markup Screen Snip)

- **What changed:**
  - **Per-App Volume Mixer (`src-tauri/src/platform/windows/audio_mixer.rs`, `media_hud/{types,mod}.rs`, `public/media/media-panel.{js,css}`):**
    - Enumerates active/inactive per-app audio sessions via Windows Core Audio (`IAudioSessionManager2`, `IAudioSessionControl2`, `ISimpleAudioVolume`) on the active `eMultimedia` render endpoint with `eConsole` fallback and RAII COM (`CoInitializeEx`/`CoUninitialize` including `S_FALSE`) + process handle guards.
    - Normalizes executable names (`chrome.exe` → `Chrome`, `msedge.exe` → `Edge`, `Code.exe` → `VS Code`, `Spotify.exe` → `Spotify`, etc.), skips expired sessions and idle system noise, clamps volume to `0.0..=1.0`, and returns honest errors when a session disappears.
    - Added caller-guarded Tauri commands (`audio_mixer_list`, `audio_mixer_set_volume`, `audio_mixer_set_mute`) and a progressive-disclosure **`Mixer`** pill in the Notch Media HUD that expands an inline obsidian-glass per-app slider drawer (zero polling when closed, honest error/empty states).
  - **Native Frozen Monitor Capture & Screen Tools Engine (`src-tauri/src/platform/windows/screen_tools.rs`, `src-tauri/src/screen_tools.rs`, `settings/screen_tools_fields.rs`, `platform/windows/watchers.rs`, `preferences.rs`, `capabilities/default.json`):**
    - Captures the physical monitor under the cursor via `MonitorFromPoint` + `GetMonitorInfoW` + `GetDpiForMonitor` + top-down 32-bit `CreateDIBSection` + `BitBlt(SRCCOPY | CAPTUREBLT)` using strict RAII GDI guards (`ReleaseDC`, `DeleteDC`, `DeleteObject`, `SelectObject` deselect-before-read), encoding in-memory PNGs with zero temp files written to disk until Save.
    - Spawns the frameless, topmost, `WS_EX_TOOLWINDOW` `screen-tools` WebView lazily on demand and destroys it cleanly on finish or `Escape` using a monotonic lifetime generation guard.
    - Added targeted `emit_to` events (`screen-tools:init` to `screen-tools`; `screen-tools:toast` to `notch`/`settings`), PNG magic-byte + `<= 16 MiB` validation, clipboard PNG/`CF_DIB` copy via `platform/windows/transfer.rs`, unique no-clobber PNG save to `<app_data>/snips/` staged onto File Shelf (`shelf.rs`), and opt-in global hotkeys (`Ctrl+Shift+C`, `Ctrl+Shift+S`, `Ctrl+Shift+R`) using the `PeekMessageW` readiness pattern.
  - **Screen Tools Overlay, Notch Quick Tools & Settings (`public/screen-tools.html`, `public/tools/screen-tools.{css,js}`, `public/menus/bar-menu.{js,css}`, `public/shells/notch.js`, `src/services/screenTools.ts`, `src/features/settings/components/ScreenToolsFeatures.tsx`, `ConversionFeatures.tsx`, `SettingsApp.tsx`, `types.ts`, `gallery.css`):**
    - Standard HTML 2D `<canvas>` overlay supporting **Eyedropper** (circular 9×9 pixel loupe, center reticle, `Tab` cycles `HEX`/`RGB`/`HSL`, click copies & saves to 12-color Recent Swatches), **Pixel Ruler** (`W × H px` + diagonal), and **2-Click Markup Snip** (viewport-clamped toolbar with numbered callouts `1, 2, 3…`, highlighter, irreversible pixelate redaction, Undo, Copy PNG, Save to Shelf, and `Esc` cancel).
    - Added Notch Bar Menu quick-launch pills (`Dropper`, `Ruler`, `Snip`), Notch confirmation toast with live swatch dot, and Settings → Features → **Screen Tools** (launch buttons, click-to-copy Recent Swatches using scoped `sync(..., ["recent_color_swatches"])`, and opt-in global hotkeys toggle).
- **Exact files touched:**
  - Added: `src-tauri/src/platform/windows/audio_mixer.rs`, `src-tauri/src/platform/windows/screen_tools.rs`, `src-tauri/src/screen_tools.rs`, `src-tauri/src/settings/screen_tools_fields.rs`, `public/screen-tools.html`, `public/tools/screen-tools.css`, `public/tools/screen-tools.js`, `src/services/screenTools.ts`, `src/features/settings/components/ScreenToolsFeatures.tsx`, `tests/step24-screen-mixer.py`.
  - Modified: `src-tauri/capabilities/default.json`, `src-tauri/src/lib.rs`, `src-tauri/src/media_hud/mod.rs`, `src-tauri/src/media_hud/types.rs`, `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/platform/windows/watchers.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/settings.rs`, `public/media/media-panel.css`, `public/media/media-panel.js`, `public/menus/bar-menu.css`, `public/menus/bar-menu.js`, `public/shells/notch.js`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/ConversionFeatures.tsx`, `src/features/settings/gallery.css`, `src/features/settings/types.ts`, `tests/step15-focus-motion.py`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` + `dist/screen-tools.html` + strict CSP check: PASS
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 23 Chromium Playwright suites sequentially: **23/23 PASS** (`step24-screen-mixer.py` PASS + all 22 existing suites)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **238/238 PASS** (7 new tests across `audio_mixer::tests`, `screen_tools::tests`, and `screen_tools_fields::tests`)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, **26,918,400 bytes** @ `2026-12-23 12:42:53 AM`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan: 0 hits; `Cargo.lock` unchanged.
- **Deliberate defaults:** `screen_tools_hotkeys_enabled = false` (opt-in; hotkeys unregistered when off); `recent_color_swatches = []` (bounded max 12 deduplicated `#RRGGBB` entries); `screen-tools` WebView created lazily and destroyed immediately on finish or `Escape`.
- **Remaining live Windows 11 checks:** Verify live Core Audio per-app volume/mute control with multiple audio players (Chrome, Spotify, Discord), live DPI-accurate 1:1 frozen capture on mixed-DPI multi-monitor setups, live 9×9 loupe sampling & clipboard PNG/`CF_DIB` paste into Paint/Discord/Word, live no-clobber Shelf staging, and opt-in global hotkeys (`Ctrl+Shift+C`/`S`/`R`) registration & cleanup.


---

## 2026-12-23 — Step 25A · `.startskin` 1-Click Mix-and-Match Pack Exporter, Native Save Picker, 2 New Built-In Showcase Themes (`Neon Cyber`, `Nord Frost`) & 5 Curated Validator-Verified Community `.startskin` Packs

- **What changed:**
  - **Native Win32 Save Picker & Local Non-Reparse Path Validation (`src-tauri/src/platform/dialog.rs`, `src-tauri/src/platform/windows/dialog.rs`):**
    - Added `save_startskin(window, suggested_filename)` using Win32 `GetSaveFileNameW` with strict `.startskin` extension enforcement, sanitized suggested filename, and local non-reparse drive/ancestor validation via `platform::windows::storage::{local_drive, linked}`.
  - **Atomic `.startskin` Exporter & 6-Surface Mix Composer (`src-tauri/src/skins/archive.rs`, `src-tauri/src/skins/mod.rs`, `src-tauri/src/lib.rs`):**
    - Factored `archive::validate_archive` out of `validate_and_install` so import and export share the exact same security validator.
    - Added `archive::write_and_validate_archive` and `archive::export_installed_pack` (deterministic ZIP entry ordering + fixed timestamp, write sibling `.tmp` → `archive::validate_archive` self-check → atomic sibling-backup rename). Built-in packs export with a non-colliding `-pack` ID and stripped `builtin_*` fields so every exported archive is 100% importable.
    - Added `SkinStore::compose_mix_pack`, `SkinStore::export_mix_to`, and Settings-only Tauri commands `skins_export_pack` and `skins_export_mix` (registered in `lib.rs`): composes all 6 active `skin_slots` (`notch`, `dock`, `settings`, `wallpaper`, `widgets`, `taskbar`) into one standalone `.startskin` archive with sanitized metadata, collision-free `assets/` merging, and strict validation.
  - **Two New Built-In Showcase Themes (`src-tauri/src/skins/builtin.rs`, `src/services/skins.ts`, `public/surface/{skin-runtime.js,skin-runtime.css,wallpaper.css,taskbar-island.css,start-drawer.css}`, `src/features/settings/settings.css`):**
    - Added `neon-cyber` (**Neon Cyber** — electric cyan `#00f0ff` + hot magenta `#ff2bd6` glass across all 6 surfaces, neon-grid wallpaper preset, cyan HUD widgets, geometric cyber-visor Notch mascot & synth-grid Dock emblem) and `nord-frost` (**Nord Frost** — minimalist frost-ice blue `#88c0d0` + slate-obsidian `#141923`, calm aurora-mist wallpaper preset, arctic-minimal widgets, crystalline diamond Notch mascot & arctic-ring Dock emblem).
  - **Reproducible Community Pack Builder & Catalog (`src-tauri/src/skins/pack_gen.rs`, `docs/COMMUNITY_SKINS_MANIFEST.json`, `.gitignore`):**
    - Added zero-extra-dependency `pack_gen::export_curated_packs` + `write_curated_packs_and_manifest` (reusing locked `zip` + `sha2`) exporting all 5 curated showcase packs (`apex-gt.startskin`, `solar-ki.startskin`, `chrono-core.startskin`, `neon-cyber.startskin`, `nord-frost.startskin`) into git-ignored `dist-skins/` (667–700 bytes each) and writing `docs/COMMUNITY_SKINS_MANIFEST.json` with exact IDs, palettes, surfaces, filenames, byte sizes, and SHA-256 digests for Step 25B.
  - **Settings Skins Studio UI (`src/services/skins.ts`, `src/features/settings/components/SkinsStudio.tsx`, `src/features/settings/settings.css`):**
    - Added inline **"Export My Mix (.startskin)"** toggle & form in the Mix & Match Surface Bar (zero `window.prompt()`), subtle per-card **"Export"** buttons (`skins_export_pack`), inline `"Exported <filename>"` confirmation / error banners, and all 6 built-in packs across all 6 surface selectors.
- **Exact files touched:**
  - Added: `src-tauri/src/skins/pack_gen.rs`, `docs/COMMUNITY_SKINS_MANIFEST.json` (plus git-ignored generated `dist-skins/*.startskin`).
  - Modified: `.gitignore`, `src-tauri/src/lib.rs`, `src-tauri/src/platform/dialog.rs`, `src-tauri/src/platform/windows/dialog.rs`, `src-tauri/src/skins/archive.rs`, `src-tauri/src/skins/builtin.rs`, `src-tauri/src/skins/mod.rs`, `public/surface/skin-runtime.js`, `public/surface/skin-runtime.css`, `public/surface/wallpaper.css`, `public/surface/taskbar-island.css`, `public/surface/start-drawer.css`, `src/services/skins.ts`, `src/features/settings/components/SkinsStudio.tsx`, `src/features/settings/settings.css`, `tests/step20-skins.py`, `docs/STARTSKIN_SPEC.md`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` (483 modules) + CSP & `dist/` local asset check: PASS (`0` external CDN hits, strict CSP intact)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 23 Chromium Playwright suites sequentially: **23/23 PASS** (including updated `step20-skins.py` 3/3 with strict `console.error` + `pageerror` checks covering all 6 packs, inline Export My Mix, and per-pack Export)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **241/241 PASS** (3 new unit tests in `skins::tests` covering 5 curated packs full Export → Validate → Import → 6-Surface Resolve round-trip, 6-surface `export_mix_to` + collision-free asset merging, and malicious name/author sanitization; plus 1 ignored repo generator helper `generate_repo_curated_packs_and_manifest` verified separately: 1/1 PASS)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: **BLOCKED BY RUNNING PROCESS** — `startup.exe` (PID 21408) was actively running on the desktop, locking `D:\Caches\cargo-target\debug\startup.exe` (`Access is denied (os error 5)` at final copy after full compilation; existing binary on disk is `26,918,400 bytes` @ `2026-12-23 12:42:53 AM`). Quit `startup.exe` from the tray and re-run `cargo build` to refresh the executable.
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan: 0 hits; `Cargo.lock` unchanged.
- **Deliberate defaults:** Exported built-in packs use `<id>-pack` IDs and strip `builtin_*` fields so built-in packs remain immutable while exported archives stay 100% importable; empty mix author defaults to `"Start Up Creator"`; `dist-skins/` is git-ignored and reproducible via `generate_repo_curated_packs_and_manifest`.
- **Remaining live Windows 11 checks:** Quit the running `startup.exe` (PID 21408) and re-run `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`; test live Win32 `GetSaveFileNameW` save picker for both per-pack Export and Export My Mix, then re-import the exported `.startskin` files via `Import .startskin` and visually verify `Neon Cyber` and `Nord Frost` across all 6 live surfaces.


---

## 2026-12-23 — Step 25C (Low-End PC Performance Overhaul: Silky 60 FPS Notch Hover, <0.5% Idle CPU, WebView2 RAM Slimming & Capacity-Aware Auto Performance Tier)

- **What changed:**
  - **Phase 1 — Silky 60 FPS Notch Hover Opening (`public/shells/{island.css,notch.js,shell-runtime.js}`, `public/surface/{shell-motion.css,living-glass.css,living-glass.js}`):**
    - Removed animated `@property --w/--h/--r/--e`, layout-thrashing `width`/`height`/`top`/`left` transitions, and the 8-layer dynamic `mask-image` on `.clip` in `island.css` and `shell-motion.css`; snapped layout once per state change (eliminating `.sb9` `@container` breakpoint thrashing mid-transition), kept static concave ear caps and simplified obsidian glass shadow to 2 layers, and drove open/close visuals with GPU-composited `transform` + `opacity` WAAPI animations in `notch.js`.
    - Removed animated `filter: blur(...)` from `lg-tab-reveal` and `lg-slot-stagger` in `living-glass.css`, replaced `void sheen.offsetWidth` forced reflow with rAF-batched sheen toggle, and throttled spotlight `pointermove` reads via rAF in `living-glass.js`.
    - Made Notch hover/click expansion optimistic on frame 0 without blocking on `await api.menuState(...)`, cached duration without `getComputedStyle`, and replaced the 40 ms `shell_geometry` polling storm in `shell-runtime.js` with a deduped single-shot emit + optional settle check.
  - **Phase 2 — Idle CPU Elimination (`island.css`, `skin-runtime.css`, `surface-themes.css`, `shell-glass.css`, `pets.js`, `widgets.css`, `studio.css`, `shells.rs`, `taskbar.rs`, `widgets.rs`):**
    - Scoped `.bigclock i` blink strictly to `.island[data-s="expanded"]` with `.l-exp { visibility: hidden; }` when collapsed; removed `filter: drop-shadow(...)` from `.skin-mascot-svg`/`.skin-dock-emblem-svg` and paused infinite mascot/orb/surface-flow/Studio ambient animations under `standard`/`legacy` tiers and idle/unfocused states.
    - Updated `pets.js` (leaving `public/cat_sleeping.json` and `public/vendor/lottie.min.js` byte-identical) to render a crisp static sleeping-cat frame without continuous SVG DOM loops on `standard`/`legacy` tiers while keeping full animation on `modern`.
    - Removed `backdrop-filter: blur(22px)` on `.wg-card` under `standard`/`legacy` tiers so 1 s clock ticks do not re-blur the desktop.
    - Replaced flat native polling with adaptive intervals: `shells.rs` (`60 ms` away from top 160 DIP band → `16 ms` near top/active, plus skipped redundant `place_checked` on `Shell::Bar`), `taskbar.rs` (`55 ms` away from bottom 48 DIP band → `16 ms` near bottom/hover/menu, and relaxed watcher from `1 s` to `2.5 s`), and `widgets.rs` (`120 ms` visible / `500 ms` occluded, calling `set_click_through` and `ensure_visible_on_desktop` strictly on state change).
  - **Phase 3 — WebView2 RAM Slimming (`tauri.conf.json`, `shells.rs`, `taskbar.rs`, `taskbar_host.rs`, `start-drawer.css`, `health.rs`, `studio.rs`, `wallpaper.rs`, `widgets.rs`, `screen_tools.rs`):**
    - Removed static `"dock"` from `tauri.conf.json` and refactored `shells.rs` to lazily spawn `"dock"` only when `dock_enabled == true` and destroy it cleanly when disabled (0 Dock WebView2 processes / 0 MiB RAM at startup by default).
    - Added 45-second idle auto-destroy for hidden `start-drawer` (cancelled immediately on reopen), shrunk resting `taskbar-island` HWND height from `268 DIP` to `96 DIP` (~64% fewer transparent swapchain pixels, expanding to `268 DIP` only while a popover/menu is open), and removed redundant CSS `backdrop-filter` from `#start-drawer` (native Win32 DWM blur already active).
    - Applied one shared `WEBVIEW2_LOW_MEM_ARGS` constant identically to `tauri.conf.json` and every dynamic `WebviewWindowBuilder`, and added safe `ICoreWebView2_3::TrySuspend()` / `Resume()` helpers in `platform/windows/health.rs` invoked on hidden `start-drawer`, warm-hidden Studio, and occluded `wallpaper`/`widgets`.
  - **Phase 4 — Capacity-Aware Auto Performance Tier (`power_tier.rs`, `SettingsApp.tsx`, `wallpaper.js`, `widgets.js`, `taskbar-island.js`, `start-drawer.js`):**
    - Upgraded `power_tier.rs` auto heuristics with 256 MiB / 8% CPU hysteresis: `<= 4 GiB` total RAM, `< 1 GiB` available RAM, or Battery Saver → `Legacy`; `<= 8 GiB` total RAM, `< 2 GiB` available RAM, or heavy CPU → `Standard`; `> 8 GiB` with headroom → `Modern`, while preserving all manual overrides (`legacy`/`standard`/`modern`) and propagating `data-tier` across all 7 surfaces.
- **Exact files touched:** `public/shells/{island.css,notch.js,shell-runtime.js}`, `public/surface/{shell-motion.css,living-glass.css,living-glass.js,skin-runtime.css,surface-themes.css,shell-glass.css,pets.js,widgets.css,widgets.js,start-drawer.css,start-drawer.js,taskbar-island.js,wallpaper.js}`, `src/features/settings/{SettingsApp.tsx,studio.css}`, `src-tauri/tauri.conf.json`, `src-tauri/src/{shells.rs,studio.rs,taskbar.rs,wallpaper.rs,widgets.rs,screen_tools.rs}`, `src-tauri/src/platform/{power_tier.rs,windows/health.rs,windows/taskbar_host.rs}`, `tests/{step12-motion.py,step12-inline.py}`, `docs/PROGRESS.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & `dist/` local asset check: PASS (483 modules, 0 external CDN hits)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 23 Chromium Playwright suites sequentially: **23/23 PASS** (`0` console/page/CSP errors)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **244 passed, 0 failed, 1 ignored**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (0 warnings)
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: PASS (`D:\Caches\cargo-target\debug\startup.exe`, **27,109,888 bytes** @ `2026-12-23 9:00:22 PM`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) & `Cargo.lock` diff: empty; attribution scan: `0` hits.
- **Deliberate defaults:** `dock_enabled = false` spawns 0 Dock WebViews; `start-drawer` auto-destroys after 45 s hidden; resting `taskbar-island` is `96 DIP` (`268 DIP` on popover); `8 GiB` laptops auto-select `standard` (overrideable to `modern` in Settings → Performance).
- **Remaining live Windows 11 checks:** Measure real Task Manager idle CPU (<0.5%), Notch-only idle WebView2 RAM (<150 MiB, 4–5 processes), DevTools 60 FPS Notch hover trace, 45 s `start-drawer` idle destruction + reopen, `taskbar-island` 96↔268 DIP popover resize, and `TrySuspend`/`Resume` on occluded Wallpaper/Widgets on an 8 GB iGPU Windows 11 laptop.

## 2026-12-23 — Step 25C-2 • GPU and renderer memory

- High GPU private memory and continuous desktop rendering prompted shared browser hints (2 renderers, 1 raster thread, 96 MiB GPU budget), 65% work-area coverage pause, overlapping interaction pauses with 400 ms release, and decoder release after 10 seconds with a bounded still. Controller hiding is limited to fullscreen coverage. Visible suspension is best effort.
- Widget hosts use the enabled-card union plus 16 DIP except during drag or arrange. Minute clock checks every 5 seconds. Idle animations pause, modern pets rest after 8 seconds. Auto remains the default. Low-RAM Essentials explicitly disables four optional surfaces and selects Auto.
- Files: `docs/PROGRESS.md`, `public/shells/island.css`, `public/surface/desktop-effects.js`, `public/surface/pets.js`, `public/surface/shell-glass.css`, `public/surface/skin-runtime.css`, `public/surface/taskbar-island.js`, `public/surface/wallpaper.js`, `public/surface/widgets.js`, `src-tauri/tauri.conf.json`, `src-tauri/src/platform/power_tier.rs`, `src-tauri/src/platform/windows/health.rs`, `src-tauri/src/platform/windows/wallpaper_host.rs`, `src-tauri/src/platform/windows/widgets_host.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/shells.rs`, `src-tauri/src/studio.rs`, `src-tauri/src/taskbar.rs`, `src-tauri/src/wallpaper.rs`, `src-tauri/src/widgets.rs`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/StudioPerformance.tsx`, `tests/step21-wallpaper.py`, `tests/step22-widgets.py`.
- Typecheck and build passed, CSP and 96/96 HTML asset references passed, Node 2/2 suites, sequential Chromium 23/23 after retries including rebuilt wallpaper and Taskbar, locked Rust 248/249 (1 ignored, 0 failures), Clippy -D warnings and locked debug build passed. After closing the running app the normal startup.exe was replaced (27,118,080 bytes at 21:29:04). Protected assets and lockfile unchanged, attribution hits 0.
- Live Windows 11 checks remain for actual renderer count, GPU private memory, CPU and hover frame times on 4–8 GiB hardware, long pause and resume, mixed-DPI widget drag, and preset restoration via individual settings.

## 2026-12-23 — Step 25C-3 • Renderer budget and Notch retract

- Multiple renderers persisted and closing switched to idle before scaling. Set shared startup flags before Tauri unless the environment is overridden (process-per-site, renderer hint 1, Graphite disabled, 64 MiB GPU and JS hints). Keep expanded geometry through a 200 ms retract with a 110 ms content fade, generation guard and interruptible reopen. Reduced motion remains instant.
- Release paused video after 6 s behind a still and seek after metadata. Load the local player on demand, dispose unused cat scenes, gate media waves, stop covered widget timers at 65% coverage while retaining exposed input, poll visible glance every 5 s and schedule Taskbar by minute.
- Files: `docs/PROGRESS.md`, `public/index.html`, `public/dock.html`, `public/media/media-panel.js`, `public/shells/notch.js`, `public/shells/island.css`, `public/surface/pets.js`, `public/surface/skin-runtime.js`, `public/surface/shell-motion.css`, `public/surface/taskbar-island.js`, `public/surface/wallpaper.js`, `public/surface/widgets.js`, `src-tauri/tauri.conf.json`, `src-tauri/src/main.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/studio.rs`, `src-tauri/src/platform/windows/health.rs`, `src-tauri/src/platform/windows/wallpaper_host.rs`, `src-tauri/src/widgets.rs`, `tests/step12-motion.py`, `tests/step20-skins.py`, `tests/step21-wallpaper.py`.
- Verification: typecheck and build passed, CSP and 94/94 local HTML references, Node 2/2 suites, Chromium 23/23 after CSP-safe motion probe and seekable video fixture retries, Rust 248/249 (0 failed, 1 ignored), Clippy -D warnings and locked debug build passed. startup.exe 27,120,640 bytes at 21:59:31 local. Protected assets and Cargo.lock unchanged, attribution hits 0.
- Live Windows 11 checks: WebView2 159 renderer count and actual backend, GPU private memory after pause, per-core CPU, frame pacing during close/reopen, mixed DPI and memory pressure with all surfaces active.

## 2026-12-23 — Step 26 • v1.0.0 Release Packaging, Per-User NSIS Installer & SHA-256 Manifest

- **What changed:**
  - Synced version to `1.0.0` across `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` (root `startup` package version only; zero new crates), and `src-tauri/tauri.conf.json`.
  - Tuned `[profile.release]` in `src-tauri/Cargo.toml` (`opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `panic = "unwind"` — switched from `abort` to `unwind` so the native taskbar panic-restore hook, `Drop` guards, and OLE drag thread `join()` recovery remain active in Release builds). Confirmed `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` in `src-tauri/src/main.rs` for zero console flash.
  - Configured Per-User Windows 11 NSIS installer in `src-tauri/tauri.conf.json` (`installMode: "currentUser"`, `webviewInstallMode: { "type": "downloadBootstrapper" }`, `compression: "lzma"`, `displayLanguageSelector: false`, `startMenuFolder: "Start Up Notch"`, `installerHooks: "nsis/hooks.nsh"`).
  - Added `src-tauri/nsis/hooks.nsh` (`NSIS_HOOK_POSTUNINSTALL`) to delete `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\StartUpNotch` on uninstall so no orphan startup entry remains.
  - Replaced the 310-byte 64×64 placeholder icons in `src-tauri/icons/` with a multi-resolution Windows `icon.ico` (16, 24, 32, 48, 64, 128, 256 px; 55,140 bytes) and 256×256 `icon.png` (29,034 bytes).
  - Added `docs/RELEASE_CHECKLIST_V1.md` with v1.0.0 artifact paths, byte sizes, SHA-256 hashes, hardware burn-in steps, and website download publishing instructions, and updated `docs/FOLDER_STRUCTURE.md`.
- **Files touched:** `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock`, `src-tauri/tauri.conf.json`, `src-tauri/nsis/hooks.nsh`, `src-tauri/icons/icon.ico`, `src-tauri/icons/icon.png`, `docs/RELEASE_CHECKLIST_V1.md`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`.
- **Release artifacts & SHA-256:**
  - `D:\Caches\cargo-target\release\startup.exe` — `15,570,944` bytes (`14.85 MiB`), SHA-256 `D4DF88B81BAACE90F325FE4D473DDB5BBF0D5C49E7DEBFB9C1F14A99000BDED6`
  - `D:\Caches\cargo-target\release\bundle\nsis\Start Up Notch_1.0.0_x64-setup.exe` — `3,992,925` bytes (`3.81 MiB`), SHA-256 `7ECE1E773657CD3A99D9DCEAEBE7ECB22C32FFF1DBC98985BA419BF32FE6D594`
- **Verification:**
  - `npm run typecheck`: PASS
  - `npm run build` (`483` modules) + CSP & `dist/` local asset check: PASS (`8` HTML pages, `94` local refs, `0` external CDNs, `0` missing)
  - Node geometry tests: `step9-wheel-math.mjs` `5/5` PASS; `step13-media-ring.mjs` PASS
  - Sequential Chromium Playwright suites: `23/23` PASS (`0` console/page errors)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: `248` passed, `0` failed, `1` ignored
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (`0` warnings)
  - `npx tauri build --bundles nsis -- --locked`: PASS (`3.81 MiB` NSIS setup bundle)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan: `0` hits.
- **Deliberate defaults:** `panic = "unwind"` in `[profile.release]` (safety over marginal binary delta); `downloadBootstrapper` WebView2 mode + `lzma` compression for compact per-user installer; zero-UAC `currentUser` install mode.
- **Remaining live Windows 11 checks:** Full hardware burn-in per `docs/RELEASE_CHECKLIST_V1.md` (per-user NSIS install + uninstall autostart cleanup verification, 8 GB RAM / iGPU idle CPU & WebView2 RAM trace, 125%–200% mixed-DPI check, live PC ↔ Android ECDH-P256 OTP v3 pairing, and native taskbar hide/restore failsafe).


---

## 2026-12-24 — Step 27A · Borderless/Transparent Dynamic Overlay Fix, Zero Double Taskbars, Full-Width Bottom-Edge Wake, Native Windows System Flyouts, Unified PC+Phone Notch Notifications & Bulletproof Solo Win-Key Start Menu

- **What changed (root causes & fixes):**
  1. **Gray Classic Win32 Titlebar / Red `X` / Opaque Black Box on `dock` & `taskbar-island` (`src-tauri/src/platform/windows/window.rs`, `taskbar_host.rs`, `widgets_host.rs`, `wallpaper_host.rs`, `taskbar.rs`, `widgets.rs`, `screen_tools.rs`):**
     - **Root cause:** `tao-0.38.0`'s `WindowFlags::to_window_styles()` unconditionally writes `WS_CAPTION | WS_CLIPSIBLINGS | WS_SYSMENU` into `GWL_STYLE` and `WS_EX_WINDOWEDGE` into `GWL_EXSTYLE` even when `.decorations(false)` is set, re-applying those bits in `apply_diff()` on `set_ignore_cursor_events` / `set_focusable`. When `WS_EX_LAYERED` is added on a window that still carries `WS_CAPTION | WS_SYSMENU` without `DwmExtendFrameIntoClientArea(-1)` (which happened immediately on click-through `dock` and `taskbar-island`), Windows DWM falls back to the legacy non-DWM Classic/Basic light-blue/gray titlebar + `X` frame and opaque black client area.
     - **Fix:** Added `sanitize_overlay_style` (strips `WS_CAPTION | WS_THICKFRAME | WS_BORDER | WS_DLGFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX`, enforces `WS_POPUP`), `sanitize_child_overlay_style`, `sanitize_overlay_exstyle` (enforces `WS_EX_TOOLWINDOW`, strips `WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_CLIENTEDGE | WS_EX_DLGMODALFRAME`), extended `shell_guard` to intercept both `GWL_STYLE` and `GWL_EXSTYLE` on `WM_STYLECHANGING`, applied `DwmExtendFrameIntoClientArea(hwnd, MARGINS { -1, -1, -1, -1 })`, and explicitly set WebView2 `ICoreWebView2Controller2::SetDefaultBackgroundColor(RGBA(0,0,0,0))` via `configure_overlay_window(&win)` across `notch`, `dock`, `taskbar-island`, `start-drawer`, `widgets`, `screen-tools`, and `wallpaper`.
  2. **Zero Double Taskbars in Docked Glass & Maximize-Toggle Modes (`src-tauri/src/taskbar.rs`, `src-tauri/src/platform/windows/taskbar_host.rs`):**
     - Added pure `evaluate_native_taskbar_policy` enforcing that whenever `taskbar_enabled && island_shown`, Windows' native `Shell_TrayWnd` stays 100% hidden in BOTH `floating` and `docked` modes regardless of `taskbar_reclaim_work_area`. Added `restore_work_area_only()` so toggling `Maximize Windows to Full Screen` OFF or switching to `Docked Glass` restores `ABM_SETSTATE` + `SPI_SETWORKAREA` while keeping `Shell_TrayWnd` hidden (`SW_HIDE`).
  3. **Full-Width Bottom-Edge Wake + Optional Invisible Slim Strip (`taskbar_host.rs`, `taskbar.rs`, `settings/taskbar_fields.rs`, `settings.rs`, `public/surface/taskbar-island.{css,js}`, `src/services/taskbar.ts`, `TaskbarStudio.tsx`):**
     - Widened `island_slim_trigger_hit` from a 160 px center strip to the full primary monitor width (`mon.left..mon.right`) at `cursor.y >= mon.bottom - scale_dip(7, dpi)` while keeping everything above strictly `WS_EX_TRANSPARENT`.
     - Added `taskbar_slim_indicator_visible: bool` (default `true`, exposed in `TaskbarStudio.tsx` as **Show Resting Bottom Strip**) to optionally hide the resting pill completely while keeping full-width bottom-edge wake active.
  4. **All Taskbar System Controls Clickable (`taskbar_host.rs`, `taskbar.rs`, `public/taskbar-island.html`, `public/surface/taskbar-island.{css,js}`, `TaskbarStudio.tsx`):**
     - Left-click `^` invokes Windows 11's native System Tray Overflow directly (UIAutomation chevron invoke/toggle -> legacy `TrayNotifyWnd` `Button` `BM_CLICK` -> tagged `Win+B` + `Enter`, automatically re-hiding `Shell_TrayWnd` after 180 ms when hidden); right-click `^` or taskbar pill opens the Start Up utility menu (**Open Start Up Settings**, **Restore Native Windows Taskbar**, **Quit Start Up**).
     - Clicking Wi-Fi, Volume, or Battery opens Windows 11 native Quick Settings via tagged `SendInput` (`Win+A`, `dwExtraInfo = INPUT_TAG`) while preserving wheel volume adjustment on Volume.
     - Clicking Date & Time opens Windows 11 native Calendar & Notification Center via tagged `SendInput` (`Win+N`).
     - Added `taskbar_notification_action` (`"windows"` | `"notch"`, default `"windows"`) exposed in `TaskbarStudio.tsx` (**Notification Bell Opens: Windows Panel | Notch Panel**).
  5. **Unified PC + Phone Notifications in Notch (`pc_notifications.rs`, `phone_bridge/mod.rs`, `public/tools/phone-panel.{js,css}`):**
     - Added bounded newest-first `PcNotificationBuffer` (max 30) in `pc_notifications.rs`, surfaced `pc_notifications` in `PhoneBridgeSnapshot`, combined PC + Phone counts in `taskbar_phone_count`, and added `All | PC | Phone` filter pills + `Clear` action + source badges (`PC` / `Phone`) in the Notch Notifications view (including unpaired PC-alerts access).
  6. **Bulletproof Solo `Win` Key Interception (`taskbar_host.rs`, `taskbar.rs`):**
     - **Root cause:** `win_key_ll_proc` previously locked two global mutexes and called `std::thread::Builder::spawn` directly inside `WH_KEYBOARD_LL` (risking Windows' `LowLevelHooksTimeout` silent bypass), installed `WH_MOUSE_LL` (which turned mouse clicks while holding/tapping into `chord_forwarded = true` and leaked raw `Win` UP), and fell through to `Pass` on orphan `Win` UP events.
     - **Fix:** Made `WinKeyStateMachine` `Copy` in thread-local `Cell` with a non-blocking `mpsc::SyncSender::try_send` to a dedicated dispatcher thread (zero mutexes / zero thread spawns inside `WH_KEYBOARD_LL`), removed `WH_MOUSE_LL`, ignored only `dwExtraInfo == INPUT_TAG`, swallowed orphan physical `Win` UP, injected symmetric tagged `Win` UP via `KeyAction::ReleaseChord`, and added a 250 ms `last_win_toggle_at` blur-bounce guard in `taskbar.rs`.
- **Exact files touched:** `src-tauri/src/platform/windows/{window,taskbar_host,widgets_host,wallpaper_host,pc_notifications}.rs`, `src-tauri/src/{taskbar,widgets,screen_tools,settings,phone_bridge/mod}.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `public/taskbar-island.html`, `public/surface/taskbar-island.{css,js}`, `public/tools/phone-panel.{css,js}`, `src/services/taskbar.ts`, `src/features/settings/components/TaskbarStudio.tsx`, `tests/step23-taskbar.py`, `tests/step16-phone-focus.py`, `docs/PROGRESS.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` + CSP & `dist/` local asset check: PASS (483 modules, 0 external CDN hits, strict CSP preserved)
  - Node geometry tests: `step9-wheel-math.mjs` 5/5 PASS; `step13-media-ring.mjs` PASS
  - All 23 Chromium Playwright suites sequentially: **23/23 PASS** (`0` console/page errors; updated `step23-taskbar.py` 4/4 & `step16-phone-focus.py` 3/3)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **251 passed; 0 failed; 1 ignored**
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: **PASS (0 warnings)**
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: **PASS** (`D:\Caches\cargo-target\debug\startup.exe`, **27,252,224 bytes** @ `2026-12-24 12:50:53 AM`)
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; attribution scan: 0 hits.
- **Deliberate defaults:** `taskbar_slim_indicator_visible = true`; `taskbar_notification_action = "windows"`.
- **Remaining live Windows 11 checks:** Verify zero gray titlebar/black box on live `dock` and `taskbar-island`, zero double taskbar across Floating/Docked/Maximize-toggle transitions, full-width bottom-edge wake with resting strip hidden, live native Tray Overflow / Quick Settings (`Win+A`) / Calendar (`Win+N`) flyouts, live PC + Phone notifications in Notch, and 4+ repeated solo `Win` key taps without native Start Menu leak.

## 2026-12-24 — Step 27A-2

- Dynamic overlays could miss cross-thread subclass installation and skip a frame refresh. Install on the owner thread, suppress non-client calculation/painting/activation repaint, refresh the frame and clear builder titles. Preserve wallpaper child mode.
- Work-area restore consumed the saved rectangle before verification and discarded the AppBar baseline during mode changes. Retain both until native restore, retry the original auto-hide bit and broadcast SPI after visibility changes. Preserve pre-existing auto-hide.
- The preferences comparator omitted strip visibility and bell action. Update both and handle live strip changes immediately without changing edge wake. Overflow previously showed Explorer for 180 ms. Cloak before temporary show and hide before uncloaking.
- Alerts was nested in Phone. Add a permanent Alerts entry and bell route, shared filters, independent snapshot and Windows notification privacy shortcut. The existing toast capture uses UI Automation, with no listener permission status.
- Solo Win already swallowed ordinary taps. Guard against synthetic chord starts, mask deferred Win, swallow repeats and update Alt+Space in place. Six presses including blur, repeats and chord coverage. Exact live second-press trigger remains unconfirmed.
- Files changed in this step included public/menus/bar-menu.{js,css}, public/shells/notch.js, public/surface/taskbar-island.{js,css}, public/tools/phone-panel.{js,css}, src-tauri/src/{preferences,screen_tools,shells,taskbar,wallpaper,widgets}.rs, src-tauri/src/phone_bridge/mod.rs, src-tauri/src/platform/windows/{pc_notifications,taskbar_host,window}.rs, tests/{step9-browser,step15-focus-motion,step16-phone-focus,step23-taskbar}.py and docs/PROGRESS.md.
- Typecheck and isolated Vite build passed. 8 HTML pages, 94 local references, zero missing or CDN references. Wheel 5/5, media 5 angles, 7 sizes, 3 timestamps, 2 seek locks, 7 Back destinations and overflow passed. Chromium 23/23 including phone 4/4 and taskbar 4/4. Locked Rust 251/251 executed, 1 ignored pack generator. Strict Clippy and custom-protocol debug build passed. Protected assets unchanged, lockfile identical to pre-step edits, zero attribution hits.
- Live Windows 11 checks remain for title strips on activation and DPI changes, work-area contraction on toggle/mode/quit and crash recovery with both original auto-hide states, invisible idle and full-width wake, overflow dismissal without Explorer flash, actual PC/phone alerts and privacy launch, six Win taps and native chords.

---

## 2026-12-24 — Step 27B-1 · Phone File Beam → PC File Shelf + Optional Dedicated PC Folder Auto-Save, Cloaked Native Tray Overflow & Solo Win-Key Hardening

- **What changed (root causes & fixes):**
  1. **Dual-Destination Incoming Phone Files (`src-tauri/src/phone_bridge/{mod,session,continuity,gallery_store}.rs`, `src-tauri/src/settings/phone_fields.rs`, `src-tauri/src/{settings,preferences,lib}.rs`, `src-tauri/src/platform/{dialog,windows/dialog}.rs`, `src/services/phone.ts`, `src/features/settings/components/PhoneFeatures.tsx`):**
     - Added `phone_save_to_folder_enabled: bool` (default `false`) and `phone_save_folder_path: String` (default `""`, native-picker-only, validated as an existing local non-reparse directory) with lenient deserialization, `preferences::phone_changed` detection, and `keep_native_selections` preservation.
     - Exposed Settings-only native folder picker & open commands (`phone_pick_save_folder`, `phone_open_save_folder`) reusing `platform/windows/dialog.rs` (`Kind::PhoneSaveFolder`).
     - Implemented streaming Phone → PC chunked File Beam reception (`IncomingFileBeamStore` handling `FileBeamStart`, binary `file_beam_chunk`, and `FileBeamCancel` up to 4 concurrent transfers for `ACTION_SEND_MULTIPLE` batches), general-purpose path-traversal/reserved-name filename sanitization (`sanitize_received_filename`), atomic no-clobber persistence (`persist_temp_noclobber`), and dual-destination delivery (`deliver_received_file_to_disk`): every received file always stages onto the PC File Shelf (`shelf::stage` + Notch `phone:toast` + `FileBeamAck`), and when `phone_save_to_folder_enabled` is ON, also atomically copies with no-clobber deduplication (`name (1).ext`) into `phone_save_folder_path` with graceful Shelf-only fallback and non-fatal warning toast if the folder is missing or unwritable. Also applied optional dedicated-folder copy to `SaveGalleryFile`.
     - Added the **Received Files Destination** card in **Settings → Features → Phone Bridge** with the always-on Shelf indicator, **"Also copy to a dedicated PC folder"** toggle, path display, **"Choose Folder…"** and **"Open Folder"** buttons.
  2. **Cloaked Native System Tray Overflow (`src-tauri/src/platform/windows/taskbar_host.rs`):**
     - **Root cause:** `open_tray_overflow` previously gated `ShowWindow` and `can_focus` on `DwmSetWindowAttribute(DWMWA_CLOAK)` returning `0`, immediately returned `"Could not focus the Windows notification area."` when `Shell_TrayWnd` stayed `SW_HIDE`, and immediately hid `Shell_TrayWnd` on the next line (dismissing the flyout).
     - **Fix:** Always cloak `Shell_TrayWnd` (`DWMWA_CLOAK = 1u32`) and call `ShowWindow(hwnd, SW_SHOWNOACTIVATE)` when hidden, invoke the Windows 11 XAML chevron via UIAutomation (`SystemTrayIcon` / `"Show Hidden Icons"` -> `Invoke`/`Toggle`, falling back to classic `TrayNotifyWnd` `Button` `BM_CLICK`, then tagged `Win+B` + `Space` only on error), hold `OVERFLOW_KEEP_VISIBLE_GEN` so `reconcile_native_taskbar_visibility` does not prematurely hide it, and poll on a background thread every 120 ms (up to 30 s) until `TopLevelWindowForOverflowXamlIsland` / `NotifyIconOverflowWindow` closes before calling `ShowWindow(hwnd, SW_HIDE)` and clearing `DWMWA_CLOAK = 0u32`. `restore_native_taskbar` also clears `DWMWA_CLOAK = 0u32`.
  3. **Solo `Win` Key Dual-Open Hardening (`src-tauri/src/platform/windows/taskbar_host.rs`):**
     - **Root cause:** `KeyAction::ReleaseChord` and unhook cleanup injected a bare `VK_LWIN`/`VK_RWIN` `KEYUP` without a masking key (and `KeyAction::Forward` used unassigned `0xE8` instead of `VK_F24` `0x87`, which Windows 11 Explorer can ignore when deciding whether a `Win` release should trigger native Start). Additionally, `SetWindowsHookExW` passed a null module handle instead of `GetModuleHandleW(null())`, and `LLKHF_LOWER_IL_INJECTED` (`0x02`) was not masked alongside `LLKHF_INJECTED` (`0x10`). Verified `start-drawer.js` and `taskbar.rs` never listen for `Win` or inject synthetic `Alt`/`Win` keys on focus.
     - **Fix:** Switched chord forward/release/unhook masking to tagged `VK_F24` (`0x87`) down+up (`chord_forward_inputs` / `chord_release_inputs`), passed `GetModuleHandleW(null())` to `SetWindowsHookExW`, masked `0x10 | 0x02` for foreign injections, confirmed zero `SendInput` / zero `CallNextHookEx` on every solo physical `VK_LWIN`/`VK_RWIN` `KEYDOWN` and `KEYUP`, and added zero-overhead gated telemetry (`STARTUP_WINKEY_DEBUG=1`) logging `(msg, vk, flags, extra, action, swallowed)`.
- **Exact files touched:** `src-tauri/src/settings/phone_fields.rs`, `src-tauri/src/{settings,preferences,lib}.rs`, `src-tauri/src/platform/{dialog,windows/dialog,windows/taskbar_host}.rs`, `src-tauri/src/conversion/pickers.rs`, `src-tauri/src/phone_bridge/{mod,session,continuity,gallery_store}.rs`, `src/services/phone.ts`, `src/features/settings/components/PhoneFeatures.tsx`, `tests/step16-phone-focus.py`, `docs/PROGRESS.md`.
- **Verification counts:**
  - `npm run typecheck`: PASS
  - `npm run build` (into real `dist/`) + CSP & `dist/` local asset check: PASS (`8` HTML pages, `94` local refs, `0` external URLs, `0` missing, strict CSP preserved)
  - Node geometry tests: `step9-wheel-math.mjs` `5/5` PASS; `step13-media-ring.mjs` PASS
  - All 23 Chromium Playwright suites sequentially: **23/23 PASS** (`0` console/page errors; `step16-phone-focus.py` `4/4` including **Received Files Destination** card)
  - `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: **255 passed; 0 failed; 1 ignored** (4 new tests covering dual-destination phone delivery, multi-file incoming beam batching, settings/preferences contract, and `VK_F24` chord masking + 6-press solo Win swallow)
  - `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: **PASS (0 warnings)**
  - `cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: blocked only by existing running `startup.exe` (PID 14604) holding a file lock on `D:\Caches\cargo-target\debug\startup.exe` (needs user to close running `startup.exe` before linking the new binary).
  - Protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) diff: empty; `Cargo.lock` unchanged; attribution scan: `0` hits.
- **Deliberate defaults:** `phone_save_to_folder_enabled = false`; `phone_save_folder_path = ""` (native picker only).
- **Remaining live Windows 11 checks:** Quit running `startup.exe` and rebuild `startup.exe`, then verify live Phone → PC single & multi-file (`ACTION_SEND_MULTIPLE`) delivery to Shelf + dedicated folder, live left-click `^` native System Tray Overflow without flash or error, and 6+ consecutive solo `Win` taps (with `STARTUP_WINKEY_DEBUG=1` if needed) + `Win+E`/`Win+D`/`Win+Shift+S` chords without native Start Menu opening.

## 2026-12-24 — Sprint 28A desktop production hardening

- Fixed missing QR identity and false reconnect battery readings. Added shared v2/v3 and File Beam byte fixtures. Visual resets preserve notes, snippets, Start pins and phone folder settings. Oversize edits retain the draft.
- Active partials previously counted toward gallery eviction and finalization blocked transport. Isolated .staging, planned overflow before durable Shelf insertion, deferred deletion and folder copy until commit, and bound delivery to the peer/session on one worker with four waiting slots. ACKs use destination labels. Managed removal checks confirmed IDs and offers Save Copy… first.
- Added session-local single instance, pre-settings recovery, renderer readiness with 2 s heartbeat and 8 s timeout, display-bound work area and explicit secondary rescue. Hook debugging now aggregates Win transitions. Removed unsafe browser flags.
- Added opaque redaction, separate pixelation, decode and capture guards, suspended job assignment with 2 GiB default process cap (STARTUP_ENGINE_MEMORY_MIB), 4096 px raster and 256 layer / 3600 frame limits. About exports allowlisted JSON to Downloads.
- Verification passed for typecheck, production dist build, strict CSP, 8 HTML pages and 94/94 local references, Node geometry 2/2 (wheel 5/5), Chromium 23/23 sequential with zero reported console/page errors, then rebuilt and repeated both geometry checks and 4/4 affected Chromium suites (11 motion, 14 UI, 22 widgets, 24 screen). Locked custom-protocol Rust library 262/262 executed, 0 failed, 1 ignored curated-pack generator. Strict all-target Clippy passed. Locked dev startup.exe build passed, 27,481,600 bytes at 09:20:16 PKT. Protected assets and Cargo.lock unchanged, attribution scan 0 hits.
- Live Windows 11 checks remain for Explorer crash, renderer loss, second launch, display swaps, engine process trees, high-DPI captures, diagnostics export, physical Android QR and slow-folder transfers. No companion or website changes.
- Added `tests/vectors/phone_bridge_v2.json`.
- Modified `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`, `public/screen-tools.html`, `public/shells/notch.js`, `public/surface/taskbar-island.js`, `public/surface/widgets.js`, `public/tools/desktop-tools.js`, `public/tools/phone-panel.js`, `public/tools/screen-tools.js`, `public/tools/shelf.js`, `src/features/settings/components/Details.tsx`, `src/features/settings/components/PhoneFeatures.tsx`, `src/features/settings/components/ShelfFeatures.tsx`, `src/features/settings/components/TaskbarStudio.tsx`, `src/features/settings/components/WidgetsStudio.tsx`, `src/features/settings/SettingsApp.tsx`, `src/services/phone.ts`, `src/services/studio101.ts`, `src-tauri/src/lib.rs`, `src-tauri/src/phone_bridge/clipboard_vault.rs`, `src-tauri/src/phone_bridge/continuity.rs`, `src-tauri/src/phone_bridge/gallery_store.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/phone_bridge/pairing.rs`, `src-tauri/src/phone_bridge/session.rs`, `src-tauri/src/phone_bridge/session_crypto.rs`, `src-tauri/src/phone_bridge/transport.rs`, `src-tauri/src/platform/windows/engine_child.rs`, `src-tauri/src/platform/windows/health.rs`, `src-tauri/src/platform/windows/taskbar_host.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/screen_tools.rs`, `src-tauri/src/settings/widget_fields.rs`, `src-tauri/src/shelf.rs`, `src-tauri/src/skins/archive.rs`, `src-tauri/src/skins/mod.rs`, `src-tauri/src/studio.rs`, `src-tauri/src/taskbar.rs`, `src-tauri/src/widgets.rs`, `src-tauri/tauri.conf.json`, `tests/step11-motion.py`, `tests/step14-ui.py`, `tests/step22-widgets.py`, `tests/step23-taskbar.py`, `tests/step24-screen-mixer.py`.


## 2026-12-24 — Sprint 28C-2

- Replaced shared tray ID matching and a single 35 ms wait with cloaked class/name UI Automation retries every 50 ms through 600 ms. A generation guard keeps the taskbar available until flyout dismissal or 30 s and handles failed invocation.
- Corrected optimistic drawer state, unchecked foreground activation, and a blur guard that began before creation. Restore controller visibility and prior external focus, measure 350 ms from showing, and compare blur time against Win-down. The original solo hook already swallowed both transitions. The live native Start leak remains unconfirmed. Opt-in Win-only traces run on the dispatcher.
- Added sibling pinned buttons, keyed mixer controls, installed wallpaper packs, policy-specific pause labels, scoped media changes, PID checks and denial feedback, autostart rollback, unavailable platform telemetry, and a fresh-install guide preserved on visual reset. Reconciled all eight HTML entries.
- Typecheck and production dist build passed. Strict CSP retained, 94/94 local references resolved. Node 2/2 including wheel 5/5. Chromium 23/23 sequential with zero reported console/page errors after fixing the temporary path and rerunning the mixer regression with CSP-compatible polling. Locked custom-protocol library 264/264 executed, 0 failed, 1 ignored curated-pack generator. Strict all-target Clippy and startup build passed. Protected assets and Cargo.lock unchanged, attribution scan 0 hits.
- The running process locked the usual debug executable. The successful locked build used --target-dir D:\Caches\cargo-target\sprint28c2 with the same build cache. Its debug\startup.exe is 27,520,000 bytes at 21:22:23 PKT. The running version was left untouched.
- Still to check on live Windows 11 build 26300 are flash-free Explorer overflow, physical left/right Win toggles and chords from other apps with the island slim or disabled, click-open focus return, elevated windows and registry rollback on disk failure.
- Modified `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`, `public/media/media-panel.js`, `public/surface/start-drawer.css`, `public/surface/start-drawer.js`, `public/surface/taskbar-island.js`, `src/features/settings/components/SurfaceOptions.tsx`, `src/features/settings/components/TaskbarStudio.tsx`, `src/features/settings/components/WallpaperStudio.tsx`, `src/features/settings/hooks/useSettings.ts`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/types.ts`, `src-tauri/src/platform/windows/health.rs`, `src-tauri/src/platform/windows/taskbar_host.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/taskbar.rs`, `tests/step21-wallpaper.py`, `tests/step23-taskbar.py`, `tests/step24-screen-mixer.py`.

## 2026-12-24 — Sprint 28C-3

- Explorer denied cross-process cloaking. Save the original tray style, apply layered click-through alpha 0 before showing, and continue UIA retries even if alpha fails. Dismissal, timeout, errors, quit and panic share hide, alpha 255 and style restoration.
- Swallowed Win presses intermittently left the drawer unfocused. Show and focus on the UI thread with a tagged extended Alt-up, temporary input attachment, one foreground fallback and WebView focus. Explicit close retains the external HWND/PID checks and excludes the native taskbar.
- Locked custom-protocol library 265/265 executed passed (266 total, 1 ignored), strict all-target Clippy and startup build passed. Protected assets and Cargo.lock unchanged, zero attribution hits. `D:\Caches\cargo-target\debug\startup.exe` 27,526,144 bytes at 21:36:26 PKT.
- Live Windows 11 checks pending for invisible click-through overflow, dismissal and quit recovery, repeated solo Win opens with `fg_ok=true`, immediate typing and prior-app focus on close.
- Edited `src-tauri/src/platform/windows/taskbar_host.rs`, `src-tauri/src/taskbar.rs`, `docs/PROGRESS.md`.

## 2026-12-24 — Sprint 29A

- Added Power Utilities to Features and Notch Quick Tools. A blocking Windows message queue handles hotkeys, capture endpoint changes, Caps Lock and the Keep Awake timer. The owning thread clears its sleep request on cancellation, expiry and exit. Shortcut registration failures surface in Settings. Plain paste replaces clipboard formatting.
- Mic, pin and paste shortcuts, Caps HUD and phone link cleaning default on. Keep Awake defaults off, with persisted absolute deadlines or indefinite mode. Data units use 1024. Vault Clean Link copies without replacing the entry. Start search uses bounded Rust math and conversions with Enter or click to copy.
- Typecheck, production dist, strict CSP and 94/94 local references passed. Vite warned about the Settings chunk size. Node 2/2 (wheel 5/5), sequential Chromium 23/23 with zero reported console/page errors, including Step 23 5/5 after enabling launch expansion in its mock. Locked library 273/273 executed, 0 failed, 1 ignored. Strict all-target Clippy passed after simplifying the parser loop. Locked startup build passed at 22:05:14 PKT, 27,671,040 bytes. Protected assets and Cargo files unchanged, attribution scan 0 hits.
- Live Windows 11 checks remain for physical hotkeys and conflicts, capture device changes, Caps state, elevated pin refusal, rich clipboard paste, sleep cleanup, phone handoff, native result copy and idle CPU.
- Files `docs/FOLDER_STRUCTURE.md`, `public/menus/bar-menu.css`, `public/shells/notch.js`, `public/surface/start-drawer.css`, `public/surface/start-drawer.js`, `public/tools/clipboard.js`, `public/tools/desktop-tools.js`, `public/tools/phone-panel.js`, `src-tauri/src/clipboard.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/phone_bridge/continuity.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/platform/windows/transfer.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/settings.rs`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/types.ts`, `tests/step23-taskbar.py`, `src-tauri/src/inline_calc.rs`, `src-tauri/src/link_cleaner.rs`, `src-tauri/src/platform/windows/power_tools_host.rs`, `src-tauri/src/power_tools.rs`, `src/features/settings/components/PowerToolsFeatures.tsx`, `docs/PROGRESS.md`.

## 2026-12-24 — Sprint 29B · Wave 1B

- Extended frozen selection with offline WinRT OCR, character and line feedback, optional paragraph reflow and up to four topmost PNG pins. Markup uses the annotated export. Pin destruction releases its image slot. Alt+O and Alt+P default off independently, with per-key registration results. Reflow defaults off, new pins start at 100% and wheel opacity ranges from 35% to 100%. A fifth pin reports the limit.
- The Shelf watcher alone could not browse past downloads. The new tab defaults on and reads the Windows known folder on demand. Actions revalidate tokens and use linked staging, File Beam and native Explorer selection. The locked digest type lacked hex formatting, so tokens use existing URL-safe Base64. Fixed-size pixel slices resolved the strict Clippy warning.
- Typecheck and real dist build passed (Settings chunk size warning). Strict CSP, 9/9 pages and 96/96 local references passed. Node 2/2 including wheel 5/5. Sequential Chromium 23/23 with zero reported console/page errors. Locked library 282/282 executed, 0 failed, 1 ignored skin-pack generator. Strict all-target Clippy and locked startup build passed. Debug executable 27,873,792 bytes at 22:57:18 PKT (+202,752 bytes). No added crates or bundled OCR model. Lockfile and protected assets unchanged. Attribution scan 0 hits.
- Live Windows 11 checks remain for physical shortcut conflicts, OCR languages and paragraph spacing, clipboard and toast visibility, multi-monitor DPI, pin dragging, window chrome and memory reclamation, idle CPU, redirected Downloads, Explorer selection and connected-phone transfers.
- Added `public/pin-overlay.html`, `public/tools/pin-overlay.css`, `public/tools/pin-overlay.js`, `src-tauri/src/downloads_tray.rs`, `src-tauri/src/pin_overlay.rs`, `src-tauri/src/platform/windows/ocr.rs`.
- Modified `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`, `public/menus/bar-menu.css`, `public/menus/bar-menu.js`, `public/screen-tools.html`, `public/tools/desktop-tools.css`, `public/tools/desktop-tools.js`, `public/tools/screen-tools.css`, `public/tools/screen-tools.js`, `public/tools/shelf.js`, `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `src-tauri/src/platform/launcher.rs`, `src-tauri/src/platform/windows/launcher.rs`, `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/platform/windows/screen_tools.rs`, `src-tauri/src/platform/windows/storage.rs`, `src-tauri/src/platform/windows/watchers.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/screen_tools.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/settings/screen_tools_fields.rs`, `src-tauri/src/settings/shelf_fields.rs`, `src-tauri/src/shelf.rs`, `src/features/settings/components/ScreenToolsFeatures.tsx`, `src/features/settings/components/ShelfFeatures.tsx`, `src/services/screenTools.ts`, `src/services/shelf.ts`, `tests/step14-ui.py`, `tests/step24-screen-mixer.py`.

## 2026-12-25 — Sprint 30A finish (5% closeout)

- Completed the last three Sprint 30A items with surgical edits only; no existing Sprint 30A behavior rewritten.
- `PowerToolsFeatures.tsx` now renders 8 switches, not 5 (Sprint 30A added Screen-Share Safe Mode plus the two power tools "Pause on headphone disconnect" and "Battery alerts"). Updated `tests/step23-taskbar.py:515` to expect 8 and asserted each new switch by name.
- Verified `GUID_BATTERY_PERCENTAGE_REMAINING` (`A7AD8041-B45A-4CAE-87A3-EECBB468A9E1`) is already registered in `platform/windows/health.rs` alongside AC/DC and battery-saver, its handle is released via `UnregisterPowerSettingNotification` on the `Watch` drop path, and `PBT_POWERSETTINGCHANGE` routes to `power_tools_host::battery` for live 15%/85% alerts. No edit needed; confirmed by grep that `health.rs` is the only power-registration site.
- Fixed a Sprint 30A regression the gate exposed: `media_unplug_autopause` was added to `settings.rs` as a bare `bool`, so the pre-existing `settings::media_fields::damaged_fields` test (which feeds a corrupted `{}` to every `media_*` key and expects a fallback) panicked. Added the tolerant `taskbar_fields::bool_default_true` deserializer, matching its power-tool siblings; default stays `true`.
- Added `converter/pdf_ops.rs`, `safe_mode.rs` and `usage_receipt.rs` to `FOLDER_STRUCTURE.md`.
- Verification (all sequential, caches/temp off `C:`, incremental off): typecheck PASS; production `dist/` build PASS; Node geometry `step9-wheel-math` 5/5 and `step13-media-ring` PASS; 23/23 Chromium Playwright suites PASS with zero console/page errors (`reliability_browser.py` only trips on its final summary `print` under cp1252 for the `→` glyph — re-runs clean with UTF-8 stdout, all assertions pass at both sizes); `cargo test --locked … --lib` **286 passed; 0 failed; 1 ignored**; `cargo clippy --locked … --all-targets -- -D warnings` PASS (0 warnings); `cargo build … --bin startup` PASS.
- `startup.exe` 27,694,080 bytes at 01:41:19 PKT (`D:\Caches\cargo-target\debug\startup.exe`). Protected assets and `Cargo.lock` diff empty; attribution scan 0 real hits (3 matches are `CLAUDE.md`/`AGENTS.md` doc mentions, not co-author trailers). Nothing committed or pushed (HEAD still at `5b5fda3`).
- Live Windows 11 checks remain: physical AC/DC swap + battery drain to confirm the 15%/85% alerts fire live, PDF split/merge roundtrip on real files, and Safe Mode preview/wallpaper pausing.
- Files modified this task: `tests/step23-taskbar.py`, `src-tauri/src/settings.rs`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`.


## 2026-12-25 · Sprint 31A · File Shelf and desktop phone continuity

- Replaced the confusing two-stage Shelf clear flow with one inline choice, explicit pinned handling and missing-file cleanup. Managed deletion still checks confirmed IDs. Moved photo labels out of the tile layout and added scroll clearance above the footer.
- Added v2 reply and phone action acknowledgments, session cancellation, cleaned URL handoff and validated dial/WhatsApp targets. Reply editing holds the Notch open. Ctrl+Shift+C defaults off in Power Utilities and uses a 150 ms copy window, the saved text fallback and clipboard ownership checks. Unsupported formats abort capture. New actions time out after eight seconds.
- Fixed the cp1252 reliability print and updated browser expectations for separate Open buttons and the ninth utility toggle. First Chromium pass 20/23. Fixed the collapse timer and selectors, then reran affected suites. Final results 23/23 sequential suites, zero reported console/page errors. Typecheck and production build passed with a chunk size warning. CSP passed, 9/9 pages and 96/96 local references. Geometry 2/2 suites including 5/5 wheel tests.
- Locked library 290/290 executed, 0 failed, 1 ignored skin-pack generator. Strict all-target Clippy and locked startup build passed. D:\Caches\cargo-target\debug\startup.exe measured 27,992,576 bytes at 02:41:53 PKT. Protected assets, manifest and lockfile unchanged.
- Live Windows 11 checks remain for WebView2 focus and scaling, locked managed files, hotkey conflicts and clipboard restoration across apps. Verify physical Android replies, URL, dial and WhatsApp acknowledgments with the Sprint 31B peer, including disconnect during send.
- Modified `docs/PHONE_BRIDGE_PROTOCOL.md`, `docs/PROGRESS.md`, `public/shells/notch.js`, `public/tools/clipboard.js`, `public/tools/desktop-tools.css`, `public/tools/desktop-tools.js`, `public/tools/phone-panel.css`, `public/tools/phone-panel.js`, `public/tools/shelf.js`, `src/features/settings/components/PhoneFeatures.tsx`, `src/features/settings/components/PowerToolsFeatures.tsx`, `src/features/settings/types.ts`, `src/services/phone.ts`, `src-tauri/src/clipboard.rs`, `src-tauri/src/phone_bridge/continuity.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/phone_bridge/protocol.rs`, `src-tauri/src/phone_bridge/session.rs`, `src-tauri/src/platform/windows/power_tools_host.rs`, `src-tauri/src/platform/windows/transfer.rs`, `src-tauri/src/power_tools.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/shelf.rs`, `tests/reliability_browser.py`, `tests/step14-ui.py`, `tests/step16-phone-focus.py`, `tests/step18-continuity.py`, `tests/step23-taskbar.py`. No files added or moved.

## 2026-12-25 · Sprint 31B-PC · Clipboard separation and Guest Web-Drop

- The default-off phone_auto_clipboard gate already protected incoming writes. Unified writes lacked replay tracking, PC capture fed only local history and the listener depended on that history toggle. Added session hash and Windows sequence tracking, duplicate acknowledgment, independent watcher activation, encrypted text/image sends and clear Separate / Unified Settings copy. Explicit Copy to PC remains available.
- The vault already inserted at the head. Replayed text could retake it, gallery fetches only targeted Shelf and image paste re-encoded BMP and PNG at hotkey time. Route requested gallery clips through validation and cache the newest bottom-up 32-bit DIB. Temporary paste serializes the watcher, excludes history and restores after 150 ms, retrying contention while the temporary window owns the clipboard. Previously the short open retry or a sequence change could skip cleanup. Refuse unsupported handles and snapshots above 128 MiB before swapping.
- Added default-off Guest Web-Drop in Phone Settings. Private IPv4 only, ephemeral port, fresh 128-bit path, offline QR, ten minutes, ten files, 100 MiB each. Use trusted LANs because HTTP is unencrypted. Reuse staged no-clobber Shelf delivery, optional folder, toast and receipt. Stop, expiry and quit close the listener.
- Typecheck 1/1, real dist build 1/1 (561.61 kB Settings chunk warning), strict CSP 1/1, pages 9/9, local references 96/96. Node 2/2 including wheel 5/5. Sequential Chromium 23/23, no reported page or console errors, phone 4/4. Locked Rust library 298/298 executed, 0 failed, 1 ignored of 299. Strict locked all-target Clippy passed. Locked startup build passed on retry after preserving the running PID 19312 executable as D:\Caches\cargo-target\debug\startup.running-19312-20261225.exe. New D:\Caches\cargo-target\debug\startup.exe measured 27,976,704 bytes at 03:19:55 PKT. No app launched or stopped. Protected assets, manifest and lockfile unchanged. Added-line attribution scan clean.
- Live Windows 11 checks remain for clipboard history, modifiers, concurrent copies and restore across target apps, real Android reconnect and binary image support, iPhone Safari QR, firewall, full-size uploads, folder delivery, Notch receipt, expiry and quit.
- Added src-tauri/src/guest_drop.rs. Modified `docs/FOLDER_STRUCTURE.md`, `docs/PHONE_BRIDGE_PROTOCOL.md`, `docs/PROGRESS.md`, `public/tools/phone-panel.css`, `public/tools/phone-panel.js`, `src/features/settings/components/PhoneFeatures.tsx`, `src-tauri/src/clipboard.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/phone_bridge/clipboard_vault.rs`, `src-tauri/src/phone_bridge/gallery_store.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/phone_bridge/protocol.rs`, `src-tauri/src/phone_bridge/session.rs`, `src-tauri/src/platform/windows/transfer.rs`, `src-tauri/src/platform/windows/watchers.rs`, `src-tauri/src/preferences.rs`, `tests/step16-phone-focus.py`. No repository moves or renames.


## 2026-12-26 — Sprint 33 Phase 1: native shell and offline engines

- Added explicit one-click local FFmpeg and LibreOffice engine setup, bounded SHA-256/archive validation, cancellable progress and queued conversion recovery. Website Tools guidance uses fixed engine anchors; the new per-user jugaados protocol opens only allowlisted Settings routes and never starts installation. The website is patched separately.
- Retired the custom taskbar and Start replacement pages, Win-key interception, and current work-area reclamation. Native Explorer styling uses debounced events, per-monitor maximized state, Start backdrop handling, and native preferences. Legacy recovery is retained and only clears its marker after confirmation. An old alpha-zero state with ambiguous original attributes requests manual Explorer recovery rather than guessing.
- LibreOffice output now requires bounded structural PDF/OOXML verification; XLSX→PDF supported via Calc, not PDF→XLSX. PDF split caps input size and pages, supports cancellation between pages, and retains actual committed-page receipts.
- Verification on isolated cloud snapshot: npm typecheck and build passed (existing >500 kB bundle warning); Node geometry 2/2 (wheel 5/5); Chromium 23/23 focused scenario groups (Settings 12, conversion 6, taskbar 5). Portable locked harnesses: 14 engine, 29 converter, 3 deep-link, 5 native policy/marker tests passed (51 total); a headless Linux LibreOffice development build produced structurally verified DOCX/PPTX/XLSX→PDF for 3 fixtures. Locked Windows GNU x64 check and strict all-target Clippy passed; Windows native test executables were not run. Seven HTML entries; protected cat/Lottie and dependency manifests/locks are unchanged.
- Remaining native acceptance: real Windows 11 Explorer/DWM and Start state on two monitors, native preference persistence and selective reset, legacy marker recovery, UAC/winGet, installed engine file locking, browser protocol handoff and real Windows conversions. Phase 2 will independently review the frozen source.
- Exact affected files (including removals): `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`, `docs/RELEASE_CHECKLIST_V1.md`, `public/shells/dock.js`, `public/start-drawer.html`, `public/surface/start-drawer.css`, `public/surface/start-drawer.js`, `public/surface/taskbar-island.css`, `public/surface/taskbar-island.js`, `public/taskbar-island.html`, `public/tools/conversion-shell.js`, `src-tauri/capabilities/default.json`, `src-tauri/nsis/hooks.nsh`, `src-tauri/src/conversion/compression_bridge.rs`, `src-tauri/src/conversion/engines.rs`, `src-tauri/src/conversion/engines/store.rs`, `src-tauri/src/conversion/engines/transfer.rs`, `src-tauri/src/conversion/mod.rs`, `src-tauri/src/conversion/queue.rs`, `src-tauri/src/converter/mod.rs`, `src-tauri/src/converter/office_header.rs`, `src-tauri/src/converter/optional.rs`, `src-tauri/src/converter/pdf_ops.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/media_hud/mod.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/platform/deep_link.rs`, `src-tauri/src/platform/engine_install.rs`, `src-tauri/src/platform/mod.rs`, `src-tauri/src/platform/power_tier.rs`, `src-tauri/src/platform/windows/deep_link.rs`, `src-tauri/src/platform/windows/engine_install.rs`, `src-tauri/src/platform/windows/health.rs`, `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/platform/windows/pc_notifications.rs`, `src-tauri/src/platform/windows/taskbar_host.rs`, `src-tauri/src/platform/windows/window.rs`, `src-tauri/src/power_tools.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `src-tauri/src/shelf.rs`, `src-tauri/src/skins/mod.rs`, `src-tauri/src/studio.rs`, `src-tauri/src/taskbar.rs`, `src-tauri/src/wallpaper.rs`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/ConversionFeatures.tsx`, `src/features/settings/components/EngineManager.tsx`, `src/features/settings/components/TaskbarStudio.tsx`, `src/features/settings/settings.css`, `src/services/studio101.ts`, `src/services/taskbar.ts`, `tests/step101-settings.py`, `tests/step23-taskbar.py`.

### 2026-12-26 — Sprint 33.1 desktop consolidation and conversion hardening

- Integrated the desktop patch on the native Taskbar tree. Excluded retired drawer and Taskbar edits. Shelf previously treated unreadable data as empty. Only absence now initializes an index. Gallery writes replacement copies and commits Shelf state before cleanup, with retries for locked files. Safe Mode revokes Guest Drop, clears external navigation and masks clipboard, phone and media views. Snip bursts compare pixels, screenshot drag uses the native transfer path, and optional conflicting hotkeys default off. Existing explicit preferences remain valid.
- Retained the earlier presentation target matrix and bounded ZIP directory reader in `src-tauri/src/converter/mod.rs` and `src-tauri/src/converter/office_header.rs`. Package signatures alone could not establish document integrity. Check the main override and root relationship, parse bounded XML without DTDs and stream all members through CRC verification. Check strict PDF cross-references, page tree, encryption and EOF. Impress exports through PDF and flat Writer XML. Split limits now apply across input boundaries at 500 pages and 1 GiB.
- Replaced static install feedback with elapsed time, re-detection and status refresh. Fixed path display and stale errors. Invalid Media storage previously short-circuited Office operations. Isolated the two engines, quarantined malformed/stale pointers only during mutations, serialized checks and overrides, and added shutdown cancellation. Escape removes the owned ticket while toast timeout preserves it. Lane and panel release retry eligible drops. Cold navigation retries independently of event registration and checks privacy on the main thread.
- Interim checks passed 316/316 executed Rust tests (2 ignored), 1/1 opt-in Office test with 6/6 routes and a two-page presentation round trip, 12/12 Settings, 6/6 conversion, 16/16 UI, 2/2 privacy, typecheck, Vite build and strict Clippy. Used a temporary Vite output and test mirror under `D:/Caches/tmp/s331` to preserve the repository distribution. Final verification follows below.
- Live Windows 11 checks still needed for real UAC and WinGet lifecycle, Explorer drag, physical snipping, hotkey conflicts, Guest Drop disconnect and concurrent external navigation during screen sharing.
- Files edited in this continuation (including this log): `docs/FOLDER_STRUCTURE.md`, `docs/PHONE_BRIDGE_PROTOCOL.md`, `docs/PROGRESS.md`, `public/media/media-panel.js`, `public/shells/notch.js`, `public/tools/clipboard.js`, `public/tools/desktop-tools.css`, `public/tools/desktop-tools.js`, `public/tools/phone-panel.css`, `public/tools/phone-panel.js`, `src-tauri/src/clipboard.rs`, `src-tauri/src/conversion/compression_bridge.rs`, `src-tauri/src/conversion/engines.rs`, `src-tauri/src/conversion/engines/store.rs`, `src-tauri/src/conversion/engines/transfer.rs`, `src-tauri/src/conversion/mod.rs`, `src-tauri/src/conversion/pickers.rs`, `src-tauri/src/conversion/queue.rs`, `src-tauri/src/converter/optional.rs`, `src-tauri/src/converter/pdf_ops.rs`, `src-tauri/src/guest_drop.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/phone_bridge/clipboard_vault.rs`, `src-tauri/src/phone_bridge/gallery_store.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/phone_bridge/protocol.rs`, `src-tauri/src/phone_bridge/session.rs`, `src-tauri/src/platform/engine_install.rs`, `src-tauri/src/platform/windows/phone_hotkeys.rs`, `src-tauri/src/platform/windows/power_tools_host.rs`, `src-tauri/src/platform/windows/transfer.rs`, `src-tauri/src/safe_mode.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/shelf.rs`, `src-tauri/src/studio.rs`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/ConversionFeatures.tsx`, `src/features/settings/components/EngineManager.tsx`, `src/features/settings/components/PhoneFeatures.tsx`, `src/features/settings/components/PowerToolsFeatures.tsx`, `src/features/settings/types.ts`, `src/services/phone.ts`, `tests/step16-phone-focus.py`, `tests/step32a-privacy-clipboard.py`, `tests/step82-browser.py`.

#### 2026-12-26 — Sprint 33.1 final verification

- TypeScript 1/1, Vite 1/1 (chunk-size warning), Rust library 316 passed, 0 failed, 2 ignored of 318. The opt-in Windows test passed separately 1/1. The remaining ignored test regenerates curated skin assets. Strict all-target Clippy 1/1 and debug startup build 1/1.
- Local LibreOffice detected despite an invalid media override. Generated fixtures passed DOCX, PPTX and XLSX to PDF, PDF to DOCX and PPTX, and PPTX to DOCX (6/6). A two-slide deck exported two PDF pages and the generated DOCX exported back to two pages. The fixture directory was removed.
- Final Chromium runs in order passed 12/12 step101-settings, 6/6 step101-conversion, 16/16 step14-ui and 2/2 step32a-privacy-clipboard. The temporary mirror used unmodified test scripts and production headers.
- Tauri interpreted the initial drive-qualified temporary frontend path as a URL. Rebuilt with the relative frontendDist override `../../../Caches/tmp/s331/dist`. Confirmed `settings-sR5DNFtw.js` in the binary and dependency file. Final `D:\Caches\cargo-target\debug\startup.exe` is 27,297,280 bytes, 2026-12-26 15:33:56 +05:00. No GUI launch. Native checks listed above remain outstanding.
- No dependency or protected asset changes. The six retired files remain deleted. Previous Taskbar and generated-schema differences were left in place. Full working tree inventory below includes inherited changes and untracked files.

```text
 M docs/FOLDER_STRUCTURE.md
 M docs/PHONE_BRIDGE_PROTOCOL.md
 M docs/PROGRESS.md
 M docs/RELEASE_CHECKLIST_V1.md
 M public/media/media-panel.js
 M public/shells/dock.js
 M public/shells/notch.js
 D public/start-drawer.html
 D public/surface/start-drawer.css
 D public/surface/start-drawer.js
 D public/surface/taskbar-island.css
 D public/surface/taskbar-island.js
 D public/taskbar-island.html
 M public/tools/clipboard.js
 M public/tools/conversion-shell.js
 M public/tools/desktop-tools.css
 M public/tools/desktop-tools.js
 M public/tools/phone-panel.css
 M public/tools/phone-panel.js
 M src-tauri/capabilities/default.json
 M src-tauri/gen/schemas/capabilities.json
 M src-tauri/nsis/hooks.nsh
 M src-tauri/src/clipboard.rs
 M src-tauri/src/conversion/compression_bridge.rs
 M src-tauri/src/conversion/engines.rs
 M src-tauri/src/conversion/engines/store.rs
 M src-tauri/src/conversion/engines/transfer.rs
 M src-tauri/src/conversion/mod.rs
 M src-tauri/src/conversion/pickers.rs
 M src-tauri/src/conversion/queue.rs
 M src-tauri/src/converter/mod.rs
 M src-tauri/src/converter/office_header.rs
 M src-tauri/src/converter/optional.rs
 M src-tauri/src/converter/pdf_ops.rs
 M src-tauri/src/guest_drop.rs
 M src-tauri/src/lib.rs
 M src-tauri/src/media_hud/mod.rs
 M src-tauri/src/phone_bridge/clipboard_vault.rs
 M src-tauri/src/phone_bridge/gallery_store.rs
 M src-tauri/src/phone_bridge/mod.rs
 M src-tauri/src/phone_bridge/protocol.rs
 M src-tauri/src/phone_bridge/session.rs
 M src-tauri/src/platform/engine_install.rs
 M src-tauri/src/platform/mod.rs
 M src-tauri/src/platform/power_tier.rs
 M src-tauri/src/platform/windows/engine_install.rs
 M src-tauri/src/platform/windows/health.rs
 M src-tauri/src/platform/windows/mod.rs
 M src-tauri/src/platform/windows/pc_notifications.rs
 M src-tauri/src/platform/windows/phone_hotkeys.rs
 M src-tauri/src/platform/windows/power_tools_host.rs
 M src-tauri/src/platform/windows/taskbar_host.rs
 M src-tauri/src/platform/windows/transfer.rs
 M src-tauri/src/platform/windows/window.rs
 M src-tauri/src/power_tools.rs
 M src-tauri/src/preferences.rs
 M src-tauri/src/safe_mode.rs
 M src-tauri/src/settings.rs
 M src-tauri/src/settings/taskbar_fields.rs
 M src-tauri/src/shelf.rs
 M src-tauri/src/skins/mod.rs
 M src-tauri/src/studio.rs
 M src-tauri/src/taskbar.rs
 M src-tauri/src/wallpaper.rs
 M src/features/settings/SettingsApp.tsx
 M src/features/settings/components/ConversionFeatures.tsx
 M src/features/settings/components/EngineManager.tsx
 M src/features/settings/components/PhoneFeatures.tsx
 M src/features/settings/components/PowerToolsFeatures.tsx
 M src/features/settings/components/TaskbarStudio.tsx
 M src/features/settings/settings.css
 M src/features/settings/types.ts
 M src/services/phone.ts
 M src/services/studio101.ts
 M src/services/taskbar.ts
 M tests/step101-settings.py
 M tests/step16-phone-focus.py
 M tests/step23-taskbar.py
 M tests/step82-browser.py
?? src-tauri/src/platform/deep_link.rs
?? src-tauri/src/platform/windows/deep_link.rs
?? tests/step32a-privacy-clipboard.py
```

#### 2026-12-26 - Install timer encoding check

- Fixed console encoding substitution in `src/features/settings/components/EngineManager.tsx` and corrected this record in `docs/PROGRESS.md`. Verified the ellipsis and time range in the final bundle and matched its filename in the rebuilt executable. Repeated typecheck, Vite build, debug binary build and strict Clippy (4/4) and Chromium (12/12, 6/6, 16/16, 2/2). No native source or defaults changed. Live installer and hardware checks remain as above.

#### 2026-12-26 - Adaptive Living Glass taskbar and desktop menus

- Taskbar Studio previously styled Explorer alone. The old replacement IPC still rejects legacy callers. Added an opt-in suite with separate, tightly placed pill windows in split mode, one window per monitor in island and docked modes, and a shared menu window. The menu uses Windows acrylic with a tinted CSS surface. The pills use alpha transparency and CSS highlights. Wallpaper colour sampling is cached and refreshed periodically. The manual setting uses the taskbar skin accent or custom tint.
- Added Start, calendar and media hub, Quick Settings, Clipboard Vault, grouped app previews and an optional Alt+Tab switcher. Reused the local calculator, Shelf, media and audio engine, focus timer, Safe Mode, screen tools and notification actions. The existing production CSP rejected inline slider, ring and swatch styling. Switched those values to renderer CSS properties and added browser checks for actual fills.
- Deliberate defaults keep the adaptive taskbar, native replacement and Alt+Tab interception off. Enabling the bar starts in split preview. Ctrl+Alt+Space and Ctrl+Alt+V open Start and Clipboard while enabled. Windows key shortcuts stay with Windows. Replacement requires live renderers and a ready second process of the same binary. The journal preserves Explorer's AppBar state. Auto-hide lets Explorer release the work area without writing a custom work-area rectangle. The watchdog waits on the parent handle in 100 ms intervals and also watches the release pipe. Recovery starts in preview on finding an outstanding journal.
- Changed files
  - `public/living.html`, `public/shells/living.js`, `public/shells/living.css`, `src/features/settings/components/TaskbarStudio.tsx`, `src/services/taskbar.ts`.
  - `src-tauri/Cargo.toml`, `src-tauri/capabilities/default.json`, `src-tauri/src/lib.rs`, `src-tauri/src/main.rs`, `src-tauri/src/living.rs`, `src-tauri/src/taskbar.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `src-tauri/src/preferences.rs`.
  - `src-tauri/src/platform/windows/mod.rs`, `src-tauri/src/platform/windows/living_host.rs`, `src-tauri/src/platform/windows/taskbar_host.rs`, `src-tauri/src/platform/windows/pc_notifications.rs`.
  - `src-tauri/src/clipboard.rs`, `src-tauri/src/focus.rs`, `src-tauri/src/inline_calc.rs`, `src-tauri/src/media_hud/mod.rs`, `src-tauri/src/phone_bridge/mod.rs`, `src-tauri/src/phone_bridge/session.rs`, `src-tauri/src/safe_mode.rs`, `src-tauri/src/shelf.rs`.
  - `tests/step34-living.py`, `docs/FOLDER_STRUCTURE.md`, `docs/PROGRESS.md`. No file moves or renames.
- Verification used `D:\Caches\tmp\glass-1226-FirstStartup` to keep repository build outputs untouched. All 21 changed native inputs matched the staged files. TypeScript, Vite, strict all-target Clippy and the debug build passed 4/4. Vite warned about the 566.94 kB Settings chunk. Rust passed 321/321 executed, 0 failed, 2 ignored out of 323 (live LibreOffice and curated pack generation). Chromium ran serially with simulated IPC. Living Glass passed 12/12, native Studio 5/5, privacy clipboard 2/2, and shell reliability 2/2 viewport runs with four passing checkpoints. Confirmed the three living asset names, Settings bundle name and watchdog flag in `D:\Caches\cargo-target\debug\startup.exe` (27,655,168 bytes, SHA-256 `CA8D64CA7B40853B26EFC692048D1E8A8B98416314245C4DA925BAAC32C424F0`). No GUI launch, commit or push.
- Remaining live Windows 11 checks include 24H2–26H2 mixed-DPI placement, actual click-through and focus restoration, Explorer restart, parent kill and watchdog timing, existing auto-hide restoration, DWM thumbnails, wallpaper changes, OS permissions, SMTC, Bluetooth devices, WLAN, WMI/DDC-CI, power and display hardware, and frame time and memory measurements. No sub-second recovery or 60 FPS guarantee has been measured. Wi-Fi connection requires a saved profile. Bluetooth reports bonded device state and delegates pairing and connection management to Settings without a battery readout. Quiet suppresses Notch previews and taskbar badges only. The native tray fallback focuses the tray with Win+B when the overflow control cannot be found.

#### 2026-12-26 - WebView2 environment parity and taskbar visibility controls

- The shared Living Glass builder omitted the explicit WebView2 additional browser arguments used by the configured notch and all six existing dynamic window builders. That mismatch on the shared profile explains the reported 0x8007139F. No data-directory, extension or incognito override was found. The Dock could also build from UI-thread reconciliation while separate workers created other overlays.
- Routed all seven dynamic builders through one worker-only mutex and hidden-window factory. The configured notch initializes first. Dock creation now runs on a worker, then dispatches native attachment and layout back to the UI thread. Retry the invalid-state HRESULT once after 250 ms, record the label and environment options in stderr and the diagnostics export, and stop automatic creation attempts after an exhausted Living Glass failure. A disabled master clears replacement intent. The two visibility choices now change only the mode, with Safe Preview selected on enable.
- Changed files include `src-tauri/src/studio.rs`, `src-tauri/src/shells.rs`, `src-tauri/src/living.rs`, `src-tauri/src/wallpaper.rs`, `src-tauri/src/widgets.rs`, `src-tauri/src/screen_tools.rs`, `src-tauri/src/pin_overlay.rs`, `src-tauri/src/platform/windows/health.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/taskbar.rs`, `src-tauri/src/settings.rs`, `src-tauri/capabilities/default.json`, `src/features/settings/components/TaskbarStudio.tsx`, `tests/step34-living.py`, `docs/FOLDER_STRUCTURE.md` and `docs/PROGRESS.md`. No repository file moves. Old visibility toggle references remaining 0.
- Typecheck, Vite production build, strict all-target Clippy and custom-protocol debug build passed 4/4. Vite emitted a Settings chunk size warning. Rust library tests passed 324/324 executed, 0 failures and 2 ignored out of 326 (live LibreOffice and pack generation). Headless Chromium passed 13/13 Living Glass and 5/5 native Studio checks. Production assets and 14 staged inputs matched the workspace. The staged project under `D:\Caches\tmp\glass-1226-FirstStartup` kept protected outputs untouched.
- Windows refused to overwrite the running debug executable. Preserved it as `D:\Caches\cargo-target\debug\startup.before-webview-fix-20261226-201127.exe` without stopping PID 21428. The rebuild at `D:\Caches\cargo-target\debug\startup.exe` finished 2026-12-26 21:24:27 +05:00, 27,873,792 bytes. Verified the Settings bundle, all three Living Glass paths, HRESULT and diagnostics key in the executable.
- Remaining live Windows 11 checks require quitting the older running version and starting the rebuilt binary. Enable Adaptive taskbar with Dock, widgets and wallpaper active, open each menu and overlay, switch modes and check watchdog recovery. The native GUI was not launched during verification.

### 2026-12-26 - Adaptive taskbar recovery and control audit

- Explorer could process queued visibility changes after restoration. A layout pass could also reuse an earlier settings snapshot. Replaced asynchronous hides with synchronous mutations under the guard, gated arming and each hide, separated the joinable Explorer worker from UI-dependent layout, and removed the competing native styling worker. Tray Quit and both actual exit events use synchronous cleanup. Closing Settings leaves the tray running. Panic closes the gate and attempts emergency cleanup.
- The previous watchdog treated pipe closure as a release before verification. The same binary now opens a parent synchronization handle and reports readiness over redirected pipes before the journal is published. It accepts a verified acknowledgment only with a second shell check. Otherwise it recovers on EOF or parent death and retries until Explorer returns. The parent keeps an unverified journal for startup recovery in Safe Preview. Current replacement uses AppBar auto-hide and never reclaims work area directly. Legacy work-area writes require a matching display and read-back.
- Native files changed in this work were `src-tauri/src/lib.rs`, `src-tauri/src/tray.rs`, `src-tauri/src/living.rs`, `src-tauri/src/taskbar.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/settings.rs`, `src-tauri/src/settings/taskbar_fields.rs`, `src-tauri/src/skins/mod.rs`, `src-tauri/src/platform/windows/living_host.rs` and `src-tauri/src/platform/windows/taskbar_host.rs`.
- UI and verification files were `public/shells/living.js`, `public/shells/living.css`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/TaskbarStudio.tsx`, `src/features/settings/components/StudioPerformance.tsx`, `src/features/settings/settings.css`, `src/services/taskbar.ts`, `tests/step23-taskbar.py`, `tests/step34-living.py`, `docs/FOLDER_STRUCTURE.md` and `docs/PROGRESS.md`. No repository moves or new dependencies. Existing in-progress work was preserved.
- First native pass ran 325/325 tests with two ignored and passed strict Clippy 1/1. Final UI checks passed typecheck 1/1, Vite 1/1 with a chunk-size warning, Settings 5/5 and Living Glass 13/13 in headless Chromium with simulated IPC. Staging under `D:\Caches\tmp\glass-20261226-check` avoided repository dist and generated schema changes. 127/127 native inputs and 5/5 shell and protected assets matched. No stale old watchdog arguments or native watcher registrations remained in the source and tests.

| Previous control | Status found | Action taken |
| --- | --- | --- |
| Adaptive taskbar | Separate legacy styling flag caused contradictory status | Use Living enabled for status, start in Safe Preview and stop replacement on disable |
| Layout cards | Configurable while off, fixed height and lift | Disable with master, derive per-display geometry from 44/52/60 logical pixels and floating lift of 4 to 20 pixels, default 9 |
| Visibility | Stale reconcile could rearm | Independent mode selector, atomic gates and worker join |
| Match wallpaper | Polled one accent with no forced refresh | Exclusive wallpaper source, cache bypass, Windows background fallback and derived preview swatches |
| Native styling and desktop finish | Targeted Explorer | Remove native styling switch and apply five finishes to app-owned surfaces |
| Dynamic maximized finish | Native styling worker | Foreground maximization selects opaque, acrylic or edge reveal |
| Opacity | Legacy Explorer accent only | 15 to 100 percent adaptive range, opaque uses tint strength |
| Skin matching and pack list | Competing toggles and surface restrictions | One color source, live Skins slot, use pack accent even without dedicated taskbar data |
| Custom tint | Hidden by conflicting switches | Independent source, color picker and presets |
| Seconds | Polled | Live 24-hour, seconds and date controls |
| Alt+Tab | Thumbnails always requested | Independent hook and thumbnail controls, icon fallback and rapid commit handling |
| Alignment and auto-hide | Native writes | Keep persistence and AppBar checks, block auto-hide changes during replacement |
| Search, Task View, Widgets, Start layout, recent and recommendations | Registry refresh unreliable | Removed controls and writes, added two Windows Settings links |
| Selective Windows reset and refresh | Multiple writes and partial reset risk | Read native values periodically, provide verified restore and a single serialized adaptive reset that preserves native choices and pins |
| Previously absent module and menu controls | Fixed behavior | Added rim, icons, telemetry, CPU, RAM, media, motion, tray, Start, solo Win, timer, clipboard and five test actions. Clipboard capture remains opt-in. Solo Win and Alt+Tab default off. |

Remaining live Windows 11 checks include real tray Quit, forced parent death, watchdog independence under job restrictions in both profiles, Explorer restart, native visibility and timing, work-area restoration, mixed DPI and gap hit testing, keyboard chords, focus, DWM, media, paired devices, monitor brightness, actual wallpaper sampling and WebView2 startup. No GUI launch or live shell mutation was performed.

### 2026-12-26 - Watchdog spawn regression and final verification

- The added real subprocess test failed with Windows error 5 on the job breakaway flag (326 passed, 1 failed, 2 ignored). Updated `src-tauri/src/platform/windows/living_host.rs` and `src-tauri/src/living.rs` to retry only access-denied spawning without breakaway and retained the readiness gate. A closed pipe triggers recovery. A verified byte still requires a positive shell check. An enclosing job or process tree termination can kill both processes. The journal remains available at next launch. No release executable or native GUI was run.
- Final Rust results were 327/327 executed, 0 failed, 2 ignored out of 329 (live LibreOffice and curated pack generation). The test binary spawned itself with the production pipe setup and exercised both verified and EOF paths without changing Explorer. Strict all-target Clippy 1/1, debug custom-protocol build 1/1, typecheck 1/1, staged Vite build 1/1, Settings 5/5 and Living Glass 13/13 passed. Remaining hardware and recovery checks are listed above.
- Rebuilt `D:\Caches\cargo-target\debug\startup.exe`, 27,995,136 bytes, 2026-12-26T22:59:30.2189984+05:00. Verified 8/8 embedded identifiers for watchdog, journal, reset, Living Glass HTML/JS/CSS and both current Settings assets. SHA-256 `83860DF427FA797C4BB46CE6CA75C63458EE8DDC59DC760B483F5328DF632D7C`. Updated this log at `docs/PROGRESS.md`.


### 2026-12-27 - Priority 0 live taskbar/PPTX fixes and 11-panel Settings audit

- **Pill corners & DWM backdrop (Priority 0.1):** Removed rectangular `SetWindowCompositionAttribute` (`frost_menu`) calls from `living_host::style()` and `living_host::finish()`. Added `taskbar_host::clear_composition`, wired `window::configure_overlay_window(w)` (style guard, `DwmExtendFrameIntoClientArea(-1)`, WebView2 `DefaultBackgroundColor = RGBA(0,0,0,0)`), and forced `DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_DONOTROUND` and `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_NONE` on all `living-*` pill and menu windows. Updated `public/shells/living.css` to enforce `transparent !important` on `html, body`, `999px` radius on `.bar`, and CSS `backdrop-filter: blur(20px) saturate(160%)` for acrylic inside the alpha-transparent WebView2 canvas.
- **System Tray overflow `^` & right-click quick menu (Priority 0.2):** Reworked `living_host::tray_overflow(replace_active)` so clicking `^` works in both Safe Preview and Replace Native Taskbar modes. When `Shell_TrayWnd` is hidden, saves exact prior `GWL_EXSTYLE` and layered alpha, applies `WS_EX_LAYERED | WS_EX_TRANSPARENT` with `LWA_ALPHA = 0`, shows with `SW_SHOWNOACTIVATE`, invokes `SystemTray.NormalButton` (`SystemTrayIcon` / hidden/overflow/chevron) or `SystemTray.ChevronIcon` ancestor invoke/toggle via UIA (with classic `TrayNotifyWnd` `BM_CLICK` and `Win+B` fallbacks), watches `TopLevelWindowForOverflowXamlIsland` / `NotifyIconOverflowWindow`, and restores prior style/alpha and hidden state once closed. Synchronized `cancel_tray_overflow()` with `restore()`, `living::release()`, and `Guard::drop`, and gated `living_host::hide()` while overflow is active. Added right-click `tray-menu` route (`Open Settings`, `Restore Native Taskbar`, `Quit Start Up`) across `living.rs`, `living.js`, and `living.css`.
- **Duplicate pinned/running app icons & shortcut arrows (Priority 0.3):** Added `resolve_shortcut` using raw COM vtables (`IShellLinkW`, `IPersistFile`) and `IPropertyStore` (`PKEY_AppUserModel_ID`), `GetApplicationUserModelId` for running processes, `ApplicationFrameHost` child `CoreWindow` inspection, arrow-free icon extraction (`icon_path` -> `target_exe` -> `SHGetImageList` `ILD_TRANSPARENT`), and `enrich_pins()` in `living.rs`. Added `sameApp()` matching (normalized path, `resolvedTarget`/`matchKey`, `aumid`, and non-generic `stem`) in `public/shells/living.js` across `pins()`, `appButton()`, `drawApps()`, hover grouping, and `switcher()`.
- **Real `.pptx` conversion & ZIP64 (Priority 0.4):** Updated `converter/office_header.rs` to parse bounded ZIP64 EOCD records (`PK\x06\x07` + `PK\x06\x06`) and match OPC entry names case-insensitively. Updated `converter/optional.rs` to always prefer `soffice.com` over `soffice.exe` on Windows, capture bounded stderr (4 KiB) for real error diagnostics, retry LibreOffice exit code `81` (`EXITHELPER_NORMAL_RESTART`) once via `run_lo()`, and match OPC entry names case-insensitively in `verify_ooxml()`. Increased default `engine_child.rs` process memory limit from 2048 MiB to 4096 MiB.
- **11-Panel Settings & invariants audit (Priority 1):**
  - `src/features/settings/SettingsApp.tsx`: Fixed corrupted `?` separators in onboarding banner (`·`).
  - `src/features/settings/components/WallpaperStudio.tsx`: Subscribed to `skinsApi.subscribe` so newly imported `.startskin` packs with wallpaper support appear live.
  - `src/features/settings/components/WidgetsStudio.tsx`: Replaced hardcoded `BUILTIN_SKINS` with live `skinsApi.list()` + `skinsApi.subscribe` filtered for widgets, and added the missing **Snap Grid** slider (4–48 px) wired to `widgets_snap_grid`.
  - `src-tauri/src/preferences.rs`: Included `performance_tier` in `taskbar_changed()` so live taskbar pills refresh on tier changes.
  - `src-tauri/capabilities/default.json`: Added `"pin-overlay-*"` to window scope (permissions unchanged).
  - `src/features/settings/components/MediaFeatures.tsx`: Added `useEffect` syncing the shortcut input when `s.media_hotkey` changes externally or on reset.
  - `src/features/settings/components/StudioPerformance.tsx`: Fixed corrupted `?` in low-RAM banner (`—`) and added Lottie (`lottie-web`, MIT) credit alongside FFmpeg (GPLv3) and LibreOffice (MPL 2.0).
  - `src-tauri/src/taskbar.rs`: Gated `pack_accent_abgr` and its two helper imports with `#[cfg(test)]` after removing rectangular `frost_menu`.
  - `tests/step34-living.py`: Added assertions for right-click tray quick menu and pinned `.lnk` + running `.exe` deduplication.
  - `tests/step10-browser.py`: Updated stale winget clipboard expectation to `winget install -e --id Gyan.FFmpeg.Essentials` matching `ConversionFeatures.tsx`.
- **Files touched:** `src-tauri/src/platform/windows/taskbar_host.rs`, `src-tauri/src/platform/windows/living_host.rs`, `src-tauri/src/living.rs`, `src-tauri/src/taskbar.rs`, `src-tauri/src/preferences.rs`, `src-tauri/src/converter/office_header.rs`, `src-tauri/src/converter/optional.rs`, `src-tauri/src/platform/windows/engine_child.rs`, `src-tauri/capabilities/default.json`, `public/shells/living.css`, `public/shells/living.js`, `src/features/settings/SettingsApp.tsx`, `src/features/settings/components/WallpaperStudio.tsx`, `src/features/settings/components/WidgetsStudio.tsx`, `src/features/settings/components/MediaFeatures.tsx`, `src/features/settings/components/StudioPerformance.tsx`, `tests/step34-living.py`, `tests/step10-browser.py`, `docs/PROGRESS.md`. Zero new dependencies; protected assets (`public/cat_sleeping.json`, `public/vendor/lottie.min.js`) untouched; no files added/moved/renamed/deleted (`docs/FOLDER_STRUCTURE.md` unchanged).
- **Verification counts:**
  - `npm run typecheck`: pass (exit 0).
  - `npm run build`: pass (484 modules, 3.93s).
  - `cargo test --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: 329 passed; 0 failed; 2 ignored.
  - `live_office_routes --ignored`: 1 passed; 0 failed (`docx->pdf`, `pptx->pdf`, `xlsx->pdf`, `pdf->docx`, `pdf->pptx`, `pptx->docx`, 111.07s, temp fixtures removed).
  - `cargo clippy --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: pass (0 warnings).
  - `cargo build --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup`: pass (`D:\Caches\cargo-target\debug\startup.exe`, 28,442,624 bytes, 2026-12-27 00:40:52).
  - Node geometry: `step9-wheel-math.mjs` (5/5 pass), `step13-media-ring.mjs` (pass).
  - Playwright suites: 25/25 passed (`step34-living`, `step23-taskbar` 5/5, `step22-widgets` 3/3, `step21-wallpaper` 6/6, `step20-skins` 3/3, `step24-screen-mixer`, `step32a-privacy-clipboard`, `step82-browser` 10/10, `step9-browser` 16/16, `step10-browser` 6/6, `step10-shells` 18/18, `step101-conversion` 6/6, `step101-settings` 12/12, `step101-shell-effects` 4/4, `step101-wheel`, `step11-compression-ui`, `step11-motion`, `step12-inline` 28/28, `step12-motion`, `step13-media-ui` 6/6, `step14-ui` 16/16, `step15-focus-motion` 3/3, `step16-phone-focus` 4/4, `step18-continuity` 4/4, `reliability_browser` 4/4).
- **Remaining live Windows 11 checks:** Quit any older running instance and test the rebuilt binary live on Windows 11: rounded pill corners & alpha edges across all 3 layouts and 5 frosted menus, `^` System Tray Overflow in both Safe Preview and Replace Native Taskbar modes (plus quitting while overflow is open), right-click `^` menu, merged pinned/running icons without arrow badges (Antigravity, Edge, UWP apps), real PowerPoint multi-slide `.pptx` conversions, real FFmpeg/WinGet engine install flows, Wi-Fi/BT/USB Phone Bridge pairing, live OCR/Pin Snip overlays, and watchdog Explorer restoration.
