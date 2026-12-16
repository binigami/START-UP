# First Startup | Master project blueprint

Engineering and product baseline • 15 December 2026 • Windows 11 desktop and proposed Android companion

This document has two byte-identical entry points, FULL_PROJECT_BLUEPRINT.txt and PROJECT_SPEC.md. Read sections 1–4 to understand what runs today. Section 5 defines the destination. Section 6 gives a new contributor a reproducible way to build, extend, test and publish it. The six delivery numbers used in commits describe working vertical slices. The two-digit catalog numbers describe end-user capabilities. Delivery #4 covers parts of catalog #02 and #03, for example. Never infer shipping status from a catalog number.

## 1. The product and its economics

**One Living Top-Edge Shell + 57+ Everyday Superpowers under 65 MB RAM & 0.0% Idle CPU.**

Someone uploading a 6 MB PDF to a form with a 2 MB limit should be able to drag it upward, choose the ceiling, and paste a file back into the form. Someone solving a problem from a lecture should be able to pin the formula above their editor, control playback, and copy text without changing windows. A student taking a phone photo of a whiteboard should eventually be able to paste the scan on a PC without first sending it to themselves.

The audience includes students, teachers, office staff, creators, freelancers, and people switching between an Android handset and a modest Windows laptop, including 8 GB machines. A single resident application can share one window, one command vocabulary, one clipboard observer, one settings file, one store and eventually one trusted-device connection. A dozen individually small apps can duplicate startup costs, global hooks, notifications and update agents. Bundling only earns its place if inactive features stay cold. Measure the complete running process tree and track whether time saved outweighs memory, attention and battery costs.

The product should be discoverable at the top center, quiet at rest and reversible. Surface the next sensible action. A success message means the operation succeeded. “Copied” requires a successful OS clipboard write. “Sent” requires peer acknowledgement. Unavailable or rejected actions need an honest explanation. Never delete an original to meet an output budget. Treat privacy-sensitive features as opt-in. Support keyboards, screen readers and DPI changes alongside direct manipulation.

### Commercial hypothesis, not implemented licensing

Offer seven days of full use, followed by a one-time personal unlock at USD 3.99 or a proposed local price around PKR 299. These are independently selected regional prices, not an exchange-rate calculation. Keep existing files exportable after expiry. Show terms before activation, an unobtrusive remaining-days display, a clear purchase action and a restore-purchase route. Decide device count, refunds, stores, taxes and upgrade entitlement before launch. Separate receipt validation from content transfer. A future signed local entitlement could allow offline use after activation without sending clipboard entries, documents or media titles to a billing service. Test offline launch, reinstall, expiry, restoration, clock changes and inaccessible payment providers. Measure conversion with consent and aggregate counts only.

### Privacy boundary and future peer model

The six desktop slices work locally. There is no running Android companion, paired transport, cloud clipboard, storefront, automatic updater or production plugin marketplace in this checkout. The unused phone placeholder has given way to the Focus and Notes triggers. Current local SQLite rows and staged files are sensitive. Do not assume encrypted storage, malware screening or automatic secure erasure.

The proposed default is direct, local peer-to-peer transport without a content relay. Discover only when enabled. Pair in person using expiring QR material, compare identities on both screens and retain per-peer public identities in OS-protected storage. Authenticate each connection with a reviewed secure transport, rotate session keys and bind protocol version, device identity and permissions to the session. Never equate LAN presence with trust. Expose separate grants for clipboard, files, notifications, camera, audio and remote input. Let either device revoke a pairing or pause sharing. Default to a visible transfer request. Do not silently fall back to public servers when discovery fails.

Proposed message envelope fields are version, message ID, type, sender, intended recipient, creation time, expiry, correlation ID, sequence, payload length and content digest where applicable. Reject unknown privileged commands, expired or repeated requests, invalid lengths and unsafe destinations. Limit outstanding work, acknowledge after durable acceptance, negotiate chunk size and support cancellation. Stage partial transfers, verify digest and publish atomically under a safe local name. A reconnect may resume verified ranges but must not duplicate completed work. Never use a peer-supplied absolute path. Keep credentials, OTPs, clipboard bodies, raw notification text and image bytes out of logs. Cloud opt-ins such as BYOK language tools, rate feeds, purchases or updates have separate policies and must never inherit permission to read local activity.

## 2. Architecture and invariants

### Runtime layers and ownership

1. main.py configures paths and starts BackendService as a context manager. --backend-only omits Qt. --smoke-test enables a readiness handshake and finite shutdown. The desktop creates FrontendApp and one QApplication. The batch launcher uses the project pythonw executable without arguments and console Python for explicit modes.
2. The kernel provides paths, validated output staging, atomic JSON configuration, SQLite, ContextBus, module discovery, a native clipboard adapter, foreground/fullscreen context and global hotkeys. It owns lifetime and dispatch. Feature-specific decisions live in plugins. BackendService closes hotkeys before the registry and storage.
3. ModuleRegistry discovers concrete BaseModule implementations under backend.modules, reads ModuleCapabilities, loads enabled names and subscribes declared topics. The registry routes a drop to handlers until one claims it. Return False promptly when a payload belongs elsewhere. A successful hold can return staged paths. close removes subscriptions and unloads modules in reverse order. A placeholder docstring is not an enabled module.
4. ContextBus is an in-process publish/subscribe bus. publish caches the latest payload, snapshots listeners under a lock and invokes them on the publishing thread. subscribe returns an unsubscribe function. A listener exception is logged. No durable queue, scheduling guarantee or replay is implied. Use get_latest for a local snapshot. Never block callbacks on a codec or access Qt from a backend thread. Marshal results through queued Qt signals.
5. The presentation layer uses PySide6 QWidget, QPainter, small native vector icons, layouts and bounded transitions. EdgeWindow assembles shelf, merge, drop and preview behavior. StateMachine arbitrates rest, peek, expanded and drop_action. A running file job has priority. Drawer subpages replace one another. Hidden pages must stop work, discard subscriptions and free large buffers.
6. The worker boundary keeps PyMuPDF/fitz, Pillow/PIL, python-docx, python-pptx, openpyxl, FFmpeg and Windows Runtime projections away from the resident UI and kernel. A file job starts a fresh child. OCR starts a short child. Media keeps one child warm across commands while the view is open. A worker crash must leave the launcher responsive. Read stdout as a protocol, report errors separately and close pipes. Use sys.executable and a guarded project working directory. Avoid shell interpolation of file names.

### Contracts a contributor must preserve

- DropPayload has paths, text, urls and action. ContextItem has kind, text, created_at, source and pinned. A file item stores a path, not file bytes. SurfaceCard carries title, subtitle, optional percent, actions, state, priority, creation time, TTL and status. Each CardAction carries a human label, topic and optional payload. ModuleCapabilities has name, topics, accepts_drops and accepted_extensions. See backend/core/models.py for exact dataclass defaults.
- data/config.json retains legacy theme and pill mode fields and the enabled module names. data/app.db owns the current preferences. Defaults fill missing keys. Explicit arrays override defaults. Add a new module to both defaults and the intended enabled list. Preserve local opt-outs. data/state.db uses SQLite WAL. context_items stores shelf, OCR and clipboard records. transfer_logs is for transfer metadata. Protect all access with the database API. WAL and SHM sidecars belong with the DB. Close the process before copying a live store, or use a SQLite-aware backup.
- For new features, define a small namespaced input, explicit output, structured failure, ownership and lifetime. Avoid bus cycles and duplicate subscriptions on repeated show/hide. Do not import a sibling feature for convenience. Shared abstractions belong to the kernel. BaseModule is the permitted base-class dependency. Never import PySide6 in backend or winrt outside backend/workers, including test code. Use the worker probe for real Windows projections.
- Storage on this workstation is D:\Projects\First Startup. Set PIP_CACHE_DIR to D:\Caches\pip-cache, PYTHONPYCACHEPREFIX to D:\Caches\python\pycache and both TEMP and TMP to D:\Caches\tmp before Python starts. No application writes to C:. Shared command-line tools may live in E:\Software\AI-Tools. ensure_safe_write_path resolves a path and permits D: or E: only. This drive guard does not grant access to an arbitrary folder. Enforce feature containment with inside and new_artifact and keep automatic outputs in the designated project folders. Do not write beside a dragged source. Do not add a fallback to a user-profile temp directory. Validate destination and staging before opening. Use unique leaf names, same-directory temporary outputs and collision-safe publication.
- Every first-party Python file must have fewer than 350 physical lines including blank lines. Split by ownership before the limit. Third-party skill scripts and installed packages do not define application architecture. No new resident heavyweight dependencies, repeating repaint loops, telemetry upload or implicit admin requirement. Target existing Microsoft Edge for browser features.
- Resource gate is strictly below 65,000,000 bytes of settled process-tree RSS and 0.0% sampled idle CPU. Monitor backend-only separately with a 32 MB engineering target. Distinguish working set from committed memory, and settled readings from startup, playback animation, OCR and codec peaks. The current implementation asks Windows to release cold pages after collapse and media initialization. Never describe this as a reduction in committed allocations. Keep startup, repeated open/close, post-stress, paused player and battery behavior visible in reviews.

### Visual and interaction system

Use logical coordinates on the selected display. The default rest pill is 196 by 30 at y=5. Notch mode docks at y=0. Expanded and drop surfaces are 480 by 256. Peek is 360 by 74. Use antialiased per-pixel translucency, rounded corners, a quiet rim and no opaque rectangular hit interceptor. Avoid a fixed bitmap mask during resize. Keep the clock readable, hover actions finite and fullscreen suppression reversible. Ctrl+Alt+Shift+P toggles visibility. The tray provides recovery and exit.

