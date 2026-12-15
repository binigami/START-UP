"""Movable desktop hub with a shared notch drawer for the selected tool."""
from PySide6.QtCore import Qt, QRect, QPoint
from PySide6.QtGui import QPainter, QColor, QPen
from PySide6.QtWidgets import QWidget, QMenu
from frontend.icons import paint
from frontend.radial_wheel import RadialWheel, clamp, local_files, jobs
from frontend.shelf_layout import PRESETS


class FloatingOrb(QWidget):
    def __init__(self, host):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.host = host
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setAcceptDrops(True)
        self.setFixedSize(52,52)
        self.setCursor(Qt.OpenHandCursor)
        self.setAccessibleName("Floating Orb")
        self.origin = None
        self.wheel = RadialWheel(self)
        self.menu = QMenu(self)
        self.menu.setStyleSheet("""
            QMenu {background:#111722;color:#F8FAFC;border:1px solid #334155;padding:6px}
            QMenu::item {padding:8px 16px;border-radius:8px}
            QMenu::item:selected {background:#34388B}
        """)
        self.menu.addAction("Expand into Notch", lambda: host.settings.set("island.mode","notch"))
        self.menu.addAction("Open Settings", lambda: host.bus.publish("settings.open",None))
        self.menu.addAction("Hide", host.toggle)
        host.orb = self
        host.machine.changed.connect(self.sync)
        host.preferences.connect(self.changed)
        self.restore()
        self.sync()

    def restore(self):
        get = self.host.settings.get
        self.move(clamp(QPoint(get("orb.x"),get("orb.y")),52))

    def changed(self, event):
        if event["key"] == "island.mode":
            self.host.rest()
            self.host.reveal()
            self.sync()

    def sync(self, *_):
        w = self.host
        label = "Expand into Notch" if w.settings.get("island.mode")=="orb" else "Switch to Floating Orb"
        w.orb_btn.setAccessibleName(label)
        w.orb_btn.setToolTip(label)
        w.check_visibility()
        visible = w.orb_rest() and not (w.capture_active or w.hidden_by_user or w.is_fullscreen())
        self.setVisible(visible)
        if not visible:
            self.wheel.hide()

    def paintEvent(self,event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setBrush(QColor(14,17,23,241))
        p.setPen(QPen(QColor(255,255,255,65),1))
        p.drawEllipse(1,1,50,50)
        p.setBrush(QColor(56,189,248,25))
        p.setPen(QPen(QColor(125,211,252,115),1))
        p.drawEllipse(6,6,40,40)
        paint(p,"hub",QRect(14,14,24,24),"#BAE6FD")
        p.end()

    def mousePressEvent(self,e):
        if e.button() == Qt.RightButton:
            self.wheel.hide()
            self.menu.popup(e.globalPosition().toPoint())
        elif e.button() == Qt.LeftButton:
            self.origin = e.globalPosition().toPoint()
            self.start = self.pos()
            self.dragged = False

    def mouseMoveEvent(self,e):
        if self.origin is None:
            return
        delta = e.globalPosition().toPoint()-self.origin
        if self.dragged or QPoint.dotProduct(delta, delta) >= 25:
            self.dragged = True
            self.move(clamp(self.start+delta,52))

    def mouseReleaseEvent(self,e):
        if self.origin is None:
            return
        self.origin = None
        if self.dragged:
            self.host.settings.set("orb.x",self.x())
            self.host.settings.set("orb.y",self.y())
        else:
            self.wheel.popup()

    def dragEnterEvent(self,event):
        paths = local_files(event)
        if paths:
            event.setDropAction(Qt.CopyAction)
            event.accept()
            self.wheel.popup(paths)

    def dropEvent(self,event):
        event.setDropAction(Qt.CopyAction)
        event.accept()
        self.wheel.activateWindow()

    def route(self,label,paths):
        w = self.host
        if paths:
            target = PRESETS[w.settings.get("tools.shelf_preset_kb")]
            for topic, spec in jobs(label, paths, target):
                w.bus.publish(topic,spec)
        elif label == "Settings":
            w.bus.publish("settings.open",None)
        elif label in ("OCR","Pin"):
            w.bus.publish("capture.select", label.lower())
        else:
            w.switch_tab(label)

    def shutdown(self):
        self.host.machine.changed.disconnect(self.sync)
        self.host.preferences.disconnect(self.changed)
        self.wheel.close()
        self.wheel.deleteLater()
        self.close()
        self.deleteLater()
