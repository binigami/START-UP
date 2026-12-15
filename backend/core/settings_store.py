"""Validated SQLite preferences and in-process change notifications."""
import json
import sqlite3
from threading import RLock
from backend.core.paths import DATA_DIR, ROOT_DIR, ensure_safe_write_path
from backend.core.settings_schema import desktop_schema


def startup(enabled):
    import winreg
    key = r"Software\Microsoft\Windows\CurrentVersion\Run"
    launcher = ensure_safe_write_path(ROOT_DIR / "start_app.bat")
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key, 0, winreg.KEY_SET_VALUE) as run:
        if enabled:
            winreg.SetValueEx(run, "First Startup", 0, winreg.REG_SZ, f'"{launcher}"')
        else:
            try:
                winreg.DeleteValue(run, "First Startup")
            except FileNotFoundError:
                pass


def validated(item, value):
    kind = item["control"]
    if kind == "toggle":
        if type(value) is bool:
            return value
    elif kind == "slider":
        if type(value) is int:
            return min(item["max"], max(item["min"], value))
    elif kind in ("select", "segmented"):
        if type(value) is type(item["default"]) and value in item["options"]:
            return value
    elif kind == "file_picker":
        if value == "":
            return ""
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
        self.schema = {}
        self.values = {}
        self.register_schema(desktop_schema())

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
                    value = validated(item, json.loads(row[0])) if row else default
                except (ValueError, TypeError, OSError):
                    value = default
                self.schema[key] = item
                self.values[key] = value

    def get(self, key):
        with self.lock:
            return self.values[key]

    def set(self, key, value):
        with self.lock:
            item = self.schema[key]
            value = validated(item, value)
            if self.values[key] == value:
                return value
            with self.conn:
                self.conn.execute("REPLACE INTO settings VALUES(?,?)", (key, json.dumps(value)))
                if key == "general.startup":
                    startup(value)
            self.values[key] = value
        self.bus.publish("settings.changed", dict(key=key, value=value))
        return value

    def reset_all(self):
        with self.lock:
            changes = [(k, item["default"]) for k, item in self.schema.items()
                       if self.values[k] != item["default"]]
            with self.conn:
                self.conn.execute("DELETE FROM settings")
                if self.values["general.startup"]:
                    startup(False)
            self.values.update(changes)
        for key, value in changes:
            self.bus.publish("settings.changed", dict(key=key, value=value))

    def close(self):
        with self.lock:
            self.conn.close()