Use #0E1117 obsidian, #161B24 elevated surfaces, #38BDF8 sky for activity, emerald for success and rose for destructive outcomes. Segoe UI Variable falls back to Segoe UI. Use a 13px semibold heading, 12px body and 11px metadata. Prefer an 8px layout cadence, 14px horizontal padding, 12px vertical padding, 30px pills, 28px icon targets and 76 by 92 shelf tiles. Use vector icons with accessible names and focus-safe controls. Keep titles plain and elide long names by measured width. Do not expose raw markup, debugging tables or every action simultaneously. Give each detail view Back, Cancel, dismissal or a safe return. Keep the merge footer fixed and the gallery scrollable. Do not animate a paused track or hidden panel. Review actual DPI screenshots, RTL strings, long names, missing images, scroll clipping and sibling geometry.

## 3. Repository atlas

Paths are relative to the checkout. Each Python entry describes responsibility. Reserved files identify extension points only.

- `AGENTS.md`, `CLAUDE.md`, `GEMINI.md` govern agent work. `CONTEXT.md` records handoffs. `README.md` introduces the app. `implementation_plan.md` and `memory/fix_analysis.md` preserve earlier planning and diagnosis.
- `PROJECT_SPEC.md` and `FULL_PROJECT_BLUEPRINT.txt` are identical. Change both together. `.gitignore` excludes local state. Review tracked logs separately.
- `requirements.txt` pins runtime dependencies. `tests/media-requirements.txt` adds Windows fixture projections. `start_app.bat` launches the desktop or forwards CLI options.
- `.agents/skills/{pyside6-notch-craft,frontend-design,ui-ux-pro-max}/` contain design instructions and supporting references or utilities. These are tooling, outside the app import graph.
- `.venv/` holds the interpreter and installed packages. `.icm/memories.db` stores local agent recall. `.pytest_cache/` is disposable. Legacy `Cachespythonpycache/` entries are not the active bytecode destination.
- `data/config.json` stores bootstrap configuration. `data/app.db` stores desktop preferences. `data/state.db` and SQLite sidecars hold local history. `data/app.log` and `data/claude_run.log` are diagnostic files. Keep private material out of commits.
- `data/{certs,staging}/` reserve trust files and scratch inputs respectively. `data/staging/shelf/` holds staged copies. `workspace/{Compressed,Converted,Scans}/` separate generated artifacts by purpose. Empty roots and leaves use .gitkeep.
- `mobile/android/app/src/main/java/com/edgebridge/companion/{bridge,features}/.gitkeep` reserve Android transport and features. No deployable companion is implied.


### backend

- `backend/__init__.py` Windows backend services and feature plugins.

### backend/bridge

- `backend/bridge/__init__.py` Reserved. Windows-to-Android peer transport.
- `backend/bridge/discovery.py` Reserved. Local peer discovery.
- `backend/bridge/peer_server.py` Reserved. Inbound peer connections.
- `backend/bridge/protocol.py` Reserved. Peer message formats.
- `backend/bridge/security.py` Reserved. Peer identity and transport trust.

### backend/core

- `backend/core/ringtone.py` Short local timer sound with a generated two-partial fallback.
- `backend/core/settings_schema.py` Declarative desktop preferences. Options are stored as their typed values.
- `backend/core/settings_store.py` Validated SQLite preferences and in-process change notifications.
- `backend/core/__init__.py` Micro-kernel services.
- `backend/core/artifacts.py` Publish completed artifacts without replacing another job's output.
- `backend/core/clipboard.py` Read and write native Windows clipboard formats without a message pump.
- `backend/core/config.py` Thread-safe atomic application configuration.
- `backend/core/database.py` Bounded local history with serialized WAL transactions.
- `backend/core/event_bus.py` Thread-safe in-process event delivery.
- `backend/core/hotkey_manager.py` Dispatch registered global shortcuts on a sleeping Win32 message loop.
- `backend/core/models.py` Immutable event, presentation and plugin contracts.
- `backend/core/module_registry.py` Discover local plugins and isolate plugin lifecycle failures.
- `backend/core/paths.py` Project and runtime storage paths.
- `backend/core/window_context.py` Sample the foreground window and shell notification state.

### backend/modules

- `backend/modules/scratchpad.py` Local draft with trailing-edge commits and explicit clipboard exports.
- `backend/modules/focus_timer.py` Deadline-driven focus sessions and on-demand machine vitals.
- `backend/modules/__init__.py` Self-contained feature plugins.
- `backend/modules/base.py` Plugin lifecycle and routing contract.
- `backend/modules/call_focus_guard.py` Reserved. Call-aware focus controls.
- `backend/modules/capture_ocr.py` Run offline text recognition outside the daemon.
- `backend/modules/clipboard_history.py` Record eligible clipboard events once and serve pin/copy commands.
- `backend/modules/feature_58_slot.py` Reserved. Reserved feature 58 slot.
- `backend/modules/file_transformer.py` Serialize file jobs in short-lived codec processes.
- `backend/modules/media_audio_hud.py` Reserved. Media and audio status cards.
- `backend/modules/media_hud.py` Media commands and snapshots. The Windows runtime stays in a page-scoped child.
- `backend/modules/phone_handoff.py` Reserved. Cross-device item handoff.
- `backend/modules/remote_control.py` Reserved. Remote control requests.
- `backend/modules/shelf_memory.py` Persist clipboard changes and explicitly held files.

### backend

- `backend/service.py` Own the lifetime of the Windows backend and its shared event bus.

### backend/workers

- `backend/workers/audit_documents.py` Real audit documents and independent decoders, always outside the GUI process.
- `backend/workers/__init__.py` Ephemeral out-of-process workers.
- `backend/workers/document_pdf.py` Offline flowing DOCX export for text, inline pictures and table rows.
- `backend/workers/media_controls.py` GSMTC transport, system media keys and timeline snapshots.
- `backend/workers/media_convert_worker.py` Isolated FFmpeg conversion with the file worker JSON contract.
- `backend/workers/media_devices.py` Windows endpoint and primary display controls. Called on one COM thread.
- `backend/workers/media_probe.py` Isolated live Windows fixtures. Run with -m backend.workers.media_probe.
- `backend/workers/media_sessions.py` Windows transport subscriptions owned by the visible media page.
- `backend/workers/media_worker.py` A blocking, event-driven Windows media bridge, active only while requested.
- `backend/workers/ocr_worker.py` One local Windows OCR request. No network or resident model.
- `backend/workers/pdf_image_worker.py` One JSON job per process. All codec state dies with the worker.

### Root

- `debug_app.py` Debug the full app flow with fixes identified
- `debug_mask30.py` Debug mask with 190x30 size (rest state)

### frontend

- `frontend/settings_widgets.py` Settings controls built from descriptors, without feature-specific pages.
- `frontend/settings_window.py` Transient native preferences window generated from SettingsStore.schema.
- `frontend/island_preferences.py` Geometry and page routing for the desktop island.
- `frontend/scratchpad_view.py` One local draft and a separate, scrollable list of reusable text.
- `frontend/focus_view.py` Pomodoro controls and visible-only system readings.
- `frontend/tool_pages.py` Lazy desk pages, keyboard focus and shared countdown indicators.
- `frontend/__init__.py` Windows desktop pill, interactive previews and native tray controls.
- `frontend/app.py` Attach the Windows pill and tray to a running backend.
- `frontend/card_renderer.py` Paint the pill contents and derive hit regions from the same layout.
- `frontend/clipboard_view.py` On-demand clipboard view. Render one page of history at a time.
- `frontend/drop_target.py` Native OLE/Qt drops, with registry dispatch off the GUI thread.
- `frontend/edge_window.py` Top-center desktop pill with per-pixel transparency.
- `frontend/icons.py` Line icons in a 20-unit coordinate system, rasterized at high DPI.
- `frontend/media_view.py` A single live player and two independent hardware controls.
- `frontend/merge_picker.py` Merge PDF picker: pinned header/footer, scrollable three-column grid (State D).
- `frontend/pinned_card.py` Temporary draggable reference overlay.
- `frontend/previews.py` Short-lived tray and surface previews.
- `frontend/progress_card.py` Centered transient job details and recovery instructions.
- `frontend/region_selector.py` Frozen virtual desktop with pixel-accurate crops on mixed-DPI displays.
- `frontend/shelf_layout.py` Layout construction for the three shelf pages.
- `frontend/shelf_tile.py` Progressive-disclosure shelf container: header, strip, action bar, panels.
- `frontend/shelf_widgets.py` Shared shelf widgets: buttons/labels, ShelfTile card, MergeCell.
- `frontend/state_machine.py` Four surface states, with manual navigation and expiring backend cards.
- `frontend/themes.py` Desktop palette and typography. Qt widget coordinates are logical pixels.
- `frontend/thumbnails.py` Lightweight aspect-preserving shelf thumbnails and file-type badge colours.
- `frontend/tray_icon.py` Tray actions for visibility, status, restart and shutdown.

### frontend/widgets

- `frontend/widgets/__init__.py` Small native controls for the notch.
- `frontend/widgets/wave_progress.py` Monotonic playback clock and seek surface. No media polling.

### Root

- `main.py` Launch the Windows backend with an optional top-edge frontend.
- `test_path_debug.py` Debug script to test path geometry and mask.contains(QPoint(95, 0))

### tests

- `tests/__init__.py` Unmocked live verification suites.
- `tests/audit_desktop.py` Drive the running main.py event loop, including native clicks and Qt MIME drops.
- `tests/audit_files.py` Subprocess entry for the audit document worker.
- `tests/audit_input.py` Physical Windows input confined to the audit's own windows.

### tests/backend

