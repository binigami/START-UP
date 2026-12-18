# Step 8.1: Dock skins and local video

Apply this ZIP over the verified Step 8 `dev/notch-tray-fixes` checkout. It adds the two Dock designs, a clearly disabled Custom Skin marketplace placeholder, and a local Live Video surface. No wallpaper, franchise image, sample video, marketplace, or radial wheel is included. The original sleeping cat and Lottie player are unchanged.

## 1. Extract and refresh timestamps

Open Windows PowerShell in your normal development setup. You need the existing x64 MSVC Rust toolchain (cloud checks used Rust/Cargo 1.100.1), Visual Studio Build Tools (**Desktop development with C++** plus Windows SDK), Edge WebView2, and Node.js 22.12+ with npm. Quit any running copy from the tray before extracting. If the ZIP is not in Downloads, change only the `$zip` line.

```powershell
Set-Location -LiteralPath 'D:\Projects\First Startup'
$env:Path = "E:\Software\cargo\bin;$env:Path"
$env:CARGO_TARGET_DIR = 'D:\Caches\cargo-target'

$zip = Join-Path $HOME 'Downloads\patch_step8_1_omnitrix_pokeball_livevideo.zip'
if (-not (Test-Path -LiteralPath $zip -PathType Leaf)) { throw "ZIP not found: $zip" }
Expand-Archive -LiteralPath $zip -DestinationPath (Get-Location).Path -Force

# Refresh only the paths updated by this patch, for a reused Cargo cache.
Add-Type -AssemblyName System.IO.Compression.FileSystem
$patch = [IO.Compression.ZipFile]::OpenRead($zip)
try {
  $now = [DateTime]::UtcNow
  foreach ($entry in $patch.Entries) {
    if ($entry.Name) {
      $path = Join-Path (Get-Location).Path $entry.FullName
      (Get-Item -LiteralPath $path -ErrorAction Stop).LastWriteTimeUtc = $now
    }
  }
} finally { $patch.Dispose() }
```

## 2. Build, test and run

Use the same PowerShell window. Stop if a command fails so the next command does not accidentally run old output.

```powershell
# Only needed if Step 8’s installed dependencies are absent.
if (-not (Test-Path -LiteralPath .\node_modules\.bin\vite.cmd)) { npm.cmd ci }
npm.cmd run typecheck
npm.cmd run build
Get-ChildItem -Recurse -File .\dist | Select-Object FullName

cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib
cargo run --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
```

Direct Cargo invocation does **not** run Vite for you. Run `npm.cmd run build` again after changing the frontend. Keep both lockfiles; don't regenerate them to work around a build error. Vite writes to `dist/` and Cargo writes to `D:\Caches\cargo-target`. First-time dependency installation may need internet; the compiled app uses local assets only and does not need Vite, Node, or a CDN at runtime.

To work on React Settings with hot reload instead, quit the embedded run and run `npm.cmd run tauri dev`. This starts Vite on port 1420; don't start a second copy. Open Settings from the tray. For a browser-only preview, `npm.cmd run dev` serves `/`, `/dock.html`, and `/settings.html`; browser previews don't move native windows or write the Windows config.

## 3. Try the new options on Windows 11

1. In **Settings → Floating Dock → Dock Skin**, choose **Omnitrix** or **Poké Orb**. Check hover and click on the desktop Dock, not just in the preview. The watch ring is a noninteractive visual preview, not a wheel. Right-click still opens the Step 8 Dock menu, and drag/snap should still work.
2. Under **Notch / Island → Glass theme / Surface**, choose **Custom Skin**. The dark fallback applies immediately; the website and import are clearly marked as not available. The same choice is available in **Floating Dock → Dock Glass Theme** when matching is off.
3. Select **Live Video** and choose a local `.mp4` or `.webm` you own. Start with a short MP4 with H.264 or a WebM with VP8/VP9. Expand the Bar: the video should loop silently behind the clock. Collapse it: it should stop playing and the rim should retain the sampled tint. The matching Dock uses the tint but never loops the video. When matching is off, choosing its own Live Video theme still uses the one shared clip.
4. Try a second clip, cancelling the picker, **Clear video**, and a restart. A cleared or undecodable clip shows the Live Video fallback tint instead. Test Battery, Reduce Motion, hide/show and tray-only recovery. A plain browser preview cannot open the desktop picker.
5. Recheck the sleeping cat, the original skins and other surfaces, 100%/125%/150% strip hover, Edge click-through, DWM transparency, and absence from Alt+Tab and the taskbar. On Windows, the embedded Cargo run is the reference for file picking and video playback.

### Where the clip is stored

Settings saves the original path and an internal cache reference in JSON. The app plays a local copy under `%LOCALAPPDATA%\com.startup.notch\live-video` (one active clip, up to 512 MiB). It leaves the original untouched and never uploads it. The desktop grants the WebView access only to that copy. **Clear video** revokes access and removes the copy; if Windows still has it open, cleanup is deferred. Network paths are not supported.

## Verification on the cloud computer

- **Build:** TypeScript and the production Vite build passed. `dist/` includes the updated Dock and Settings plus the local video renderer; the sleeping-cat data and bundled Lottie player are byte-for-byte unchanged. The npm lockfile is unchanged. The included Cargo lockfile adds the range-request dependency required by Tauri’s file asset protocol.
- **Chromium:** Inspected both new skins, the Custom Skin placeholder and Live Video at **960 × 650** and **820 × 540**, with zero CSP or console errors in the verified runs. With a simulated Tauri bridge and local media responses, also checked actual H.264 MP4 and WebM playback, muted looping, reduction/visibility pause, tint-only Dock, corrupt-file fallback, and same-name reselection.
- **Rust:** The Linux-host `cargo test --locked` suite passed **18 tests**, including Step 8 migration, the new enum values, path validation, and a copy that preserves the previous import on failure. The Windows x64 Cargo cross-check passed. The Windows picker, actual WebView2 asset transport, and DWM/Alt+Tab behavior still need the Windows 11 smoke checks above.
