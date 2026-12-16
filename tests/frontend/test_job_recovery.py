"""Real Qt delivery, job cancellation and failure expiry."""
from PySide6.QtCore import Qt
from PySide6.QtTest import QTest
from frontend.app import FrontendApp
from tests.backend.test_pdf_5mb_progress import sample
from tests.frontend.test_settings_functional import isolated_service


def test_job_controls(qtbot):
    with isolated_service() as service:
        source = sample(service.db.path.parent)
        store = service.settings
        store.set("appearance.shape","Notch")
        store.set("tools.shelf_auto_copy",False)
        ui = FrontendApp(service)
        bar = ui.window
        controls = bar.file_ui
        try:
            for mode in ("bar","dock"):
                store.set("shell.mode",mode)
                service.bus.publish("file.convert",dict(input_path=str(source),target_format="pptx"))
                qtbot.waitUntil(lambda: controls.current is not None and controls.current.status=="processing")
                if mode=="bar":
                    bar.leaveEvent(None)
                    assert not bar.auto_close_timer.isActive()
                    button = controls.cancel
                else:
                    from PySide6.QtWidgets import QPushButton
                    button = controls.popup.findChild(QPushButton)
                assert button.isVisible()
                QTest.mouseClick(button,Qt.LeftButton)
                qtbot.waitUntil(lambda: controls.current is not None and controls.current.status=="failed")
                assert controls.current.title=="Cancelled" and not button.isVisible()
            store.set("shell.mode","bar")
            broken = source.with_name("broken.pdf")
            from backend.core.paths import ensure_safe_write_path
            ensure_safe_write_path(broken).write_bytes(b"not pdf")
            service.bus.publish("file.convert",dict(input_path=str(broken),target_format="docx"))
            qtbot.waitUntil(lambda: bool(bar.machine.job and bar.machine.job.title=="Transformation failed"))
            assert bar.progress==0 and controls.failure.isActive()
            qtbot.waitUntil(lambda:bar.machine.active[0]=="rest",timeout=4500)
            assert bar.machine.job is None and not controls.failure.isActive()
        finally:
            ui.close()


def test_real_notch_drop(qtbot):
    from PySide6.QtCore import QMimeData, QPointF, QUrl
    from PySide6.QtGui import QDragEnterEvent, QDropEvent
    from backend.core.paths import ensure_safe_write_path
    with isolated_service() as service:
        source = sample(service.db.path.parent)
        service.settings.set("tools.shelf_auto_copy",False)
        service.settings.set("appearance.shape","Notch")
        ui = FrontendApp(service)
        bar = ui.window
        try:
            mime = QMimeData()
            mime.setUrls([QUrl.fromLocalFile(str(source))])
            args = Qt.CopyAction,mime,Qt.LeftButton,Qt.NoModifier
            enter = QDragEnterEvent(QPointF(90,2),*args)
            ui.app.sendEvent(bar,enter)
            qtbot.waitUntil(lambda:bar.tray.isVisible())
            assert {"TXT","DOCX","PPTX","XLSX","PNG","JPG","Compress"} <= bar.destinations.keys()
            assert "PDF" not in bar.destinations
            button = bar.destinations["TXT"]
            pos = button.mapTo(bar,button.rect().center())
            ui.app.sendEvent(bar,QDropEvent(QPointF(pos),*args))
            qtbot.waitUntil(lambda:bool(bar.machine.job and bar.machine.job.status=="complete"),timeout=15000)
            txt = ensure_safe_write_path(bar.file)
            try:
                assert txt.suffix == ".txt"
                assert "Notch sample 5" in txt.read_text(encoding="utf8")
            finally:
                txt.unlink()
        finally:
            ui.close()
