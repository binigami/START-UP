"""Dock polish: shelf/clipboard isolation, hub gap, pinned tools/More, watcher,
orbit countdown, pin resize geometry, unified polar seek, animations."""
import pytest
from contextlib import contextmanager
from pathlib import Path

from PySide6.QtCore import Qt, QPoint, QEvent
from PySide6.QtTest import QTest

from backend.core.models import ContextItem
from frontend.app import FrontendApp
from frontend.dock_painter import polar
from frontend.pinned_card import PinnedCard, EDGE_PX, CORNER_PX, LEFT, RIGHT, TOP, BOTTOM
from PySide6.QtGui import QPixmap
from tests.frontend.test_settings_functional import isolated_service

POLLUTION = ("36c882c66c", "571ca3bc33", "'; DROP TABLE", "sadasd")


@pytest.fixture
def dock():
    with isolated_service() as svc:
        ui = FrontendApp(svc)
        try:
            svc.settings.set("shell.mode", "dock")
            yield ui, svc.settings, ui.orb, ui.orb.wheel
        finally:
            ui.close()


def test_shelf_clipboard_strict_separation(dock):
    ui, s, o, w = dock
    db = ui.service.db
    # Clipboard copies land in clipboard history only, never the shelf.
    db.update_history(ContextItem("text", "copied link https://example.test", source="pc_clipboard"))
    db.update_history(ContextItem("text", "also copied", source="pc_clipboard"))
    shelf_texts = [i.text for i in db.recent_shelf()]
    assert not any("copied" in t for t in shelf_texts)
    assert len(db.clipboard_items()) == 2
    # Explicit pinboard capture is the only automatic shelf feed.
    ui.service.bus.publish("pinboard.active", True)
    db.pinboard_add(ContextItem("text", "explicit screenshot note", source="pinboard"))
    shelf_texts = [i.text for i in db.recent_shelf()]
    assert "explicit screenshot note" in shelf_texts


def test_real_db_has_no_pollution_markers():
    from backend.core.paths import DATA_DIR
    import sqlite3
    state = DATA_DIR / "state.db"
    if not state.exists():
        pytest.skip("no real state.db")
    conn = sqlite3.connect(f"file:{state}?mode=ro", uri=True)
    try:
        rows = conn.execute("SELECT text FROM context_items").fetchall()
        rows += conn.execute("SELECT label||content FROM pinned_snippets").fetchall()
    except sqlite3.Error:
        pytest.skip("schema differs")
    finally:
        conn.close()
    joined = "\n".join(str(r[0]) for r in rows)
    for marker in POLLUTION:
        assert marker not in joined


def test_hub_gap_widens_inner_radius(dock):
    ui, s, o, w = dock
    s.set("dock.hub_gap_px", 14)
    assert w.inner() == 41 + 14
    s.set("dock.hub_gap_px", 30)
    assert w.inner() == 41 + 30
    # Hit testing follows the live gap: at max gap, the old inner ring misses.
    w.open_view("Main")
    centre = w.rect().center()
    near_hub = centre + QPoint(int(45 * w.width() / 260), 0)
    assert w.hit(near_hub) == -1
    s.set("dock.hub_gap_px", 4)
    near_hub2 = centre + QPoint(int(60 * w.width() / 260), 0)
    assert w.hit(near_hub2) >= 0


def test_pinned_tools_more_overflow(dock):
    ui, s, o, w = dock
    s.set("dock.pinned_tools", ["Media", "Settings"])
    w.popup()
    assert w.labels == ["Media", "Settings", "More"]
    w.choose(w.point(2))
    assert w.view == "More"
    assert set(w.labels) == {"Shelf", "OCR", "Pin", "Clipboard", "Focus", "Notes", "Eyedropper", "Markup"}
    # Choosing an overflow tool still routes to its view.
    w.choose(w.point(w.labels.index("Shelf")))
    assert w.view == "Shelf"


def test_all_pinned_has_no_more_wedge(dock):
    ui, s, o, w = dock
    all_tools = ("Shelf", "Media", "Focus", "Clipboard", "OCR", "Pin", "Notes", "Eyedropper", "Markup", "Settings")
    s.set("dock.pinned_tools", list(all_tools))
    w.popup()
    assert "More" not in w.labels
    assert set(w.labels) == set(all_tools)


def test_auto_close_settings_live(dock):
    ui, s, o, w = dock
    s.set("dock.auto_close_enabled", True)
    s.set("dock.auto_close_sec", 1.0)
    w.present(o)
    w.inactivity_timer.setInterval(1)
    w.inactivity_timer.timeout.emit()
    QTest.qWait(300)
    assert not w.isVisible()
    w.present(o)
    assert w.isVisible()
    w.hide()
    QTest.qWait(300)
    assert not w.isVisible()


def test_notes_hub_add_snippet_and_back(dock):
    ui, s, o, w = dock
    w.open_view("Notes")
    assert w.hub == "notes"
    centre = w.rect().center()
    # Left half: Add Snippet popup (no Quick Note in Dock mode).
    w.choose(centre + QPoint(0, -10))
    assert o.snippet is not None and o.snippet.isVisible()
    o.snippet.label_edit.setPlainText("Hub tool")
    o.snippet.body.setPlainText("Body from hub test")
    o.snippet.save()
    QTest.qWait(150)
    state = ui.service.bus.get_latest("scratchpad.state") or {}
    assert any(lbl == "Hub tool" for _, lbl, _ in state.get("snippets", ()))
    # Saving returns to Notes. The lower half returns to Main.
    assert w.view == "Notes" and "Hub tool" in w.labels
    w.choose(centre + QPoint(0, 10))
    assert w.view == "Main"


