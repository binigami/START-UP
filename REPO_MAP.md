# Repository Atlas

A quick reference for the START-UP project structure.

## backend/core/
- `artifacts.py`: Publish completed jobs.
- `clipboard.py`: Native Windows clipboard access.
- `config.py`: Configuration management.
- `database.py`: Bounded history storage.
- `event_bus.py`: In-process pub/sub bus.
- `hotkey_manager.py`: Global shortcut registration.
- `models.py`: Core data contracts.
- `module_registry.py`: Plugin discovery and lifecycle.
- `paths.py`: Project storage paths.
- `ringtone.py`: Timer sound generator.
- `screen_tools.py`: Geometry and color math for Eyedropper/Ruler/Markup.
- `settings_schema.py`: Declarative settings schema.
- `settings_store.py`: Persistent settings management.
- `window_context.py`: Foreground window sampling.

## backend/modules/
- `audio_mixer.py`: Per-app volume and audio endpoint controller.
- `base.py`: Base class for plugins.
- `capture_ocr.py`: Offline OCR trigger.
- `clipboard_history.py`: Clipboard tracking and deduplication.
- `file_transformer.py`: Media/document conversion queue.
- `focus_timer.py`: Focus sessions.
- `media_hud.py`: Media control and metadata.
- `scratchpad.py`: Local notes and snippets.
- `shelf_memory.py`: Shelf persistence.

## backend/workers/
- `audio_mixer_worker.py`: Isolated per-app mixer control via pycaw/comtypes.
- `audit_documents.py`: Audit test helpers.
- `document_pdf.py`: DOCX-to-PDF reflow.
- `media_controls.py`: Media transport bridge.
- `media_convert_worker.py`: FFmpeg conversion bridge.
- `media_devices.py`: Primary display and endpoint probe.
- `media_probe.py`: Live integration probe.
- `media_sessions.py`: Windows transport sessions.
- `media_worker.py`: Media transport worker.
- `ocr_worker.py`: WinRT OCR request worker.
- `pdf_image_worker.py`: PDF-to-image worker.

## frontend/
- `app.py`: Frontend entry and App controller.
- `audio_mixer_popover.py`: Audio mixer and output switcher UI.
- `card_renderer.py`: Pill rendering and hit regions.
- `clipboard_view.py`: Clipboard history drawer.
- `dock_orb.py`: Dock shell orb and transitions.
- `dock_painter.py`: Radial view painting.
- `dock_popups.py`: Radial wheel note viewer, custom focus and quick note dialogs.
- `dock_radial_views.py`: Radial wheel logic and sub-pages.
- `dock_wheel.py`: Polar input and drop dispatch.
- `drop_target.py`: Native drop handler.
- `edge_window.py`: Top-edge Shell pill.
- `focus_view.py`: Focus timer UI.
- `icons.py`: Vector icons.
- `island_preferences.py`: Shell geometry and mirroring.
- `loupe_paint.py`: Eyedropper/Ruler painting.
- `markup_canvas.py`: Markup vector drawing.
- `markup_editor.py`: Snip/markup workflow editor.
- `media_view.py`: Media player and hardware controls.
- `merge_picker.py`: PDF merge grid.
- `pinned_card.py`: Reference pinboard pins.
- `previews.py`: Tray and surface previews.
- `progress_card.py`: Progress card painting.
- `region_selector.py`: Region cropper.
- `scratchpad_view.py`: Notes and snippets UI.
- `screen_tools_host.py`: Screen tool host integration.
- `screen_tools_overlay.py`: Frozen screen capture overlay.
- `settings_widgets.py`: Settings form widgets.
- `settings_window.py`: Settings window panel.
- `shelf_layout.py`: Shelf drawer layout.
- `shelf_tile.py`: Shelf content tiles.
- `shelf_widgets.py`: Shelf UI widgets.
- `state_machine.py`: Shell surface state machine.
- `theme_tokens.py`: Centralized obsidian-glass palette, specular rims, accents, and animation tokens.
- `themes.py`: Legacy palette and typography.
- `thumbnails.py`: Shelf thumbnail caching.
- `tool_pages.py`: Drawer tool page registry.
- `tray_icon.py`: Tray application icon.

## tests/
- `backend/`: Headless core/worker verification.
- `frontend/`: Interactive shell/UI verification.
- `live_e2e_audit.py`: Desktop-wide interaction audit.


## Desktop refactor, 2026-12-16
- `backend/core/file_conversion_rules.py` separates format eligibility from shell destinations.
- `backend/workers/doc_optimizer.py` estimates safe bounds, optimizes PDF and Office resources and starts isolated LibreOffice exports.
- `backend/workers/audio_outputs.py` enumerates and selects active render endpoints for the mixer and BackendService.
- `frontend/compress_popup.py` renders the safe-window target-size slider before compression runs.
- `frontend/drop_actions.py` maps local drops to commands for the button tray and wheel.
- `frontend/media_styles.py` draws shared playback arcs and lines.
- `frontend/output_buttons.py` owns bar output selection and subscriptions.
- `frontend/pin_resize.py` computes anchored reference geometry.
- `frontend/settings_preview.py` renders the fixed preview above settings.
- `tests/backend/private_clipboard.py` isolates clipboard cases on a private Windows station.
- `tests/backend/test_doc_optimizer.py` checks selectable slides, size and bounds.
- `tests/frontend/layout_checks.py` verifies sibling geometry.
- `tests/frontend/test_all_settings_exhaustive.py` exercises preferences, reference edges, drag cancel and audio routing.
- `tests/shell_footprint.py` samples a fresh process tree per shell mode.


## File job progress and cancellation
- `frontend/drop_target.py` routes releases over tray destinations. A plain drop holds files on Shelf. `frontend/shelf_tile.py` publishes explicit conversions and compression.
- `backend/modules/file_transformer.py` owns the serial queue, file.cancel subscription, progress cards and completion events.
- `backend/workers/worker_pool.py` supervises each child independently of stdout and cleans up its own pending output.
- `backend/workers/pdf_image_worker.py` runs JSON jobs. `convert_worker.py` streams PDF exports and `doc_optimizer.py` reports page and image passes.
- `frontend/file_job_ui.py` manages cancellation, the Dock popup and error expiry. `progress_card.py` paints the Notch job.
- `tests/backend/test_pdf_5mb_progress.py` covers all PDF targets, deadlines and queue recovery. `tests/frontend/test_job_recovery.py` checks Notch drop routing, cancellation and failed job expiry.
