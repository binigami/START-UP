"""Thread-safe atomic application configuration."""
from copy import deepcopy
import json
import os
from threading import RLock

from backend.core.paths import DATA_DIR, ensure_safe_write_path


class Config:
    defaults = dict(theme="dark_glass", pill_mode="island", pill_top_offset=2,
                    enabled_modules=["file_transformer", "shelf_memory", "capture_ocr", "clipboard_history", "media_hud", "focus_timer", "scratchpad", "audio_mixer"], idle_ram_limit_mb=65)
    _lock = RLock()

    def __init__(self, path=DATA_DIR / "config.json"):
        self.path = ensure_safe_write_path(path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        with self._lock:
            if not self.path.exists():
                self._write(self.defaults)

    def _read(self):
        with self.path.open(encoding="utf-8") as source:
            return deepcopy(self.defaults) | json.load(source)

    def _write(self, values):
        name = self.path.with_name(f".{self.path.name}.{os.urandom(12).hex()}.tmp")
        try:
            with open(name, "x", encoding="utf-8") as out:
                json.dump(values, out, indent=2)
                out.flush()
                os.fsync(out.fileno())
            os.replace(name, self.path)
        finally:
            if os.path.exists(name):
                os.unlink(name)

    def get(self, key):
        with self._lock:
            return self._read()[key]

    def set(self, key, value):
        with self._lock:
            values = self._read()
            values[key] = value
            self._write(values)