- `tests/backend/test_settings_store.py` Persistent schemas, validation and live updates.
- `tests/backend/test_scratchpad.py` Scratchpad storage and native clipboard integration.
- `tests/backend/test_focus_timer.py` Focus lifecycle, clock and power tests.
- `tests/backend/__init__.py` Test package marker.
- `tests/backend/test_bridge_loopback.py` Reserved. Local peer transport loopback verification.
- `tests/backend/test_capture_ocr.py` Live Windows OCR with a private clipboard and isolated SQLite history.
- `tests/backend/test_clipboard_history.py` Native clipboard checks without touching the interactive user's clipboard.
- `tests/backend/test_core_backend.py` Live backend contracts, process isolation and idle budget.
- `tests/backend/test_file_transformer.py` Live worker, shelf, clipboard and daemon working-set acceptance test.
- `tests/backend/test_media_hud.py` Session boundary tests plus live read-only Windows probes.

### tests/frontend

- `tests/frontend/settings_checks.py` Live Qt settings and phase alert interactions.
- `tests/frontend/tool_checks.py` Interactive desktop tool and shared page geometry assertions.
- `tests/frontend/__init__.py` Test package marker.
- `tests/frontend/media_checks.py` Drive actual Qt controls against a dedicated event bus.
- `tests/frontend/test_shell_ui.py` Exercise the visible native pill and measure the full launcher at rest.

### tests

- `tests/live_e2e_audit.py` Run on an unlocked Windows desktop. The audit takes control of mouse and clipboard.
- `tests/live_process.py` Measure both launch modes against the same process-tree idle budget.

## 4. Shipped desktop slices and operating recipes

“Implemented” below describes code in this checkout. A fixture demonstrates a case, not compatibility with every monitor, browser version, file or language pack. The verification matrix at the end separates live checks from simulations.

### Delivery #1 | Drop, keep, transform and paste

Open the clock to see the Shelf or drag Explorer files into the painted pill. Drag enter sets drop_action. Native file URLs become local paths. Browser links and text have a distinct payload and may enter a preview if unclaimed. A hold dispatch runs off the GUI thread. The shelf copies files to data/staging/shelf via a unique pending artifact, records the published path as a pinned pc_drop ContextItem and emits shelf.held. A held copy survives changing the original path. A failed copy must not present a nonexistent item. Do not confuse clearing a database reference with erasing its source or all staged bytes.

The strip scrolls horizontally, including via a wheel. Pick a thumbnail to change the active item. A file exposes Save As and Remove on hover. Save As requires a permitted destination. A dragged tile exports a QDrag with a local QUrl or text to the target, which decides whether it accepts the drop. Copy uses a Unicode shell file list (CF_HDROP, format 15) for files or CF_UNICODETEXT for text. This makes Ctrl+V into an upload target or Explorer different from pasting a path string. Respect clipboard ownership transfer and close the clipboard on all paths. A busy clipboard cannot invalidate a successful disk job.

- shelf.hold accepts DropPayload or a paths mapping. shelf.copy accepts a ContextItem and produces shelf.copied. shelf.remove identifies an item. shelf.clear clears the list. shelf.pin and shelf.clear_unpinned are separate operations. A direct shell.drop also routes through ModuleRegistry. The toolbar is derived from the selected kind and extension. Back changes pages without losing the staged collection.
- Compress shows original bytes, target size and 500 KB, 1 MB or 2 MB decimal limits, plus a 10–95 percent size slider. Percent is a size goal, not a JPEG quality number. file.compress accepts input_path and target_bytes or quality_percent. The plugin maps the operation to compress_target. A valid under-budget input is copied byte-for-byte after decode validation. For images the worker composites transparency when JPEG is required, searches quality 25 through 88 at native scale, then downscales toward 35 percent if necessary. PDF compression first tries structural cleanup, then replaces eligible image streams while preserving page structure. Report a floor failure rather than claiming an oversized result meets the ceiling. Do not promise retention of digital signatures or exact color reproduction.
- Convert opens the applicable chips. file.convert uses input_path and target_format. Raster inputs include PNG, JPEG, WebP, BMP and TIFF. Image targets include JPEG, PNG, WebP, BMP, ICO and PDF. PDF exports include DOCX, PPTX, XLSX, TXT, JPG and PNG. Office exports have different semantics. DOCX carries extracted text and pictures, PPTX uses visual pages and XLSX attempts tables then text. A multi-page image export is a continuous image. DOCX to PDF reflows text, inline pictures and table rows. This is not a Word rendering engine. Arbitrary Office-to-Office conversions and fidelity guarantees are outside this release.
- Audio/video targets include MP4, MKV, WebM, MOV, MP3 and GIF. The isolated media converter requires FFmpeg on PATH and benefits from ffprobe for duration/progress. Missing executable support must result in a useful failure card. This path is separate from GSMTC playback. Never run a user file name as a shell command.
- Merge PDF appears for multiple eligible images. A three-column scrolling picker starts with all selected. Select All and Deselect All change the count. Cancel leaves inputs untouched. Merge into PDF (K) publishes file.merge_pdf with ordered input_paths. The picker uses batch order before remaining shelf images. One selected image becomes one page. The lower-level worker can also append PDF pages. Inspect page count and output order. The latest result becomes active so Merge → Compress works without redropping.

The file module serializes requests and launches the selected worker with JSON input. Progress lines carry type, stage and percent. A terminal record carries ok, output_path, original_bytes, final_bytes and error. shell.card displays processing, complete or failed. A published artifact goes to workspace/Compressed or workspace/Converted with collision suffixes such as (1). The plugin records source=file_transformer, attempts clipboard copy, emits file.transformed or file.failed and supports file.open_folder. Sizes are measured on disk. Completion permits another transformation. A failure should permit returning to the Shelf. Exercise empty, corrupt, inaccessible, missing, read-only, Unicode and duplicate names, a locked clipboard, long filenames and very small inputs.

### Delivery #2 | Offline OCR and floating references

Alt+O or Grab Text publishes capture.select with ocr. Alt+P or Pin Screen uses pin. The GUI hides the pill before freezing screen images, calculates virtual bounds and displays a crosshair with pixel dimensions. Drag to select. Escape or cancellation closes the overlay. A sub-threshold rectangle does nothing. Avoid multiple simultaneous selectors. Restore the original visibility on close. Mixed physical DPI and negative monitor coordinates require hardware-specific regression tests.

OCR exclusively creates D:\Caches\tmp\ocr_crop.png after the path guard. capture.ocr passes that exact location to capture_ocr. The plugin serializes recognition, starts backend.workers.ocr_worker and expects JSON text. Windows Media OCR uses installed recognition languages locally. Remove the crop even if decode, timeout or recognition fails. Distinguish no text from a busy clipboard. A successful recognition stores source=ocr and copies Unicode text where possible. The compact card reports line count. Hold in Shelf publishes capture.hold and records a pinned ocr_hold entry. Explicit captures bypass ordinary history heuristics. Do not capture credentials or assume OCR results are secret-filtered.

Pinning keeps the selected pixmap in a frameless topmost tool window. Drag its body to reposition, roll the wheel from about 35% through 100%, resize with the eight corner/edge handles (Shift locks aspect to the source image), copy the original image, or close via the hover control. Pins are visual references, not automatic disk exports. Release window references on destruction and close remaining pins at shutdown. Test with formulas, small text, large crops, multiple pins and an interrupted selection.

### Delivery #3 | Smart Clipboard

Desktop mode uses QClipboard.dataChanged and the headless service retains the sleeping 1.2-second clipboard watcher. clipboard.poll can request the same check. Read only a changed sequence, retry later on a busy clipboard and do not spawn PowerShell. Read Unicode strings, links or CF_HDROP paths. Honor supported exclusion markers. Ignore empty, very large (over 8192 characters), secret-like and repeated content. Examples include credential-bearing URLs, private key markers, OTP labels and some numeric strings. A path is a reference and may later vanish. Heuristics can miss secrets or discard benign values. There is no guarantee of redaction.

clipboard.changed publishes a ContextItem for each eligible value. clipboard_history updates SQLite by kind and text, retains pin state on duplicate copy and caps the displayed history at 50 or 100. This is a local record under pc_clipboard. The drawer replaces Shelf with a paged four-row view. TEXT, LINK and FILE badges expose the kind. Previous/Next moves by four. Copy dispatches history.copy and reflects history.copied. Pin toggles history.pin and changes ordering. Back returns to the shelf. Clear All removes every non-pinned pc_clipboard entry (Database.clear_clipboard_history) and refreshes the drawer immediately. Copy prepares a normal Ctrl+V and does not inject a paste into another app. Clipboard history is distinct from explicit shelf holds and from any future paired-device vault.

### Delivery #4 | Media HUD, quick audio and brightness

Alt+M publishes media.toggle. The musical-note button provides the same page. Back returns to Shelf. The shortcut again collapses the expanded view. Keep capture and active file processing undisturbed. On show, subscribe to media.state then issue media.open. On hide unsubscribe, stop timers, clear artwork and issue media.close. One MediaHUD channel persists while visible or while Loop or ambient media is enabled. Commands use newline-delimited JSON [action, value] on stdin. Snapshots on stdout include ready, manager_available, sessions, app_id, title, artist, art, playing, rate, duration, position, updated_at, can_seek, shuffle, repeat, volume, muted, brightness and support flags as available. A control response carries action, requested, control_path and control_ms. No active session still permits hardware controls.

MediaHUD owns the queue, writers and process teardown. The child requests GlobalSystemMediaTransportControlsSessionManager once, subscribes to session list and current-session changes, and maintains per-player metadata, playback and timeline hooks. Retain the raw ID for media.select. A compact switcher cycles available players, using readable Microsoft Edge, Google Chrome, Spotify or VLC labels. Duplicate source IDs get an ordinal for the current list. Do not rely on that ordinal as a durable identity. When a player closes, release its listeners, prefer the selected player if still present and otherwise follow Windows. Missing metadata is valid. Normalize whitespace, limit each text field to 512 characters and elide by pixel width. Artwork is a bounded base64 PNG/JPEG, with a fallback note icon. Its loader operates separately from the transport queue, discards obsolete revisions and coalesces requests. Timeline and playback notifications reuse cached art. The UI rejects oversized image dimensions.

