# Step 4: Windows 11 transparent notch and click-through

Apply this **overlay** to `dev/notch-tray-fixes`: the partner's `3248400` source with `patch_step3_tray_fixes.zip` already applied. It is not a full project and does not target the React rebuild. Nothing in `Files/` or `src/` is replaced. The HTML, CSS, cat JSON and Lottie player are unchanged.

## 1. Apply and launch

1. **Quit** the existing notch from its tray menu. Commit/back up any uncommitted edits before overwriting matching files. Save this ZIP to Downloads.
2. Open **PowerShell** and paste:

```powershell
Set-Location -LiteralPath 'D:\Projects\First Startup'
Test-Path -LiteralPath '.\src-tauri\src\tray.rs'
Test-Path -LiteralPath '.\public\cat_sleeping.json'
```

Both checks should print `True`. Confirm this is your Step 3 checkout; if either check fails, stop. Extract into the project root (not a new subfolder), then build and launch:

```powershell
Expand-Archive -LiteralPath "$HOME\Downloads\patch_step4_fix_white_box.zip" -DestinationPath 'D:\Projects\First Startup' -Force
$env:Path = 'E:\Software\cargo\bin;' + $env:Path
$env:CARGO_TARGET_DIR = 'D:\Caches\cargo-target'
cargo --version
rustc -vV
cargo run --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
```

Use Rust/Cargo 1.100.1 and the MSVC host (usually `x86_64-pc-windows-msvc`), Visual Studio C++ Build Tools with **Desktop development with C++** and a Windows SDK, and the Edge WebView2 Runtime. [Windows prerequisites](https://v2.tauri.app/start/prerequisites/#windows). No npm, Node, Vite, Python, or frontend server is needed. `--locked` works with the existing **Step 3** lock: the only dependency change is which Windows API features are enabled. The first build may download crates. Build outputs go to your configured Cargo target directory; `src-tauri/gen/` can regenerate. Stop the app with tray **Quit**.

Run the shipped hit-test and positioning unit tests in the same PowerShell after quitting:

```powershell
cargo test --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --lib
```

## 2. Windows 11 smoke test

| Check | What to do and what should happen |
|---|---|
| **No white box at 150% (144 DPI)** | Set the display scale to 150%, put a maximized dark Edge window under the notch and relaunch. Inspect the cat, ears, rounded lower corners, expanded clock and the entire animation when opening/closing. The page or dark bar must remain visible through the empty portions of the 520 × 190 logical-pixel canvas. No white rectangle, white fringe or misplaced window at startup. Repeat with the cursor stationary **outside** (click-through active) and **inside** (click-through inactive), then over a light surface. Tauri/Tao changes Windows input-related extended styles; Chromium alone cannot certify DWM compositing in either mode. |
| **Edge URL bar and tabs** | With the notch **collapsed**, click the Edge address bar just below the cat and inside the notch window's invisible canvas. Type in the bar. Click an Edge tab just beside the pill and the transparent area under an ear. Those clicks must reach Edge, without activating the notch. Use a harmless page and don't hit Close accidentally. The painted pill and its thin ears should still react. Soft shadows are not hit targets. |
| **Stationary enter/leave** | Move into the idle black pill and stop moving: the clock should open without a second mouse movement. Move outside the expanded silhouette and stop, still inside the transparent canvas: clicks should pass through; the normal **850 ms** delay and original CSS collapse should finish. There must be no stuck-open state or clipped animation. |
| **Rapid reversals** | Enter and leave quickly, re-enter **before** the 850 ms expires, then cross the ears and rounded bottom corners during a spring transition. Return while it is shrinking. Expect timer cancellation on re-entry, one smooth transition, no repeated enter loop, and no dead zone requiring another pixel of movement. A 40 ms monitor inherently samples, so a pass entirely between ticks can be missed; motion/shape boundaries can lag roughly a sample (plus layout reporting during an animation). |
| **Scaling, orientation, placement** | Repeat startup/hover at 100%, 125% and 150%. If possible, place a secondary display left/above the primary (negative coordinates), temporarily make it the launch/primary display, then relaunch. Check that the visible center and the real mouse target agree, including at both side edges. Initial placement still uses the window's current monitor, falling back to primary, not cursor-following. |
| **Tray and lifecycle** | In the tray/overflow, choose **Hide Notch**. The window disappears, the icon stays, and the monitor parks. Choose **Show Notch**; test motionless hover again. Repeat rapidly and try repeated Show or Hide. Select **Quit** once while shown and again on a second run while hidden. The process and icon should disappear, the terminal should return, and a fresh launch should work normally. |

**Real idle CPU and RAM:** Quit the debug instance, then run the release build below. In Task Manager or Process Explorer, identify `startup.exe` and **only its own** WebView2 browser/renderer/GPU/utility processes. Do not include your regular Edge windows, Cargo, or the editor.

```powershell
cargo run --release --locked --manifest-path .\src-tauri\Cargo.toml --features tauri/custom-protocol --bin startup
```

After startup settles, leave the visible notch collapsed for one minute. Record the time-averaged CPU, private working set for the app and for its WebView2 children, and their sum. Repeat after a minute hidden, then after Show and ten hover cycles. Use the same metric and machine conditions every time; private working set avoids double-counting shared pages. The **cursor monitor** has no timer wakeups while parked; hiding is not a claim that every WebView2 subprocess will show zero CPU. No memory trimming or RAM-limit claim.

## 3. What changed and what was checked

- No app code sets a window region. Startup remains hidden → position → initialize click-through and tray → show. The native canvas is still fixed, non-focusable, always on top, frameless, shadowless and transparent. WebView2/DWM owns painting; input changes use Tauri's `set_ignore_cursor_events` only when the desired mode changes.
- A visible Windows monitor samples `GetCursorPos` and `GetWindowRect` every ~40 ms on a per-monitor-DPI-aware thread. It uses **signed physical screen coordinates**, not global logical coordinates. The hit shape is the black body, concave ears, and rounded lower corners, with no old shadow/overshoot rectangle. The frontend reports real interpolated CSS dimensions only when they change, including overshoot/reversals. There is no steady-state stream of geometry messages. Enter/leave edges use an ordered Tauri channel, independent of WebView2's mouse messages. Browsers and non-Windows builds keep ordinary DOM hover.
- The original cat/clock, appearance, delay and spring are preserved. The old 780 ms delayed *native region shrink* is gone because there is no clipping; it was not a visual animation timer. Configurable hover-expand delay and collapsed click-through mode remain future settings, not new controls.
- A locked Windows x64 GNU/LLVM **cross-build** linked from Linux using Rust/Cargo 1.100.1. Host tests exercised the production geometry at all three scales with both positive and negative origins, including actual/transparent parts of both ears and lower corners, intermediate footprints and spring overshoot. A test using simulated Windows input/window calls exercised the real monitor loop: stationary enter, independent leave, no redundant OS toggles, stale/out-of-order geometry, hidden parking, Show resynchronization, and clean stop.
- Chromium with the Step 3 CSP enforced passed checks for hover, re-entry cancellation, cat pause/resume and clock updates; static compact and expanded screenshots matched Step 3 pixel for pixel at controlled frames. A simulated native hover channel additionally exercised enter/leave without browser mouse events, Hide/Show synchronization, exact final shapes, and no shape IPC at rest. **These are not Windows DWM/WebView2 or tray runtime tests**. Use the checklist above on the affected machine to confirm the fix and record CPU/RAM.
