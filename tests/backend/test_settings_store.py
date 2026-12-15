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
                    store.set("tools.clipboard_limit", 100)
                    for i in range(55):
                        db.update_history(ContextItem("text", f"row {i}", source="pc_clipboard"))
                    self.assertEqual(len(db.clipboard_items()), 55)
                    store.set("tools.clipboard_limit", 50)
                    self.assertEqual(len(db.clipboard_items()), 50)
                    self.assertFalse(eligible("password: sample", store.get("tools.clipboard_filter_sensitive")))
                    store.set("tools.clipboard_filter_sensitive", False)
                    self.assertTrue(eligible("password: sample", store.get("tools.clipboard_filter_sensitive")))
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
            self.assertTrue(store.get("tools.timer_ring"))
            store.set("appearance.distance_from_top", 200)
            self.assertEqual(changes[-1], {"key": "appearance.distance_from_top", "value": 24})
            store.set("tools.pin_default_opacity", 1)
            self.assertEqual(store.get("tools.pin_default_opacity"), 35)
            for key, bad in (("tools.timer_ring", "false"), ("island.position", "Middle"),
                             ("tools.timer_ringtone", r"C:\x.wav"), ("appearance.distance_from_top", True)):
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
            self.assertEqual(store.get("appearance.distance_from_top"), 24)
            store.reset_all()
            self.assertFalse(store.get("demo.enabled"))
            self.assertEqual(store.get("appearance.distance_from_top"), 5)
            store.close()

    def test_native_startup(self):
        import winreg
        from backend.core.win_accessibility import RUN
        from backend.core.paths import ROOT_DIR
        with TemporaryDirectory(dir=ensure_safe_write_path(TEMP_DIR)) as folder, winreg.OpenKey(
                winreg.HKEY_CURRENT_USER, RUN, 0, winreg.KEY_READ | winreg.KEY_SET_VALUE) as run:
            def read():
                try:
                    return winreg.QueryValueEx(run, "First Startup")
                except FileNotFoundError:
                    return None
            prior = read()
            store = SettingsStore(ContextBus(), Path(folder)/"startup.db")
            try:
                store.set("general.launch_at_startup", True)
                self.assertEqual(read(), (f'"{ROOT_DIR / "start_app.bat"}"', winreg.REG_SZ))
                store.set("general.launch_at_startup", False)
                self.assertIsNone(read())
            finally:
                store.close()
                if prior:
                    winreg.SetValueEx(run, "First Startup", 0, prior[1], prior[0])
                elif read():
                    winreg.DeleteValue(run, "First Startup")
