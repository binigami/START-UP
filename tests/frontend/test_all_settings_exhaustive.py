"""Shell and reference regressions."""
from PySide6.QtCore import QRect, QPoint, Qt
from frontend.pin_resize import anchored


def test_anchors():
    start = QRect(200, 200, 400, 240)
    for x in (Qt.LeftEdge, Qt.RightEdge, Qt.Edge(0)):
        for y in (Qt.TopEdge, Qt.BottomEdge, Qt.Edge(0)):
            if not (x or y):
                continue
            for delta in (QPoint(30, 40), QPoint(900, 900), QPoint(-900, -900)):
                for ratio in (None, 2):
                    r = anchored(start, x | y, delta, ratio)
                    assert r.width() >= 120 and r.height() >= 80
                    assert r.right() == start.right() if x == Qt.LeftEdge else r.left() == start.left()
                    assert r.bottom() == start.bottom() if y == Qt.TopEdge else r.top() == start.top()
                    if ratio:
                        assert abs(r.width() - ratio * r.height()) <= 1


def test_settings_controls(monkeypatch):
    from PySide6.QtTest import QTest
    from frontend.app import FrontendApp
    from tests.frontend.test_settings_functional import isolated_service
    from backend.core.settings_store import SettingsStore
    # Exercise the preference without altering the developer's login registration.
    startup = []
    monkeypatch.setattr("backend.core.settings_store.set_windows_startup",startup.append)
    with isolated_service() as service:
        ui = FrontendApp(service)
        try:
            ui.open_settings()
            panel, store = ui.settings_window, service.settings
            bar, orb = ui.window, ui.orb
            wheel = orb.wheel
            assert store.get("shelf.watch_downloads") is True
            for dock, island in ((True,False),(True,True),(False,True)):
                for key, desired in (("dock.enabled",dock),("island.enabled",island)):
                    if store.get(key)!=desired:
                        panel.rows[key].widget.click()
                QTest.qWait(330)
                assert (orb.isVisible(),bar.isVisible()) == (dock,island)
            for category in panel.nav:
                panel.select(category)
                ui.app.processEvents()
                assert not panel.scroll.isAncestorOf(panel.preview)
                for key, row in panel.rows.items():
                    item = store.schema[key]
                    if item["category"] != category:
                        continue
                    control = row.widget
                    kind = item["control"]
                    old = store.get(key)
                    if kind == "toggle":
                        control.click()
                        assert store.get(key) != old, key
                        control.click()
                    elif kind == "checklist":
                        for name, box in control.buttons.items():
                            for _ in range(2):
                                box.click()
                                assert (name in store.get(key)) == box.isChecked()
                                if key.startswith("dock."):
                                    assert (name in wheel.main_labels()) == box.isChecked()
                                else:
                                    assert (name in bar._pinned_bar_tools) == box.isChecked()
                    elif kind == "slider":
                        for number in (control.minimum(), control.maximum()):
                            control.setValue(number)
                            assert store.get(key) == number, key
                            if key=="dock.hub_gap_px":
                                assert wheel.inner() == 41+number
                    elif kind in ("select","segmented"):
                        for i, value in enumerate(item["options"]):
                            if kind == "segmented":
                                control.buttons[value].click()
                            else:
                                control.setCurrentIndex(i)
                                control.activated.emit(i)
                            assert store.get(key) == value, key
                    elif kind == "hotkey_info":
                        assert control.text()
                    else:
                        assert kind == "file_picker" and control.isEnabled()
                        from PySide6.QtWidgets import QFileDialog, QPushButton
                        from backend.core.ringtone import bell
                        chosen = str(bell())
                        monkeypatch.setattr(QFileDialog,"getOpenFileName",lambda *a,**kw:(chosen,""))
                        control.click()
                        assert store.get(key)==chosen
                        reset = next(b for b in row.findChildren(QPushButton)
                                     if b.accessibleName()=="Use built-in bell")
                        reset.click()
                        assert store.get(key)=="builtin"
                    store.set(key,old)
            assert startup == [True,False]
            for category, key in (("Dock","dock"),("Island","island")):
                panel.select(category)
                preview = panel.preview
                preview.mode("Resting")
                resting = preview.grab().toImage()
                preview.mode("Open")
                images = []
                for style in store.schema[key+".media_progress_style"]["options"]:
                    store.set(key+".media_progress_style",style)
                    image = preview.grab().toImage()
                    assert image != resting and image not in images
                    images.append(image)
            store.set("island.enabled",True)
            store.set("dock.enabled",True)
            store.set("island.auto_close_sec",1)
            bar.drawer()
            bar.more_btn.click()
            assert bar._overflow_open
            bar.leaveEvent(None)
            QTest.qWait(1300)
            assert not bar._overflow_open and not bar.auto_close_timer.isActive()
            copy = SettingsStore(service.bus,store.path)
            try:
                assert copy.values == store.values
            finally:
                copy.close()
        finally:
            ui.close()


def test_file_gap_and_outputs():
    from PySide6.QtCore import QMimeData, QUrl, QPointF
    from PySide6.QtGui import QDropEvent, QDragLeaveEvent
    from backend.core.event_bus import ContextBus
    from frontend.app import FrontendApp
    from tests.frontend.test_settings_functional import isolated_service
    with isolated_service() as service:
        ui = FrontendApp(service)
        try:
            service.settings.set("shell.mode","dock")
            wheel = ui.orb.wheel
            wheel.popup(("sample.pptx",))
            assert wheel.labels == ["PDF","Compress","Send to Phone","Shelf"]
            wheel.dragLeaveEvent(QDragLeaveEvent())
            assert wheel._drag_drop_active and wheel.isVisible()
            assert wheel.hit(wheel.point(0,45)) == -1
            mime = QMimeData()
            mime.setUrls([QUrl.fromLocalFile("sample.pptx")])
            wheel.dropEvent(QDropEvent(QPointF(wheel.rect().center()),Qt.CopyAction,mime,
                                       Qt.LeftButton,Qt.NoModifier))
            assert not wheel.isVisible() and not wheel._drag_drop_active
            bus = wheel.bus = ContextBus()
            bus.publish("audio.state",{"devices":[dict(name="USB",id="a",active=True),
                                                dict(name="HDMI",id="b",active=False)]})
            wheel.open_view("Output")
            assert wheel.labels == ("USB","HDMI")
            wheel.choose(wheel.point(1))
            assert bus.get_latest("audio.set_device")=="b"
            wheel.choose(wheel.rect().center())
            assert wheel.view=="Main"
        finally:
            ui.close()


def test_real_reference_drag(qtbot):
    from PySide6.QtGui import QPixmap
    from PySide6.QtTest import QTest
    from frontend.pinned_card import PinnedCard
    image = QPixmap(800,400)
    image.fill(Qt.white)
    pin = PinnedCard(image)
    qtbot.addWidget(pin)
    pin.setGeometry(80,90,400,250)
    pin.show()
    QTest.qWait(50)
    for point,delta in ((QPoint(3,120),QPoint(70,0)),(QPoint(120,3),QPoint(0,40)),
                        (QPoint(12,12),QPoint(30,15))):
        before = pin.geometry()
        QTest.mousePress(pin,Qt.LeftButton,pos=point)
        QTest.mouseMove(pin,point+delta)
        QTest.mouseRelease(pin,Qt.LeftButton,pos=point)
        assert pin.geometry().bottomRight()==before.bottomRight()
        assert pin.pos()==before.topLeft()+delta
    pin.toggle_fit()
    assert pin.preview.pixmap().size()==image.size()
    pin.toggle_fit()
    assert pin.preview.pixmap().width()<=pin.width()
