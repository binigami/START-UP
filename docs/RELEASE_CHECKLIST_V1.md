# Start Up Notch — v1.0.0 Release Checklist & Manifest

**Release version:** `1.0.0`  
**Build date:** `2026-12-23`  
**Branch:** `dev/notch-tray-fixes`  
**Target platform:** Windows 11 (`x86_64-pc-windows-msvc`, Per-User NSIS)

---

## 1. Release Artifacts & SHA-256 Checksums

| Artifact | Path | Size (Bytes) | Size (MiB) | SHA-256 |
|---|---|---:|---:|---|
| Release Executable | `D:\Caches\cargo-target\release\startup.exe` | `15,570,944` | `14.85 MiB` | `D4DF88B81BAACE90F325FE4D473DDB5BBF0D5C49E7DEBFB9C1F14A99000BDED6` |
| Per-User NSIS Installer | `D:\Caches\cargo-target\release\bundle\nsis\Start Up Notch_1.0.0_x64-setup.exe` | `3,992,925` | `3.81 MiB` | `7ECE1E773657CD3A99D9DCEAEBE7ECB22C32FFF1DBC98985BA419BF32FE6D594` |

Verify locally in PowerShell before publishing:

```powershell
Get-FileHash 'D:\Caches\cargo-target\release\startup.exe' -Algorithm SHA256
Get-FileHash 'D:\Caches\cargo-target\release\bundle\nsis\Start Up Notch_1.0.0_x64-setup.exe' -Algorithm SHA256
```

---

## 2. Packaging & Runtime Profile

- **Version sync:** `1.0.0` across `package.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` (root `startup` package only, zero new crates), and `src-tauri/tauri.conf.json`.
- **Release profile (`src-tauri/Cargo.toml`):** `opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `panic = "unwind"` (preserves the native taskbar panic-restore hook, `Drop` guards, and OLE drag thread `join()` recovery in Release builds).
- **Console suppression (`src-tauri/src/main.rs`):** `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` ensures zero console flash on launch.
- **Per-User NSIS installer (`src-tauri/tauri.conf.json`):**
  - `installMode: "currentUser"` (installs under `%LocalAppData%\Programs\Start Up Notch` with zero UAC elevation).
  - `webviewInstallMode: { "type": "downloadBootstrapper" }` (keeps the installer compact at `3.81 MiB` while automatically installing WebView2 Runtime if absent).
  - `compression: "lzma"`, `displayLanguageSelector: false`, `startMenuFolder: "Start Up Notch"`.
  - **Uninstall hygiene (`src-tauri/nsis/hooks.nsh`):** `NSIS_HOOK_POSTUNINSTALL` deletes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\StartUpNotch` if present, leaving zero orphan startup entries.
- **Icons (`src-tauri/icons/`):** Multi-resolution `icon.ico` (`16`, `24`, `32`, `48`, `64`, `128`, `256` px) and `256x256` `icon.png`.
- **Security invariants:** Zero `SetWindowRgn`, zero WebGL/WebGPU, zero external CDNs (`94/94` local `dist/` HTML references verified), strict production CSP (`script-src 'self'`, `img-src 'self' data:`), `WS_EX_TOOLWINDOW`, DWM/layered transparency, Windows APIs isolated under `src-tauri/src/platform/windows/`.

---

## 3. Automated Pre-Release Verification

- `npm run typecheck`: PASS
- `npm run build` (`483` modules) + CSP & `dist/` local asset check: PASS (`8` HTML pages, `94` local refs, `0` external CDNs, `0` missing)
- Node geometry tests: `step9-wheel-math.mjs` (`5/5` PASS), `step13-media-ring.mjs` (PASS)
- Chromium Playwright suites (sequential, production CSP): `23/23` PASS (`0` console/page errors)
- `cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib`: `248` passed, `0` failed, `1` ignored
- `cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings`: PASS (`0` warnings)
- `npx tauri build --bundles nsis -- --locked`: PASS (`startup.exe` + `Start Up Notch_1.0.0_x64-setup.exe`)

