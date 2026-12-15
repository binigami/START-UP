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
            assert len(items) == 2 and items[1].text == "sample"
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
            assert board.items()[0].text == "A private test"
            app.clipboard().setText("password: sample")
            QTest.qWait(180)
            image = QImage(180,100,QImage.Format_RGB32)
            image.fill(0xff38bdf8)
            app.clipboard().setImage(image)
            QTest.qWait(180)
            assert len(board.items()) == 2 and QImage(board.items()[0].text).size()==image.size()
            assert clipboard.copy_file(__file__)
            QTest.qWait(180)
            assert Path(board.items()[0].text) == Path(__file__)
        finally:
            board.close()
            for module in modules:
                module.on_unload()
