# Folder Structure — Start Up Notch

> Read this before you create, move, rename, or reorganize **any** file in this repo.
> Keep it current: whenever a file or folder is added, moved, renamed, or deleted,
> update this document in the same task (and run a stale-path grep afterward).
>
> This is a **Rust + Tauri 2 + React 19 + TypeScript** desktop app that paints a
> transparent always-on-top notch on Windows. `docs/Work.md` describes an *intended*
> team layout; this file describes what the code **actually is** today. Where they
> disagree, the code wins — this file tracks the code.

---

## The one-line mental model

```
What the user sees        → public/          (raw static shell, 7 HTML pages: living.html, index.html, dock.html, wallpaper.html, widgets.html, screen-tools.html, pin-overlay.html)
                           settings.html      (React Settings panel entry, at repo root)
                           src/features/     (React Settings app)
                           src/services/      (TS wrappers over the Rust IPC bridge)

How it works / the OS     → src-tauri/       (Rust backend: windows, media, conversion,
                                              compression, shelf, clipboard, tray)

How to prove it works     → tests/           (Node geometry + Chromium/Playwright suites)

What we decided why       → docs/  + docs/PROGRESS.md  (rationale + dated changelog)
```

---

## Top-level tree (excluding git-ignored / generated dirs)

```
.
├─ settings.html              React Settings panel HTML entry (Vite rollup input +
                              tauri.conf.json window url + Rust WebviewUrl target)
├─ README.md  CLAUDE.md  AGENTS.md  (kept at root — GitHub/AI tools auto-load them)
├─ public/                    Static shell pages + grouped assets (loaded at page URL)
│  ├─ living.html               adaptive taskbar pills and shared menu renderer
│  ├─ index.html                main notch "bar" window
│  ├─ dock.html                 floating dock ("orb + radial wheel") window
│  ├─ wallpaper.html            lazy desktop live wallpaper window (0 MB RAM when disabled)
│  ├─ widgets.html              lazy single-canvas desktop widgets window (0 MB RAM when disabled)
│  ├─ screen-tools.html         lazy on-demand Screen Tools overlay (Eyedropper 9×9 loupe, Pixel Ruler, Markup Snip, OCR, Pin Snip; destroyed on finish/Esc)
│  ├─ pin-overlay.html          ninth entry surface, up to four temporary topmost image references
│  ├─ vendor/lottie.min.js      [PROTECTED] Lottie runtime — never edit bytes
│  ├─ cat_sleeping.json         [PROTECTED] sleeping-cat Lottie data — never edit bytes
│  ├─ shells/                   notch.js, dock.js, shell-runtime.js + island.css, dock.css, living.js/.css
│  ├─ menus/                    bar-menu.js/.css, wheel-menu.js/.css
│  ├─ media/                    media-panel.js/.css, media-wheel.js
│  ├─ tools/                    shelf.js, clipboard.js, desktop-tools.js/.css,
│  │                            focus-panel.js/.css, phone-panel.js/.css,
│  │                            conversion-shell.js/.css, compression-panel.js/.css,
│  │                            screen-tools.js/.css, pin-overlay.js/.css
│  ├─ surface/                  shell-glass.css, surface-themes.css, shell-motion.css,
│  │                            living-glass.js/.css, desktop-effects.js/.css,
│  │                            dock-skins.js/.css, skin-runtime.js/.css, live-video.js/.css,
│  │                            wallpaper.js/.css, widgets.js/.css, pets.js/.css
│  └─ icons/                    shell-icons.svg   (shared SVG symbol sheet)
├─ src/
│  ├─ features/settings/   the live React Settings app (components, hooks, css, types)
│  │  └─ components/       TaskbarStudio.tsx, PhoneFeatures.tsx, ScreenToolsFeatures.tsx, PowerToolsFeatures.tsx, WidgetsStudio.tsx, WallpaperStudio.tsx, SkinsStudio.tsx and shared controls
│  └─ services/            thin TS wrappers over the Rust IPC bridge
│     ├─ media.ts   loads /media/media-panel.css + /media/media-wheel.js
│     ├─ shelf.ts  clipboard.ts  focus.ts  phone.ts  skins.ts  wallpaper.ts  widgets.ts  taskbar.ts  screenTools.ts  conversion.ts  tauri.ts  studio101.ts
├─ src-tauri/
│  ├─ Cargo.toml
│  ├─ capabilities/           default.json for shell surfaces, settings.json for the Settings WebView
│  ├─ icons/                  multi-resolution icon.ico (16–256 px) + 256×256 icon.png
│  ├─ nsis/                   hooks.nsh (per-user protocol registration and guarded uninstall cleanup)
│  ├─ tauri.conf.json         window/CSP/security/build/bundle config (frontendDist = ../dist)
│  └─ src/                   the Rust crate (see "src-tauri/src/" below)
├─ tests/                     Node (.mjs) geometry checks + Chromium/Playwright (.py) suites
│  └─ fixtures/               sample media files the tests load
├─ docs/                      project documentation (single home for all docs)
│  ├─ FOLDER_STRUCTURE.md     this file — layout + rationale + where-X-goes cheat sheet
│  ├─ PHONE_BRIDGE_PROTOCOL.md v3 OTP enrollment, v2 AES-GCM sessions, byte vectors and 3-tier failover
│  ├─ STARTSKIN_SPEC.md       declarative `.startskin` archive format, security limits, exporter & mix-and-match spec
│  ├─ COMMUNITY_SKINS_MANIFEST.json  catalog of the 5 curated community `.startskin` packs (id, palette, filename, SHA-256)
│  ├─ PROGRESS.md             dated changelog — append an entry after every step/fix
│  ├─ RELEASE_CHECKLIST_V1.md v1.0.0 release manifest, SHA-256 hashes, hardware burn-in & website publishing guide
│  ├─ RUN_STEPS.md            step-by-step build/patch instructions
│  ├─ Work.md                 intended team layout / responsibilities (reference)
│  └─ UI.md                   UI-file reference notes (reference)
├─ Files/                     [PROTECTED] user output archives (Backup/Demo/Demo-UI .zip)
├─ .gitignore  package.json  package-lock.json  tsconfig.json  vite.config.ts
└─ node_modules/ dist/ src-tauri/target/   (git-ignored / generated — do not browse or move)
```

