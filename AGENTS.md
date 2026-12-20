# AGENTS.md — standing rules for AI agents

Applies to any AI agent working in this repo. Rules are permanent and override default
behavior. Full context lives in `docs/FOLDER_STRUCTURE.md`; this is the short contract.

## Before you touch the tree
1. **Read `docs/FOLDER_STRUCTURE.md`.** Follow its "Where does a new X go?" cheat sheet.
2. After any add / move / rename / delete, **update `docs/FOLDER_STRUCTURE.md` in the same task**.
3. **Zero-breakage rule:** update *every* reference to a moved/renamed file across the whole
   repo in the same task, run a stale-path grep to confirm `0` leftover references, and
   re-run build/tests to confirm nothing broke.

## After any step or bug fix
3. **Append a dated entry to the end of `docs/PROGRESS.md`** (the log is chronological:
   oldest at top, newest at bottom): what changed, root cause + fix, exact files
   touched, exact test pass/total counts, deliberate defaults, and remaining
   live-Windows-11 checks.

## Environment
4. Keep **all caches/temp off `C:`** (`CARGO_HOME=E:\Software\cargo`,
   `RUSTUP_HOME=E:\Software\rustup`, `CARGO_TARGET_DIR=D:\Caches\cargo-target`,
   `npm_config_cache=D:\Caches\npm-cache`, `TEMP/TMP=D:\Caches\tmp`).
5. Run Python/Chromium suites one at a time, never during a Cargo build.

## Hard safety
6. **Do not** `git commit`/`push`/`reset`/`checkout`, create ZIPs, delete user files, or
   launch a blocking `cargo run` / `npm run tauri dev` / `startup.exe` unless explicitly told.
7. **Never modify** `.env`/secrets, `Files/`, `node_modules/`, `dist/`, `src-tauri/gen/`,
   or the separate website repo (`D:\Projects\First Startup Website`).
8. **Keep `public/cat_sleeping.json` and `public/vendor/lottie.min.js` byte-identical.**
9. Preserve the invariants: zero `SetWindowRgn`, zero WebGL/WebGPU, zero external CDNs,
   strict CSP (`script-src 'self'`, `img-src 'self' data:`), `WS_EX_TOOLWINDOW`,
   DWM/layered transparency.
10. **Keep all Windows-only OS calls under `src-tauri/src/platform/windows/`.**

## Authorship
11. **Never add AI/assistant names or co-author trailers** in code, comments, docs, or commits.
