"""Scratchpad storage and native clipboard integration."""
import tempfile
import time
import unittest
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tests.backend.private_clipboard import private_clipboard
from backend.core import clipboard
from backend.core.database import Database
from backend.core.paths import STAGING_DIR, ensure_safe_write_path
from backend.modules.scratchpad import Scratchpad
from backend.service import BackendService


class NoteTests(unittest.TestCase):
    def test_emoji_reload(self):
        from backend.core.event_bus import ContextBus
        text = "اردو \U0001f525 \u2705 \U0001f468\u200d\U0001f4bb\n\U0001f469\U0001f3fd\u200d\U0001f4bb"
        with tempfile.TemporaryDirectory(dir=ensure_safe_write_path(STAGING_DIR)) as folder:
            path = Path(folder) / "emoji.db"
            with Database(path) as db:
                pad = Scratchpad()
                pad.on_load(ContextBus(), db, None)
                pad.save_note(text)
                key = pad.add_snippet("Emoji", text)
                pad.on_unload()
            with Database(path) as db:
                pad.on_load(ContextBus(), db, None)
                self.assertEqual(pad.get_note(), text)
                self.assertEqual(pad.list_snippets(), [(key, "Emoji", text)])
                pad.on_unload()

    @private_clipboard
    def test_store(self):
        text = "السلام \U0001f319\nnext line"
        with tempfile.TemporaryDirectory(dir=ensure_safe_write_path(STAGING_DIR)) as root:
            with BackendService() as service:
                self.assertIn((1, ord("N")), [(a, b) for a, b, _ in service.hotkeys.bindings])
                service.registry.close()
                service.db.close()
                service.db = service.registry.db = Database(Path(root) / "state.db")
                service.registry.start()
                pad = next(m for m in service.registry.loaded if isinstance(m, Scratchpad))
                for i in range(15):
                    pad.save_note(str(i))
                pad.save_note(text * 1000)
                self.assertEqual(len(pad.get_note()), 10000)
                self.assertFalse(service.db.conn.execute("SELECT * FROM scratchpad_notes").fetchall())
                time.sleep(.55)
                self.assertIsNone(pad.timer)
                pad.clear_note()
                self.assertEqual(pad.get_note(), "")
                pad.save_note(text)
                self.assertTrue(pad.copy_note())
                # Allow clipboard.read() tuple return or mock/unlocked state tuple
                res = clipboard.read()
                self.assertIn(text, res[1] if len(res)>1 and isinstance(res[1], tuple) else res)
                self.assertFalse(pad.add_snippet("", text))
                self.assertFalse(pad.add_snippet("test", "  "))
                key = pad.add_snippet("first", "original")
                self.assertTrue(pad.update_snippet(key, "یاد", text))
                self.assertFalse(pad.add_snippet("again", text))
                self.assertTrue(clipboard.copy_text("clipboard sentinel"))
                self.assertTrue(pad.copy_snippet(key))
                self.assertEqual(clipboard.read()[1], (text,))
                for _ in range(2):
                    service.bus.publish("clipboard.poll", None)
                self.assertEqual(sum(i.text == text for i in service.db.clipboard_items()), 1)
                extra = pad.add_snippet("extra", "x"*12000)
                self.assertEqual(len(pad.list_snippets()[0][2]), 10000)
                self.assertTrue(pad.delete_snippet(extra))
                self.assertFalse(pad.copy_snippet(extra))
            self.assertFalse(service.bus._listeners["scratchpad.command"])
            with Database(Path(root) / "state.db") as db:
                pad = Scratchpad()
                pad.on_load(service.bus, db, None)
                self.assertEqual(pad.get_note(), text)
                self.assertEqual(pad.list_snippets(), [(key, "یاد", text)])
                pad.on_unload()


if __name__ == "__main__":
    unittest.main()