---

## What moved, and why (this cleanup)

| Old path | New path | Referencing files updated |
|---|---|---|
| `PROGRESS.md` | `docs/PROGRESS.md` | `git mv` (tracked) |
| `RUN_STEPS.md` | `docs/RUN_STEPS.md` | `git mv` (tracked) |
| `FOLDER_STRUCTURE.md` | `docs/FOLDER_STRUCTURE.md` | untracked move |
| `public/*.js` / `*.css` | `public/{shells,menus,media,tools,surface}/` | `index.html`, `dock.html`, `settings.html`, `src/services/media.ts`, `tests/step9-wheel-math.mjs`, `tests/step13-media-ring.mjs` |
| `public/shell-icons.svg` | `public/icons/shell-icons.svg` | 5 public JS files + 3 React components (`MenuControls.tsx`, `MenuSpecimen.tsx`, `PreviewStage.tsx`) |

**Dropped (verified unreferenced — see stale-path audit):**  
`docs/ARCHITECTURE.md`, `docs/DEVELOPMENT.md`, `docs/FEATURES.md` (0-byte placeholders); root `diag-compression-320.png` (untracked stray screenshot); untracked `.venv/` + `.pytest_cache/`; `src/main.tsx`, `src/app/`, `src/styles/`, `src/features/notch/` (0-byte dead scaffolding); Rust orphans `src-tauri/src/{core,commands,security,services,platform/macos}/` (20 files, no `mod`/`#[path]`/import reaches them).

---

## Intentionally kept in place (do NOT move)

- **`settings.html` stays at the repo root.** It is the Vite `rollupOptions.input`
  entry **and** the Rust `tauri::WebviewUrl::App("settings.html")` target
  (`src-tauri/src/studio.rs:98`). Moving it would break the build input *and* require
  touching Rust.
- **Eight HTML entry pages share the output root.** Vite copies the seven static pages
  from `public/` (`index.html`, `living.html`, `dock.html`, `wallpaper.html`, `widgets.html`,
  `screen-tools.html`, `pin-overlay.html`) and builds the
  root React entry `settings.html` into the same `dist/` directory.
