"""Drive the running main.py event loop, including native clicks and Qt MIME drops."""
import subprocess
import sys
from PySide6.QtCore import QMimeData, QPoint, QPointF, Qt, QUrl
from PySide6.QtGui import QDragEnterEvent, QDropEvent
from PySide6.QtWidgets import QApplication
from backend.core import clipboard
from backend.core.paths import STAGING_DIR as files, ensure_safe_write_path as safe
from tests.audit_input import sensor, captures, click, settle, wait, move, user
from tests.frontend.test_shell_ui import FrontendChecks


def check(w, *labels):
    settle(.3)
    FrontendChecks()._assert_clean(w, labels)
    from PySide6.QtWidgets import QWidget
    for viewport in (w.strip_scroll.viewport(), w.merge_scroll.viewport()):
        if not viewport.isVisible():
            continue
        for child in viewport.findChildren(QWidget):
            if child.isVisible():
                region = child.visibleRegion().boundingRect()
                if not region.isEmpty():
                    region.translate(child.mapTo(w, QPoint()))
                    assert w.rect().contains(region), (child, region)


def drop(w, *paths):
    mime = QMimeData()
    mime.setUrls([QUrl.fromLocalFile(str(p)) for p in paths])
    for cls, pos in ((QDragEnterEvent, QPoint(95, 4)), (QDropEvent, QPointF(95, 4))):
        event = cls(pos, Qt.CopyAction, mime, Qt.LeftButton, Qt.NoModifier)
        QApplication.sendEvent(w, event)
        assert event.isAccepted()
        settle(.28)
    wait(lambda: not w.holding)
    settle(.28)
    assert w.machine.active[0] == "expanded"
    if paths[0].exists():
        assert len(w.batch) == len(paths)
        for staged, original in zip(w.batch, paths):
            assert safe(staged).read_bytes() == original.read_bytes()


def job(w, button, fail=False, verify=True):
    old = w.machine.job
    click(button)
    wait(lambda: w.machine.job and w.machine.job is not old and
         w.machine.job.status in ("complete", "failed"), 60)
    settle(.32)
    result = w.machine.job
    assert (result.status == "failed") == fail, result
    if fail:
        return
    p = safe(w.file)
    assert p.exists() and p.drive.lower() == "d:" and p.stat().st_size
    assert w.items[0].source == "file_transformer" and w.items[0].text == str(p)
    assert clipboard.read() == ("file", (str(p),))
    if verify:
        print(p.name, p.stat().st_size)
        subprocess.run([sys.executable, "-m", "tests.audit_files", str(p), "3"], check=True)
    return p


