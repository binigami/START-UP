"""Live Windows OCR with a private clipboard and isolated SQLite history."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from backend.core.paths import TEMP_DIR, ensure_safe_write_path


def run_probe():
    from tests.backend.test_clipboard_history import private_station
    private_station()
    from backend.core import clipboard
    from backend.core.database import Database
    from backend.core.event_bus import ContextBus
    from backend.modules.capture_ocr import CaptureOCR
    from threading import Event
    crop = ensure_safe_write_path(TEMP_DIR / "ocr_crop.png")
    with tempfile.TemporaryDirectory(dir=TEMP_DIR) as folder, Database(Path(folder)/"test.db") as db:
        bus = ContextBus()
        ready = Event()
        bus.subscribe("shell.card", lambda card: ready.set())
        original = crop.read_bytes()
        plugin = CaptureOCR()
        plugin.on_load(bus, db, None)
        plugin.on_event("capture.ocr", str(crop))
        assert ready.wait(30)
        plugin.on_unload()
        card = bus.get_latest("shell.card")
        assert "Copied" in card.title, card
        assert not crop.exists()
        text = clipboard.read()[1][0]
        assert "ORANGE" in text.upper() and "PLANET" in text.upper(), text
        assert db.query_recent_context()[0].text == text
        plugin.on_event("capture.hold", card)
        assert db.recent_shelf()[0].text == text
        from backend.core.settings_store import SettingsStore
        from types import SimpleNamespace
        store = SettingsStore(bus, Path(folder)/"ocr.db")
        try:
            store.set("tools.ocr_auto_copy", False)
            assert clipboard.copy_text("Keep me")
            with crop.open("xb") as out:
                out.write(original)
            plugin.on_load(bus, db, SimpleNamespace(settings=store))
            plugin.on_event("capture.ocr", str(crop))
            plugin.on_unload()
            assert bus.get_latest("shell.card").title.startswith("Recognized")
            assert clipboard.read()[1][0] == "Keep me"
            assert not crop.exists()
        finally:
            store.close()
        print(text)


class TestOCR(unittest.TestCase):
    def test_dark_small_text(self):
        for chord in ("Alt+O", "Alt+0"):
            with self.subTest(chord=chord):
                self.check_dark(chord)

    def check_dark(self, chord):
        from PySide6.QtGui import QImage, QFont, QPainter, QColor
        from PySide6.QtWidgets import QApplication
        from PySide6.QtCore import Qt
        import json
        app = QApplication.instance() or QApplication([])
        image = QImage(200, 32, QImage.Format_RGB32)
        image.fill(QColor("#13161d"))
        painter = QPainter(image)
        font = QFont("Segoe UI")
        font.setPixelSize(16)
        painter.setFont(font)
        painter.setPen(Qt.white)
        painter.drawText(image.rect(), Qt.AlignCenter, f"PDF   {chord}   10")
        painter.end()
        path = ensure_safe_write_path(TEMP_DIR / "ocr_crop.png")
        path.touch(exist_ok=False)
        try:
            self.assertTrue(image.save(str(path)))
            result = subprocess.check_output([sys.executable, "-m", "backend.workers.ocr_worker"],
                                             text=True, timeout=30)
            self.assertEqual("".join(json.loads(result).split()), f"PDF{chord}10")
            self.assertFalse(path.exists())
        finally:
            path.unlink(missing_ok=True)

    def test_live(self):
        from PySide6.QtGui import QImage, QFont, QPainter
        from PySide6.QtWidgets import QApplication
        from PySide6.QtCore import Qt
        app = QApplication.instance() or QApplication([])
        image = QImage(820, 180, QImage.Format_RGB32)
        image.fill(Qt.white)
        painter = QPainter(image)
        painter.setFont(QFont("Arial", 32))
        painter.drawText(image.rect(), Qt.AlignCenter, "ORANGE PLANET")
        painter.end()
        crop = ensure_safe_write_path(TEMP_DIR / "ocr_crop.png")
        with crop.open("xb") as stream:
            pass
        try:
            self.assertTrue(image.save(str(crop)))
            subprocess.run([sys.executable, __file__, "probe"], check=True, cwd=ROOT, timeout=45)
        finally:
            crop.unlink(missing_ok=True)


if __name__ == "__main__":
    if sys.argv[1:] == ["probe"]:
        run_probe()
    else:
        unittest.main()