- **`public/cat_sleeping.json` and `public/vendor/lottie.min.js` stay at their exact
  root paths** (`git diff --stat` on both must stay empty). `pets.js`'s
  `fetch("./cat_sleeping.json")` is document-base-relative and stays valid.
- **`src/services/media.ts`** loads `/media/media-panel.css`,
  `/media/media-wheel.js`, `/media/media-panel.js` — kept as absolute root paths.
- **`converter/image_matrix_tests.rs`** stays in `converter/` (wired with
  `#[path]` inside `converter/images.rs`; moving it changes `super` hops).
- **`platform/launcher.rs`** + `platform/windows/launcher.rs` are *live* (declared in
  `platform/mod.rs` and used by `features/notch/controller.rs` and `phone_bridge/`).
- **The website is a separate repo** at `D:\Projects\First Startup Website`
  (`https://github.com/binigami/notch-site`). Nothing here touches it.

---

## `public/` subfolder roles

| Subfolder | Role |
|---|---|
| `shells/` | Bar/dock shell JS + CSS (`notch`, `dock`, `shell-runtime`, `island.css`, `dock.css`) |
| `menus/` | Bar menu + radial wheel JS/CSS (`bar-menu`, `wheel-menu`) |
| `media/` | Media panel + media wheel JS/CSS (`media-panel`, `media-wheel`) |
| `tools/` | Shelf / clipboard / focus / conversion / compression panels (JS + CSS) |
| `surface/` | Shared shell chrome: glass, surface themes, shell motion, living-glass spotlight/sheen, desktop effects, dock skins, live video, pets |
| `icons/` | Shared SVG symbol sheet (`shell-icons.svg`) |
| `vendor/` | Protected third-party assets (`lottie.min.js`) |

The static pages reference assets by sibling-relative paths. The same subfolder prefixes
apply across the seven static pages. Vite resolves the Settings imports.

---

## `src-tauri/src/` — the Rust crate

