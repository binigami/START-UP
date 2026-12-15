# Multi-LLM Engineering Rules — First Startup (D:\Projects\First Startup)

## 1. Speed Gate (Prevent Slow Over-Engineering)
- **Small Tasks (<= 2 files or < 150 lines):** Do NOT spawn subagents, write design docs, or run multi-pass reviews. Write a 3-line plan, implement the code, run py_compile / live test, and finish fast.
- **New Multi-File Modules (> 150 lines):** Follow **Plan -> Write Failing Test -> Minimal Implementation -> Live Verification -> Retry Until Passing**. Use context7 when calling unfamiliar PySide6, winsdk, PyMuPDF, or Android Jetpack Compose / ML Kit APIs.

## 2. Hard Architecture & Hardware Rules
- **Storage (Zero C: Writes):** All code, .venv, SQLite DBs (data/), and outputs (workspace/) live in D:\Projects\First Startup\. All caches live in D:\Caches\. Shared CLI tools live in E:\Software\AI-Tools\.
- **8 GB RAM Budget:** Keep the Windows core + top-edge UI under 65 MB idle RAM (0% idle CPU). Offload heavy PDF/image/media work to short-lived workers/ subprocesses.
- **Modularity (< 350 lines/file):** Every feature in backend/modules/ must be self-contained and communicate strictly via backend/core/event_bus.py and backend/core/models.py—never import sibling modules directly.
- **Browser Target:** Always target existing Microsoft Edge (msedge.exe).

## Shared source layout
- backend/service.py owns BackendService. backend/core/, backend/modules/, backend/bridge/ and backend/workers/ are GUI-independent. Keep frontend and Qt imports out of backend/.
- frontend/app.py owns FrontendApp. Keep the Windows pill, tray and all PySide6 presentation code in frontend/.
- mobile/android/ owns the Android companion.
- tests/backend/test_core_backend.py verifies the headless kernel. tests/frontend/test_shell_ui.py verifies Qt interactions and the full application. tests/live_process.py measures both launch modes.
- main.py and start_app.bat accept --backend-only for headless operation and --smoke-test for automated shutdown.

## 3. Session Handoff
- Read CONTEXT.md and REPO_MAP.md, and check icm memory before coding; append a concise dated entry to CONTEXT.md, update REPO_MAP.md when adding files, and store key architectural facts in icm before ending.

## 4. Git Identity
- Never add `Co-Authored-By` trailers or attribute commits/collaborator roles to Claude; commit strictly under the repository owner's Git identity.
