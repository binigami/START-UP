from PySide6.QtCore import Qt, QPoint, QPointF
from PySide6.QtGui import QWheelEvent, QDragLeaveEvent
from PySide6.QtTest import QTest
from frontend.app import FrontendApp
from backend.core.models import ContextItem
from tests.frontend.test_settings_functional import isolated_service
import pytest


@pytest.fixture
def dock():
    with isolated_service() as svc:
        ui = FrontendApp(svc)
        try:
            svc.settings.set("shell.mode","dock")
            yield ui, svc.settings, ui.orb, ui.orb.wheel
        finally:
            ui.close()


def test_modes(dock):
    ui,s,o,w = dock
    bar = ui.window
    assert o.isVisible() and not bar.isVisible()
    o.move(200,180)
    assert o.menu.actions()[0].text()=="Expand into Island"
    o.menu.actions()[0].trigger()
    QTest.qWait(300)
    assert bar.isVisible() and not o.isVisible() and bar.pos()==QPoint(200,180)
    assert bar.draggable and s.get("island.position")=="Custom"
    bar.rest()
    QTest.qWait(300)
    QTest.mousePress(bar,Qt.LeftButton,pos=QPoint(20,12))
    QTest.mouseMove(bar,QPoint(50,17))
    QTest.mouseRelease(bar,Qt.LeftButton)
    assert bar.x()==s.get("island.custom_x")==230
    for side in ("Left","Right","Center"):
        s.set("island.position",side)
        assert not bar.draggable
    assert bar.x()==(bar.screen_ref.geometry().width()-bar.width())//2
    s.set("appearance.shape","Notch")
    bar.shell_menu().actions()[1].trigger()
    assert o.menu.actions()[1].text()=="Expand into Notch"
    o.menu.actions()[1].trigger()
    assert not bar.draggable and bar.y()==0 and not o.isVisible()


def test_cancel_and_settings(dock):
    ui,s,o,w=dock
    for host in (o,ui.window):
        w.popup(("one.pdf",),host)
        assert w.monitor.isActive() and "PDF" not in w.labels
        ui.app.sendEvent(w,QDragLeaveEvent())
        QTest.qWait(280)
        assert not w.isVisible() and not w.monitor.isActive()
    w.popup(("one.jpg",),o)
    QTest.qWait(600)
    assert not w.isVisible()
    ui.open_settings()
    panel=ui.settings_window
    panel.select("Dock")
    for key,n in (("orb_size",68),("wheel_size",220),("opacity",48)):
        panel.rows["dock."+key].widget.setValue(n)
    assert o.width()==68 and w.width()==220 and abs(o.windowOpacity()-.48)<.01
    panel.rows["dock.snap"].widget.click()
    o.place(QPoint(120,90),True)
    assert o.y()==o.screen().availableGeometry().top()
    panel.reset_dock.click()
    assert (o.geometry().center()-ui.app.primaryScreen().availableGeometry().center()).manhattanLength()<=2


