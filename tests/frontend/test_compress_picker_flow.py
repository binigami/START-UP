"""A real file drop must ask before launching a compression job."""
import pytest
from PySide6.QtCore import Qt, QUrl, QMimeData, QPointF
from PySide6.QtGui import QDragEnterEvent, QDropEvent
from PySide6.QtTest import QTest

from backend.core.paths import ensure_safe_write_path, COMPRESSED_DIR
from frontend.app import FrontendApp
from tests.backend.test_pdf_5mb_progress import sample
from tests.frontend.test_settings_functional import isolated_service


def drop(ui, path, dock):
    mime = QMimeData()
    mime.setUrls([QUrl.fromLocalFile(str(path))])
    args = Qt.CopyAction,mime,Qt.LeftButton,Qt.NoModifier
    target = ui.orb if dock else ui.window
    def enter(widget, point):
        event = QDragEnterEvent(QPointF(point),*args)
        ui.app.sendEvent(widget,event)
        assert event.isAccepted()
    enter(target,target.rect().center())
    if dock:
        target = ui.orb.wheel
        point = target.point(target.labels.index("Compress"))
        enter(target,point)
    else:
        ui.app.processEvents()
        button = target.destinations["Compress"]
        point = button.mapTo(target,button.rect().center())
    event = QDropEvent(QPointF(point),*args)
    ui.app.sendEvent(target,event)
    assert event.isAccepted()


@pytest.mark.parametrize("shape",["dock","Notch","Island"])
def test_confirm(qtbot,shape):
    with isolated_service() as service:
        src = sample(service.db.path.parent)
        store = service.settings
        store.set("tools.shelf_auto_copy",False)
        if shape=="dock":
            store.set("shell.mode","dock")
        else:
            store.set("appearance.shape",shape)
        ui = FrontendApp(service)
        sent = []
        service.bus.subscribe("file.compress",sent.append)
        try:
            drop(ui,src,shape=="dock")
            assert not sent
            picker = ui.window.compress_popup
            assert picker.isVisible()
            qtbot.waitUntil(picker.confirm.isEnabled,timeout=15000)
            low,high = picker.slider.minimum(),picker.slider.maximum()
            assert 0 < low < high == src.stat().st_size
            assert picker.slider.value()==round(picker.bounds["recommended_mb"]*1e6)
            picker.slider.setValue(low-1)
            assert picker.slider.value()==low
            picker.slider.setValue(high+1)
            assert picker.slider.value()==high
            target = low+(high-low)//3
            picker.slider.setValue(target)
            ui.window.leaveEvent(None)
            assert not ui.window.auto_close_timer.isActive()
            assert not sent
            picker.confirm.click()
            assert len(sent)==1 and sent[0]["target_bytes"]==target
            qtbot.waitUntil(lambda:bool(service.bus.get_latest("file.transformed")),timeout=30000)
            out = ensure_safe_write_path(service.bus.get_latest("file.transformed").text)
            try:
                assert 0 < out.stat().st_size <= target
                assert out.read_bytes().startswith(b"%PDF")
            finally:
                out.unlink()
        finally:
            ui.close()


def test_cancel(qtbot):
    with isolated_service() as service:
        src = sample(service.db.path.parent)
        ui = FrontendApp(service)
        bar = ui.window
        before = set(COMPRESSED_DIR.iterdir())
        try:
            bar.drawer()
            bar.file = src
            for escape in (False,True):
                bar.compress_btn.click()
                popup = bar.compress_popup
                qtbot.waitUntil(popup.confirm.isEnabled,timeout=15000)
                if escape:
                    QTest.keyClick(popup,Qt.Key_Escape)
                else:
                    popup.cancel.click()
                assert bar.compress_popup is None
                assert service.bus.get_latest("file.compress") is None
            assert before==set(COMPRESSED_DIR.iterdir())
        finally:
            ui.close()
