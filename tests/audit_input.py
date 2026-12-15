"""Physical Windows input confined to the audit's own windows."""
import ctypes as c
from ctypes import wintypes as wt
import time
from PySide6.QtCore import QPoint, Qt
from PySide6.QtWidgets import QApplication, QLabel, QPushButton
from backend.core import clipboard
from backend.core.paths import TEMP_DIR

user = c.windll.user32
user.WindowFromPoint.restype = wt.HWND
TEXT = "CS234 GRAPH BFS 98765"


def settle(seconds=.12):
    until = time.monotonic()+seconds
    while time.monotonic() < until:
        QApplication.processEvents()
        time.sleep(.008)


def wait(condition, seconds=5):
    end = time.monotonic()+seconds
    while not condition():
        if time.monotonic() >= end:
            raise AssertionError(f"Timed out at {condition.__code__.co_filename}:{condition.__code__.co_firstlineno}")
        settle(.03)


def key(*keys):
    for k in keys:
        user.keybd_event(k, 0, 0, 0)
    for k in reversed(keys):
        user.keybd_event(k, 0, 2, 0)
    settle(.3)


def move(widget, point=None):
    assert widget.isVisible() and widget.isEnabled(), widget
    pos = widget.mapToGlobal(point if point is not None else widget.rect().center())
    ratio = widget.devicePixelRatioF()
    pt = wt.POINT(round(pos.x()*ratio), round(pos.y()*ratio))
    if widget.window().windowTitle() == "First Startup Pill":
        widget.window().raise_()
    actual = wt.POINT()
    for _ in range(3):
        if user.SetCursorPos(pt.x, pt.y):
            settle(.06)
            if user.GetCursorPos(c.byref(actual)) and (actual.x, actual.y) == (pt.x, pt.y):
                break
        settle(.15)
    else:
        raise RuntimeError(f"Cursor unavailable or moved during desktop audit: {actual.x},{actual.y} expected {pt.x},{pt.y}")
    if widget.window().windowTitle() == "First Startup Pill":
        widget.window().raise_()
        settle(.04)
    hit = user.WindowFromPoint(pt)
    pid = wt.DWORD()
    user.GetWindowThreadProcessId(wt.HWND(hit), c.byref(pid))
    assert pid.value == c.windll.kernel32.GetCurrentProcessId(), (pos, hit, pid.value)
    return hit


def click(widget, point=None):
    if isinstance(widget, str):
        widget = next(b for b in QApplication.allWidgets() if isinstance(b, QPushButton)
                      and b.isVisible() and widget in (b.text() or b.accessibleName()))
    hit = move(widget, point)
    assert hit == int(widget.window().winId()), (hit, widget)
    user.mouse_event(2, 0, 0, 0, 0)
    try:
        settle(.04)
    finally:
        user.mouse_event(4, 0, 0, 0, 0)
    settle()


