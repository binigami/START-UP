"""Native clipboard checks without touching the interactive user's clipboard."""
import ctypes
from ctypes import wintypes
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))


def private_station():
    user = ctypes.windll.user32
    user.CreateWindowStationW.restype = wintypes.HANDLE
    station = user.CreateWindowStationW(None, 0, 0xF037F, None)
    assert station and user.SetProcessWindowStation(wintypes.HANDLE(station))


def probe():
    private_station()
    from backend.core import clipboard
    from backend.core.database import Database
    from backend.core.event_bus import ContextBus
    from backend.core.paths import TEMP_DIR
    from backend.modules.clipboard_history import ClipboardHistory
    from backend.modules.shelf_memory import ShelfMemory

    with tempfile.TemporaryDirectory(dir=TEMP_DIR) as folder, Database(Path(folder)/"test.db") as db:
        bus = ContextBus()
        history = ClipboardHistory()
        history.on_load(bus, db, None)
        bus.subscribe("clipboard.changed", lambda item: history.on_event("clipboard.changed", item))
        watcher = ShelfMemory()
        watcher.on_load(bus, db, None)
        try:
            for text in ("hello", "https://example.org", "hello", "123456", "password: abc", "   "):
                assert clipboard.copy_text(text)
                watcher.poll()
            assert clipboard.copy_file(__file__)
            watcher.poll()
            items = db.clipboard_items()
            assert [i.kind for i in items] == ["file", "text", "url"], items
            history.on_event("history.pin", items[1])
            history.on_event("history.copy", items[2])
            assert clipboard.read()[1][0] == items[2].text
            for i in range(110):
                assert clipboard.copy_text(f"message {i}")
                watcher.poll()
            assert len(db.clipboard_items()) == 100
            assert db.clipboard_items()[0].text == "hello"
        finally:
            watcher.on_unload()
            history.on_unload()


class TestHistory(unittest.TestCase):
    def test_native(self):
        subprocess.run([sys.executable, __file__, "probe"], check=True, timeout=30)


if __name__ == "__main__":
    if sys.argv[1:] == ["probe"]:
        probe()
    else:
        unittest.main()
