"""Live Qt settings and phase alert interactions."""
import gc
import weakref
from pathlib import Path
from tempfile import TemporaryDirectory
from PySide6.QtCore import Qt, QEvent, QCoreApplication
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication
from backend.core.paths import TEMP_DIR, ensure_safe_write_path
from backend.core.settings_store import SettingsStore
from backend.service import BackendService
from frontend.app import FrontendApp


def verify(test):
    with TemporaryDirectory(dir=ensure_safe_write_path(TEMP_DIR)) as tmp:
        service = BackendService()
        service.settings.close()
        service.settings = service.config.settings = service.db.settings = SettingsStore(
            service.bus, Path(tmp) / "ui.db")
        with service:
            ui = FrontendApp(service)
            w = ui.window
            try:
                w.drawer()
                QTest.qWait(300)
                test.assertIsNone(ui.settings_window)
                service.settings.register_schema([dict(key="sample.on", category="Tools", group="Extra",
                    title="Sample tool", description="Test schema", control="toggle", default=False)])
                count = len(service.bus._listeners["settings.changed"])
                for _ in range(2):
                    w.settings_btn.click()
                    QTest.qWait(200)
                    panel = ui.settings_window
                    test.assertEqual(panel.width(), 800)
                    test.assertEqual(len(panel.nav), 8)
                    panel.search.setText("sample tool")
                    test.assertTrue(panel.rows["sample.on"].isVisible())
                    panel.rows["sample.on"].widget.click()
                    test.assertTrue(service.settings.get("sample.on"))
                    panel.search.setText("ringtone")
                    test.assertEqual([k for k, r in panel.rows.items() if r.isVisible()], ["tools.timer_ringtone"])
                    panel.search.setText("impossiblequery")
                    test.assertTrue(panel.empty.isVisible())
                    for category in panel.nav:
                        panel.nav[category].click()
                        QTest.qWait(40)
                        test.assertEqual(panel.scroll.horizontalScrollBar().maximum(), 0)
                        visible = [r for r in panel.rows.values() if r.isVisible()]
                        test.assertTrue(visible)
                        for r in visible:
                            test.assertTrue(r.rect().contains(r.widget.geometry()))
                        for a, b in zip(visible, visible[1:]):
                            test.assertFalse(a.geometry().intersects(b.geometry()))
                    panel.select("Appearance")
                    panel.rows["appearance.distance_from_top"].widget.setValue(16)
                    panel.rows["appearance.shape"].widget.buttons["Notch"].click()
                    panel.commit("island.position","Left")
                    panel.commit("a11y.reduce_motion", "On")
                    QTest.qWait(100)
                    test.assertEqual(w.y(), 0)
                    test.assertEqual(w.x(), w.screen_ref.geometry().x()+(w.screen_ref.geometry().width()-w.width())//2)
                    test.assertTrue(w.notch and w.reduced)
                    panel.select("Tools")
                    panel.rows["tools.timer_ring"].widget.click()
                    test.assertFalse(service.registry.owners["focus_timer"][0].ring_enabled)
                    panel.store.reset_all()
                    test.assertEqual(w.y(), 5)
                    ref = weakref.ref(panel)
                    panel.close()
                    del panel, visible, a, b, r
                    QCoreApplication.sendPostedEvents(None, QEvent.DeferredDelete)
                    QApplication.processEvents()
                    gc.collect()
                    test.assertIsNone(ui.settings_window)
                    test.assertIsNone(ref())
                    test.assertEqual(len(service.bus._listeners["settings.changed"]), count)
                service.settings.set("tools.timer_ring", False)
                service.settings.set("general.default_open_tab", "Focus")
                w.rest()
                w.open_default()
                focus = w.tools.pages["focus"]
                focus.more.click()
                focus.minutes.setValue(0)
                focus.seconds.setValue(5)
                focus.apply_time.click()
                test.assertEqual(focus.clock.text(), "00:05")
                focus.go.click()
                w.tools.open("notes")
                for _ in range(65):
                    QTest.qWait(100)
                    if w.machine.active[0] == "peek":
                        break
                test.assertEqual(w.machine.active[0], "peek", (service.bus.get_latest("focus.state"),
                                                              service.bus.get_latest("shell.card")))
                test.assertEqual(w.machine.active[1].title, "Focus Complete!")
                test.assertEqual([s for _, s in w.controls()], ["Dismiss", "Start Break"])
                QTest.mouseClick(w, Qt.LeftButton, pos=w.controls()[1][0].center())
                state = service.bus.get_latest("focus.state")
                test.assertEqual((state["phase"], state["status"]), ("break", "running"))
                service.bus.publish("focus.command", ("reset",))
                w.rest()
                timer = service.registry.owners["focus_timer"][0]
                timer.start(seconds=5)
                with timer.lock:
                    timer.deadline = 0
                timer.pause()
                QTest.qWait(250)
                test.assertEqual(w.machine.active[0], "peek")
                QTest.mouseClick(w, Qt.LeftButton, pos=w.controls()[0][0].center())
                test.assertEqual(w.machine.active[0], "rest")
            finally:
                ui.close()
                QCoreApplication.sendPostedEvents(None, QEvent.DeferredDelete)