def test_add_snippet_rejects_empty(dock):
    ui, s, o, w = dock
    w.open_view("Notes")
    w.choose(w.rect().center())
    assert o.snippet.isVisible()
    o.snippet.label_edit.setPlainText("")
    o.snippet.body.setPlainText("body only")
    o.snippet.save()
    QTest.qWait(60)
    assert o.snippet.isVisible()  # stays open for correction


def test_custom_focus_cancel_and_escape(dock):
    ui, s, o, w = dock
    w.open_view("Focus")
    w.activate(3)
    assert o.custom_focus.isVisible()
    QTest.keyClick(o.custom_focus, Qt.Key_Escape)
    QTest.qWait(60)
    assert not o.custom_focus.isVisible()
    focus = ui.service.bus.get_latest("focus.state") or {}
    assert focus.get("status") != "running"


def test_orb_focus_ring_state(dock):
    ui, s, o, w = dock
    o._focus_state(dict(status="running", remaining=600, total=1800))
    assert o._countdown_left == pytest.approx(1 / 3)
    assert o.focus_timer.isActive()
    o._focus_state(dict(status="paused", remaining=300, total=1800))
    assert not o.focus_timer.isActive()
    o._focus_state(dict(status="idle", remaining=0, total=0))
    assert o._countdown_left == 0.0


def test_downloads_watcher_setting(dock):
    ui, s, o, w = dock
    s.set("shelf.watch_downloads", True)
    o._sync_downloads_watch()
    folder = str(Path.home() / "Downloads")
    if Path(folder).exists():
        assert folder in o.downloads.directories()
    s.set("shelf.watch_downloads", False)
    o._sync_downloads_watch()
    assert folder not in o.downloads.directories()


def test_pinned_card_edge_zones(dock):
    pix = QPixmap(320, 200)
    pix.fill(Qt.white)
    card = PinnedCard(pix)
    try:
        card.resize(300, 220)
        assert card._get_edge(QPoint(EDGE_PX - 2, 110)) & LEFT
        assert card._get_edge(QPoint(300 - EDGE_PX + 2, 110)) & RIGHT
        assert card._get_edge(QPoint(150, EDGE_PX - 2)) & TOP
        assert card._get_edge(QPoint(150, 220 - EDGE_PX + 2)) & BOTTOM
        corner = card._get_edge(QPoint(CORNER_PX - 2, CORNER_PX - 2))
        assert corner & LEFT and corner & TOP
        assert card._get_edge(QPoint(150, 110)) == Qt.Edge(0)
        assert card.testAttribute(Qt.WA_Hover)
        for child in card.findChildren(object):
            pass
        for child in card.children():
            if hasattr(child, "testAttribute"):
                assert child.testAttribute(Qt.WA_Hover)
    finally:
        card.close()
        card.deleteLater()


def test_unified_polar_helper():
    # 12 o'clock = 0.0, 3 o'clock = 0.25, 6 o'clock = 0.5, 9 o'clock = 0.75.
    assert polar(-90) == pytest.approx(0.0)
    assert polar(0) == pytest.approx(0.25)
    assert polar(90) == pytest.approx(0.5)
    assert polar(180) == pytest.approx(0.75)
    assert polar(-180) == pytest.approx(0.75)


def test_media_seek_six_oclock_is_half(dock):
    ui, s, o, w = dock
    seeked = []
    stop = ui.service.bus.subscribe("media.seek", seeked.append)
    ui.service.bus.publish("media.state", dict(app_id="fixture", title="T", playing=False,
                                               position=0, duration=400, volume=50))
    w.open_view("Media")
    from PySide6.QtGui import QMouseEvent
    from PySide6.QtCore import QPointF
    cx, cy = w.width() / 2, w.height() / 2
    below = QPointF(cx, cy + w.height()*38/260)
    evt = QMouseEvent(QEvent.MouseButtonRelease, below, Qt.LeftButton, Qt.LeftButton, Qt.NoModifier)
    w.pressed = QPoint(int(cx), int(cy))
    w.mouseReleaseEvent(evt)
    stop()
    assert len(seeked) == 1
    assert abs(seeked[0] - 200.0) < 2.0


def test_wheel_open_animation_idle_stop(dock):
    ui, s, o, w = dock
    w.popup()
    assert w.isVisible()
    QTest.qWait(260)
    if not o.host.reduced:
        assert w.reveal.state() != w.reveal.State.Running
        assert w.reveal_anim.state() != w.reveal_anim.State.Running
    w.hide()
    QTest.qWait(300)
    assert not w.isVisible()
    assert w.turn.state() != w.turn.State.Running
    assert w.pop.state() != w.pop.State.Running


def test_island_overflow_buttons_present():
    with isolated_service() as svc:
        ui = FrontendApp(svc)
        try:
            svc.settings.set("shell.mode", "bar")
            bar = ui.window
            assert hasattr(bar, "toggle_overflow")
            assert hasattr(bar, "more_btn")
            assert hasattr(bar, "tool_buttons")
            before = bar.overflow_bar.isVisible()
            bar.toggle_overflow()
            assert bar.overflow_bar.isVisible() != before
            bar.toggle_overflow()
        finally:
            ui.close()
