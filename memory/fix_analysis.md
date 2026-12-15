## Fix Analysis for Feature #1 Bugs - COMPLETED

### Issue 1: Shelf interactivity for converted files
- **Location**: `frontend\shelf_tile.py`
- **Fix**: Added `OFFICE = {".docx", ".pptx", ".xlsx", ".txt"}` constant; extended conditions in `studio_controls()` and `paint_studio()` to show compression presets/slider and "Current/Target" size labels for office files; updated `formats_for()` to return `["PDF", "JPG", "PNG"]` for office file suffixes; added "DOC" tag/cyan color for office file icons.

### Issue 2: PDF compression size bloat (`+378%` Bug)
- **Location**: `backend\workers\pdf_image_worker.py`
- **Fix**: After `compress_pdf()` result, compare `len(compressed)` against `original`; if larger, preserve original file bytes and report original size; added `final_bytes` calculation that falls back to `temp.stat().st_size`.

### Issue 3: Office file format support
- **Location**: `backend\workers\pdf_image_worker.py`
- **Fix**: Added `docx`, `pptx`, `xlsx` format handling in `export_pdf()` function; added Office format options in `formats_for()` returning `["PDF", "JPG", "PNG"]`.

### All 4 test suites pass:
- `tests/backend/test_file_transformer.py`: 1/1 passed
- `tests/backend/test_core_backend.py`: 2/2 passed  
- `tests/frontend/test_shell_ui.py::FrontendChecks::test_full_app`: PASSED
- `tests/frontend/test_shell_ui.py::FrontendChecks::test_interactions`: PASSED
