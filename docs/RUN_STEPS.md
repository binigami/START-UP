# Build, Test & Smoke-Check Guide — Start Up Notch

Standard Windows 11 contributor workflow from a clean repository checkout. Everything runs
out of the repository root on a normal `C:`-only Windows 11 machine.

Open **ordinary PowerShell (not as administrator)** — Start Up Notch must run at the same
privilege level as Windows Explorer for drag-and-drop to work.

---

## 1. Prerequisites

- **Node.js 22.12+ or 24 LTS** (`node --version`, `npm --version`)
- **Rust / Cargo** (`rustc --version`, `cargo --version`, plus `rustup component add clippy`)
- **Visual Studio C++ Build Tools** with Windows 11 SDK
- **Microsoft Edge WebView2 Runtime** (built into Windows 11)
- *(Optional, for Chromium UI suites)* **Python 3.11+** with Playwright:
  ```powershell
  py -m pip install playwright
  py -m playwright install chromium
  ```

---

## 2. Install, Build & Verify

Run from the repository root:

```powershell
npm ci
npm run typecheck
npm run build
node tests/step9-wheel-math.mjs
node tests/step13-media-ring.mjs
cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib
cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings
```

### Debug & Release Binaries

```powershell
# Debug binary
cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup

# Optimized Release binary (lean native build: opt-level="s", thin LTO, strip=true)
cargo build --release --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
```

### Per-User Windows NSIS Installer (Zero UAC Prompt)

`src-tauri/tauri.conf.json` configures `bundle.windows.nsis.installMode = "currentUser"`.
With NSIS (`makensis.exe`) installed, build the installer with:

```powershell
npx tauri build --bundles nsis -- --locked
```

### Browser Regression Suites (Playwright Chromium)

Run browser suites **one at a time**, never concurrently with a Cargo build. They serve the
local `dist/` build over loopback with a simulated Tauri bridge and zero external network
access:

```powershell
py tests/step101-settings.py
py tests/step16-phone-focus.py
py tests/step18-continuity.py
```

---

## 3. Optional: Off-`C:` Cache Overrides

If your `C:` drive has limited space, set these environment variables in your shell before
building so Cargo, Rustup, npm, and temp files stay on secondary drives:

```powershell
$env:RUSTUP_HOME = 'E:\Software\rustup'
$env:CARGO_HOME = 'E:\Software\cargo'
$env:CARGO_TARGET_DIR = 'D:\Caches\cargo-target'
$env:npm_config_cache = 'D:\Caches\npm-cache'
$env:TEMP = 'D:\Caches\tmp'
$env:TMP = 'D:\Caches\tmp'
```

---

## 4. Windows 11 Live Smoke Checks

1. **Shells & DPI scaling (100% / 125% / 150% / 200%).** Verify the Notch / Island and
   Floating Dock sit cleanly in the work area without stealing clicks on transparent margins,
   and stay hidden from `Alt+Tab` (`WS_EX_TOOLWINDOW`).
2. **Start with Windows (Settings → Motion & System).** Toggle **Start with Windows** on,
   confirm `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` contains `"StartUpNotch"`
   with the quoted `startup.exe` path, then toggle off and confirm the value is removed.
3. **Media HUD, Focus & Phone Bridge.** Check live media playback controls, Focus timer,
   and Settings → Features → Phone Bridge 2-step onboarding (Step 1 Companion download QR +
   "Already installed" toggle → Step 2 local pairing QR & 6-digit code).
4. **Drag-and-drop Shelf / Convert / Compress.** From a non-admin Explorer window, drop
   images, PDFs, or Office files onto the Notch/Dock and verify non-destructive outputs.
5. **Tray lifecycle.** Confirm tray Show/Hide/Settings/Quit all respond cleanly and quit
   leaves no stray child processes.
