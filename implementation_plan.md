# Implementation Plan: Three Upgrades

## Upgrade 1: NotchPixel-Inspired Minimal Visual Thumbnail Shelf

### Affected Files
- `frontend/shelf_tile.py` - Complete redesign for minimal thumbnail shelf
- `frontend/card_renderer.py` - Update painting logic for new shelf style
- `frontend/themes.py` - Add NotchPixel accent colors if needed

### Key Changes

**frontend/shelf_tile.py** (currently ~190 lines, keep under 350):
- Replace the `Studio` class with a minimal `ThumbnailShelf` class
- Add thumbnail QPixmap generation from file paths (max 128x128, aspect-ratio fit)
- Replace `studio_controls()` with shelf-specific controls: close button, preset size badges, and drag handling
- Update `paint_studio()` to draw:
  - Minimal header with title and file count
  - Grid of rounded-thumbnail tiles (16x16 to 48x48) with subtle borders
  - No progress bars (shelf items are static thumbnails)
  - Drag silhouette preview when moving items
- Add `mousePressEvent` for item selection drag-start
- Add `studio_move` for drag completion
- Keep `activate_studio` handling for: "Clear", "×", folder, copy, and preset size badges
- Add `preset` tracking (500 KB, 1 MB, 2 MB) for compress targets

**Key line references in shelf_tile.py:**
- Lines 13-17: Add `thumbnail_size = QSize(96, 96)` and `IMAGES = {".jpg", ".jpeg", ".png", ".webp", ".bmp", ".tiff", ".pdf"}`
- Lines 36-46: Replace `Studio.init_studio()` → `ThumbnailShelf.__init__()` with `self.thumbnails = {}`
- Lines 49-68: Replace `Studio.load_studio()` → `ThumbnailShelf.load_sthelf()` that generates QPixmap thumbnails via `QPixmap.fromImage(QImage(path).scaled(thumbnail_size, Qt.KeepAspectRatio, Qt.SmoothTransformation))`
- Lines 70-90: Replace `Studio.studio_controls()` → shelf-specific control rectangles (close × at QRect(431, 8, 27, 27), preset badges, drag handle)
- Lines 92-155: Replace `Studio.paint_studio()` → `ThumbnailShelf.paint_studio()` with thumbnail grid drawing (lines 120-140 area)
- Lines 164-190: Replace `mousePressEvent` → support thumbnail click selection + drag start
- Lines 175-190: Replace `studio_move` → drag completion to publish "shelf.remove" or "shelf.copy"

**frontend/card_renderer.py** changes:
- Minimal: update `mark()` calls if shelf title changes, otherwise no changes needed since shelf has its own paint method

**Test considerations:**
- Add unit tests for thumbnail generation in `tests/frontend/`
- Verify QPixmap loading doesn't crash on unsupported files
- Test drag start/stop signals

---

## Upgrade 2: Interactive Merge PDF Visual Preview & Multi-Select Picker

### Affected Files
- `frontend/merge_picker.py` - **NEW FILE** (create, keep under 350 lines)
- `backend/workers/pdf_image_worker.py` - Add `merge_pdf` operation + visual preview data
- `frontend/shelf_tile.py` - Integrate merge_picker signals
- `frontend/card_renderer.py` - Preview rendering for merged PDFs

### Key Changes

**backend/workers/pdf_image_worker.py** modifications:
- Add `".pdf"` to `IMAGES` set (line 17) → `IMAGES = {".png", ".jpg", ".jpeg", ".bmp", ".webp", ".tiff", ".pdf"}`
- In `execute()` function, add `elif op == "merge_pdf":` branch (after line 214)
- Add merge_pdf output naming: `name = source.stem + "-merged.pdf"` (similar to line 215)
- Call `merge(paths, temp)` from the existing `merge()` function (lines 104-116)
- Return `dict(ok=True, output_path=str(published[0]), original_bytes=original, final_bytes=final, error=None)`

**Key line references in pdf_image_worker.py:**
- Line 17: Add `".pdf"` to IMAGES set
- Lines 192-194: Add `elif op == "merge_pdf":` before the final `raise ValueError`
- Line 215: Add `name = source.stem + "-merged.pdf"` in the merge_pdf branch
- Lines 224-225: Add `elif op == "merge_pdf": merge(paths, temp)` in the execute function

