# Step 12 · Preview motion and faster compression

Apply this source overlay over the verified **Step 11** desktop project on `dev/notch-tray-fixes`. It is not a website update or an installer. Originals and existing conversions are never overwritten by Compress.

## 1. Back up and apply the patch

Quit START-UP from the tray, back up or commit any local changes, and put `patch_step12_preview_parity_and_fast_compress.zip` in Downloads. Open **ordinary PowerShell, not as administrator**. Start-up must run at the same permission level as Explorer for drag-and-drop.

```powershell
Set-Location -LiteralPath 'D:\Projects\First Startup'
$env:Path = "E:\Software\cargo\bin;$env:Path"
$env:CARGO_TARGET_DIR = 'D:\Caches\cargo-target'
git branch --show-current
git status --short

# Optional: verify the original Step 11 ZIP if you still have it.
$previous = Join-Path $HOME 'Downloads\patch_step11_compression_and_animations.zip'
if (Test-Path -LiteralPath $previous -PathType Leaf) {
  $sha = (Get-FileHash -LiteralPath $previous -Algorithm SHA256).Hash
  if ($sha -ne 'AB19777929E2B2A245D54FE8EF9C7C82BA1B5E9D2947DAFFA98FC3B76247B6F1') {
    throw 'The archived Step 11 base does not match. Stop and verify your checkout.'
  }
}
$zip = Join-Path $HOME 'Downloads\patch_step12_preview_parity_and_fast_compress.zip'
if (-not (Test-Path -LiteralPath $zip -PathType Leaf)) { throw "Missing ZIP: $zip" }
if ((Read-Host 'Apply to the backed-up Step 11 desktop project? Type YES') -cne 'YES') {
  throw 'Cancelled without extracting.'
}
Expand-Archive -LiteralPath $zip -DestinationPath (Get-Location).Path -Force

# Refresh only the files in this overlay so your Cargo cache notices changed assets.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [IO.Compression.ZipFile]::OpenRead($zip)
try {
  $now = [DateTime]::UtcNow
  foreach ($entry in $archive.Entries) {
    if ($entry.Name) {
      $file = Join-Path (Get-Location).Path $entry.FullName
      if ([IO.File]::Exists($file)) { [IO.File]::SetLastWriteTimeUtc($file, $now) }
    }
  }
} finally { $archive.Dispose() }
```

## 2. Build, test and launch

Prerequisites: Node.js 22.12+ or 24 LTS with npm, Rust/Cargo, Visual Studio C++ build tools with Windows SDK, and the Edge WebView2 Runtime. Run the following lines one at a time. Stop if one fails. The first dependency restore may use the internet. The app doesn't fetch anything when launched or idle; existing optional-engine installation still requires an explicit action.

```powershell
rustc --version
cargo --version
node --version
npm.cmd ci
npm.cmd run typecheck
npm.cmd run build
node tests/step9-wheel-math.mjs
cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol
cargo clippy --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --all-targets -- -D warnings
cargo build --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
cargo run --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
```

If Clippy isn't installed and you use rustup, run `rustup component add clippy` and retry. The last command stays open until **Quit** in the tray. npm writes `node_modules\`, Vite writes `dist\`, and Cargo uses `D:\Caches\cargo-target` from above. These folders and external engine packages are not in the ZIP.

For realistic speed testing, quit the debug instance from the tray first, then run the optimized build. The first release build will take longer to compile; don't count that time as compression time.

```powershell
cargo run --release --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
```

To rerun just the Windows history regression:

```powershell
cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib conversion::history::tests::duplicate_toggle_and_format_switch_preserve_real_output_history -- --exact
```

For the optional browser tests, install the Playwright Chromium harness once, then run the parity, inline-notice and retained Step 11 regressions after building. They use local production pages and a simulated Tauri bridge, not a native Windows tray/Explorer session.

```powershell
py -m pip install playwright
py -m playwright install chromium
py tests/step12-motion.py
py tests/step12-inline.py
py tests/step11-motion.py
py tests/step11-compression-ui.py
```

## 3. Windows 11 smoke checks

1. **Start at 150% display scaling.** In Settings, compare the live Notch and Island against **Desktop Simulator → S / 01**, and the Floating Dock against the **S / 02** orb and **Preview Menu**. The radial wheel and the right-click list are different menus. Try the orb near every edge and corner. The wheel should glide within the transparent frame, stay inside the work area, and return to the same resting position without a white flash or jump. Repeat at 100%, 125%, 200%, and with a secondary monitor left of the primary if available. Try opening, closing, Escape, repeated clicks and both normal and reduced motion.
2. **Check the transparent edges.** Try clicking Edge tabs and dragging a file where the frame is empty. The frame must never steal those clicks or drops. Try the slim hover strip, Alt+Tab, and tray Show/Hide/Quit. Try Auto on AC and battery, then Modern, Standard and Legacy; Legacy should still animate core interactions unless reduced or instant motion is intentionally selected. Check Quick shell styles and 300/500/1000 ms surface fades.
3. **Compress from Explorer.** With a normal, non-admin Explorer window, drop a photo-heavy PDF, JPEG, PNG and short MP4 on **Compress**. Enter **2.53 MB** (2,530,000 bytes in the app) when the size is available, then select **Compress**. The picker should disappear immediately. The shell should show local stages, elapsed time and a percentage only when measurable. The last stage checks the result before publishing. Measure picker scan and press-to-notice separately; compare size and integrity with the original. For PDF, verify all pages and selectable text; for image, check transparency/orientation; for MP4, verify playback and any audio/subtitle tracks.
4. **Read the inline notice.** Success and already-optimized notices disappear after 3.5 seconds of unhovered time; a closest-safe-size or error notice gets 5 seconds. Hover to pause, then move away and confirm the countdown resumes. **Open** and **Folder** should work on a saved result. No closable result dialog should remain. If the safe floor exceeds the target, expect the actual size and requested target, not a success claim that it hit the target.
5. **Cancel and check recovery.** Cancel during scanning, Verify/Checking integrity or a longer FFmpeg encode. Verify the source is unchanged and no partial file remains after the active step exits. A single bounded codec call may finish before it can return control. Test an already-optimized PNG, a too-low target, a signed/encrypted PDF, and history/retry with duplicates allowed and disallowed. If FFmpeg is missing, verify Engine Manager queues but never auto-installs. Quit the app after testing.

Compression is local. It does not upload files, remove PDF content or drop media tracks to meet a target. Complex inputs may only get smaller to a safe floor or cannot be reduced safely. If you have the exact file that previously took five minutes, retest it using the release command and note file type, target, stage, elapsed time and saved size. Benchmark and cross-build results are in the separate verification report; neither replaces this native Windows smoke test.
