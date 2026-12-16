"""Resting Dock, positioning and transitions between exclusive desktop shells."""
import os
from pathlib import Path
from PySide6.QtCore import Qt, QRect, QRectF, QPoint, QTimer, QFileSystemWatcher
from PySide6.QtGui import QPainter, QColor, QPen
from PySide6.QtWidgets import QWidget, QMenu, QApplication
from frontend.icons import paint
from frontend.dock_wheel import DockWheel
from frontend.drop_actions import local_files, jobs

MENU = """
QMenu {background:#111722;color:#F8FAFC;border:1px solid #334155;padding:6px}
QMenu::item {padding:8px 16px;border-radius:8px}
QMenu::item:selected {background:#34388B}
"""


def bounded(pos,size,area):
    return QPoint(max(area.x(),min(pos.x(),area.right()+1-size.width())),
                  max(area.y(),min(pos.y(),area.bottom()+1-size.height())))


class DockOrb(QWidget):
    def __init__(self, host):
        super().__init__(None,Qt.Tool|Qt.FramelessWindowHint|Qt.WindowStaysOnTopHint)
        self.host = host
        host.orb = self
        self.store = host.settings
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setAcceptDrops(True)
        self.setCursor(Qt.OpenHandCursor)
        self.setAccessibleName("Floating Dock")
        self.origin = self.note = None
        self.snippet = None
        self.focus = {}
        self._countdown_left = 0.0
        self.focus_bus_stop = host.bus.subscribe("focus.state", self._focus_state)
        self.focus_timer = QTimer(self)
        self.focus_timer.timeout.connect(self._focus_tick)
        self._seen_downloads = set()
        self.downloads = QFileSystemWatcher(self)
        self.downloads.directoryChanged.connect(self._downloads_changed)
        self._sync_downloads_watch()
        self.wheel = DockWheel(self)
        self.menu = QMenu(self)
        self.menu.setStyleSheet(MENU)
        self.expand_action = self.menu.addAction("Expand into Island",lambda:self.expand("Island"))
        self.menu.addAction("Expand into Notch",lambda:self.expand("Notch"))
        self.menu.addAction("Open Settings",lambda:host.bus.publish("settings.open",None))
        self.menu.addAction("Hide Dock",lambda:self.store.set("dock.enabled",False))
        self.unsubscribe = host.bus.subscribe("dock.reset",self.reset)
        host.preferences.connect(self.changed)
        self.changed({"key":"dock.orb_size"})
        host.check_visibility()

    def _focus_state(self,state):
        self.focus = state or {}
        status = self.focus.get("status")
        if status in ("running","paused"):
            total = max(1,self.focus.get("total",1))
            remaining = self.focus.get("remaining",total)
            self._countdown_left = remaining/total if total else 0.0
            if status=="running" and not self.focus_timer.isActive():
                self.focus_timer.start(1000)
            elif status!="running":
                self.focus_timer.stop()
        else:
            self._countdown_left = 0.0
            self.focus_timer.stop()
        self.update()

    def _focus_tick(self):
        self.focus = self.host.bus.get_latest("focus.state") or {}
        status = self.focus.get("status")
        if status=="running":
            remaining = max(0,self.focus.get("remaining",0)-1)
            total = max(1,self.focus.get("total",1))
            self._countdown_left = remaining/total
            self.focus["remaining"] = remaining
        elif status=="paused":
            self.focus_timer.stop()
        else:
            self.focus_timer.stop()
            self._countdown_left = 0.0
        self.update()

    def _sync_downloads_watch(self):
        folder = Path.home() / "Downloads"
        watched = self.downloads.directories()
        if self.store.get("shelf.watch_downloads") and folder.exists():
            if str(folder) not in watched:
                self._seen_downloads.clear()
                self._downloads_changed(initial=True)
                self.downloads.addPath(str(folder))
        else:
            if str(folder) in watched:
                self.downloads.removePath(str(folder))

    def _downloads_changed(self,*_,initial=False):
        if not self.store.get("shelf.watch_downloads"):
            return
        folder = Path.home() / "Downloads"
        paths = []
        try:
            for child in folder.iterdir():
                if child.is_file():
                    try:
                        stamp = (child.stat().st_mtime, child.stat().st_size)
                    except OSError:
                        continue
                    key = (str(child), stamp[0], stamp[1])
                    if key not in self._seen_downloads:
                        self._seen_downloads.add(key)
                        paths.append(str(child))
        except OSError:
            return
        if paths and not initial:
            self.host.bus.publish("shelf.hold", dict(paths=paths))

    def changed(self,event):
        key = event["key"]
        get = self.store.get
        if key in ("dock.enabled","island.enabled"):
            self.host.poll.tick()
        if key=="dock.hub_gap_px":
            self.wheel.set_hub_gap(get(key))
        if key=="dock.pinned_tools" and self.wheel.view in ("Main","More"):
            self.wheel.open_view(self.wheel.view)
        if key in ("dock.auto_close_enabled","dock.auto_close_sec") and self.wheel.inactivity_timer.isActive():
            self.wheel.inactivity_timer.stop()
            self.wheel._start_inactivity_timer()
        self.wheel.update()
        if key in ("dock.orb_size","dock.wheel_size","dock.opacity","orb.x","orb.y"):
            self.setFixedSize(get("dock.orb_size"),get("dock.orb_size"))
            self.setWindowOpacity(get("dock.opacity")/100)
            self.place(QPoint(get("orb.x"),get("orb.y")))
            self.wheel.resize_wheel()
        if key=="shelf.watch_downloads":
            self._sync_downloads_watch()
        if key=="shell.mode":
            self.wheel.hide()
            if self.note:
                self.note.hide()
            self.host.rest()
            if self.host.orb_rest():
                self.host.hide()
            else:
                self.hide()
            self.host.reveal()
            self.host.poll.tick()

    def expand(self, shape=None):
        if shape:
            self.store.set("appearance.shape",shape)
        if self.store.get("appearance.shape")=="Notch":
            self.store.set("island.position","Center")
            self.store.set("island.edge_margin_px",0)
        if self.store.get("appearance.shape")=="Island":
            self.host.persist_position(self.pos())
            self.store.set("island.position","Custom")
        self.store.set("shell.mode","bar")
        self.host.drawer()
        self.host.reposition()

    def reset(self,_):
        point = QApplication.primaryScreen().availableGeometry().center()-self.rect().center()
        self.place(point,True,snap=False)

    def place(self,point,persist=False,snap=True):
        screen = QApplication.screenAt(point+self.rect().center()) or QApplication.primaryScreen()
        area = screen.availableGeometry()
        pos = bounded(point,self.size(),area)
        if persist and snap and self.store.get("dock.snap"):
            edges = (QPoint(area.x(),pos.y()),QPoint(area.right()+1-self.width(),pos.y()),
                     QPoint(pos.x(),area.y()),QPoint(pos.x(),area.bottom()+1-self.height()))
            pos = min(edges,key=lambda p:(p-pos).manhattanLength())
        self.move(pos)
        if persist:
            self.store.set("orb.x",pos.x())
            self.store.set("orb.y",pos.y())

    def enterEvent(self,event):
        self.setWindowOpacity(1)
        # Visual tactile pop effect on hover
        self.update()

    def leaveEvent(self,event):
        self.setWindowOpacity(self.store.get("dock.opacity")/100)
        self.update()

    def paintEvent(self,event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        size = self.width()
        pop = 1.05 if self.underMouse() else 1.0
        p.translate(size/2, size/2)
        p.scale(size/52 * pop, size/52 * pop)
        p.translate(-26, -26)

        # Outer Glass Layer
        p.setBrush(QColor(11,14,20,245))
        p.setPen(QPen(QColor(255,255,255,40),1))
        p.drawEllipse(1,1,50,50)

        # Core Radial Ambient Glow
        p.setBrush(QColor(56,189,248,35))
        p.setPen(QPen(QColor(125,211,252,140),1))
        p.drawEllipse(6,6,40,40)

        paint(p,"hub",QRect(14,14,24,24),"#BAE6FD")
        status = (self.focus or {}).get("status")
        if status in ("running","paused"):
            total = max(1,self.focus.get("total",1))
            fraction = self._countdown_left or self.focus.get("remaining",total)/total
            fraction = max(0.0,min(1.0,fraction))
            p.setPen(QPen(QColor("#38BDF8"),2.2,Qt.SolidLine,Qt.RoundCap))
            p.drawArc(QRectF(4,4,44,44),90*16,-round(5760*fraction))
            remaining = self.focus.get("remaining",0)
            minutes, seconds = divmod(max(0,int(remaining)),60)
            from frontend.themes import font
            p.setFont(font(9,True))
            p.setPen(QColor("#E2E8F0"))
            p.drawText(QRectF(0,20,52,12),Qt.AlignCenter,f"{minutes:02}:{seconds:02}")
        p.end()

    def mousePressEvent(self,e):
        if e.button()==Qt.RightButton:
            self.wheel.hide()
            self.menu.popup(e.globalPosition().toPoint())
        elif e.button()==Qt.LeftButton:
            self.origin = e.globalPosition().toPoint()
            self.start = self.pos()
            self.dragged = False

    def mouseMoveEvent(self,e):
        if self.origin is None:
            return
        delta = e.globalPosition().toPoint()-self.origin
        if self.dragged or QPoint.dotProduct(delta,delta)>=25:
            self.dragged = True
            self.place(self.start+delta)

    def mouseReleaseEvent(self,e):
        if self.origin is None:
            return
        self.origin = None
        if self.dragged:
            self.place(self.pos(),True)
        else:
            self.wheel.popup()

    def dragEnterEvent(self,event):
        paths = local_files(event)
        if paths:
            event.setDropAction(Qt.CopyAction)
            event.accept()
            self.wheel.popup(paths,self)

    def dragLeaveEvent(self,event):
        self.wheel.left_source()
        event.accept()

    def dropEvent(self,event):
        self.wheel.hide()
        event.ignore()

    def route(self,label,paths,anchor=None):
        if label=="Compress":
            from frontend.compress_popup import open_picker
            open_picker(self.host,anchor or self,paths)
            return
        if label=="Send to Phone":
            from PySide6.QtWidgets import QToolTip
            from PySide6.QtGui import QCursor
            if self.host.bus.has_subscribers("phone.send"):
                self.host.bus.publish("phone.send",dict(paths=tuple(paths)))
            else:
                QToolTip.showText(QCursor.pos(),"Send to Phone requires a connected companion.")
            return
        if label in ("Add to Shelf","Shelf"):
            from backend.core.models import DropPayload
            self.host.submit_drop(DropPayload(tuple(paths),action="hold"))
            return
        for topic,spec in jobs(label,paths):
            self.host.bus.publish(topic,spec)

    def shutdown(self):
        self.focus_bus_stop()
        self.focus_timer.stop()
        self.unsubscribe()
        self.host.preferences.disconnect(self.changed)
        if self.note:
            self.note.close()
        if self.snippet:
            self.snippet.close()
        self.wheel.close()
        self.wheel.deleteLater()
        self.close()
        self.deleteLater()
