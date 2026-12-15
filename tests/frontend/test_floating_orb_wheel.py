from PySide6.QtCore import Qt, QPoint
from PySide6.QtTest import QTest
from frontend.app import FrontendApp
from tests.frontend.test_settings_functional import isolated_service


def test_orb():
    with isolated_service() as service:
        ui = FrontendApp(service)
        try:
            w = ui.window
            w.drawer()
            w.orb_btn.click()
            orb = ui.orb
            assert orb.isVisible() and not w.isVisible()
            QTest.mousePress(orb, Qt.LeftButton, pos=QPoint(26,26))
            QTest.mouseMove(orb, QPoint(12,32))
            QTest.mouseRelease(orb, Qt.LeftButton)
            assert service.settings.get("orb.x") == orb.x()
            assert service.settings.get("orb.y") == orb.y()
            assert not orb.wheel.isVisible()
            orb.move(w.screen_ref.availableGeometry().topLeft())
            QTest.mouseClick(orb, Qt.LeftButton)
            wheel = orb.wheel
            assert wheel.isVisible() and w.screen_ref.availableGeometry().contains(wheel.geometry())
            for i in range(8):
                assert wheel.hit(wheel.point(i)) == i
            QTest.mouseClick(wheel, Qt.LeftButton, pos=wheel.point(0))
            assert w.machine.active[0] == "expanded" and w.isVisible()
            w.rest()
            orb.menu.actions()[0].trigger()
            assert service.settings.get("island.mode") == "notch" and w.isVisible()
            ui.open_settings()
            ui.settings_window.select("Island")
            switch = ui.settings_window.rows["island.mode"].widget.buttons
            switch["orb"].click()
            assert orb.isVisible()
            switch["notch"].click()
            assert not orb.isVisible()
            from backend.core.settings_store import SettingsStore
            copy = SettingsStore(service.bus,service.settings.path)
            try:
                assert copy.get("orb.x") == service.settings.get("orb.x") != 80
                assert copy.get("orb.y") == service.settings.get("orb.y") != 180
            finally:
                copy.close()
        finally:
            ui.close()


def test_format_routes():
    from frontend.radial_wheel import jobs
    paths = ("a.png", "b.jpg")
    assert list(jobs("Merge PDF", paths, 500000)) == [("file.merge_pdf", dict(input_paths=paths))]
    assert list(jobs("Compress", paths, 500000))[1][1]["target_bytes"] == 500000
    for fmt in ("PNG", "JPG", "WEBP", "PDF", "DOCX"):
        assert list(jobs(fmt, ("a.pdf",), 500000))[0] == (
            "file.convert", dict(input_path="a.pdf", target_format=fmt.lower()))


def test_drop_wheel(tmp_path):
    from PySide6.QtCore import QMimeData, QUrl, QPointF
    from PySide6.QtGui import QDragEnterEvent, QDropEvent, QImage
    from backend.core.paths import ensure_safe_write_path
    from pathlib import Path
    from uuid import uuid4
    with isolated_service() as service:
        ui = FrontendApp(service)
        try:
            service.settings.set("island.mode","orb")
            service.settings.set("tools.shelf_auto_copy", False)
            source = ensure_safe_write_path(tmp_path/(uuid4().hex+".png"))
            image = QImage(100,100,QImage.Format_RGB32)
            image.fill(Qt.blue)
            assert image.save(str(source))
            mime = QMimeData()
            mime.setUrls([QUrl.fromLocalFile(str(source))])
            def enter(widget, p):
                event = QDragEnterEvent(QPointF(p),Qt.CopyAction,mime,Qt.LeftButton,Qt.NoModifier)
                ui.app.sendEvent(widget,event)
                assert event.isAccepted()
            orb = ui.orb
            enter(orb,orb.rect().center())
            wheel = orb.wheel
            assert wheel.isVisible() and wheel.paths == (str(source),)
            pos = wheel.point(wheel.labels.index("JPG"))
            enter(wheel,pos)
            drop = QDropEvent(QPointF(pos),Qt.CopyAction,mime,Qt.LeftButton,Qt.NoModifier)
            ui.app.sendEvent(wheel,drop)
            assert drop.isAccepted()
            for _ in range(200):
                QTest.qWait(50)
                if service.bus.get_latest("file.transformed"):
                    break
            item = service.bus.get_latest("file.transformed")
            assert item and Path(item.text).stem == source.stem
            output = ensure_safe_write_path(item.text)
            try:
                assert output.suffix == ".jpg" and not QImage(str(output)).isNull()
            finally:
                output.unlink(missing_ok=True)
        finally:
            ui.close()