**frontend/merge_picker.py** (NEW - keep under 350 lines):
- Class `MergePicker(QWidget)` with:
  - `QListWidget` for multi-select file list (allow Ctrl+Click, Shift+Click)
  - Preview area showing first page of each PDF as thumbnail
  - "Merge" button that publishes `file.merge_pdf` with selected paths
  - "Cancel" button
  - Signal/slot for `bus.publish("file.merge_pdf", dict(input_paths=...))`
  - Method `select_all()`, `deselect_all()`, `invert_selection()`
  - `set_paths(paths: list[Path])` to populate the list
  - `selected_paths() → list[Path]` getter
- Use `fitz` to generate page 1 thumbnails (same as pdf_image_worker.extract_image)
- Layout: left list with checkable items, right preview area

**frontend/shelf_tile.py** integration:
- In `activate_studio`, add case forMerge PDF menu item or hotkey
- When "Merge PDF" preset is clicked, open `MergePicker` dialog
- Connect picker `merged` signal to shelf refresh

**Test considerations:**
- Test merge_pdf operation with 2+ PDFs via worker CLI
- Test merge_picker multi-select (Ctrl+Click, Shift+Click)
- Test preview thumbnail generation for first PDF page
- Ensure merged PDF is valid and readable

---

## Upgrade 3: Real Determinate Progress Bar

### Affected Files
- `frontend/card_renderer.py` - Update progress bar rendering for determinate mode
- `backend/workers/pdf_image_worker.py` - Add progress reporting in execute()
- `backend/workers/media_convert_worker.py` - Add progress reporting
- `frontend/app.py` or new `frontend/progress_card.py` - if creating new progress card

### Key Changes

**frontend/card_renderer.py** modifications (lines 96-103):
- Current code already has progress rendering (lines 96-103):
  ```python
  if card.progress is not None:
      top = 43 if card.actions else 53
      track = QRect(14, top, w-28, 3 if card.actions else 5)
      rounded(p, track, 2, ELEVATED, BORDER)
      filled = QRect(track)
      filled.setWidth(round(track.width() * card.progress / 100))
      if filled.width() > 0:
          rounded(p, filled, 2, color, color)
  ```
- Enhancement: Change from indeterminate-like to proper determinate bar
- Add `progress` argument to `SurfaceCard` if not already present (it is: `progress: int | None = None`)
- When `card.progress` is not None, draw a filled progress bar with:
  - Track background in MUTED
  - Filled portion in CYAN with rounded corners
  - Optional percentage text label at end
- When `card.progress` is None, hide the bar (current behavior)

**backend/workers/pdf_image_worker.py** progress:
- Modify `execute()` to yield/return progress updates
- Since worker is single-job, add progress reporting via bus publish mid-execute
- Or: add `progress` field to job dict and have frontend listen for `file.progress` events
- Simpler approach: add progress percentage calculation based on bytes processed

**backend/workers/media_convert_worker.py** progress:
- Similar progress reporting via subprocess output parsing
- Or emit progress via bus at milestones (start, 50%, done)

**New file option: frontend/progress_card.py** (keep under 350 lines):
- Could create a dedicated progress card component
- But given card_renderer.py already handles progress, may not be needed
- If creating: class `ProgressCard` with determinate QProgressBar, percentage label, cancel button

**Test considerations:**
- Test progress bar renders at 0%, 50%, 100%
- Test progress bar hides when progress is None
- Test worker emits progress events correctly
- Test live app shows determinate bar during actual compress/convert operations

---

## Cross-Upgrade Considerations

### Event Bus Topics
- `file.merge_pdf` - new topic for merge picker (upgrade 2)
- `file.progress` - new topic for progress updates (upgrade 3, optional)
- `shelf.refresh` - shelf refresh after operations

### Configuration
- `backend/core/config.py` - may add `progress_update_interval` if needed
- No new config keys needed for these upgrades

### RAM Budget Impact
- All upgrades stay under 65 MB idle RAM budget
- Thumbnail generation: QPixmap scaled is lightweight
- PDF merge: fitz in-memory, no temp large files
- Progress bar: negligible overhead

### Modularity Check
- All code stays within `< 350 lines/file` constraint
- Backend workers remain GUI-independent (no Qt imports)
- Frontend changes only in `frontend/` directory
- Communication via event bus and model contracts