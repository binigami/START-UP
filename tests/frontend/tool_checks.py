"""Interactive desktop tool and shared page geometry assertions."""
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QPushButton


def check_tools(test, w):
    def press(title):
        next(b for b in w.header.findChildren(QPushButton) if b.accessibleName() == title).click()
        QTest.qWait(250)

    press("Focus")
    focus = w.tools.pages["focus"]
    test._assert_clean(w, ("Back", "Start", "Reset", "Custom", "25:00"))
    focus.more.click()
    QTest.qWait(80)
    test._assert_clean(w, ("15m", "45m", "60m", "Set"))
    focus.choose(180)
    focus.go.click()
    QTest.qWait(60)
    test._assert_clean(w, ("Pause", "180:00"))
    focus.back.click()
    QTest.qWait(80)
    test.assertFalse(focus.refresh.isActive())
    test.assertTrue(w.tools.countdown)
    test._assert_clean(w, ("Focus", "Notes", "Media", "Clipboard"))
    press("Notes")
    page = w.tools.pages["notes"]
    test._assert_clean(w, ("Back", "Quick Note", "Copy Note", "Saved"))
    test.assertIn("Segoe UI Emoji", page.editor.font().families())
    from PySide6.QtCore import Qt
    QTest.mouseClick(page.editor.viewport(), Qt.LeftButton)
    test.assertEqual(w.focusWidget(), page.editor)
    page.pins.click()
    QTest.qWait(100)
    test._assert_clean(w, ("Snippets", "Add Snippet"))
    page.add.click()
    QTest.qWait(80)
    test._assert_clean(w, ("Cancel", "Save"))
    page.cancel.click()
    page.back.click()
    w.show_history()
    QTest.qWait(80)
    test._assert_clean(w, ("Clipboard", "Back"))
    w.close_history()
    press("Focus")
    focus.go.click()
    test.assertFalse(w.tools.countdown)
    focus.back.click()