- media.play_pause prefers explicit pause when playing and play when paused or stopped, then toggle. media.next_track and media.previous_track call the matching skip operations. Resolve the async result and check success. If rejected, system media keys 0xB3, 0xB0 and 0xB1 are sent as down/up pairs. Windows can route these global keys to another current player. A successful dispatch cannot prove a visible action. A stale Edge session has been observed accepting commands without changing playback.
- The wave displays local monotonic interpolation from the last published position, timestamp and rate. M:SS changes to H:MM:SS at an hour. An active visible wave paints a moving elapsed segment, muted remainder and thumb. Pause flattens the wave. There is no per-second WinRT query. A click or drag previews local time immediately. Release sends one media.seek in seconds. The worker rounds seconds × 10,000,000 to 100 ns ticks. Hold the local position for about 1.2 seconds and ignore older pre-seek stamps, but let a rejected request or different track reset the preview. The one-shot confirmation reconciles with the player. Missing duration or disabled seeking leaves seeking unavailable.
- media.loop enables or cancels Smart Track Loop. Previous, Play/Pause, Next and Loop are the only transport buttons. The media worker retains low-level native transport support. Loop uses position rather than provider repeat modes.
- media.volume, media.mute and media.brightness operate on system hardware, not the selected track. Clamp levels to 0–100. Use Core Audio endpoint scalar/mute and WMI brightness for the matching primary panel, with DDC fallback for a compatible monitor. Unavailable devices disable the corresponding control. Avoid writing a laptop panel when a different display is primary. Test primary monitor changes, disconnected devices, sleep and wake. media.refresh requests fresh session information. Page close must release native handlers and child handles. Inspect the complete process tree while open, after Back and after repeated activation.

### Delivery #5 | Focus Timer and System Glance

Press Alt+T or click the timer icon. Choose Focus 25m, Break 5m or Long 15m. Custom reveals shortcuts for 15, 45 and 60 minutes plus minutes and seconds clamped to 5 seconds through 180 minutes. Set chooses a focus duration. Start begins timing, Pause preserves fractional seconds and Resume continues. Reset restores the selected duration. Skip advances without a completion notification. Ring defaults on and is shared with Settings. Back restores Shelf. Press the shortcut again to collapse. A running timer replaces the rest clock and puts a countdown in the Shelf, Media, Clipboard and Notes headers. Pause and reset remove it.

BackendService sends focus.toggle. The registry loads focus_timer. Commands on focus.command are tuples beginning with start, pause, resume, reset, skip_phase, set_preset, ring or glance. The backend stores a monotonic deadline and schedules only the next second boundary while running. Each callback verifies its identity under a lock so cancelled ticks cannot alter a replacement session. focus.state carries phase, label, status, total and remaining seconds, plus ring_enabled. On expiry a completed snapshot with zero seconds goes to focus.completed exactly once. The next phase is ready and idle. Focus queues a five-minute break. A break returns to the chosen focus duration. The shell.card event opens Focus Complete! or Break Over! above the current view for up to one minute. Choose Dismiss or start the queued phase. Sessions do not survive process exit.

FocusView requests focus.glance on entry and every three seconds while visible. Closing the page stops this refresh. Windows power status supplies battery percent and AC connection when available. A desktop without a battery shows No battery. App MB is summed process RSS including child workers. System RAM is machine-wide use. Network reports Windows connectivity without probing an external server. It cannot guarantee a particular website is reachable. The active glance reading can differ from the resting process tree measured by the launcher audit.

### Delivery #6 | Quick Scratchpad and pinned snippets

Alt+N or the note icon opens the Notes page. Quick Note supports Unicode and multiple lines. The count is in Python characters up to 10,000. Copy Note exports the whole draft. Clear empties it. Snippets opens an independent scroll area. Add Snippet opens a label and multiline text editor. Save returns to the list on success. Cancel abandons that form. Each row provides Copy, Edit and Delete. Whitespace-only fields and exact duplicate bodies are rejected. The saved list is independent of transient clipboard history. Copying a snippet can create a normal history entry subject to the existing filters. Deleting a snippet does not erase that clipboard copy.

The scratchpad module owns scratchpad.command requests and scratchpad.state snapshots. The snapshot includes note, saved, snippets and message. Autosave replaces a single pending 400 ms timer and commits the latest draft under the Database lock. Normal unload flushes pending work. An abrupt process kill before the delay can lose the last edit. The scratchpad_notes table has a single row with id 1. pinned_snippets uses stable integer IDs and unique content. SQLite and clipboard text are local and unencrypted. Avoid storing passwords or other secrets. Storage failure and clipboard contention must never produce false success messages.

### Shared integration and verification

The eight global shortcuts are Ctrl+Alt+Shift+P for visibility, Alt+O for OCR, Alt+P for pins, Alt+M for Media, Alt+T for Focus, Alt+N for Notes, Alt+Shift+E for the eyedropper/ruler and Alt+Shift+A for the 2-click markup snip. ToolPages creates pages lazily and forwards background events to Qt signals. Keyboard activation is scoped to the tool pages. The active file job and region selector retain priority. ModuleRegistry.unregister(name) detaches owned subscriptions and drop routes before teardown. Updating an older custom config requires adding focus_timer and scratchpad to enabled_modules if absent.

Run the complete suites in section 6 with the existing pill closed. The live audit uses a disposable copy of the checkout. It types into a real editor, waits for autosave, adds a snippet, verifies a clipboard round trip and checks one corresponding history entry. It runs the countdown during Media, history, merges, compression, pinning and OCR. The drift check compares every observed remaining value with elapsed monotonic time. The idle check runs after reset with the pages closed.

Windows 11 verification on 2026-12-15: 29 tests passed across eight pytest suites in 81.31 s. The isolated live desktop audit exited 0. All six hotkeys, physical cursor input, native note typing, clipboard history, ten successive transformations, six OCR selections and movable reference pins passed. Focus recorded 73 ticks with 29 ms maximum deviation from the monotonic reference. The Media-open process tree measured 54.28 MB. Post-stress peak was 20.54 MB, settled RSS was 21.34 MB and both CPU samples were 0.0% with no residual workers. A separate start_app.bat launch was visible at the top center and hit-tested. The trimmed resting process tree sampled 9.27 MB and 0.0% CPU over five seconds. These readings are machine-specific. FFmpeg was unavailable, so the audit covered the missing-codec path.

### Desktop preferences and extension contract

Open the shelf and choose the gear. frontend/app.py imports frontend/settings_window.py on first request. There is one non-modal window at a time. Closing unsubscribes its listener and requests deferred Qt deletion via WA_DeleteOnClose. The destroyed signal clears the application reference. Python modules and shared font caches can remain resident. Test object destruction separately from the process working set.

Preferences live in data/app.db, separate from clipboard history and notes in data/state.db. Each row of settings is a unique key and a JSON scalar. BackendService owns one SettingsStore and passes it to plugins through config.settings in on_load. The store validates known values, falls back to defaults when persisted input is invalid, commits before notifying subscribers and does not publish redundant writes. reset_all clears preferences without deleting personal content. A user-selected file must be a readable local PCM WAV on D or E. Missing files fall back to the generated bell. The generated WAV and the settings database are ignored by Git.

- General controls the per-user Windows Run entry, the optional 26-pixel resting strip over maximized windows and the click destination. Last tab remembers the current session's most recent page. Explicit Back returns to Shelf.
- Accessibility follows Windows text size, high contrast and animation preferences unless overridden. Longer notices double the dismissal time. The preview on this page, Appearance and Island shares the runtime outline and playback meter.
- Appearance controls floating or docked shape, the floating gap, rest content, overall and open zoom, playback meter and motion cadence. Balanced uses 16 ms on AC and 33 ms on battery for the active media wave. Choosing Media & status subscribes to the media worker even with the page closed. Other idle content releases it when leaving Media.
- Island sets alignment, edge margin, target monitor, a 2 px hidden sensor, hover delay, wheel direction and transition duration. Every screen mirrors the interactive window and transfers control on hover. A maximized browser gets 120 ms extra hover grace. The wheel controls volume at rest and changes pages over the drawer background.
- Island also offers independent volume, brightness and battery notices. backend/core/system_hud_monitor.py subscribes to Core Audio endpoint notifications on a background thread and registers native display brightness and power notifications. A change opens an adjustable level card or a battery notice. An open editor stays open. External displays may omit brightness notifications. Test on hardware by changing volume, using brightness keys, and disconnecting and reconnecting AC. Switch each notice off and repeat. Test Every screen with a second display attached, then select Main display and check that the mirror closes.
- Tools controls the timer bell, initial compression budget, automatic clipboard writes for files and OCR, initial pin opacity and history retention. The history filter defaults on. Turning it off can expose secrets in local history. Blank, oversized and Windows-excluded clipboard data remain ineligible. The selected history cap applies when reading and on subsequent writes.
- Keys reports the actual registration results captured by the existing hotkey manager. A conflict means another application or Windows already owns the shortcut. No temporary registrations occur when opening Settings.
- About identifies the desktop preview and data location and asks for confirmation before resetting. Search spans category, group, title, description, control metadata and available choices.

#### Desktop shells, radial tools and reference cards (2026-12-16)

Settings > Dock and Settings > Island / Notch control dock.enabled and island.enabled independently. Both may run together. Legacy shell.mode chooses a single shell during a conversion. Right-click the Dock to expand into a custom Island at the same clamped position or a centered top Notch. Right-click the bar to change its shape, collapse into Dock, open Settings or hide it. A Notch converts at the screen's top center. Custom islands can move freely. The aligned modes lock dragging. The edge margin adjusts the top and aligned side, while the hidden sensor remains flush with the top.