---

## 4. Hardware Burn-In Checklist (Live Windows 11)

Complete these live checks on a physical Windows 11 machine before public release:

1. **Per-User NSIS Install & Clean Uninstall Failsafe**
   - [ ] Run `Start Up Notch_1.0.0_x64-setup.exe` on a standard Windows 11 user account; confirm zero UAC prompt and installation into `%LocalAppData%\Programs\`.
   - [ ] Confirm crisp icon rendering in the installer wizard, Start Menu (`Start Up Notch`), Task Manager, and System Tray.
   - [ ] Launch the app and confirm zero console window flash.
   - [ ] Enable **Start with Windows** in Settings, verify `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\StartUpNotch` is written with the quoted installed path.
   - [ ] Quit from the tray, run the uninstaller from Windows Settings -> Installed Apps, and confirm `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\StartUpNotch` is automatically removed by `NSIS_HOOK_POSTUNINSTALL`.
2. **8 GB RAM / Integrated GPU Performance Burn-In**
   - [ ] Measure Task Manager idle CPU (`<0.5%`) and Notch-only idle WebView2 RAM (`<150 MiB`) and renderer process count.
   - [ ] Verify smooth 60 FPS Notch hover open and 200 ms retract / interruptible reopen.
   - [ ] Confirm disabled lazy surfaces own no active resources, no replacement taskbar or Start window is created, and occluded Wallpaper/Widgets suspend and resume cleanly.
3. **125%–200% DPI & Multi-Monitor Scaling**
   - [ ] Test at `100%`, `125%`, `150%`, and `200%` display scaling (including mixed-DPI secondary displays).
   - [ ] Verify Notch placement, Floating Dock radial wheel bounds, Desktop Widgets drag/snap, Taskbar Island (`96 <-> 268 DIP`), Start Drawer, and Screen Tools (Eyedropper 9x9 loupe, Pixel Ruler, Markup Snip).
4. **Live PC <-> Android Phone Bridge (ECDH-P256 OTP v3)**
   - [ ] Open Settings -> Phone Bridge, generate offline SVG QR code, and pair with the Android companion app using ECDH-P256 OTP v3 enrollment.
   - [ ] Verify v2 AES-256-GCM encrypted session, shared clipboard sync, File Beam transfer, link handoff, caller ID capsule, and 3-tier Wi-Fi / Bluetooth / USB failover.
5. **Native Taskbar Hide/Restore Failsafe**
   - [ ] Enable Floating Island Taskbar with native taskbar hidden; verify instant restoration via Tray **Restore Native Taskbar**, Settings toggle, Quit, and crash-recovery marker on relaunch.

---

## 5. Publishing to the Website (`D:\Projects\First Startup Website`)

Once hardware burn-in passes, copy the verified v1.0.0 Windows installer and signed Android companion APK into the separate website repository:

```powershell
# 1. Copy the Windows NSIS installer into the website downloads directory
Copy-Item `
  'D:\Caches\cargo-target\release\bundle\nsis\Start Up Notch_1.0.0_x64-setup.exe' `
  'D:\Projects\First Startup Website\public\downloads\StartUpNotch-1.0.0-x64-setup.exe'

# 2. Copy the release Android companion APK alongside it (from D:\Projects\StartUpCompanion)
Copy-Item `
  'D:\Projects\StartUpCompanion\app\build\outputs\apk\release\app-release.apk' `
  'D:\Projects\First Startup Website\public\downloads\StartUpCompanion-1.0.0.apk'

# 3. Verify published SHA-256 hashes match this manifest before deploying the website
Get-FileHash 'D:\Projects\First Startup Website\public\downloads\*' -Algorithm SHA256
```

Update the website download links and published SHA-256 checksums in `D:\Projects\First Startup Website` to point to the `1.0.0` filenames before deploying.
