"""Resting Dock, positioning and transitions between exclusive desktop shells."""
from PySide6.QtCore import Qt, QRect, QPoint
from PySide6.QtGui import QPainter, QColor, QPen
from PySide6.QtWidgets import QWidget, QMenu, QApplication
from frontend.icons import paint
from frontend.dock_wheel import DockWheel, local_files, jobs
from frontend.shelf_layout import PRESETS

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
        self.wheel = DockWheel(self)
        self.menu = QMenu(self)
        self.menu.setStyleSheet(MENU)
        self.expand_action = self.menu.addAction("Expand",self.expand)
        self.menu.addAction("Open Settings",lambda:host.bus.publish("settings.open",None))
        self.menu.addAction("Hide",host.toggle)
        self.unsubscribe = host.bus.subscribe("dock.reset",self.reset)
        host.preferences.connect(self.changed)
        self.changed({"key":"dock.orb_size"})
        host.check_visibility()

    def changed(self,event):
        key = event["key"]
        get = self.store.get
        self.expand_action.setText("Expand into "+get("appearance.shape"))
        if key in ("dock.orb_size","dock.wheel_size","dock.opacity","orb.x","orb.y"):
            self.setFixedSize(get("dock.orb_size"),get("dock.orb_size"))
            self.setWindowOpacity(get("dock.opacity")/100)
            self.place(QPoint(get("orb.x"),get("orb.y")))
            self.wheel.resize_wheel()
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

    def expand(self):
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

    def leaveEvent(self,event):
        self.setWindowOpacity(self.store.get("dock.opacity")/100)

    def paintEvent(self,event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.scale(self.width()/52,self.height()/52)
        p.setBrush(QColor(14,17,23,241))
        p.setPen(QPen(QColor(255,255,255,65),1))
        p.drawEllipse(1,1,50,50)
        p.setBrush(QColor(56,189,248,25))
        p.setPen(QPen(QColor(125,211,252,115),1))
        p.drawEllipse(6,6,40,40)
        paint(p,"hub",QRect(14,14,24,24),"#BAE6FD")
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

    def route(self,label,paths):
        if label=="Add to Shelf":
            from backend.core.models import DropPayload
            self.host.submit_drop(DropPayload(tuple(paths),action="hold"))
            return
        for topic,spec in jobs(label,paths,PRESETS[self.store.get("tools.shelf_preset_kb")]):
            self.host.bus.publish(topic,spec)

    def shutdown(self):
        self.unsubscribe()
        self.host.preferences.disconnect(self.changed)
        if self.note:
            self.note.close()
        self.wheel.close()
        self.wheel.deleteLater()
        self.close()
        self.deleteLater()
