# Start Up Notch

A Tauri 2 desktop app that paints a transparent always-on-top notch on Windows 11, with a
floating dock, native media controls, Focus timer, zero-cloud Android Phone Bridge, file
shelf, clipboard vault, local file conversion, and non-destructive compression. Built with
**Rust + Tauri 2 + React 19 + TypeScript**.

## What this is

- **Notch & Dock** — transparent always-on-top shell windows (`public/` static pages).
- **Media** — album art, progress bar, volume, source-app badging, loop/shuffle, output
  switching via native Windows media sessions (GSMTC).
- **Focus & Phone Bridge** — Pomodoro timer and zero-cloud encrypted Android companion
  bridge (Wi-Fi / Hotspot / Bluetooth / USB failover).
- **File Shelf / Clipboard Vault** — drag-in/drag-out shelf and session-scoped clipboard
  vault.
- **Conversion & Compression** — local offline image/office/media conversion and
  non-destructive DOCX/PPTX/XLSX/PDF/image compression.
- **Settings** — React Studio panel (`settings.html`) wired into Rust via Tauri IPC.

## Quick start (Windows 11)

### 1. Prerequisites

- **Windows 11** (ordinary non-admin PowerShell — the app must run at the same privilege
  level as Explorer for drag-and-drop)
- **Node.js 22.12+ or 24 LTS** (with `npm`)
- **Rust & Cargo** (`rustup` with `clippy`: `rustup component add clippy`)
- **Visual Studio C++ Build Tools** with the Windows 11 SDK
- **Microsoft Edge WebView2 Runtime** (preinstalled on Windows 11)
- *(Optional, for browser UI tests)* **Python 3.11+** with `playwright` and Chromium

### 2. Install & Build

Run from the repository root:

```powershell
npm install
npm run build               # builds frontend -> dist/
cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
```

For an optimized release binary:

```powershell
cargo build --release --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
```

To build the per-user Windows NSIS installer (zero UAC prompt, requires NSIS `makensis.exe`
on `PATH` or installed via Tauri bundler):

```powershell
npx tauri build --bundles nsis -- --locked
```

### 3. Verify

```powershell
npm run typecheck           # tsc --noEmit
npm run build
node tests/step9-wheel-math.mjs
node tests/step13-media-ring.mjs
cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib
cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings
```

Run the Playwright Chromium suites under `tests/` one at a time (never concurrently with a
Cargo build). See `docs/RUN_STEPS.md`.

### Optional: Off-`C:` Cache Overrides

If your `C:` drive has limited free space, you can optionally point Cargo, Rustup, npm, and
temp directories to secondary drives before running build commands:

```powershell
$env:RUSTUP_HOME = 'E:\Software\rustup'
$env:CARGO_HOME = 'E:\Software\cargo'
$env:CARGO_TARGET_DIR = 'D:\Caches\cargo-target'
$env:npm_config_cache = 'D:\Caches\npm-cache'
$env:TEMP = 'D:\Caches\tmp'
$env:TMP = 'D:\Caches\tmp'
```

## Project documentation

- `docs/FOLDER_STRUCTURE.md` — how everything is laid out, what goes where, and the
  "Where does a new X go?" cheat sheet.
- `docs/PROGRESS.md` — dated changelog of completed steps and fixes.
- `docs/RUN_STEPS.md` — step-by-step build, test, release, and smoke-check guide.
- `docs/PHONE_BRIDGE_PROTOCOL.md` — zero-cloud Phone Bridge v2 (AES-256-GCM) wire protocol.
- `docs/Work.md` — intended team layout & frontend/backend responsibilities.
- `docs/UI.md` — UI-file reference notes.

## Constraints (read before editing)

- Zero `SetWindowRgn`, zero WebGL/WebGPU, zero external CDNs.
- Strict production CSP: `script-src 'self'`, `img-src 'self' data:`.
- Windows-only OS calls live under `src-tauri/src/platform/windows/`.
- `public/cat_sleeping.json` and `public/vendor/lottie.min.js` stay byte-identical.
- No AI/assistant names or co-author trailers anywhere.
- When moving/renaming any file, update every reference across the whole repo, run a
  stale-path grep, and re-verify builds/tests pass. See `docs/FOLDER_STRUCTURE.md`.
