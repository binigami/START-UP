"""Shared radial surface for Dock tools and transient file drops on either shell."""
from math import atan2, degrees, cos, sin, radians
from pathlib import Path
import ctypes
from PySide6.QtCore import Qt, QPoint, QTimer, Signal, QVariantAnimation, QEasingCurve
from PySide6.QtGui import QCursor
from PySide6.QtWidgets import QWidget, QApplication
from backend.core.file_conversion_rules import get_valid_wheel_actions
from frontend.dock_radial_views import RadialViews, LISTS
from frontend.dock_popups import QuickNote
from frontend.dock_painter import render
from frontend.pinboard_drag import make_drag


def jobs(label, paths, budget):
    if label=="Merge PDF":
        yield "file.merge_pdf", dict(input_paths=paths)
    elif label=="Add to Shelf":
        yield "shelf.hold", dict(paths=paths)
    else:
        for path in paths:
            if label=="Compress":
                yield "file.compress", dict(input_path=path,target_bytes=budget)
            else:
                yield "file.convert", dict(input_path=path,target_format=label.lower())


def local_files(event):
    return tuple(str(Path(u.toLocalFile())) for u in event.mimeData().urls() if u.isLocalFile())


class DockWheel(RadialViews,QWidget):
    updated = Signal()

    def __init__(self,orb):
        super().__init__(None,Qt.Tool|Qt.FramelessWindowHint|Qt.WindowStaysOnTopHint)
        self.orb = orb
        self.bus = orb.host.bus
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAcceptDrops(True)
        self.setMouseTracking(True)
        self.stops = []
        self.view = ""
        self.labels = self.paths = ()
        self.hot = -1
        self.page = 0
        self.pages = 1
        self.pressed = None
        self.tick = QTimer(self,interval=250)
        self.tick.timeout.connect(self.update)
        self.monitor = QTimer(self,interval=150)
        self.monitor.timeout.connect(self.check_drag)
        self.inactivity_timer = QTimer(self, singleShot=True)
        self.inactivity_timer.timeout.connect(self.check_auto_close)
        self.turn = QVariantAnimation(self,duration=170)
        self.turn.setEasingCurve(QEasingCurve.OutCubic)
        self.turn.valueChanged.connect(lambda _:self.update())
        self.updated.connect(self.refresh)
        self.resize_wheel()

    def resize_wheel(self):
        n = self.orb.store.get("dock.wheel_size")
        self.setFixedSize(n,n)
        if self.isVisible():
            self.present(self.anchor)

    def present(self,anchor):
        from frontend.dock_orb import bounded
        self.anchor = anchor
        center = anchor.geometry().center()
        screen = QApplication.screenAt(center) or QApplication.primaryScreen()
        self.move(bounded(center-self.rect().center(),self.size(),screen.availableGeometry()))
        self.show()
        self.raise_()
        if not self.monitor.isActive():
            self.activateWindow()
        self._start_inactivity_timer()
        self.update()

    def _start_inactivity_timer(self):
        enabled = self.orb.store.get("dock.auto_close_enabled", True)
        if enabled:
            sec = self.orb.store.get("dock.auto_close_sec", 2.5)
            self.inactivity_timer.start(int(sec * 1000))

    def check_auto_close(self):
        if self.isVisible() and not self.monitor.isActive():
            self.hide()

    def enterEvent(self, event):
        self.inactivity_timer.stop()
        super().enterEvent(event)

    def leaveEvent(self, event):
        self.hot = -1
        self.update()
        if not self.monitor.isActive():
            self._start_inactivity_timer()
        super().leaveEvent(event)

    def popup(self,paths=(),anchor=None,from_shelf=False):
        self.release_view()
        if not paths:
            self.open_view("Main")
            return
        self.view = "Files"
        self.paths = paths
        self.labels = get_valid_wheel_actions(paths)
        self.from_shelf = from_shelf
        if not from_shelf:
            self.monitor.start()
        self.present(anchor or self.orb)

    def point(self,i,radius=84):
        a = radians(i*360/max(1,len(self.labels))-90)
        z = self.width()/260
        return QPoint(round((130+radius*cos(a))*z),round((130+radius*sin(a))*z))

    def radius(self,pos):
        return ((pos.x()-self.width()/2)**2+(pos.y()-self.height()/2)**2)**.5*260/self.width()

    def hit(self,pos):
        if not self.labels or not 44<=self.radius(pos)<=129:
            return -1
        x,y = pos.x()-self.width()/2,pos.y()-self.height()/2
        step = 360/len(self.labels)
        return int(((degrees(atan2(y,x))+90+step/2)%360)/step)

    def choose(self,pos):
        i = self.hit(pos)
        if i>=0:
            self.activate(i)
        elif self.radius(pos)>44 or self.view=="Main":
            self.hide()
        elif self.view in LISTS and pos.y()<self.height()*.54:
            if self.view == "Notes":
                self.hide()
                if not self.orb.note:
                    self.orb.note = QuickNote(self.bus)
                self.orb.note.popup(self.orb)
            else:
                self.cycle(1)
        elif self.view=="Files" and self.from_shelf:
            self.open_view("Shelf")
        else:
            self.open_view("Main")

    def mousePressEvent(self,event):
        if event.button()==Qt.LeftButton:
            self.pressed = event.position().toPoint()

    def mouseMoveEvent(self,event):
        i = self.hit(event.position())
        if self.hot!=i:
            self.hot = i
            self.update()
        if self.pressed is not None and self.view in LISTS:
            index = self.hit(self.pressed)
            if index>=0 and (event.position().toPoint()-self.pressed).manhattanLength()>=10:
                item = self.rows[index]
                self.pressed = None
                if self.view == "Notes":
                    self.pressed = None
                    return
                drag = make_drag(self,item.kind,item.get("text", item.get("content","")) if isinstance(item, dict) else item.text)
                self.hide()
                drag.exec(Qt.CopyAction)
                drag.deleteLater()

    def mouseReleaseEvent(self,event):
        if self.pressed is not None:
            pos = event.position()
            if self.view == "Media" and self.radius(pos) <= 41:
                duration = self.media.get("duration", 0)
                if duration:
                    angle = degrees(atan2(pos.y()-self.height()/2, pos.x()-self.width()/2))
                    fraction = (90 - angle + 45) % 360 / 360.0
                    target = fraction * duration
                    self.bus.publish("media.seek", target)
                self.pressed = None
                self.update()
                return
            self.pressed = None
            self.choose(pos)

    def wheelEvent(self,event):
        delta = event.angleDelta().y() or event.pixelDelta().y()
        if delta:
            self.cycle(1 if delta<0 else -1)
        event.accept()

    def keyPressEvent(self,event):
        if event.key()==Qt.Key_Escape:
            self.hide()

    def focusOutEvent(self,event):
        if not self.monitor.isActive():
            self.hide()

    def hideEvent(self,event):
        self.pressed = None
        self.release_view()

    def check_drag(self):
        pos = self.mapFromGlobal(QCursor.pos())
        down = QApplication.mouseButtons()!=Qt.NoButton or ctypes.windll.user32.GetAsyncKeyState(1)&0x8000
        if not down or self.radius(pos)>130 or ctypes.windll.user32.GetAsyncKeyState(27)&0x8000:
            self.hide()

    def left_source(self):
        if self.monitor.isActive() and self.radius(self.mapFromGlobal(QCursor.pos()))>130:
            self.hide()

    def dragEnterEvent(self,event):
        paths = local_files(event)
        if paths and event.source() is not self:
            if paths!=self.paths or not self.monitor.isActive():
                self.popup(paths,self.anchor)
            event.setDropAction(Qt.CopyAction)
            event.accept()

    def dragMoveEvent(self,event):
        self.hot = self.hit(event.position())
        self.update()
        event.setDropAction(Qt.CopyAction)
        event.accept()

    def dragLeaveEvent(self,event):
        self.hide()
        event.accept()

    def dropEvent(self,event):
        i = self.hit(event.position())
        if i>=0 and self.view=="Files" and local_files(event)==self.paths:
            event.setDropAction(Qt.CopyAction)
            event.accept()
            self.activate(i)
        else:
            self.hide()
            event.ignore()

    def paintEvent(self,event):
        render(self)