def test_views(dock):
    ui,s,o,w=dock
    db=ui.service.db
    for i in range(14):
        db.update_history(ContextItem("text",str(i),source="pc_clipboard"))
        db.record_context_item(ContextItem("file",str(i)+".pdf",source="pc_drop",pinned=True))
    for name in ("Shelf","Clipboard"):
        w.popup()
        QTest.mouseClick(w,Qt.LeftButton,pos=w.point(w.labels.index(name)))
        assert w.view==name and len(w.labels)==6 and not ui.window.isVisible()
        def scroll():
            ui.app.sendEvent(w,QWheelEvent(QPointF(90,90),QPointF(90,90),QPoint(),QPoint(0,-120),
                                          Qt.NoButton,Qt.NoModifier,Qt.NoScrollPhase,False))
        scroll()
        assert w.page==1
        s.set("dock.scroll","Reversed")
        scroll()
        assert w.page==0
        s.set("dock.scroll","Natural")
        QTest.mouseClick(w,Qt.LeftButton,pos=w.rect().center())
        assert w.view=="Main"
    w.open_view("Focus")
    w.choose(w.point(0))
    assert w.focus["total"]==900
    w.choose(w.point(4))
    for _ in range(30):
        QTest.qWait(60)
        if w.focus.get("remaining",900)<900:
            break
    assert w.focus["remaining"]<900
    w.choose(w.point(5))
    assert w.focus["status"]=="idle"
    w.open_view("Notes")
    assert w.view == "Notes"
    # Click the "+ Add Snippet" hub in the center: Dock Notes is snippet-only.
    QTest.mouseClick(w, Qt.LeftButton, pos=w.rect().center())
    assert o.snippet is not None and o.snippet.isVisible()
    o.snippet.label_edit.setPlainText("From hub")
    o.snippet.body.setPlainText("Hub snippet body")
    o.snippet.save()
    QTest.qWait(150)
    assert not ui.window.isVisible()
    # Notes wheel lists real snippets with DB ids; viewer edits/deletes by ID
    ui.service.bus.publish("scratchpad.command", ("add_snippet", "Idea", "Ship the widget"))
    QTest.qWait(150)
    ui.service.bus.publish("scratchpad.command", ("add_snippet", "Second", "Another snippet"))
    QTest.qWait(150)
    w.open_view("Notes")
    assert w.view == "Notes" and len(w.rows) == 3
    saved = {r["label"]: r for r in w.rows}
    assert int(saved["Idea"]["id"]) > 0 and saved["Idea"]["content"] == "Ship the widget"
    # Open the viewer on the newest wedge, edit, and save it back
    w.choose(w.point(0))
    assert o.note_viewer.isVisible()
    o.note_viewer.editor.setPlainText("Edited idea text")
    o.note_viewer.save()
    QTest.qWait(150)
    state = ui.service.bus.get_latest("scratchpad.state") or {}
    assert any(s[2] == "Edited idea text" for s in state.get("snippets", ()))
    # Delete the other snippet through the viewer
    w.open_view("Notes")
    w.refresh()
    target = next(r for r in w.rows if r["label"] == "Second")
    w.activate(w.rows.index(target))
    assert o.note_viewer.isVisible()
    o.note_viewer.delete()
    QTest.qWait(150)
    state = ui.service.bus.get_latest("scratchpad.state") or {}
    assert all(s[0] != target["id"] for s in state.get("snippets", ()))
    # Custom focus popup publishes minutes+seconds, not total seconds as minutes.
    w.open_view("Focus")
    w.activate(3)
    assert o.custom_focus.isVisible()
    o.custom_focus.m.setPlainText("2")
    o.custom_focus.s.setPlainText("30")
    o.custom_focus.start()
    QTest.qWait(150)
    focus = ui.service.bus.get_latest("focus.state") or {}
    assert focus.get("total") == 150 and focus.get("status") == "running"
    ui.service.bus.publish("focus.command", ("reset",))
    # Circular media seek: clicking the hub arc publishes a position in seconds
    seeked = []
    stop = ui.service.bus.subscribe("media.seek", seeked.append)
    ui.service.bus.publish("media.state", dict(app_id="fixture", title="T", playing=False,
                                               position=0, duration=200, volume=50))
    w.open_view("Media")
    from PySide6.QtGui import QMouseEvent
    from PySide6.QtCore import QEvent
    evt = QMouseEvent(QEvent.MouseButtonRelease, w.rect().center() + QPoint(round(w.width()*38/260), 0),
                      Qt.LeftButton, Qt.LeftButton, Qt.NoModifier)
    w.pressed = w.rect().center()
    w.mouseReleaseEvent(evt)
    stop()
    assert len(seeked) == 1 and 0.0 <= seeked[0] <= 200.0
    assert abs(seeked[0] - 50.0) < 2.0  # right of center is 25% through the track (unified polar helper)