```
lib.rs          crate root: wires modules + invoke_handler! command registry
main.rs         the `startup` binary (windows_subsystem = windows)
│
├─ settings.rs    central Settings model + load/save/defaults
│  └─ settings/   per-domain field deserializers + validators
│     ├─ clipboard_fields.rs   clipboard vault defaults/bounds
│     ├─ conv.rs              conversion-domain settings
│     ├─ focus_fields.rs      focus timer defaults/deserializers
│     ├─ media_fields.rs      media (surface finish) settings
│     ├─ menu.rs              bar/wheel/menu enums + settings
│     ├─ phone_fields.rs      phone defaults, paired clipboard hotkeys and deserializers
│     ├─ screen_tools_fields.rs screen tools preferences, pin opacity & bounded 12-color swatches
│     ├─ shelf_fields.rs     shelf (Downloads tab, watcher, auto-close) settings
│     ├─ skin_fields.rs      per-surface mix-and-match skin_slots defaults/deserializer
│     ├─ taskbar_fields.rs   Windows 11 taskbar settings defaults, native mode migration and legacy compatibility fields
│     ├─ wallpaper_fields.rs live wallpaper defaults, bounds, and local media path validator
│     └─ widget_fields.rs    desktop widgets defaults, placement clamping, 16 KiB scratchpad & pinned snippets
├─ preferences.rs settings commands, per-window privacy projection and monitor helpers
├─ power_tools.rs Power Utilities settings, shortcut status, timer and shell commands
├─ inline_calc.rs bounded offline math and unit conversions (legacy drawer command retained for compatibility)
├─ link_cleaner.rs HTTP(S) tracking parameter removal for handoffs and Clipboard Vault
├─ pin_overlay.rs  bounded in-memory PNG slots and reference window lifecycle
├─ downloads_tray.rs  on-demand Windows Downloads snapshots and token-validated actions
├─ screen_tools.rs lazy Screen Tools engine (Eyedropper, Pixel Ruler, Markup Snip, OCR, Pin Snip, PNG validation & no-clobber Shelf save)
├─ focus.rs       event-driven Focus / Pomodoro timer state machine + commands
├─ phone_bridge/  zero-cloud Phone Bridge (v3 OTP, v2 AES-256-GCM, DPAPI and 3-tier failover)
│  ├─ mod.rs            targeted snapshots, pairing lifecycle, link inbox and commands
│  ├─ session.rs        five-second pre-auth deadline, encrypted I/O, gallery receipts and failover
│  ├─ session_crypto.rs v3 ECDH-P256 OTP proofs and grant, v2 session authentication and AES-GCM
│  ├─ gallery_store.rs  pending fetches, no-clobber saves and pin-aware 256 MiB reservations
│  ├─ clipboard_vault.rs 20-item / 32 MiB vault, sensitive flags, shared images and ACKs
│  ├─ continuity.rs     session-bound File Beam, source checks, ACK deadline, link and call handling
│  ├─ pairing.rs        DPAPI migration, corrupt backups, OTP lockout and QR payload
│  ├─ protocol.rs       wire message types, sanitizers, cleartext handshake framing
│  ├─ qr.rs             100% offline ISO/IEC 18004 SVG QR generator
│  └─ transport.rs      3-tier Wi-Fi/BT/USB failover & UDP v2 discovery beacon
├─ media.rs       live video / album-art source commands
├─ media_hud/     native GSMTC media HUD and cross-surface IPC (mod.rs, controller.rs, labels.rs, types.rs)
├─ shells.rs      Bar + Dock desktop windows + placement + lifecycle
├─ skins/         declarative `.startskin` skin engine (manifest.rs, archive.rs, builtin.rs, pack_gen.rs, mod.rs)
├─ wallpaper.rs   lazy Live Wallpaper engine, narrow asset scoping, auto-pause policy & commands
├─ widgets.rs     lazy single-WebView Desktop Widgets engine, hit-testing, scratchpad & commands
├─ living.rs      Adaptive windows, IPC, joined Explorer mutation worker and same-executable --taskbar-watchdog handshake
├─ taskbar.rs     Shutdown gate, recovery journal, native alignment and auto-hide, atomic adaptive reset and retired IPC compatibility
├─ shelf.rs       File Shelf, gallery admission, staging outcomes, merge-to-PDF and drag in/out
├─ guest_drop.rs  Opt-in ten-minute LAN guest uploads to File Shelf
├─ clipboard.rs   Clipboard Vault (session-scoped — no disk persistence)
├─ safe_mode.rs   Screen-Share Safe Mode flag (privacy:changed; hides previews / pauses wallpaper)
├─ usage_receipt.rs anonymous weekly activity receipts (Converted/Beamed/Links/Ocr/Paused/Stripped)
├─ studio.rs      power/perf runtime, Settings launch and shared serialized dynamic WebView factory
├─ tray.rs        system-tray menu (Windows)
├─ compression/   non-destructive compression backend (+ office.rs DOCX/PPTX/XLSX)
├─ conversion/    media/file conversion pipeline (engines, queue, history)
├─ converter/     image + office inspect & convert core (42 image routes)
│  └─ pdf_ops.rs  lopdf split/merge (page-extract + multi-file → PDF, byte-verified roundtrip)
├─ features/notch/ notch geometry + behavior + native controller
└─ platform/      OS abstraction
   ├─ windows/  ★ ALL Windows-only Win32/COM/OLE calls live here (no where else)
   │              (adb.rs, audio_mixer.rs, audio_output.rs, autostart.rs, bluetooth.rs, crypto.rs,
   │               deep_link.rs, dialog.rs, engine_child.rs, engine_install.rs, health.rs, living_host.rs,
   │               launcher.rs, media_sessions.rs, net.rs, ocr.rs (offline WinRT recognition), pc_notifications.rs,
   │               phone_hotkeys.rs, power_tools_host.rs, screen_tools.rs, storage.rs, taskbar_host.rs, transfer.rs, wallpaper_host.rs, watchers.rs, widgets_host.rs, window.rs)
   │              living_host.rs owns Explorer visibility, watchdog monitoring, palette, apps, DWM thumbnails, hardware and hotkeys.
   │              taskbar_host.rs verifies Explorer restoration, applies glass to app windows and handles Windows alignment and AppBar preferences. deep_link.rs owns per-user protocol registration and validated single-instance handoff.
   │              crypto.rs owns CNG/DPAPI. transfer.rs handles clipboard preservation.
   │              pc_notifications.rs owns UI Automation. adb.rs and net.rs isolate transport helpers.
   └─ power_tier.rs  engine_install.rs  dialog.rs  storage.rs  engine_child.rs  deep_link.rs
                          launcher.rs
```