def history(ui):
    w = ui.window
    db = ui.service.db
    text, url = "Audit note", "https://example.org/audit"
    file = str(files/"sample.docx")
    for value in (text, url, file, text, "password: fake", ""):
        assert (clipboard.copy_file if value == file else clipboard.copy_text)(value)
        settle(1.4)
    rows = db.clipboard_items()
    assert sorted(x.text for x in rows) == sorted((text, url, file, "Quick snippet 2026"))
    assert len([x for x in db.query_recent_context() if x.source == "pc_clipboard"]) == 4
    click(w, QPoint(w.width()//2, 2))
    wait(w.header.isVisible)
    settle(.4)
    click("Clipboard")
    check(w, "Back", "Pin")
    view = w.history_panel
    for i, item in enumerate(view.items):
        click(view.rows[i][1])
        assert w.bus.get_latest("history.copied"), (i, item.kind)
        wait(lambda: clipboard.read() == (item.kind, (item.text,)), 2)
    click(view.rows[0][2])
    assert db.clipboard_items()[0].pinned
    click("Back")
    assert not view.isVisible() and w.header.isVisible()
    print("Clipboard watcher, deduplication, filtering, Copy, Pin and Back passed")


def chain_b(w):
    images = [*sorted(files.glob("alpha*.png")), files/"small.png", files/"photo.webp"]
    drop(w, *images)
    assert len(w.items) == 9 and w.strip_scroll.horizontalScrollBar().maximum() > 0
    check(w, "Merge PDF", "Compress", "Convert")
    click("Clipboard")
    check(w, "Back")
    click("Back")
    click(w.compress_btn)
    wait(lambda:w.compress_popup.confirm.isEnabled(),30)
    click(w.compress_popup.cancel)
    click(w.convert_btn)
    check(w, "JPG")
    click(w.v_back)
    move(w.strip_scroll.viewport())
    user.mouse_event(0x800, 0, 0, -240, 0)
    settle()
    assert w.strip_scroll.horizontalScrollBar().value() > 0
    for i in range(9):
        tile = w.strip_layout.itemAt(i).widget()
        w.strip_scroll.ensureWidgetVisible(tile, 0, 0)
        settle(.06)
        move(w.action_bar)
        move(tile)
        wait(lambda: tile._save.isVisible() and tile._remove.isVisible())
    click(w.merge_open)
    check(w, "9 of 9", "Cancel", "Merge into PDF (9)")
    for k in (0, 9, 0):
        click(w.merge_toggle_btn)
        assert len(w.merge_selected) == k and w.merge_btn.isEnabled() == bool(k)
        check(w, f"{k} of 9")
    for i in (0, 4, 8):
        cell = w._merge_cells[w.merge_images[i]]
        w.merge_scroll.ensureWidgetVisible(cell, 0, 0)
        settle()
        click(cell)
    check(w, "Merge into PDF (3)")
    assert len(w.merge_selected) == 3
    assert job(w, w.merge_btn).suffix == ".pdf"
    click(w.compress_btn)
    picker = w.compress_popup
    wait(picker.confirm.isEnabled,30)
    picker.slider.setValue(2000000)
    budget = picker.target_bytes()
    assert job(w,picker.confirm).stat().st_size <= budget
    tile = w.strip_layout.itemAt(0).widget()
    w.strip_scroll.ensureWidgetVisible(tile, 0, 0)
    move(tile)
    removed = tile.path
    click(tile._remove)
    assert not any(item.text == removed for item in w.items)
    click(w.clear_btn)


def chain_a(w):
    source = next(files.glob("Report*.pdf"))
    print("Source", source.name, source.stat().st_size)
    drop(w, source)
    click(w.compress_btn)
    picker = w.compress_popup
    wait(picker.confirm.isEnabled,30)
    picker.slider.setValue(2000000)
    budget = picker.target_bytes()
    assert job(w,picker.confirm).stat().st_size <= budget
    for fmt in ("DOCX", "PDF"):
        click(w.convert_btn)
        assert job(w, fmt).suffix == "."+fmt.lower()
    drop(w, files/"small.png")
    click(w.compress_btn)
    picker = w.compress_popup
    wait(picker.confirm.isEnabled,30)
    picker.slider.setValue(picker.slider.maximum())
    assert job(w,picker.confirm).read_bytes() == (files/"small.png").read_bytes()


def boundaries(w):
    try:
        safe(r"C:\Windows\Temp\blocked.pdf")
    except PermissionError:
        pass
    else:
        raise AssertionError("C drive guard")
    for name in ("empty.pdf", "bad.jpg", "dummy.mp4", "missing.pdf"):
        drop(w, files/name)
        if name == "dummy.mp4":
            click(w.convert_btn)
            job(w, "GIF", True)
        elif name != "missing.pdf":
            click(w.compress_btn)
            picker = w.compress_popup
            wait(lambda: picker.original.text()=="Size check failed",30)
            assert not picker.confirm.isEnabled()
            click(picker.cancel)
            continue
        assert w.machine.active[0] == "expanded" and w.machine.job.status == "failed"
        assert w.machine.job.subtitle and w.isVisible()
        print(name, w.machine.job.subtitle)
        click(w)
        assert w.header.isVisible() and w.items


def exercise(ui):
    w = ui.window
    import time
    ticks = []
    unsubscribe = w.bus.subscribe("focus.state", lambda s: ticks.append((time.monotonic(), s)))
    sensor(ui)
    assert w.tools.countdown
    ui.tray.build_menu()
    for action, state in zip(ui.tray.menu.actions(), ("rest", "peek", "expanded", "drop_action", "drop_action")):
        action.trigger()
        settle(.35)
        assert w.machine.active[0] == state
    ui.tray.menu.actions()[0].trigger()
    settle(.5)
    history(ui)
    chain_b(w)
    chain_a(w)
    boundaries(w)
    outputs, failures = [], []
    w.bus.subscribe("file.transformed", outputs.append)
    w.bus.subscribe("file.failed", failures.append)
    for i in range(10):
        source = files/"alpha3.png" if not outputs else safe(outputs[-1].text)
        topic = "file.compress" if i%2 else "file.convert"
        w.bus.publish(topic, dict(input_path=str(source), target_bytes=2000000,
                                  target_format="png" if i%4 else "jpg"))
        wait(lambda: len(outputs) > i or failures, 30)
        assert not failures and safe(outputs[-1].text).stat().st_size, failures
    assert len(set(x.text for x in outputs)) == 10
    settle(.5)
    print("10 successive transformations passed")
    captures(ui)
    unsubscribe()
    running = [(at, s["remaining"]) for at, s in ticks if s["status"] == "running"]
    assert len(running) > 10 and w.tools.countdown
    first, initial = running[0]
    drift = max(abs(initial - left - (at - first)) for at, left in running)
    print(f"Focus during media, history, transformations and captures: {len(running)} ticks, max drift {drift:.3f}s")
    assert drift < 1.05
    w.bus.publish("focus.command", ("reset",))
    assert not w.tools.countdown
    settle(.5)
    assert not set(sys.modules).intersection({"fitz", "PIL", "docx", "pptx", "openpyxl", "winrt"})
