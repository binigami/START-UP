"""Validated SQLite preferences and in-process change notifications."""
import json
import sqlite3
from threading import RLock
from backend.core.paths import DATA_DIR, ROOT_DIR, ensure_safe_write_path
from backend.core.settings_schema import desktop_schema


from backend.core.win_accessibility import set_windows_startup

LEGACY = {'island.edge_margin': 'island.edge_margin_px', 'dock.watch_downloads': 'shelf.watch_downloads', 'island.mode': 'shell.mode',
          'general.startup': 'general.launch_at_startup',
          'general.slim': 'general.slim_under_maximized',
          'general.open': 'general.default_open_tab',
          'island.offset': 'appearance.distance_from_top',
          'island.shape': 'appearance.shape',
          'island.motion': 'a11y.reduce_motion',
          'focus.ring_enabled': 'tools.timer_ring',
          'focus.ringtone': 'tools.timer_ringtone',
          'shelf.target': 'tools.shelf_preset_kb',
          'shelf.copy': 'tools.shelf_auto_copy',
          'ocr.copy': 'tools.ocr_auto_copy',
          'tools.pin_opacity': 'tools.pin_default_opacity',
          'history.limit': 'tools.clipboard_limit',
          'history.filter': 'tools.clipboard_filter_sensitive'}


def validated(item, value, restoring=False):
    if item["key"] in ("appearance.shape","island.position") and isinstance(value,str):
        value = value.title()
    kind = item["control"]
    if kind == "toggle":
        if type(value) is bool:
            return value
    elif kind == "slider":
        if type(value) in (int, float):
            return min(item["max"], max(item["min"], value))
    elif kind in ("select", "segmented"):
        if type(value) is type(item["default"]) and (value in item["options"] or (restoring and item["key"] == "island.monitor" and value.startswith("Display "))):
            return value
    elif kind == "checklist":
        if isinstance(value, list) and all(isinstance(x, str) and x in item["options"] for x in value):
            return list(value)
    elif kind == "file_picker":
        if value in ("builtin", ""):
            return item["default"]
        if isinstance(value, str):
            from backend.core.ringtone import validate_wav
            return str(validate_wav(value))
    elif kind == "hotkey_info" and value == item["default"]:
        return value
    raise ValueError("Invalid value for " + item["key"])


class SettingsStore:
    def __init__(self, bus, path=DATA_DIR / "app.db"):
        self.bus = bus
        self.path = ensure_safe_write_path(path)
        self.path.parent.mkdir(parents=True, exist_ok=True)
        self.lock = RLock()
        self.conn = sqlite3.connect(self.path, check_same_thread=False)
        self.conn.execute("CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        with self.conn:
            for old, new in LEGACY.items():
                row = self.conn.execute("SELECT value FROM settings WHERE key=?", (old,)).fetchone()
                if row:
                    value = row[0]
                    if old == "island.mode":
                        value = json.dumps("dock" if value == '"orb"' else "bar")
                    if old == "island.motion":
                        value = json.dumps("On" if json.loads(value) == "Reduced" else "Off")
                    self.conn.execute("INSERT OR IGNORE INTO settings VALUES(?,?)", (new, value))
                    self.conn.execute("DELETE FROM settings WHERE key=?", (old,))
        self.schema = {}
        self.values = {}
        self.register_schema(desktop_schema())
        if self.get("shell.mode") == "dock" and not self.conn.execute(
                "SELECT 1 FROM settings WHERE key IN ('dock.enabled','island.enabled')").fetchone():
            self.set("dock.enabled", True)
            self.set("island.enabled", False)

    def register_schema(self, items):
        with self.lock:
            for descriptor in items:
                item = dict(descriptor)
                for field in ("category", "group", "title", "description", "key", "control", "default"):
                    if field not in item:
                        raise ValueError("Missing " + field)
                key = item["key"]
                if key in self.schema:
                    if item != self.schema[key]:
                        raise ValueError("Conflicting setting " + key)
                    continue
                default = validated(item, item["default"])
                if default != item["default"]:
                    raise ValueError("Default outside bounds")
                row = self.conn.execute("SELECT value FROM settings WHERE key=?", (key,)).fetchone()
                try:
                    value = validated(item, json.loads(row[0]), restoring=True) if row else default
                except (ValueError, TypeError, OSError):
                    value = default
                self.schema[key] = item
                self.values[key] = value

    def get(self, key, default=None):
        if key=="island.edge_margin":
            key = "island.edge_margin_px"
        with self.lock:
            return self.values.get(key, default)

    def set(self, key, value):
        if key=="island.edge_margin":
            key = "island.edge_margin_px"
        if key == "shell.mode" and value in ("dock", "bar"):
            self.set("dock.enabled", value == "dock")
            self.set("island.enabled", value == "bar")
        with self.lock:
            item = self.schema[key]
            value = validated(item, value)
            if self.values[key] == value:
                return value
            with self.conn:
                self.conn.execute("REPLACE INTO settings VALUES(?,?)", (key, json.dumps(value)))
                if key == "general.launch_at_startup":
                    set_windows_startup(value)
            self.values[key] = value
        self.bus.publish("settings.changed", dict(key=key, value=value))
        return value

    def reset_all(self):
        with self.lock:
            changes = [(k, item["default"]) for k, item in self.schema.items()
                       if self.values[k] != item["default"]]
            with self.conn:
                self.conn.execute("DELETE FROM settings")
                if self.values["general.launch_at_startup"]:
                    set_windows_startup(False)
            self.values.update(changes)
        for key, value in changes:
            self.bus.publish("settings.changed", dict(key=key, value=value))

    def close(self):
        with self.lock:
            self.conn.close()
