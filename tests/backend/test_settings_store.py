"""Persistent schemas, validation and live updates."""
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from backend.core.event_bus import ContextBus
from backend.core.paths import TEMP_DIR, ensure_safe_write_path
from backend.core.settings_store import SettingsStore


class SettingsTests(unittest.TestCase):
    def test_tool_preferences(self):
        from backend.core.database import Database
        from backend.core.models import ContextItem
        from backend.core.clipboard import eligible
        bus = ContextBus()
        with TemporaryDirectory(dir=ensure_safe_write_path(TEMP_DIR)) as folder:
            store = SettingsStore(bus, Path(folder) / "app.db")
            try:
                with Database(Path(folder) / "state.db") as db:
                    db.settings = store
                    store.set("history.limit", 50)
                    for i in range(55):
                        db.update_history(ContextItem("text", f"row {i}", source="pc_clipboard"))
                    self.assertEqual(len(db.clipboard_items()), 50)
                    self.assertFalse(eligible("password: sample", store.get("history.filter")))
                    store.set("history.filter", False)
                    self.assertTrue(eligible("password: sample", store.get("history.filter")))
                    self.assertFalse(eligible(" " * 30, False))
                    self.assertFalse(eligible("x" * 9000, False))
            finally:
                store.close()

    def test_schema(self):
        bus = ContextBus()
        changes = []
        bus.subscribe("settings.changed", changes.append)
        with TemporaryDirectory(dir=ensure_safe_write_path(TEMP_DIR)) as folder:
            path = Path(folder) / "settings.db"
            store = SettingsStore(bus, path)
            self.assertTrue(store.get("focus.ring_enabled"))
            store.set("island.offset", 200)
            self.assertEqual(changes[-1], {"key": "island.offset", "value": 24})
            store.set("tools.pin_opacity", 1)
            self.assertEqual(store.get("tools.pin_opacity"), 35)
            for key, bad in (("focus.ring_enabled", "false"), ("island.position", "Middle"),
                             ("focus.ringtone", r"C:\x.wav"), ("island.offset", True)):
                with self.assertRaises((ValueError, PermissionError)):
                    store.set(key, bad)
            descriptor = dict(key="demo.enabled", category="New", group="Demo", title="Example",
                              description="Test option", control="toggle", default=False)
            store.register_schema([descriptor])
            store.set("demo.enabled", True)
            store.close()
            store = SettingsStore(bus, path)
            store.register_schema([descriptor])
            self.assertTrue(store.get("demo.enabled"))
            self.assertEqual(store.get("island.offset"), 24)
            store.reset_all()
            self.assertFalse(store.get("demo.enabled"))
            self.assertEqual(store.get("island.offset"), 2)
            store.close()
