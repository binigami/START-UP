"""Exercise the visible native pill and measure the full launcher at rest."""
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from tests.live_process import check_idle


def _set_shell_mode(mode):
    from backend.core.event_bus import ContextBus
    from backend.core.settings_store import SettingsStore
    probe = SettingsStore(ContextBus(), path=Path("data/app.db"))
    try: previous = probe.get("shell.mode"); probe.set("shell.mode", mode)
    finally: probe.close()
    return previous


class FrontendChecks(unittest.TestCase):
    def test_settings_window(self):
        from tests.frontend.settings_checks import verify
        verify(self)
    def test_wave_controls(self):
        from tests.frontend.media_checks import check_media
        check_media(self)

    def test_full_app(self):
        # Drive the real launcher without importing Qt or test libraries in its process.
        import ctypes, time, psutil
        from ctypes import wintypes
        previous_mode = _set_shell_mode("bar")
        self.addCleanup(lambda: _set_shell_mode(previous_mode))
        def open_and_close_drawer(pid):
            user = ctypes.windll.user32
            user.FindWindowW.restype = wintypes.HWND
            hwnd = wintypes.HWND(user.FindWindowW(None, "First Startup Pill"))
            owner = wintypes.DWORD()
            user.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
            self.assertIn(owner.value, [pid, *(p.pid for p in psutil.Process(pid).children(recursive=True))])
            def width():
                bounds = wintypes.RECT()
                self.assertTrue(user.GetClientRect(hwnd, ctypes.byref(bounds)))
                return bounds.right
            def click(y=10, x=None):
                xy = (y << 16) | (x if x is not None else width() // 2)
                user.SendMessageW(hwnd, 0x0201, 1, xy); user.SendMessageW(hwnd, 0x0202, 0, xy)
                time.sleep(0.5)
            initial = width()
            click()
            for _ in range(10):
                if width() > initial: break
                time.sleep(.5)
            self.assertGreater(width(), initial)
            xy = (12 << 16) | 45
            user.SendMessageW(hwnd, 0x0201, 1, xy); user.SendMessageW(hwnd, 0x0202, 0, xy)
            for _ in range(10):
                time.sleep(.5)
                if width() == initial: break
            self.assertEqual(width(), initial)
        check_idle(self, before_measure=open_and_close_drawer)

    def test_interactions(self):
        from PySide6.QtCore import QMimeData, QPoint, QPointF, Qt, QUrl
        from PySide6.QtGui import QDragEnterEvent, QDragLeaveEvent, QDropEvent
        from PySide6.QtTest import QTest
        from tests.frontend.test_settings_functional import isolated_service
        from backend.core.models import CardAction, SurfaceCard
        from frontend.app import FrontendApp

        with isolated_service() as service:
            ui = FrontendApp(service)
            w = ui.window

            def settled(state, width):
                for _ in range(40):
                    QTest.qWait(25)
                    if (w.machine.active[0] == state and w.width() == width and
                            w.motion.state() == w.motion.State.Stopped):
                        break
                self.assertEqual(w.machine.active[0], state)
                self.assertEqual(w.width(), width)
                self.assertFalse(w.path.contains(QPointF(0, 0)))

            def click(index):
                QTest.mouseClick(w, Qt.LeftButton, pos=w.controls()[index][0].center())

            try:
                settled("rest", 196)
                self.assertTrue(w.path.contains(QPointF(95, 1)))
                pixels = w.grab().toImage()
                self.assertGreater(pixels.pixelColor(pixels.width() // 2, pixels.height() // 2).alpha(), 200)
                self.assertEqual(pixels.pixelColor(0, 0).alpha(), 0)
                QTest.mouseClick(w, Qt.LeftButton, pos=w.rect().center())
                settled("expanded", 560)
                from frontend.shelf_tile import formats_for
                self.assertEqual(formats_for("x.PDF"), ["DOCX","PPTX","XLSX","JPG","PNG","TXT"])
                self.assertIn("Merge PDF", formats_for("x.webp", True))
                self.assertIn("ICO", formats_for("x.png"))
                self.assertIn("GIF", formats_for("x.mp4"))
                service.bus.publish("shell.card", SurfaceCard("Test.pdf", "Compressing", progress=0,
                                                             status="processing", ttl_ms=100))
                QTest.qWait(450)
                w.rest()
                self.assertEqual(w.machine.active[1].status, "processing")
                service.bus.publish("shell.card", SurfaceCard("Done", status="complete"))
                QTest.qWait(280)
                w.rest()
                card = SurfaceCard("**Transfer**", "Complete", 80, (CardAction("Open", "open"),))
                service.bus.publish("shell.card", card)
                settled("peek", 360)
                click(0)
                self.assertEqual(service.bus.get_latest("open"), card)
                w.rest()
                settled("rest", 196)
                mime = QMimeData()
                # Deliver an actual local file onto Hold Here through the same Qt drop events.
                from tempfile import TemporaryDirectory
                from backend.core.paths import STAGING_DIR, ensure_safe_write_path
                with TemporaryDirectory(dir=STAGING_DIR, prefix="ui-drop-") as folder:
                    src = ensure_safe_write_path(Path(folder) / (Path(folder).name + ".png"))
                    self.assertTrue(w.grab().save(str(src)))
                    mime.setUrls([QUrl.fromLocalFile(str(src))])
                    enter = QDragEnterEvent(QPointF(95, 2), Qt.CopyAction, mime, Qt.LeftButton, Qt.NoModifier)
                    ui.app.sendEvent(w, enter)
                    self.assertTrue(ui.orb.wheel.isVisible() and ui.orb.wheel.monitor.isActive())
                    self.assertNotIn("PNG", ui.orb.wheel.labels)
                    self.assertEqual(w.machine.active[0], "rest")
                    pos = w.rect().center()
                    held = STAGING_DIR / "shelf" / src.name
                    try:
                        drop = QDropEvent(QPointF(pos), Qt.CopyAction, mime, Qt.LeftButton, Qt.NoModifier)
                        ui.app.sendEvent(w, drop)
                        settled("expanded", 560)
                        import time
                        for _ in range(150):
                            time.sleep(.02)
                            ui.app.processEvents()
                            if w.items and w.items[0].text == str(held):
                                break
                        self.assertEqual(w.items[0].text, str(held))
                        self.assertEqual(src.read_bytes(), held.read_bytes())
                        self.assertIn("ICO", w.formats_for_file(Path(held)))
                        w.compress_btn.click()
                        w.c_slider.setValue(10)
                        self.assertEqual(w.value, 10)
                        w.c_preset_group.buttons()[0].click()
                        self.assertEqual(w.target_bytes(), 500000)
                        import ctypes
                        from backend.core.paths import COMPRESSED_DIR
                        result = ensure_safe_write_path(COMPRESSED_DIR / (held.stem + "-compressed.png"))
                        self.assertTrue(ctypes.windll.user32.OpenClipboard(None))
                        try:
                            w.c_now.click()
                            for _ in range(200):
                                time.sleep(.04)
                                ui.app.processEvents()
                                if w.machine.job and w.machine.job.status == "complete" and w.file == result:
                                    break
                            self.assertEqual(w.file, result)
                            self.assertEqual(result.read_bytes(), held.read_bytes())
                            self.assertTrue(w.convert_btn.isVisible())
                        finally:
                            ctypes.windll.user32.CloseClipboard()
                            result.unlink(missing_ok=True)
                            with service.db.conn:
                                service.db.conn.execute("DELETE FROM context_items WHERE text=?", (str(result),))
                        w._on_remove(str(held))
                        self.assertNotIn(str(held), [i.text for i in w.items])
                    finally:
                        w.close_drops()
                        held.unlink(missing_ok=True)
                        with service.db.lock, service.db.conn:
                            service.db.conn.execute("DELETE FROM context_items WHERE source='pc_drop' AND text=?",
                                                    (str(held),))
            finally:
                ui.close()

    def test_no_overlapping_or_clipped_controls(self):
        from PySide6.QtCore import QObject, QPoint, Qt
        from PySide6.QtTest import QTest
        from backend.core.models import ContextItem
        from tests.frontend.test_settings_functional import isolated_service
        from frontend.app import FrontendApp
        from frontend.shelf_tile import Studio  # noqa: F401  (methods are used through the window)

        with isolated_service() as service:
            ui = FrontendApp(service)
            w = ui.window

            self.addCleanup(ui.close)
            from tempfile import TemporaryDirectory
            from backend.core.paths import STAGING_DIR, ensure_safe_write_path
            from PySide6.QtGui import QImage
            with TemporaryDirectory(dir=STAGING_DIR, prefix="geo-") as folder:
                paths = []
                for n in range(8):
                    src = ensure_safe_write_path(Path(folder) / f"img{n}.png")
                    QImage(36, 36, QImage.Format_RGB32).save(str(src))
                    paths.append(src)
                for path in paths:
                    service.db.record_context_item(ContextItem("file", str(path), source="pc_drop", pinned=True))
                w.load_studio(None)
                w.machine.navigate("expanded")
                self._settle(w, QTest)
                self.assertEqual(w.header.height(), 38)
                self.assertEqual(w.y(), 5)
                self.assertFalse(w.collapse_btn.icon().isNull())
                bar = w.strip_scroll.horizontalScrollBar()
                self.assertGreater(bar.maximum(), 0)
                for i in range(8):
                    tile = w.strip_layout.itemAt(i).widget()
                    self.assertEqual((tile.width(), tile.height()), (76, 92))
                    self.assertFalse(tile._size.text() == "")
                    w.strip_scroll.ensureWidgetVisible(tile, 0, 0)
                    QTest.qWait(20)
                    self.assertTrue(w.strip_scroll.viewport().rect().contains(tile.mapTo(w.strip_scroll.viewport(),tile.rect().center())))
                    from PySide6.QtGui import QEnterEvent
                    pos = tile.rect().center()
                    ui.app.sendEvent(tile, QEnterEvent(pos, tile.mapTo(w,pos), tile.mapToGlobal(pos)))
                    QTest.qWait(40)
                    self.assertTrue(tile._save.isVisible() and tile._remove.isVisible())
                    self.assertFalse(tile._save.geometry().intersects(tile._remove.geometry()))
                self._assert_clean(w, ("Compress", "Convert", "Merge PDF", "Copy"))

                w.compress_btn.click()
                QTest.qWait(30)
                self.assertEqual(w.shelf_view, "compress")
                self._assert_clean(w, ("Back", "Compress Now", "500 KB", "1 MB", "2 MB"))

                w.show_view("shelf")
                w.convert_btn.click()
                QTest.qWait(30)
                self.assertEqual(w.shelf_view, "convert")
                self._assert_clean(w, ("Back", "JPG", "PNG", "WEBP", "PDF", "BMP", "ICO"))

                w.show_view("shelf")
                w.merge_open.click()
                QTest.qWait(30)
                self.assertTrue(w.merge_mode)
                self._assert_clean(w, ("Deselect All", "Cancel", f"Merge into PDF ({len(w.merge_images)})"))
                self.assertGreater(w.merge_scroll.verticalScrollBar().maximum(), 0)
                w.merge_toggle_btn.click()
                self.assertFalse(w.merge_btn.isEnabled())
                w.merge_toggle_btn.click()
                self.assertEqual(len(w.merge_selected), len(w.merge_images))
                w.merge_cancel_btn.click()
                self.assertEqual(w.shelf_view, "shelf")
                w.show_history()
                QTest.qWait(80)
                self._assert_clean(w, ("Clipboard", "Back"))
                w.close_history()
                from tests.frontend.tool_checks import check_tools
                check_tools(self, w)
                w.media_btn.click()
                QTest.qWait(350)
                page = w.media_panel
                self.assertTrue(page.isVisible())
                self.assertFalse(w.header.isVisible())
                self._assert_clean(w, ("Back", "Media", "Volume", "Brightness"))
                # Stop live updates before driving deterministic rendering fixtures.
                page.detach()
                QTest.qWait(50)
                for art in ("", "not-base64!", "YmFk"):
                    page.render_state(dict(ready=True, title="x"*500, artist="اردو", art=art,
                                           sessions=["a"*500, "b"], app_id="b"))
                    QTest.qWait(30)
                    self.assertFalse(page.cover.pixmap().isNull())
                    self.assertFalse(page.volume.isEnabled() or page.light.isEnabled())
                    self._assert_clean(w, ("Back", "Media", "Play", "Next"))
                page.render_state(dict(ready=True, sessions=["MSEdge"], app_id="MSEdge",
                                       title="A"*500, artist="Song", duration=7323, position=3712,
                                       loop_enabled=True, can_seek=True, can_toggle=True))
                QTest.qWait(80)
                self._assert_clean(w, ("Loop: Track", "1:01:52", "2:02:03"))
                page.buttons["loop"].click()
                self.assertEqual(page.buttons["loop"].accessibleName(), "Loop: Off")
                page.back.click()
                self.assertTrue(w.header.isVisible() and page.isHidden())
                w.rest()
                QTest.qWait(350)
                from frontend.card_renderer import quick_actions
                QTest.mouseClick(w, Qt.LeftButton, pos=quick_actions()[0][0].center())
                QTest.qWait(500)
                self.assertFalse(w.isVisible())
                self._assert_clean(ui.selector, ())
                QTest.keyClick(ui.selector, Qt.Key_Escape)
                QTest.qWait(500)
                self.assertTrue(w.isVisible())
                QTest.mouseClick(w, Qt.LeftButton, pos=quick_actions()[1][0].center())
                QTest.qWait(500)
                QTest.mousePress(ui.selector, Qt.LeftButton, pos=QPoint(10, 10))
                QTest.mouseRelease(ui.selector, Qt.LeftButton, pos=QPoint(180, 90))
                QTest.qWait(450)
                self.assertTrue(ui.pins[0].isVisible())
                self._assert_clean(ui.pins[0], ())
                ui.pins[0].close()
                w.rest()
                self._settle(w, QTest)

    @staticmethod
    def _settle(w, QTest):
        mgr = w.motion
        for _ in range(40):
            QTest.qWait(25)
            if mgr.state() == mgr.State.Stopped:
                break
        w.resize(w.width(), w.height())
        QTest.qWait(30)

    def _assert_clean(self, w, required):
        from PySide6.QtCore import QRect
        from PySide6.QtWidgets import QWidget
        widgets = [wd for wd in w.findChildren(QWidget) if wd.isVisible() and wd is not w]
        texts = [wd.text() or wd.accessibleName() for wd in widgets if hasattr(wd, "text")]
        for need in required:
            self.assertTrue(any(need in t for t in texts),
                            f"missing visible control {need!r}; have {texts}")
        win = QRect(0, 0, w.width(), w.height())

        def window_rect(wd):
            geo = wd.geometry()
            point = geo.topLeft()
            parent = wd.parentWidget()
            while parent is not None and parent is not w:
                point += parent.geometry().topLeft()
                parent = parent.parentWidget()
            return QRect(point, geo.size())

        for wd in widgets:
            rect = window_rect(wd)
            if any(root is wd or root.isAncestorOf(wd) for root in (getattr(w,"strip",None), getattr(w,"merge_grid_widget",None)) if root is not None):
                continue
            self.assertTrue(win.contains(rect),
                            f"{wd.__class__.__name__}({getattr(wd, 'text', lambda: '')()!r}) clipped: {rect} outside {win}")
        siblings = {}
        for wd in widgets:
            siblings.setdefault(id(wd.parentWidget()), []).append(wd)
        for group in siblings.values():
            for i, a in enumerate(group):
                for b in group[i + 1:]:
                    self.assertTrue(a.geometry().intersected(b.geometry()).isEmpty(),
                                    f"overlap {a.geometry()} vs {b.geometry()}")


if __name__ == "__main__":
    unittest.main()