def test_media_and_escape(dock):
    from backend.core.event_bus import ContextBus
    ui,s,o,w=dock
    # Keep transport and volume commands away from the interactive user's player.
    bus = w.bus = ContextBus()
    bus.publish("media.state",dict(app_id="fixture",title="Now playing",playing=True,
                                  position=10,duration=20,volume=99,loop_enabled=False))
    w.open_view("Media")
    assert w.tick.isActive() and w.progress()==.5
    for i,topic in enumerate(("previous_track","play_pause","next_track","loop","volume","volume")):
        received=[]
        stop=bus.subscribe("media."+topic,received.append)
        QTest.mouseClick(w,Qt.LeftButton,pos=w.point(i))
        assert received==[[None,None,None,True,94,100][i]]
        stop()
    bus.publish("media.state",dict(app_id="fixture",playing=False,loop_enabled=True))
    assert not w.tick.isActive()
    w.choose(w.point(3))
    assert bus.get_latest("media.loop") is False
    QTest.keyClick(w,Qt.Key_Escape)
    QTest.qWait(300)
    assert not w.isVisible() and not ui.window.isVisible() and o.isVisible()
    assert not w.stops and not w.monitor.isActive()


def test_shelf_to_files_and_back(dock):
    ui,s,o,w=dock
    ui.service.db.record_context_item(ContextItem("file","sample.pdf",source="pc_drop",pinned=True))
    w.open_view("Shelf")
    w.choose(w.point(0))
    assert w.view=="Files" and "DOCX" in w.labels and "PDF" not in w.labels
    assert not w.monitor.isActive()
    w.choose(w.rect().center())
    assert w.view=="Shelf"
    w.choose(w.rect().center()+QPoint(0,23))
    assert w.view=="Main"
    w.choose(w.rect().center())
    QTest.qWait(300)
    assert not w.isVisible() and o.isVisible()


def test_bar_cancel_and_custom_clamp(dock):
    from PySide6.QtGui import QDragEnterEvent
    from PySide6.QtCore import QUrl,QMimeData
    ui,s,o,w=dock
    s.set("shell.mode","bar")
    bar=ui.window
    s.set("island.position","Custom")
    bar.persist_position(QPoint(-99000,99000))
    assert bar.screen_ref.availableGeometry().contains(bar.geometry())
    mime=QMimeData()
    mime.setUrls([QUrl.fromLocalFile(__file__)])
    event=QDragEnterEvent(QPointF(45,10),Qt.CopyAction,mime,Qt.LeftButton,Qt.NoModifier)
    ui.app.sendEvent(bar,event)
    assert event.isAccepted() and "Shelf" in bar.destinations and not w.isVisible()
    ui.app.sendEvent(bar,QDragLeaveEvent())
    QTest.qWait(200)
    assert not w.monitor.isActive() and not w.isVisible() and not o.isVisible()
    assert bar.machine.active[0]=="rest"


def test_hotkeys_and_paging_limits(dock):
    ui,s,o,w=dock
    ui.service.bus.publish("focus.toggle",None)
    assert w.view=="Focus" and not ui.window.isVisible()
    w.choose(w.point(4))  # "Start" at index 4 (after Custom at index 3)
    assert w.focus["phase"]=="focus" and w.focus["total"]==1500
    w.choose(w.point(4))  # Pause
    assert w.focus["status"]=="paused"
    w.choose(w.point(5))  # Reset
    assert w.focus["status"]=="idle"
    w.open_view("Clipboard")
    assert not w.labels
    for i in range(7):
        ui.service.db.update_history(ContextItem("text",str(i),source="pc_clipboard"))
    w.refresh()
    w.cycle(-1)
    assert w.page==1 and len(w.rows)==1
    w.cycle(1)
    assert w.page==0
    w.hide()
    assert not w.tick.isActive() and not w.monitor.isActive()