def sensor(ui):
    w = ui.window
    back = QPushButton("Hit test")
    back.setWindowFlags(Qt.FramelessWindowHint | Qt.Tool | Qt.WindowStaysOnTopHint)
    back.setGeometry(w.x()-40, 0, 280, 80)
    hits = []
    back.clicked.connect(lambda: hits.append(1))
    back.show()
    back.activateWindow()
    user.SetForegroundWindow(wt.HWND(int(back.winId())))
    w.raise_()
    settle(.4)
    assert w.y() == 5 and w.isVisible()
    click(back, back.mapFromGlobal(w.mapToGlobal(QPoint(1, 1))))
    assert hits
    click(w, QPoint(w.width()//2, 2))
    settle(.35)
    assert w.machine.active[0] == "expanded"
    click(w.collapse_btn)
    settle(.4)
    assert w.machine.active[0] == "rest"
    key(17, 18, 16, 80)
    wait(lambda: not w.isVisible())
    key(17, 18, 16, 80)
    wait(w.isVisible)
    key(18, ord("T"))
    wait(lambda: "focus" in w.tools.pages)
    focus = w.tools.pages["focus"]
    click(focus.go)
    wait(lambda: bool(w.tools.countdown))
    key(18, ord("T"))
    wait(lambda: not focus.refresh.isActive() and w.machine.active[0] == "rest")
    key(18, ord("N"))
    wait(lambda: "notes" in w.tools.pages)
    notes = w.tools.pages["notes"]
    click(notes.editor.viewport())
    wait(notes.editor.hasFocus)
    key(ord("7"))
    wait(lambda: notes.editor.toPlainText() == "7")
    wait(lambda: notes.message.text() == "Saved")
    click(notes.pins)
    click(notes.add)
    notes.label.setText("Audit")
    notes.value.setPlainText("Quick snippet 2026")
    click(notes.save)
    wait(lambda: notes.scroll.isVisible())
    from tests.frontend.test_shell_ui import FrontendChecks
    FrontendChecks()._assert_clean(w, ("Copy", "Edit", "Delete"))
    def action(name):
        click(next(b for b in notes.scroll.findChildren(QPushButton)
                   if b.isVisible() and b.accessibleName() == name))
    action("Copy")
    wait(lambda: clipboard.read() == ("text", ("Quick snippet 2026",)))
    wait(lambda: sum(i.text == "Quick snippet 2026" for i in ui.service.db.clipboard_items()) == 1)
    action("Delete")
    wait(lambda: not notes.rows)
    key(18, ord("N"))
    wait(lambda: w.machine.active[0] == "rest")
    print("Alt+T, Alt+N, native note typing, autosave, snippet copy, history and delete passed")
    key(18, ord("M"))
    wait(lambda: w.media_panel is not None and w.media_panel.isVisible())
    wait(lambda: (ui.service.bus.get_latest("media.state") or {}).get("ready"), 15)
    import psutil
    settle(1.5)
    process = psutil.Process()
    tree = [process, *process.children(recursive=True)]
    if process.parent() and process.parent().name().lower() == "python.exe":
        tree.append(process.parent())
    assert any("backend.workers.media_worker" in p.cmdline() for p in tree)
    rss = sum(p.memory_info().rss for p in tree)
    print(f"Media open RSS {rss/1e6:.2f} MB")
    assert rss < 65000000
    key(18, ord("M"))
    wait(lambda: w.machine.active[0] == "rest" and w.media_panel.isHidden())
    settle(.4)
    print("Alt+M opened and dismissed Media")
    back.close()
    print("Corner click-through, top-edge click, collapse and visibility shortcut passed")


def captures(ui):
    sample = QLabel(TEXT)
    sample.setWindowFlags(Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
    sample.setStyleSheet("background:white;color:black;font: bold 38px Arial;")
    sample.setAlignment(Qt.AlignCenter)
    sample.setGeometry(80, 270, 700, 125)
    sample.show()
    sample.activateWindow()
    settle(.5)

    def select(letter):
        key(18, ord(letter))
        wait(lambda: hasattr(ui.selector, "box"))
        settle(.18)
        move(sample, QPoint(4, 4))
        user.mouse_event(2, 0, 0, 0, 0)
        try:
            settle(.05)
            move(sample, QPoint(695, 120))
        finally:
            user.mouse_event(4, 0, 0, 0, 0)
        wait(lambda: ui.selector is None)

    select("P")
    assert len(ui.pins) == 1
    sample.hide()
    pin = ui.pins[0]
    pin.raise_()
    settle(.25)
    assert user.GetWindowLongW(wt.HWND(int(pin.winId())), -20) & 8
    start = pin.pos()
    move(pin)
    user.mouse_event(2, 0, 0, 0, 0)
    try:
        settle(.08)
        move(pin, pin.rect().center()+QPoint(50, 15))
    finally:
        user.mouse_event(4, 0, 0, 0, 0)
    settle()
    assert pin.pos() != start
    move(pin)
    for direction, expected in ((-1, .35), (1, 1)):
        user.mouse_event(0x800, 0, 0, direction*1200, 0)
        settle()
        assert .35 <= pin.windowOpacity() <= 1 and abs(pin.windowOpacity()-expected) < .01
    click(pin.copy)
    assert not ui.app.clipboard().image().isNull()
    click(pin.dismiss)
    wait(lambda: not ui.pins)
    print("Topmost pin, wheel bounds, Copy and close passed")
    sample.show()
    settle(.35)
    db = ui.service.db
    for i in range(6):
        select("O")
        wait(lambda: len([x for x in db.query_recent_context() if x.source == "ocr"]) == i+1, 15)
        assert clipboard.read() == ("text", (TEXT,)), clipboard.read()[0]
        assert next(x for x in db.query_recent_context() if x.source == "ocr").text == TEXT
        assert not (TEMP_DIR/"ocr_crop.png").exists()
        settle(.3)
        print("OCR", i+1, TEXT)
    sample.close()
    ui.window.rest()
    settle(.6)
