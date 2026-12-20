# Start Up Notch

A Tauri 2 desktop app that paints a transparent always-on-top notch on Windows, with a
floating dock, native media controls, a file shelf, a clipboard vault, and office
compression. Built with **Rust + Tauri 2 + React 19 + TypeScript**.

## What this is

- **Notch & Dock** — transparent always-on-top shell windows (`public/` static pages).
- **Media** — album art, progress bar, volume, source-app badging, loop/shuffle, output
  switching via native Windows media sessions.
- **File Shelf / Clipboard Vault** — persistent metadata stores with drag-in/drag-out.
- **Compression** — pure-Rust DOCX/PPTX/XLSX raster-part rewriting, non-destructive.
- **Settings** — React panel (`settings.html`) wiring into Rust via Tauri IPC.

## Quick start

### 1. Prerequisites (keep caches/temp off `C:`)
```
Path=E:\Software\cargo\bin;...
RUSTUP_HOME=E:\Software\rustup
CARGO_HOME=E:\Software\cargo
CARGO_TARGET_DIR=D:\Caches\cargo-target
npm_config_cache=D:\Caches\npm-cache
TEMP=TMP=D:\Caches\tmp
```

### 2. Build
```powershell
Set-Location -LiteralPath 'D:\Projects\First Startup'
npm install
npm run build               # frontend -> dist/
cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
# startup.exe -> D:\Caches\cargo-target\debug\startup.exe
```

### 3. Verify
```powershell
npm run typecheck           # tsc --noEmit
npm run build
cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib
cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings
```

Run the browser/Node test suites under `tests/` one at a time (never during a Cargo
build). See `docs/RUN_STEPS.md`.

## Project documentation

- `docs/FOLDER_STRUCTURE.md` — how everything is laid out, what goes where, and the
  "Where does a new X go?" cheat sheet.
- `docs/PROGRESS.md` — dated changelog of completed steps and fixes.
- `docs/RUN_STEPS.md` — step-by-step build / patch instructions.
- `docs/Work.md` — intended team layout & frontend/backend responsibilities.
- `docs/UI.md` — UI-file reference notes.

## Separate website

The marketing/documentation website lives in its own repo:
`D:\Projects\First Startup Website` → `https://github.com/binigami/notch-site`.
Nothing in this repo is part of it; do not touch that folder from here.

## Constraints (read before editing)

- Zero `SetWindowRgn`, zero WebGL/WebGPU, zero external CDNs.
- Strict production CSP: `script-src 'self'`, `img-src 'self' data:`.
- Windows-only OS calls live under `src-tauri/src/platform/windows/`.
- `public/cat_sleeping.json` and `public/vendor/lottie.min.js` stay byte-identical.
- No AI/assistant names or co-author trailers anywhere.
- When moving/renaming any file, update every reference across the whole repo, run a
  stale-path grep, and re-verify builds/tests pass. See the zero-breakage rule in
  `CLAUDE.md` / `AGENTS.md` and `docs/FOLDER_STRUCTURE.md`.