**Rule:** any new Win32/COM/OLE call goes in `platform/windows/`. Cross-platform
`platform/*.rs` (outside `windows/`) must stay free of Windows-only API calls.

**Orphan scaffolding removed in this cleanup** (verified unreachable from any mod tree): `core/`, `commands/`, `security/`, `services/`, `platform/macos/`.

---

## `tests/`

- **Geometry (Node, `node` directly):** `step9-wheel-math.mjs`, `step13-media-ring.mjs`.
- **Browser (Chromium + Playwright):** `step82/step9/step10/step10-shells/step101-*/step11-*/step12-*/step13-media-ui/step14-ui/step15-focus-motion/step16-phone-focus/step18-continuity/step20-skins/step21-wallpaper/step22-widgets/step23-taskbar/step24-screen-mixer/reliability_browser.py`.
- **`vectors/phone_bridge_v2.json`** — pinned protocol interoperability fixtures.
- **`fixtures/`** — sample media the suites load.
- Convention: `stepNN-*.py` (browser) / `stepNN-*.mjs` (geometry).

---

## Where does a new X go? (cheat sheet)

| You are adding… | Put it in… | Also touch… |
|---|---|---|
| A new **Tauri command** | the module that owns its domain (e.g. `media_hud/`, `shelf.rs`, `clipboard.rs`) | `lib.rs` → `invoke_handler![…]`; add a `src/services/*.ts` wrapper; add a `tests/stepNN-*.py` case |
| A new **Windows-only OS call** | `src-tauri/src/platform/windows/` | register in `platform/windows/mod.rs`; never cross-platform `platform/*.rs` |
| A new **settings field / default** | `src-tauri/src/settings.rs` (field + default) + `src-tauri/src/settings/<domain>.rs` | `settings/` submodule; a `settings_*` test in `settings.rs` |
| A new **shell (bar/dock) UI behaviour** | a new `public/*.js` (+ `.css`), mounted into `index.html`/`dock.html` | keep in `public/` subfolders; reference by subfolder path |
| A new **Settings UI panel** | `src/features/settings/components/<X>Features.tsx` | a `src/services/` wrapper if it calls Rust; register the row in `Sidebar`/`SettingsApp` |
| A new **compression/conversion type** | `src-tauri/src/compression/` or `…/conversion/` | a `mod` line in that folder's `mod.rs`; a test fixture in `tests/fixtures/` |
| A new **test** | `tests/stepNN-*.py` (browser) or `stepNN-*.mjs` (geometry) | document pass/total in `docs/PROGRESS.md` |

---

## Protected / generated / never-move

- `public/cat_sleeping.json`, `public/vendor/lottie.min.js` — **byte-identical**; their `git diff --stat` must stay empty.
- `Files/` (`Backup.zip`, `Demo.zip`, `Demo-UI.zip`) — user output archives; **never touch or delete**.
- `.env` (or secrets), `node_modules/`, `dist/`, `src-tauri/gen/`, `src-tauri/target/` — generated/secret; don't browse or move.
- `settings.html` (root) — see "Intentionally kept in place".
- All Windows-only OS calls under `src-tauri/src/platform/windows/`.

---

## Standing maintenance rules (also in `CLAUDE.md` / `AGENTS.md`)

1. Read this file **before** creating/moving/renaming any file; follow it strictly.
2. Update this file **in the same task** whenever anything is added/moved/renamed/deleted.
3. **Zero-breakage rule:** update *every* reference to a moved/renamed file across the
   whole repo in the same task, run a stale-path grep to confirm `0` leftovers, and
   re-run build/tests to confirm nothing broke.
4. Append a dated entry to `docs/PROGRESS.md` after every completed step or bug fix.
5. Keep all caches/temp off `C:`; keep Windows-only OS calls under
   `src-tauri/src/platform/windows/`; never modify protected assets; never touch
   `.env`/`Files/`/the website repo; never add AI/assistant names or co-author trailers.

- `tests/step23-taskbar.py` checks adaptive Settings changes, native recovery commands, Skin slots and utilities. `tests/step34-living.py` checks layouts, live options, Start, hub, Quick Settings, switcher and Clipboard with simulated IPC. Both support a staged production build through `GLASS_DIST`.
- `tests/step32a-privacy-clipboard.py` checks privacy and clipboard behavior on the notch and Dock.
