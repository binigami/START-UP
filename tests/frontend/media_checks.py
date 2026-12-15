"""Drive actual Qt controls against a dedicated event bus."""
from backend.core.event_bus import ContextBus


def check_media(test):
    import os
    os.environ.setdefault("QT_QPA_PLATFORM", "windows:fontengine=gdi")
    from PySide6.QtCore import Qt, QPoint
    from PySide6.QtWidgets import QApplication, QWidget
    from PySide6.QtTest import QTest
    from frontend.media_view import MediaView, source_name
    from frontend.widgets.wave_progress import timestamp
    app = QApplication.instance() or QApplication([])
    for raw, clean in (("MSEdge.test", "Microsoft Edge"), ("Chrome.123", "Google Chrome"),
                       ("SpotifyAB!Spotify", "Spotify"), ("vlc.exe", "VLC")):
        test.assertEqual(source_name(raw), clean)
    test.assertEqual([timestamp(n) for n in (0, 65, 3599, 3600)], ["0:00", "1:05", "59:59", "1:00:00"])
    host = QWidget()
    host.bus = ContextBus()
    host.close_media = host.hide
    page = MediaView(host)
    page.resize(452, 232)
    host.resize(page.size())
    host.show()
    try:
        state = dict(ready=True, app_id="MSEdge.test", sessions=["MSEdge.test"], playing=True,
                     duration=120, position=1, rate=1, can_seek=True)
        page.render_state(state)
        test.assertTrue(page.buttons["shuffle"].isEnabled() and page.buttons["repeat"].isEnabled())
        page.buttons["shuffle"].click()
        test.assertIs(host.bus.get_latest("media.shuffle"), True)
        for expected in (2, 1, 0):
            page.buttons["repeat"].click()
            test.assertEqual(host.bus.get_latest("media.repeat"), expected)
        page.render_state(dict(state, shuffle=False))
        test.assertEqual(page.buttons["shuffle"].accessibleName(), "Shuffle On")
        QTest.qWait(1150)
        test.assertEqual(page.elapsed.text(), "0:02")
        bar = page.wave
        center = QPoint(bar.width()//2, bar.height()//2)
        import time
        start = time.perf_counter()
        QTest.mouseClick(bar, Qt.LeftButton, pos=center)
        test.assertLess(time.perf_counter()-start, .05)
        page.render_state(state)
        test.assertEqual(page.elapsed.text(), "1:00")
        test.assertAlmostEqual(host.bus.get_latest("media.seek"), 60, delta=.3)
        QTest.mousePress(bar, Qt.LeftButton, pos=center)
        end = QPoint(bar.width()-1, center.y())
        QTest.mouseMove(bar, end)
        QTest.mouseRelease(bar, Qt.LeftButton, pos=end)
        test.assertEqual(host.bus.get_latest("media.seek"), 120)
        test.assertEqual(page.elapsed.text(), "2:00")
        page.render_state(dict(state, playing=False, shuffle=False, repeat=0))
        test.assertFalse(bar.timer.isActive())
        # An acknowledgement can precede the new GSMTC timestamp.
        bar.lock_until = 0
        bar.sync(dict(state, playing=False, updated_at=10))
        QTest.mouseClick(bar, Qt.LeftButton, pos=center)
        bar.lock_until = 0
        bar.sync(dict(state, playing=False, updated_at=10))
        test.assertEqual(page.elapsed.text(), "1:00")
        bar.sync(dict(state, playing=False, updated_at=12, position=61))
        test.assertEqual(page.elapsed.text(), "1:01")
        commands = []
        for action, button in page.buttons.items():
            host.bus.subscribe("media."+action, lambda _, a=action: commands.append(a))
            QTest.mouseClick(button, Qt.LeftButton)
        test.assertEqual(commands, list(page.buttons))
    finally:
        host.close()
        app.processEvents()
