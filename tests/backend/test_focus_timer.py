"""Focus lifecycle, clock and power tests."""
import time
import unittest
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from threading import Event
from unittest.mock import patch
from backend.service import BackendService
from backend.modules.focus_timer import FocusTimer


class FocusTests(unittest.TestCase):
    def test_independent_unload(self):
        with BackendService() as service:
            bus = service.bus
            names = ("file_transformer", "shelf_memory", "capture_ocr", "clipboard_history", "media_hud", "audio_mixer")
            retained = {name: service.registry.owners[name][0] for name in names}
            listeners = {topic: tuple(bus._listeners[topic]) for module in retained.values()
                         for topic in module.capabilities().topics}
            bus.publish("focus.command", ("start",))
            timer = service.registry.owners["focus_timer"][0]
            for module, channel in (("focus_timer", "focus.command"), ("scratchpad", "scratchpad.command")):
                self.assertTrue(service.registry.unregister(module))
                self.assertFalse(service.registry.unregister(module))
                self.assertFalse(bus._listeners[channel])
                for topic, callbacks in listeners.items():
                    self.assertTrue(callbacks)
                    self.assertEqual(tuple(bus._listeners[topic]), callbacks)
            self.assertIsNone(timer.timer)
            self.assertEqual(set(service.registry.loaded), set(retained.values()))

    def test_native_bindings(self):
        import ctypes
        user = ctypes.windll.user32
        with BackendService() as service:
            for index, (modifier, code, _) in enumerate(service.hotkeys.bindings, 700):
                name = "+".join([n for bit, n in ((2, "Ctrl"), (1, "Alt"), (4, "Shift")) if modifier & bit] + [chr(code)])
                if name in service.hotkeys.status:
                    self.assertTrue(service.hotkeys.status[name], f"Hotkey {name} failed to register")

    def test_seconds_and_wav(self):
        import tempfile
        from backend.core.paths import TEMP_DIR, ensure_safe_write_path
        from backend.core.ringtone import bell, play
        from backend.core.settings_store import SettingsStore
        from backend.core.event_bus import ContextBus
        from types import SimpleNamespace

        with tempfile.TemporaryDirectory(dir=ensure_safe_write_path(TEMP_DIR)) as root:
            bus = ContextBus()
            store = SettingsStore(bus, Path(root) / "sound.db")
            sound = ensure_safe_write_path(Path(root) / "custom.wav")
            sound.write_bytes(bell().read_bytes())
            timer = FocusTimer()
            timer.on_load(bus, None, SimpleNamespace(settings=store))
            stop = bus.subscribe("settings.changed", lambda e: timer.on_event("settings.changed", e))
            try:
                self.assertTrue(timer.ring_enabled)
                store.set("tools.timer_ring", False)
                self.assertFalse(timer.ring_enabled)
                store.set("tools.timer_ringtone", str(sound))
                self.assertEqual(str(sound), timer.ringtone)
                self.assertEqual(play(timer.ringtone), sound)
                for m, s, expected in [(0, 0, 5), (0, 6, 6), (1, 5, 65), (180, 59, 10800)]:
                    timer.start(minutes=m, seconds=s)
                    self.assertEqual(timer.total, expected)
                timer.set_preset("break", 0, 5)
                timer.start()
                with timer.lock:
                    timer.deadline = time.monotonic() - .1
                timer.pause()
                self.assertEqual(bus.get_latest("shell.card").title, "Break Over!")
            finally:
                import winsound
                winsound.PlaySound(None, 0)
                timer.on_unload()
                stop()
                store.close()

    def test_clock(self):
        with BackendService() as service:
            timer = next(m for m in service.registry.loaded if isinstance(m, FocusTimer))
            bindings = {(a, b) for a, b, _ in service.hotkeys.bindings}
            self.assertEqual(len(bindings), 8)
            self.assertIn((1, ord("T")), bindings)
            for mode, minutes, expected in [
                ("focus", None, 25), ("break", None, 5), ("long", None, 15),
                ("custom", -10, 1), ("custom", 0, 1), ("custom", 9999, 180),
                ("custom", None, 25), ("custom", 45, 45), ("custom", 60, 60)
            ]:
                timer.set_preset(mode, minutes)
                self.assertEqual(timer.get_state()["remaining"], expected * 60)
            for _ in range(20):
                timer.start()
                timer.pause()
                self.assertIsNone(timer.timer)
                timer.resume()
                timer.reset()
                self.assertIsNone(timer.timer)
            done = Event()
            calls = []
            stop = service.bus.subscribe("focus.completed", lambda s: (calls.append(s), done.set()))
            timer.start(1)
            with timer.lock:
                timer.deadline = time.monotonic() + .1
            self.assertTrue(done.wait(2))
            self.assertEqual(calls[0]["remaining"], 0)
            self.assertEqual(timer.get_state()["phase"], "break")
            self.assertIsNone(timer.timer)
            timer.skip_phase()
            self.assertEqual(timer.get_state()["phase"], "focus")
            self.assertEqual(len(calls), 1)
            stop()
            with patch("backend.modules.focus_timer.power", return_value=(None, None)):
                self.assertIsNone(timer.get_system_glance()["battery"])
            self.assertGreater(timer.get_system_glance()["rss"], 0)
        self.assertFalse(service.bus._listeners["focus.command"])
        self.assertIsNone(timer.timer)


if __name__ == "__main__":
    unittest.main()
