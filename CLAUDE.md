# Standing rules — Start Up Notch

These are permanent. Every session (human or AI) follows them. They apply on top of
the project code — they do not replace the code.

## 1. Folder layout

- **Read `docs/FOLDER_STRUCTURE.md` before you create, move, rename, or delete any
  file, and follow it strictly.**
- **Update `docs/FOLDER_STRUCTURE.md` in the same task** whenever a file or folder is
  added, moved, renamed, or deleted. If it would go stale, fix it then — don't leave
  it for later.
- **Zero-breakage rule:** when you move or rename any file, update *every* reference to
  it across the whole repo in the same task, then run a stale-path grep to confirm
  `0` leftover references, and re-run the build/tests to confirm nothing broke.

## 2. Progress log

- After every completed step or bug fix, **append a dated entry to the end of
  `docs/PROGRESS.md`** (the log is chronological: oldest at top, newest at bottom). Each
  entry records: what changed, root cause + fix, the exact files touched, exact test
  pass/total counts, any deliberate defaults, and what still needs a live Windows 11
  hardware check.

## 3. Environment (keep everything off `C:`)

```
Path=E:\Software\cargo\bin;...
RUSTUP_HOME=E:\Software\rustup
CARGO_HOME=E:\Software\cargo
CARGO_TARGET_DIR=D:\Caches\cargo-target
npm_config_cache=D:\Caches\npm-cache
TEMP=D:\Caches\tmp   TMP=D:\Caches\tmp
```

Run browser/Python suites with the system Python that has Playwright
(`C:\Python313\python.exe`), one at a time, never concurrently with a Cargo build.

## 4. Safety

- Do **not** `git commit` / `push` / `reset` / `checkout`, create ZIPs, or delete user
  files without being explicitly asked. Never launch a blocking `cargo run`,
  `npm run tauri dev`, or `startup.exe`.
- **Never touch** `.env` (or any secrets), `Files/`, `node_modules/`, `dist/`,
  `src-tauri/gen/`, or the separate website repo
  (`D:\Projects\First Startup Website` / `https://github.com/binigami/notch-site`).
- **Keep `public/cat_sleeping.json` and `public/vendor/lottie.min.js` byte-identical** —
  their `git diff --stat` must stay empty.

## 5. Runtime & security invariants (do not break)

- Zero `SetWindowRgn`. Zero WebGL / WebGPU. Zero external CDNs (all assets local).
- Strict production CSP: `script-src 'self'`, `img-src 'self' data:` (see
  `src-tauri/tauri.conf.json`).
- Preserve `WS_EX_TOOLWINDOW` and DWM/layered transparency.
- **All Windows-only OS calls live under `src-tauri/src/platform/windows/`.** Cross-
  platform `platform/*.rs` must stay free of Windows-only APIs.

## 6. Authorship

- **Never add AI/assistant names or co-author trailers** anywhere — not in code,
  comments, `FOLDER_STRUCTURE.md`, `PROGRESS.md`, or commit bodies.
- Keep Windows platform code isolated, and never move `settings.html` (root) or the
  flat `public/` tree without checking `FOLDER_STRUCTURE.md` first (both are load-bearing
  for the Vite build and the Rust webview URL).
