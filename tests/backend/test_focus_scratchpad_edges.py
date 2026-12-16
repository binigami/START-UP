"""Adversarial edge cases for Features #5 (Focus) and #6 (Scratchpad).

Every case here goes beyond the happy-path suites: malformed bus payloads,
boundary durations, double completion, hardware fallbacks, SQL-injection
text, rapid debounced bursts and listener hygiene after unload.
"""
import logging
import sys
import tempfile
import time
import unittest
from pathlib import Path
from threading import Event

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tests.backend.private_clipboard import private_clipboard
from backend.core import clipboard
from backend.core.database import Database
from backend.core.paths import STAGING_DIR, ensure_safe_write_path
from backend.modules.focus_timer import FocusTimer, power
from backend.modules.scratchpad import Scratchpad, bounded
from backend.service import BackendService


class NoisyLog(logging.Handler):
    def __init__(self):
        super().__init__(level=logging.ERROR)
        self.records = []

    def emit(self, record):
        self.records.append(record)


class FocusEdgeTests(unittest.TestCase):
    def setUp(self):
        self.service = BackendService()
        self.service.registry.start()
        self.timer = self.service.registry.owners["focus_timer"][0]
        self.noise = NoisyLog()
        logging.getLogger().addHandler(self.noise)
        self.timer.set_preset("focus", 25)

    def tearDown(self):
        logging.getLogger().removeHandler(self.noise)
        self.timer.reset()
        self.service.close()

    def publish(self, topic, payload):
        before = len(self.noise.records)
        self.service.bus.publish(topic, payload)
        self.assertEqual(len(self.noise.records), before,
                         f"subscriber error handling {topic} {payload!r}")

    def test_malformed_focus_commands_are_ignored(self):
        for payload in [(), (None,), ("chime",), ("set_preset",), ("unknown",),
                        ("pause", "junk"), ("resume", 1, 2),
                        ("reset", "x"), ("skip_phase", None), ("glance", 1)]:
            self.publish("focus.command", payload)
        self.assertTrue(self.timer.ring_enabled)
        state = self.timer.get_state()
        self.assertEqual(state["status"], "idle")
        self.assertEqual(state["remaining"], 300)
        self.assertIsNone(self.timer.timer)

    def test_boundary_and_nonnumeric_durations(self):
        cases = [
            (0, 60), (-10, 60), (1, 60), (180, 10800), (9999, 10800),
            (None, 1500), ("abc", 1500), (float("nan"), 1500),
            (float("inf"), 1500), (float("-inf"), 1500), (True, 1500),
            (False, 1500), (2.9, 120), ("45", 2700), ([], 1500),
        ]
        for minutes, expected in cases:
            self.timer.set_preset("custom", minutes)
            self.assertEqual(self.timer.get_state()["remaining"], expected, minutes)
        for mode, expected in [("break", 300), ("long", 900), ("bogus", 1500), (None, 1500)]:
            self.timer.set_preset(mode)
            self.assertEqual(self.timer.get_state()["total"], expected, mode)

    def test_rapid_state_thrash_single_timer(self):
        for _ in range(20):
            self.timer.start()
            self.timer.pause()
            self.timer.pause()
            self.timer.resume()
            self.timer.resume()
            self.timer.reset()
            self.timer.reset()
            self.timer.skip_phase()
        state = self.timer.get_state()
        self.assertEqual(state["status"], "idle")
        self.assertIsNone(self.timer.timer)
        self.timer.set_preset("focus", 25)
        for _ in range(10):
            self.timer.start()
        self.assertTrue(self.timer.timer.is_alive())
        self.timer.pause()
        self.assertIsNone(self.timer.timer)

    def test_completion_fires_once_and_labels_next_phase(self):
        done = Event()
        calls = []
        stop = self.service.bus.subscribe(
            "focus.completed", lambda s: (calls.append(s), done.set()))
        cards = []
        stop_card = self.service.bus.subscribe("shell.card", cards.append)
        try:
            self.timer.start(1)
            with self.timer.lock:
                self.timer.deadline = time.monotonic() + .05
            self.assertTrue(done.wait(3))
            time.sleep(.3)
            self.assertEqual(len(calls), 1, calls)
            self.assertEqual(calls[0]["remaining"], 0)
            self.assertEqual(calls[0]["phase"], "focus")
            state = self.timer.get_state()
            self.assertEqual(state["phase"], "break")
            self.assertEqual(state["status"], "idle")
            self.assertEqual(state["remaining"], 300)
            self.assertIsNone(self.timer.timer)
            self.assertTrue(cards)
            self.assertEqual(cards[-1].title, "Focus Complete!")
            self.assertIn("Break ready", cards[-1].subtitle)
            # A second pause past the deadline must not re-fire completion.
            with self.timer.lock:
                self.timer.deadline = time.monotonic() - 1
            self.timer.pause()
            time.sleep(.1)
            self.assertEqual(len(calls), 1)
        finally:
            stop()
            stop_card()

    def test_pause_at_deadline_completes_once(self):
        calls = []
        stop = self.service.bus.subscribe("focus.completed", calls.append)
        try:
            self.timer.start(1)
            with self.timer.lock:
                self.timer.deadline = time.monotonic() - 1
            self.timer.pause()
            self.assertEqual(len(calls), 1)
            self.assertEqual(self.timer.get_state()["phase"], "break")
            self.assertIsNone(self.timer.timer)
        finally:
            stop()

    def test_glance_fallback_without_battery_or_network(self):
        import backend.modules.focus_timer as focus_module
        original = focus_module.power
        try:
            for battery, ac in [(None, None), (128, None), (255, None), (101, True), (0, False)]:
                focus_module.power = lambda b=battery, a=ac: (b, a)
                glance = self.timer.get_system_glance()
                if battery is None or battery > 100:
                    self.assertIsNone(glance["battery"], (battery, ac))
                self.assertIn(glance["ac"], (True, False, None))
                self.assertGreaterEqual(glance["rss"], 0)
        finally:
            focus_module.power = original
        battery, ac = power()
        self.assertTrue(battery is None or 0 <= battery <= 100)
        self.assertIn(ac, (True, False, None))

    def test_hotkeys_and_unload_cleanup(self):
        pairs = [(m, v) for m, v, _ in self.service.hotkeys.bindings]
        self.assertEqual(len(pairs), len(set(pairs)))
        self.assertEqual(len(pairs), 8)
        self.assertIn((1, ord("T")), pairs)
        self.assertIn((1, ord("N")), pairs)
        self.assertTrue(self.service.registry.unregister("focus_timer"))
        self.assertFalse(self.service.bus._listeners["focus.command"])
        self.assertIsNone(self.timer.timer)


class ScratchpadEdgeTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(dir=ensure_safe_write_path(STAGING_DIR))
        self.db = Database(Path(self.tmp.name) / "edge.db")
        from backend.core.event_bus import ContextBus
        self.bus = ContextBus()
        self.pad = Scratchpad()
        self.addCleanup(self.bus.subscribe("scratchpad.command",
                        lambda payload: self.pad.on_event("scratchpad.command", payload)))
        self.pad.on_load(self.bus, self.db, None)
        self.noise = NoisyLog()
        logging.getLogger().addHandler(self.noise)

    def tearDown(self):
        logging.getLogger().removeHandler(self.noise)
        self.pad.on_unload()
        self.db.close()
        self.tmp.cleanup()

    def publish(self, payload):
        before = len(self.noise.records)
        self.bus.publish("scratchpad.command", payload)
        self.assertEqual(len(self.noise.records), before,
                         f"subscriber error handling {payload!r}")

    def test_malformed_scratchpad_commands_are_ignored(self):
        self.pad.save_note("keep me")
        self.pad.on_unload()
        self.pad.on_load(self.bus, self.db, None)
        for payload in [(), (None,), ("save_note",), ("add_snippet",),
                        ("update_snippet", 1), ("copy_snippet",), ("bogus", 1),
                        ("save_note", None), ("save_note", 123), ("save_note", b"x"),
                        ("delete_snippet", "not-a-number"), ("copy_snippet", None)]:
            self.publish(payload)
        self.assertEqual(self.pad.get_note(), "keep me")

    @private_clipboard
    def test_unicode_injection_and_oversize_text(self):
        urdu = "ٹیسٹ 123"
        injection = "'; DROP TABLE pinned_snippets;--"
        payload = urdu + "\n" + injection + "\n🌙 ```\ncode\n```"
        self.pad.delete_snippet(self.pad.add_snippet(payload, payload) or 0)
        key = self.pad.add_snippet("qa-label", payload)
        self.assertTrue(key)
        self.assertTrue(self.pad.copy_snippet(key))
        self.assertEqual(clipboard.read()[1], (payload,))
        rows = [r for r in self.pad.list_snippets() if r[0] == key]
        self.assertEqual(rows[0][1], "qa-label")
        self.assertEqual(rows[0][2], payload)
        # Table survives the injection attempt and stays queryable.
        self.assertTrue(self.pad.delete_snippet(key))
        self.assertTrue(self.pad.add_snippet("after", "table alive"))
        self.pad.save_note("x" * 12000)
        self.assertEqual(len(self.pad.get_note()), 10000)
        self.assertEqual(len(bounded(payload * 2000)), 10000)
        self.assertEqual(bounded("a\0b"), "ab")
        self.assertEqual(bounded(None), "")
        self.assertEqual(bounded(42), "")

    def test_blank_duplicate_and_missing_ids(self):
        self.assertFalse(self.pad.add_snippet("", "body"))
        self.assertFalse(self.pad.add_snippet("   ", "body"))
        self.assertFalse(self.pad.add_snippet("label", "  \n\t "))
        self.assertFalse(self.pad.add_snippet("label", ""))
        self.assertFalse(self.pad.update_snippet(999999, "ghost", "text"))
        self.assertFalse(self.pad.delete_snippet(999999))
        self.assertFalse(self.pad.copy_snippet(999999))
        first = self.pad.add_snippet("first", "same body")
        self.assertTrue(first)
        self.assertFalse(self.pad.add_snippet("second", "same body"))
        self.assertFalse(self.pad.update_snippet(first, "renamed", ""))
        self.assertTrue(self.pad.update_snippet(first, "renamed", "new body"))
        self.assertFalse(self.pad.add_snippet("copy", "new body"))
        self.assertTrue(self.pad.delete_snippet(first))
        self.assertFalse(self.pad.delete_snippet(first))
        self.assertEqual(self.pad.list_snippets(), [])

    def test_rapid_keystroke_burst_coalesces_and_persists(self):
        root = Path(self.tmp.name)
        db_path = root / "burst.db"
        pad = Scratchpad()
        pad.on_load(self.bus, self.db, None)
        for i in range(50):
            pad.save_note(f"burst {i}")
        time.sleep(.7)
        self.assertIsNone(pad.timer)
        row = self.db.conn.execute(
            "SELECT content FROM scratchpad_notes WHERE id=1").fetchone()
        self.assertEqual(row[0], "burst 49")
        key = pad.add_snippet("اردو عنوان", "ٹیسٹ 123 🌙")
        self.assertTrue(key)
        pad.on_unload()
        self.pad.on_load(self.bus, self.db, None)
        self.assertEqual(self.pad.get_note(), "burst 49")
        self.assertEqual(self.pad.list_snippets(),
                         [(key, "اردو عنوان", "ٹیسٹ 123 🌙")])

    def test_unload_cleanup(self):
        with BackendService() as service:
            self.assertTrue(service.registry.unregister("scratchpad"))
            self.assertFalse(service.bus._listeners["scratchpad.command"])


if __name__ == "__main__":
    unittest.main()