Each panel keeps Live preview above the scrolling form. Resting and Open reflect the selected size, shape, tools and progress style. The Dock supports 44–68 px orb and 220–360 px wheel diameters. Its center gap changes the wedge hit radius. Media styles are Circular Ring, Segmented Arc and Thick Glow Arc for Dock, and Wave Bar, Minimal Line and Segmented for the bar. The 120 × 4 hover indicator reveals the resting bar. Leaving starts a one-shot collapse unless disabled. The bar keeps focused editors open and resets More when it closes. The Downloads watcher snapshots existing files on activation and defaults on.

- frontend/dock_orb.py owns the orb and transitions. frontend/dock_wheel.py handles polar input and drag cancellation. frontend/dock_painter.py draws the segmented ring and live media timestamps. frontend/dock_radial_views.py binds each tool to the existing service and releases subscriptions on exit; frontend/dock_popups.py holds the full-note viewer, custom focus and quick-note dialogs.
- Shelf and Clipboard use 4, 6 or 8 items per page. Scroll to change pages and click the center to return. In Notes, the upper hub adds a snippet and the lower hub returns. Closing a snippet editor restores Notes. Output lists active render devices inside the current shell. Selecting an endpoint changes console and multimedia playback. Communications remains separate.
- Media shows artwork, title, a live MM:SS / MM:SS (or H:MM:SS past an hour) timestamp and a playback arc. Clicking the circular progress ring seeks to the clicked fraction, publishing media.seek in seconds. Previous, Play/Pause, Next, Loop and volume adjustments use the same media channel as the bar. Focus uses the shared countdown, three work presets, a five-minute break, Start/Pause/Resume and Reset. The dock Focus wheel adds a Custom wedge that opens a minutes/seconds popover; choosing it publishes focus.command start with separate minutes and seconds arguments (never a single total-seconds value), clamped by the shared timer. Notes opens a paged wheel of pinned snippets (label + first line, 4/6/8 per page, wheel to page, click a snippet for the full-note viewer with Copy/Edit/Delete, or the hub's + Quick Note for the draft editor). OCR and Pin start selection. Settings opens the same preferences window. Tool use keeps the bar hidden.
- The bar uses a horizontal button tray and Dock uses a radial wheel. Both use shell_actions for formats, compression, Send to Phone and Shelf. Send to Phone requires a phone.send subscriber. The current checkout has no companion transport. While dragging, the wheel stays open across gaps. Drop at the center, release elsewhere or press Escape to cancel.
- The worker converts ICO images and DOCX text, exports common PowerPoint text, tables and pictures, and paginates spreadsheet values. Complex Office formatting, charts and formulas without cached values may not reproduce. Media conversion uses FFmpeg on PATH or the imageio-ffmpeg executable in the project environment. GIF from audio renders a waveform.
- The worker tries LibreOffice in a private temporary profile, then uses portable document rendering. Slides retain selectable text and use compact image streams. Compression estimates the floor from a trial encoding, preserves PDF text and vector content, skips masked images, and never re-renders whole pages. A target below the floor can return a larger file with a safe-limit notice. Right-click a pinned image to copy, run OCR, adjust opacity, fit or toggle always-on-top. Resize at any edge or corner. Shift preserves the source aspect ratio.

The desktop pinboard uses the clipboard history filter for file URLs and text. Clipboard images and Alt+P captures become content-addressed PNGs under data/pinboard. SQLite stores the 50 most recent automatic entries separately from manual holds. The strip uses cached thumbnails and colored pins. Drag a preview into a local folder or file upload control, or drag a document preview into an editor. Windows negotiates file drops from local URLs. Each destination decides what it accepts. Hover for Save As, OCR Text or Copy and Remove. Removing a captured card can delete its managed PNG. Save permanent copies first. Clipboard history is independent of clearing the Shelf.

MediaHUD tracks the selected app and schedules a single cancellable deadline from duration, position, timestamp and rate. For playing tracks longer than three seconds, it seeks to zero at 1.2 seconds remaining with a two-second cooldown. A paused track has no deadline. Switching apps disables Loop. Closing the drawer keeps an enabled loop alive. A provider must expose a valid timeline and accept seeking.

Desktop visibility uses foreground and window geometry events. The clock schedules the next minute boundary. Native volume callbacks enqueue changes without polling. Test entry points include tests/backend/test_file_conversion_rules.py, tests/frontend/test_dock_radial_modes.py, tests/frontend/test_floating_orb_wheel.py, tests/frontend/test_pinboard_drag.py and tests/backend/test_media_hud.py.

#### Register a setting for delivery #7 or later

Use a stable, feature-prefixed key. Register in on_load before accessing it. A feature may instead contribute a descriptor to backend/core/settings_schema.py if the preference should be available even when the module is disabled. Keep ownership in one place. Example for an optional future tool:

```python
def on_load(self, bus, db, config):
    self.settings = config.settings
    self.settings.register_schema([{
        "key": "reading.words_per_minute",
        "category": "Tools",
        "group": "Reading",
        "title": "Reading speed",
        "description": "Estimate reading time using this speed.",
        "control": "slider",
        "min": 100,
        "max": 500,
        "unit": " wpm",
        "default": 220,
    }])
    self.speed = self.settings.get("reading.words_per_minute")

def on_event(self, topic, payload):
    if topic == "settings.changed" and payload["key"] == "reading.words_per_minute":
        self.speed = payload["value"]
```

Include settings.changed in ModuleCapabilities.topics for the registry to own cleanup. Its payload is {"key": key, "value": value}. Use settings.set(key, value) for edits from any other view. Reopening Settings picks up new descriptors, including new groups and categories. No feature-specific edits to SettingsWindow are required. Supported controls are toggle (bool), slider (integer or float min/max, optional step and unit), select or segmented (typed options), file_picker (local WAV, "builtin" for the generated bell) and hotkey_info (read-only). Reusing an identical descriptor is safe. Conflicting definitions are rejected. UI callbacks should cross threads via a Qt signal. Exercise restart persistence, invalid types, bounds, reset, live updates and unsubscribe in tests/backend/test_settings_store.py and tests/frontend/settings_checks.py.

### Recognition, countdown and emoji verification

The OCR subprocess normalizes luminance, inverts dark crops, scales small inputs up to 2.5 times within the WinRT dimension limit, applies autocontrast and an unsharp mask, and adds a 24 px white margin. A narrow postprocessing rule uses ink geometry to distinguish a round O from a narrower zero at the end of a keyboard shortcut. Tests render both Alt+O and Alt+0 next to PDF and 10. Ambiguous glyphs can still vary by typeface. Disable automatic OCR copying to keep results in the card and history only.

Use Alt+T, Custom, 0 min, 5 sec, Set and Start. Collapse the island or open Notes. Verify the centered alert and both actions. Ring follows the persisted setting. Tools offers Preview and a built-in reset alongside the custom WAV picker. backend/core/ringtone.py generates data/sounds/timer_ring.wav on demand using two harmonic components and a short attack and decay. Playback is asynchronous.

Alt+N activates the note editor on click. The default Windows Qt font engine and Segoe UI Emoji fallback support joined and multicolor glyphs. Verify paste and Win+. on an unlocked desktop. The note and snippet tests round-trip Urdu, joined emoji, modifiers and newlines through SQLite. The 10,000 limit counts code points, so a grapheme near the limit can span multiple positions.

## 5. End-state product catalogue

These numbers index capabilities, independently of the six delivery milestones above. Treat every entry as proposed unless it explicitly identifies a delivered subset. All shortcuts beyond section 4 are proposed defaults subject to conflict checks. Each expected result is an acceptance criterion. The last pillar separates power actions from visibility and software distribution from extensibility. #58 illustrates the open extension slot.

### Pillar 1 · Living top pill and ambient awareness

#### #01 Rest Glance (desktop implemented)

- **Trigger** Approach the top center or click the clock.
- **Surface** Keep a quiet clock and health dot until the user requests detail.
- **Expected result** The shelf opens without stealing clicks at transparent corners. Collapse restores the same anchor.
- **Implementation** Use screen-relative logical coordinates and a minute-aligned clock refresh. Recompute bounds on DPI or primary-display changes and test fullscreen suppression.

#### #02 Living Media Island (Media page implemented)

- **Trigger** Press Alt+M or choose Media while a player is available.
- **Surface** Show art, source, track, timeline and controls. A future compact track-change peek yields to file work.
- **Expected result** Seeking responds locally before acknowledgement. Changing sessions discards old progress and art.
- **Implementation** Reuse the visible-page worker and timestamp projection. For passive peeks require an event source within the idle budget. Test player exit during a seek.

#### #03 Top-bezel volume, brightness and Caps Lock HUD (sliders implemented)

- **Trigger** Use hardware keys or the quick sliders.
- **Surface** Briefly show a labeled meter or Caps state without taking focus.
- **Expected result** Bursts replace one card. An unsupported monitor shows no fabricated percentage.
- **Implementation** Subscribe to endpoint changes and keyboard state notifications. Debounce device changes and coalesce dismissal deadlines. Check external keyboards and monitor swaps.

#### #04 Which Speaker? output switcher

- **Trigger** Click the speaker name after connecting headphones.
- **Surface** List available endpoints with the active one checked and a sample action.
- **Expected result** Switch once, confirm actual routing and retain the prior choice if the target disappears.
- **Implementation** Identify endpoints by stable device IDs. Listen for device changes and use supported routing facilities or open Windows sound settings where direct switching is unavailable.

#### #05 Headphone-unplug auto-pause

- **Trigger** Enable the rule and unplug the listening device.
- **Surface** Show the paused player with a Resume action.
- **Expected result** Prevent accidental loud playback. Never start a previously paused player or resume automatically on reconnect.
- **Implementation** Correlate endpoint loss with the playing session and issue explicit pause once per loss. Suppress duplicate Bluetooth transitions and avoid global toggle fallback.

#### #06 Incoming call card and auto-pause

- **Trigger** Allow call-state sharing on a paired phone and receive a call.
- **Surface** Show a private incoming-call card with actions supported by that phone.
- **Expected result** Pause the selected playing session. Offer resume only after the call ends if the user has not changed tracks.
- **Implementation** Transmit call lifecycle IDs with minimal metadata. Require OS permissions for actions, expire missing end events and handle overlapping calls.

#### #07 WhatsApp peek and inline reply

- **Trigger** Opt in to a notification channel and expand a message.
- **Surface** Show a redacted preview until revealed. Expose Reply only for actionable notifications.
- **Expected result** Send exactly one reply to the displayed conversation or explain expiration without sending elsewhere.
- **Implementation** Bind the reply to the Android notification key and RemoteInput action. Use an expiring request ID and clear drafts on lock or unpair.

#### #08 Live activity cards

- **Trigger** Allow a rider, delivery or ETA notification and follow it.
- **Surface** A compact countdown expands to the last provider update and source shortcut.
- **Expected result** New estimates replace the existing trip. Completed trips disappear and stale estimates are labeled.
- **Implementation** Normalize approved structured notifications by provider and activity ID. Persist an expiry and schedule only meaningful display changes. Reject out-of-order updates.

#### #09 Battery health alerts

- **Trigger** Connect a laptop or paired phone crossing 15% while draining or 85% while charging.
- **Surface** Show the device, percentage and a dismissible charge or unplug suggestion.
- **Expected result** One alert per crossing. An 85% reminder must not imply hardware charging has stopped.
- **Implementation** Consume power broadcasts and peer telemetry with hysteresis. Enable actual charge caps only through verified vendor support. Test suspend and resume.

#### #10 Prayer time and next-event countdown

- **Trigger** Choose a locality, calculation method or calendar and enable reminders.
- **Surface** Show the next event and remaining minutes with optional discreet advance notice.
- **Expected result** Acknowledge, snooze or skip without shifting the next event. Handle midnight and travel.
- **Implementation** Compute prayer times locally with explicit timezone and daylight rules. Merge permitted calendar occurrences by UTC start and rearm on clock change.

#### #11 Connection and internet pulse

- **Trigger** Open network status or lose connectivity during a beam.
- **Surface** Distinguish local peer reachability, internet availability and optional measured latency.
- **Expected result** A LAN transfer continues during an internet outage. Failed probes show unknown latency.
- **Implementation** Use OS network-change events, one bounded user-initiated probe and independent peer acknowledgements. Avoid continuous ping traffic and captive-portal misclassification.

#### #12 Silent phone finder

- **Trigger** Choose Ring My Phone for a trusted device.
- **Surface** Show the device, acknowledgement and Stop control on both screens.
- **Expected result** The phone sounds only when its permissions allow and stops automatically. Offline requests expire.
- **Implementation** Send an authenticated one-use command with a short lifetime. Respect Android alert policy, rate-limit repeats and stop on local dismissal.

### Pillar 2 · Instant continuity and smart clipboard

#### #13 Live cross-device session continuity

- **Trigger** Choose Continue Here after moving between trusted devices.
- **Surface** Offer the latest eligible activity with source, age and a dismiss action.
- **Expected result** Resume only on explicit acceptance. Discard superseded offers and avoid a handoff bouncing back.
- **Implementation** Exchange versioned activity envelopes with origin ID, content locator, timestamp and expiry. Suppress private sessions and require a compatible receiver.

#### #14 Exact-timestamp video and tab handoff

- **Trigger** Send the active Edge tab at a chosen playback point.
- **Surface** Show site, tab title and timestamp on the destination.
- **Expected result** Open the same resource at that offset where supported. Otherwise present the link and time separately.
- **Implementation** Use an opt-in browser integration to read public URL and currentTime. Filter sensitive query parameters and adapt known timestamp formats. Test live streams and signed-in content.

#### #15 Article passage handoff

- **Trigger** Select a paragraph and choose Continue Reading.
- **Surface** Show a brief quote and domain before opening the article.
- **Expected result** Scroll to the matching passage or leave the quotation available if the page changed.
- **Implementation** Send a text fragment with bounded prefix and suffix context. Match normalized text locally and refuse ambiguous automatic selection. Never transfer cookies.

#### #16 PDF page continuity

- **Trigger** Share a document location from a participating reader.
- **Surface** Display document name, human page number and optional zoom.
- **Expected result** Resume on the same page of the same revision. Ask before transferring missing bytes.
- **Implementation** Bind a zero-based page index to a file digest and version. Validate page bounds at destination and fall back to page guidance for unsupported readers.

#### #17 Paste From Phone

- **Trigger** Press Ctrl+Shift+V in a destination editor after enabling the shortcut.
- **Surface** Offer the latest approved phone item with type and provenance.
- **Expected result** Paste once into the intended editor. A focus change leaves a copy-only option.
- **Implementation** Request a foreground-approved Android clipboard export. Bind the reply to the original window and expiry. Respect browser shortcut conflicts and protected inputs.

#### #18 Push PC selection to phone

- **Trigger** Press Ctrl+Shift+C with text selected.
- **Surface** Preview a bounded excerpt and select a trusted recipient.
- **Expected result** The receiving phone offers Copy and acknowledges receipt. Empty selection never resends stale clipboard data.
- **Implementation** Prefer accessible selection APIs. If authorized copying is required, verify a new clipboard sequence and restore only when no later user change would be lost.

#### #19 Policy-safe OTP bridge

- **Trigger** Explicitly share a permitted code from the phone for one sign-in.
- **Surface** Display only source and expiry until the user chooses one-time use.
- **Expected result** Expire after use or timeout. Never place codes in history, logs, suggestions or automatic sync.
- **Implementation** Use an ephemeral encrypted payload with replay protection and local unlock confirmation. Honor app restrictions and skip when confidentiality cannot be preserved.

#### #20 Dual-device clipboard vault (desktop history implemented)

- **Trigger** Open Clipboard or the proposed Alt+V shortcut.
- **Surface** Filter by device, TEXT, LINK, FILE or pinned status.
- **Expected result** Equivalent entries collapse while preserving pin state. Removing a peer revokes further reads.
- **Implementation** Extend local history with origin, stable content fingerprints and deletion records. Sync only opted-in entries and fetch file bytes separately with consent.

#### #21 Plain-text paste

- **Trigger** Press Ctrl+Alt+V over a rich-text destination.
- **Surface** Briefly indicate plain-text mode and expose Copy when paste is unavailable.
- **Expected result** Insert Unicode text without formatting, preserving paragraph breaks and RTL order.
- **Implementation** Read CF_UNICODETEXT or sanitize a permitted text representation. Guard target identity and clipboard sequence. Skip image-only inputs and prevent self-recording.

#### #22 Paste-in-order queue

- **Trigger** Select several entries in order and start a queue.
- **Surface** Show the next item index with Skip, Undo advance and Stop.
- **Expected result** Each confirmed paste advances once. Failed focus checks leave the cursor unchanged.
- **Implementation** Keep a session-local ordered list of entry IDs. Serialize requests, suppress key repeat, handle expired references and clear the queue on lock.

#### #23 Snippets and fill-in templates

- **Trigger** Choose a saved snippet and supply named fields.
- **Surface** Show only required inputs, then a final rendered preview.
- **Expected result** Repeated placeholders share one value. Cancel leaves the destination and clipboard intact.
- **Implementation** Store versioned plain-text templates locally. Parse a closed placeholder grammar without code evaluation. Validate required fields and keep private field values out of history.

### Pillar 3 · Files, phone camera scanner and local studio

#### #24 Edge File Beam

- **Trigger** Drop files onto a paired-device target in either direction.
- **Surface** Show destination, count, total bytes and per-transfer progress with Cancel.
- **Expected result** Acknowledge only verified complete files. A broken link permits bounded resume.
- **Implementation** Negotiate a manifest, free space and chunk hashes. Stage under validated names, reject traversal and finalize collision-free only after full digest verification.

#### #25 Multi-page phone document scanner

- **Trigger** Capture pages, correct corners, reorder and tap Send to PC.
- **Surface** Show page count during transfer and a desktop Ready to Paste card.
- **Expected result** Ctrl+V pastes one ordered PDF. Cancel removes incomplete pages without deleting phone originals.
- **Implementation** Apply perspective correction on the phone or isolated worker. Merge locally, verify count, write under workspace/Scans and publish CF_HDROP only on success.

#### #26 Wireless 4K phone webcam

- **Trigger** Pair the camera and explicitly start sharing into a meeting.
- **Surface** Display an unmistakable camera indicator, negotiated resolution and Stop on both devices.
- **Expected result** Provide 4K only when supported. Reduce bitrate or resolution under congestion and stop on revocation.
- **Implementation** Use an authenticated local stream, hardware encoding and supported Windows virtual camera provider. Bound frame queues and measure latency, heat and reconnect behavior.

#### #27 Local file compression (desktop implemented)

- **Trigger** Select a file, choose a byte budget or percentage and start.
- **Surface** Display before and target sizes, progress and the resulting file.
- **Expected result** Meet the budget without enlarging a small source. Preserve the original on impossible targets.
- **Implementation** Use a disposable worker and bounded quality and scale search. Verify final size and readability, test corrupt and read-only inputs and keep the result available for chaining.

#### #28 Document and media conversion (desktop subset implemented)

- **Trigger** Select an item and open Convert.
- **Surface** Offer only compatible targets. Show a clear reason for missing dependencies.
- **Expected result** Return a usable new file without promising lossless Office layout or codec coverage.
- **Implementation** Route by input and output family to isolated image, Office and optional FFmpeg adapters. Validate signatures, page or stream presence and unsupported media errors.

#### #29 Image-to-PDF merger (desktop implemented)

- **Trigger** Open Merge PDF with multiple images, select a subset and confirm.
- **Surface** Keep a scrollable grid and fixed footer with count, bulk selection and Cancel.
- **Expected result** Three chosen images yield three pages in displayed order and a new active shelf item.
- **Implementation** Freeze the chosen paths at submission. Decode separately, handle alpha and orientation and validate page count. Test nine items and a missing source.

#### #30 Instant drag-out shelf (desktop implemented)

- **Trigger** Drop files at the top edge and drag a thumbnail to another application.
- **Surface** Show compact thumbnails, sizes, Save As and Remove controls with horizontal overflow.
- **Expected result** A destination receives real file URLs. Removing a tile leaves the original safe.
- **Implementation** Use QDrag with local URLs and copy semantics. Retain staged paths throughout the drag and validate existence again before starting a chained action.

#### #31 QR guest share

- **Trigger** Choose a file and generate a temporary nearby download.
- **Surface** Display a scannable one-use invitation, expiry and Stop.
- **Expected result** Only the selected bytes are available. A second redemption or expired link is refused.
- **Implementation** Bind a short-lived local endpoint to the intended adapter with an unguessable grant. Require recipient confirmation and secure transport. Never expose directory browsing.

#### #32 Smart downloads auto-sorter

- **Trigger** Opt into a watched folder and preview extension or naming rules.
- **Surface** Show proposed destinations and allow per-item exclusion.
- **Expected result** Completed files move once. Incomplete downloads and ambiguous matches stay in place.
- **Implementation** Use filesystem notifications, completion checks and an operation journal. Validate both paths, avoid recursive moves and support undo without replacing newer files.

#### #33 Batch watermark and rename

- **Trigger** Select multiple files and preview a pattern or watermark.
- **Surface** Show original and proposed names plus a representative visual sample.
- **Expected result** Preserve originals by default and report partial failures individually.
- **Implementation** Preflight collisions and Windows reserved names. Apply a stable sequence and render overlays in a bounded worker. Keep a manifest for safe rollback.

#### #34 Offline OCR screen grab (desktop implemented)

- **Trigger** Press Alt+O, drag over readable text and release.
- **Surface** Show the dimension HUD and then line count with a shelf action.
- **Expected result** Recognized text reaches the clipboard. Esc cancels capture and an empty result leaves prior data intact.
- **Implementation** Crop locally with DPI-aware bounds and use a disposable WinRT OCR worker. Verify deletion after success and failure, language availability and offline operation.

### Pillar 4 · Focus, study and workspace mastery

#### #35 Pomodoro and focus timer (desktop countdown implemented)

- **Trigger** Choose focus and break lengths, then start a round.
- **Surface** A remaining-time badge expands to Pause, Skip and End.
- **Expected result** Resume accurately after sleep and issue one transition reminder per round.
- **Implementation** Persist phase and deadline, interpolate with a monotonic clock and reconcile on wake. Schedule display boundaries instead of a permanent animation.

#### #36 Distraction blocker and Zen dimmer

- **Trigger** Start a focus session with a chosen allowlist.
- **Surface** Dim unrelated surfaces with an obvious escape control and visible duration.
- **Expected result** Allowed work stays accessible. Ending the round removes every overlay even if an app closes.
- **Implementation** Track foreground changes and exclusions with OS hooks. Prefer reversible overlays and explicit browser integration. Never intercept system security prompts.

#### #37 Floating reference pins (desktop implemented)

- **Trigger** Press Alt+P, select a region, then drag or scroll the resulting card.
- **Surface** Keep the crop above work windows with Copy and a hover close control.
- **Expected result** Wheel input clamps opacity to 35–100%. Copy exports the picture and closing frees it.
- **Implementation** Retain the crop in the Qt card, hide the shell during selection and remove closed window references. Test repeated pins and display disconnect.

#### #38 Scratchpad and notes drawer (desktop draft and snippets implemented)

- **Trigger** Open Notes and type a short thought or paste a citation.
- **Surface** Expand one editor with autosave state, recent notes and search.
- **Expected result** Return to the last caret and recover committed drafts after restart.
- **Implementation** Debounce local SQLite writes with revision checks. Flush edits on close, separate notes from clipboard retention and preserve text on write failure.

#### #39 Window layout snapshots

- **Trigger** Save a named arrangement and restore it after docking.
- **Surface** Preview applications and monitor assignments with missing windows marked.
- **Expected result** Restore available windows within current work areas without silently launching missing programs.
- **Implementation** Record normalized bounds, display identity and show state. Match by application plus stable hints. Clamp positions after DPI changes and skip elevated windows.

#### #40 Per-app volume mixer (implemented)

- **Trigger** Expand the master volume row into active audio sessions from Media.
- **Surface** Show an application label, mute state, slider per session, and output device switcher.
- **Expected result** Adjust one stream without changing master output or another process.
- **Implementation** Core Audio enumerator, IPolicyConfig endpoint switching, and thread-isolated pycaw/comtypes worker child.

#### #41 Lecture audio recorder

- **Trigger** Confirm recording permission and choose microphone or system audio.
- **Surface** Show a persistent recording indicator, elapsed time, Pause and Stop.
- **Expected result** Finalize a playable local file and preserve completed segments if the device disappears.
- **Implementation** Use an isolated capture and encoding pipeline with bounded buffers, disk-space checks and recoverable segments. Never resume recording silently after restart.

#### #42 Offline or BYOK summarizer and translator

- **Trigger** Select text, language and explicit local or external processing mode.
- **Surface** Preview the exact outbound selection before a remote request and offer local-only cancellation.
- **Expected result** Return editable output beside the source. Offline mode sends nothing and failure never switches providers automatically.
- **Implementation** Run local inference in a disposable worker. Protect optional provider credentials, redact logs and bound request size, time and expense. Treat selected instructions as data.

#### #43 System health and memory glance

- **Trigger** Open the health view and optionally request cache release.
- **Surface** Show measured process RSS, CPU, worker count and sample age.
- **Expected result** Refresh on demand and report actual before and after values. Preserve active work.
- **Implementation** Sample the process tree, release owned idle caches and close unused workers. Avoid external process trimming or persistent telemetry. Recheck after return to rest.

### Pillar 5 · Screen tools and everyday micro-utilities

#### #44 Screen eyedropper

- **Trigger** Choose Pick Color and point at a desktop pixel.
- **Surface** Show a magnifier, swatch and HEX or RGB value.
- **Expected result** Click copies the displayed value. Esc preserves the clipboard.
- **Implementation** Reuse region capture with device pixel mapping and explicit sRGB conversion. Clamp edge samples and verify a known color at mixed DPI.

#### #45 Pixel ruler and alignment guide

- **Trigger** Drag between points and optionally hold an axis constraint.
- **Surface** Show delta X, delta Y and guide lines over the frozen desktop.
- **Expected result** Measurements follow physical pixels with a distinct logical-unit option. Escape clears guides.
- **Implementation** Map each display independently and identify discontinuities. Test reversed endpoints, negative origins and screen boundaries.

#### #46 Screenshot markup and redaction

- **Trigger** Capture a rectangle, then select arrow, text or opaque redaction.
- **Surface** Preview edits with undo and explicit Copy or Export.
- **Expected result** Redacted pixels cannot be recovered from exported layers, thumbnails or metadata.
- **Implementation** Flatten into a fresh bitmap, remove source metadata and validate export by reopening. Never publish the original crop while editing.

#### #47 QR from selection

- **Trigger** Select approved text or a URL and choose Generate QR.
- **Surface** Display a high-contrast code with quiet margins and a content preview.
- **Expected result** A scan returns the exact UTF-8 payload. Oversize content receives a size warning.
- **Implementation** Encode locally in an isolated helper. Bound payload and output dimensions, test round-trip decoding and never follow the supplied URL automatically.

#### #48 Unit, currency and timezone converter

- **Trigger** Enter a value and target units, currencies or cities.
- **Surface** Show the interpreted input, result and rate date or timezone offset.
- **Expected result** Copy a locale-correct answer. Flag stale rates and ambiguous daylight-saving times.
- **Implementation** Use decimal arithmetic and typed dimensions, cached dated rates with explicit refresh and timezone-aware conversion. Reject incompatible dimensions.

#### #49 Bluetooth quick-connect

- **Trigger** Open Devices and select a previously paired accessory.
- **Surface** Show current connection, progress and a Windows settings fallback.
- **Expected result** Confirm actual connection or surface timeout and Retry. Never pair without consent.
- **Implementation** Use supported per-profile device APIs and device events. Stop scans on view close and handle radios disabled mid-request.

#### #50 Wi-Fi and hotspot share

- **Trigger** Choose an owned network or hotspot and explicitly supply or authorize sharing details.
- **Surface** Reveal a temporary QR only after confirmation with a clear Hide action.
- **Expected result** A compatible phone joins by scanning. Locking hides the code and no secret enters history.
- **Implementation** Encode escaped Wi-Fi fields locally. Honor managed-network restrictions, avoid credential logging and never retrieve unrelated stored passwords.

### Pillar 6 · Pocket remote, automation and polish

#### #51 Phone trackpad and keyboard

- **Trigger** Authorize remote input on an unlocked PC and start a phone session.
- **Surface** Show a connected-device indicator and immediate local Disconnect.
- **Expected result** Gestures move the pointer and approved text reaches the focused normal application. Disconnect releases held keys.
- **Implementation** Authenticate each session, order input batches and bound motion queues. Stop on lock, lost heartbeat or privilege boundary. Test stuck modifiers.

#### #52 One-tap PC lock and sleep

- **Trigger** Choose Lock or Sleep from the paired phone after enabling power controls.
- **Surface** Distinguish the two actions and require additional confirmation for sleep when work is active.
- **Expected result** Apply one requested power action. Returning online cannot replay a stale request.
- **Implementation** Use device-specific grants, expiring nonces and supported Windows power APIs. Check available sleep states and never force-close documents.

#### #53 Panic-hide (desktop shortcut implemented)

- **Trigger** Press Ctrl+Alt+Shift+P or request the proposed paired visibility action.
- **Surface** Hide the shell immediately. Provide the same local shortcut and tray route to return.
- **Expected result** Restore one usable pill without duplicates. Hiding is a visibility action and does not lock Windows.
- **Implementation** Keep the global hotkey registered while hidden. Track user visibility separately from fullscreen suppression and test rapid toggles during capture.

#### #54 Custom obsidian and Mica skins

- **Trigger** Choose appearance, accent, contrast and motion preference.
- **Surface** Preview the rest pill, expanded view and selected controls before saving.
- **Expected result** Apply consistently without resizing hit targets. Revert safely on unsupported effects.
- **Implementation** Use shared theme tokens and capability checks for composition effects. Fall back to opaque high contrast when needed. Test all views at multiple scale factors.

#### #55 Interactive first-run walkthrough

- **Trigger** Start setup or replay it from Help.
- **Surface** Guide one practice drop, region selection and Media toggle, with Skip available throughout.
- **Expected result** Finish without requiring pairing or private files. Restore the real shelf unchanged.
- **Implementation** Use clearly labeled disposable fixtures, persist a versioned completion marker and clean up after cancellation. Show conflict remediation for unavailable shortcuts.

#### #56 Auto-update

- **Trigger** Check manually or opt into scheduled checks.
- **Surface** Display version, signed release details and install timing.
- **Expected result** Install only after verification and when no worker owns an unfinished job. Failed downloads leave the current build launchable.
- **Implementation** Stage on D, verify signature and digest against trusted release metadata, preserve compatible data and support rollback. Test corrupted packages and interrupted replacement.

#### #57 Modular plugin SDK (internal BaseModule implemented)

- **Trigger** A contributor adds a capability and enables its unique module name.
- **Surface** Surface only registered actions relevant to the current context.
- **Expected result** Load once, handle events and detach cleanly without changing sibling modules.
- **Implementation** Formalize the lifecycle below as a versioned API. Validate contracts and permissions, test duplicate names and isolate untrusted extensions outside the daemon. Current discovery is for trusted code.

#### #58 Open extension slot · example automation

- **Trigger** Opt into a rule such as suggesting compression after a large file arrives.
- **Surface** Preview the triggering event, proposed action and a disable switch.
- **Expected result** One qualifying arrival produces one suggestion. Generated outputs never trigger their own chain.
- **Implementation** This is an example rather than a locked product commitment. Use typed events, an allowlist, origin tracing, depth limits and a dry-run journal. Require consent for transfers and destructive actions.

## 6. Contributor runbook

### 6.1 Prepare Windows

Use a Windows 11 interactive desktop with Python 3.13 x64, Git and a writable D volume. The reference interpreter is 3.13.7. Provision the interpreter and tools on approved storage first. Run the following in PowerShell before invoking Python. Skip cloning on an existing checkout. Do not replace a working environment merely to update packages.

```powershell
$env:PIP_CACHE_DIR='D:\Caches\pip-cache'
$env:PYTHONPYCACHEPREFIX='D:\Caches\python\pycache'
$env:TEMP=$env:TMP='D:\Caches\tmp'
$env:PYTHONUTF8='1'
New-Item -ItemType Directory -Force -Path $env:PIP_CACHE_DIR,$env:PYTHONPYCACHEPREFIX,$env:TEMP,'D:\Projects'
git clone https://github.com/binigami/START-UP.git 'D:\Projects\First Startup'
Set-Location 'D:\Projects\First Startup'
py -3.13 -m venv .venv
$python='D:\Projects\First Startup\.venv\Scripts\python.exe'
& $python -m pip install -r requirements.txt -r tests/media-requirements.txt pytest pytest-qt
& $python main.py --backend-only --smoke-test
& $python main.py --smoke-test
```

Confirm the Windows OCR language is available for English fixtures. Ensure the optional FFmpeg executable is discoverable from an approved location before promising audio or video conversions. Run the launcher normally in an unlocked desktop. Headless mode can exercise kernel and module behavior but cannot demonstrate compositor hit tests, global shortcuts or a real selection. Use the tray Quit command before interactive tests so one process owns the hotkeys.

### 6.2 A first trusted module

Create a failing contract test first. For example, subscribe to example.result, publish example.request with a bounded request ID and expect one matching result. Repeat after closing the registry and expect no further deliveries. A minimal implementation in backend/modules/example.py would be:

```python
from backend.core.models import ModuleCapabilities
from backend.modules.base import BaseModule


class Example(BaseModule):
    def capabilities(self):
        return ModuleCapabilities(name="example", topics=("example.request",))

    def on_load(self, bus, db, config):
        self.bus = bus

    def on_event(self, topic, payload):
        if topic != "example.request" or not isinstance(payload, dict):
            return
        key = payload.get("id")
        if isinstance(key, str) and 0 < len(key) <= 64:
            self.bus.publish("example.result", {"id": key, "ok": True})

    def on_drop(self, payload):
        return False

    def on_unload(self):
        self.bus = None
```

Add example to enabled_modules in the test configuration. Discovery imports local packages, instantiates concrete classes without arguments and checks signatures and unique names. Keep constructors free of side effects even when disabled. Registry start passes bus, db and config, then subscribes declared topics. Do not subscribe a second time to the same request. Direct subscriptions return unsubscribe callbacks. Invoke them when the owner closes. Registry shutdown removes its subscriptions before reverse-order teardown.

The in-process EventBus is ContextBus. publish delivers a single payload to subscribers on the calling thread. get_latest reads a snapshot, not a durable queue. Keep mutable work private and publish fresh values. Marshal changes through Qt signals on the frontend. Use a distinct result topic to prevent recursion. For asynchronous requests include correlation and owner identity, drop stale replies and never publish credentials. For drops opt into accepts_drops, validate the actual DropPayload and return a truthy claim only when taking responsibility. The first claim stops routing. Never assume an extension is proof of a valid format.

For heavy work define an explicit worker request, result, error and cancellation contract. Launch with sys.executable and the approved environment. Reserve stdout for framed protocol data and bound stderr. Validate all destination paths before creation and on result acceptance. Close pipes, release OS registrations and reap the child on shutdown. Exercise worker crash, timeout, stale responses and repeated load/unload. New views must include a route back, keyboard access, focus restoration and geometry assertions.

### 6.3 Reproduce the verification

Keep the same PowerShell environment. Save current clipboard work and close unrelated media players before the controlled tests. Live tests move the cursor, change clipboard contents and exercise desktop shortcuts. Avoid typing during them.

```powershell
& $python -m pytest tests/backend tests/frontend -v
if ($LASTEXITCODE) { throw 'Regression suite failed' }
& $python -m backend.workers.media_probe WindowsProbe.test_live_players
if ($LASTEXITCODE) { throw 'Player fixture failed' }
& $python tests/live_e2e_audit.py
if ($LASTEXITCODE) { throw 'Desktop audit failed' }
& $python -m compileall -q backend frontend tests main.py
git diff --check
```

Review the suites separately. Core checks path safety, persistence and routing. Transformer covers generated documents and output handling. Capture checks actual OCR and cleanup. History tests filtering and deduplication. Media checks control projections, timing, fallback and lifecycle. Focus checks native shortcut registration, phase transitions and independent teardown. Scratchpad checks SQLite reload, Unicode and clipboard integration. Shell checks layouts and input. The separate audit stresses the live desktop. Keep its tracked audit helpers. Inspect first-party source with AST import checks and a 349-line maximum. Do not count installed packages as application code.

For real-player acceptance open one seekable track in Spotify and one in Edge. Press Alt+M and identify each source separately. Seek to 25%, 75% and back to 10%, including one drag across several timestamps. Compare the player's position with the local label after the lock expires. Enable Loop near the end of the timeline and verify a real restart after closing the drawer. Check the player itself after each acknowledgement. A provider may decline commands even when the UI is responsive. Record provider version, timeline availability, requested target, boolean result and observed state. Test track changes during the lock, close the player and confirm old data disappears.

Measure the whole app process tree after opening Media, after dismissal and after stress. Record RSS in decimal MB, interval CPU, worker count and sampling duration. Distinguish trimmed working set from peak memory and private allocations. A zero CPU sample describes that interval only. For a release, repeat across display scaling, low battery, monitor removal and a cold launch. Verify the native window is visible and top-center points actually hit it. Confirm transparent corners resolve to the application underneath.

### 6.4 Team workflow

Read AGENTS.md and CONTEXT.md, recall project memory and inspect git status before editing. Coordinate ownership of shared view and registry files. Preserve other contributors’ pending work. With a clean checkout:

```powershell
git switch main
git pull --rebase origin main
git switch -c feature/short-description
# Write a failing test, implement, run the checks above and update the handoff.
git status --short
git add -p
# Stage new files explicitly by path as well.
git diff --cached --check
git diff --cached --stat
git commit -m "feat(scope): describe the user-visible change"
git fetch origin
git rebase origin/main
git push -u origin HEAD
```

Resolve conflicts with the file owner and rerun affected suites after rebase. Open a review describing user steps, touched topics, test evidence, unsupported devices and rollback. Never commit private inputs, clipboard contents, tokens, local databases, caches or generated test outputs. Keep both specification copies byte-identical and add dated scope and evidence to CONTEXT.md. Check the remote branch SHA before handing off. Launch start_app.bat for the demo only after tests release the global shortcuts.
