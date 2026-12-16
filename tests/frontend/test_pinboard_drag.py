from PySide6.QtWidgets import QApplication, QWidget
from PySide6.QtGui import QImage
from pathlib import Path


def test_drag():
    from frontend.pinboard_drag import make_drag
    app = QApplication.instance() or QApplication([])
    source = QWidget()
    drag = make_drag(source, "text", "text\nsecond")
    assert drag.mimeData().text() == "text\nsecond"
    path = str(Path(__file__).resolve())
    drag = make_drag(source, "file", path)
    assert Path(drag.mimeData().urls()[0].toLocalFile()) == Path(path)


def test_capture(tmp_path):
    from frontend.pinboard_shelf import Pinboard
    from backend.core.database import Database
    from backend.core.event_bus import ContextBus
    from backend.modules.clipboard_history import ClipboardHistory
    from backend.core.models import ContextItem
    app = QApplication.instance() or QApplication([])
    bus = ContextBus()
    with Database(tmp_path/"test.db") as db:
        history = ClipboardHistory()
        history.on_load(bus, db, None)
        for topic in ("clipboard.changed", "pinboard.add"):
            bus.subscribe(topic, lambda data, t=topic: history.on_event(t, data))
        board = Pinboard(bus, db, tmp_path)
        try:
            bus.publish("clipboard.changed", ContextItem("text","sample", source="pc_clipboard"))
            image = QImage(120,80,QImage.Format_RGB32)
            image.fill(0xff38bdf8)
            board.capture(image)
            board.capture(image)
            items = board.items()
            # Plain clipboard text no longer mirrors into the Shelf; only the
            # captured screenshot (a pinboard.add) lands on the shelf.
            assert len(items) == 1 and "sample" not in [i.text for i in items]
            assert QImage(items[0].text).size() == image.size()
        finally:
            board.close()


def test_windows_clipboard():
    import subprocess
    import sys
    subprocess.run([sys.executable, "-m", "tests.frontend.test_pinboard_drag"], timeout=25, check=True)


if __name__ == "__main__":
    from tests.backend.test_clipboard_history import private_station
    private_station()
    from PySide6.QtTest import QTest
    from tempfile import TemporaryDirectory
    from backend.core.paths import TEMP_DIR, ensure_safe_write_path
    from backend.core.database import Database
    from backend.core.event_bus import ContextBus
    from backend.core import clipboard
    from backend.modules.clipboard_history import ClipboardHistory
    from backend.modules.shelf_memory import ShelfMemory
    from frontend.pinboard_shelf import Pinboard
    app = QApplication([])
    with TemporaryDirectory(dir=ensure_safe_write_path(TEMP_DIR)) as temp, Database(Path(temp)/"test.db") as db:
        bus = ContextBus()
        modules = [ClipboardHistory(), ShelfMemory()]
        for module in modules:
            module.on_load(bus, db, None)
            for topic in module.capabilities().topics:
                bus.subscribe(topic, lambda data, t=topic, m=module: m.on_event(t, data))
        board = Pinboard(bus,db,Path(temp))
        try:
            app.clipboard().setText("A private test")
            QTest.qWait(180)
            app.clipboard().setText("password: sample")
            image = QImage(180,100,QImage.Format_RGB32)
            image.fill(0xff38bdf8)
            app.clipboard().setImage(image)
            QTest.qWait(180)
            # Strict separation: plain text and sensitive copies stay in the
            # Clipboard history; only the explicit screenshot capture reaches the Shelf.
            items = board.items()
            assert len(items) == 1 and QImage(items[0].text).size()==image.size()
            assert "A private test" not in [i.text for i in items]
        finally:
            board.close()
            for module in modules:
                module.on_unload()
