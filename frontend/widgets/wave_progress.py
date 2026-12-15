"""Monotonic playback clock and seek surface. No media polling."""
import math
import time
from PySide6.QtCore import QPointF, Qt, QTimer, Signal
from PySide6.QtGui import QPainter, QPainterPath, QPen
from PySide6.QtWidgets import QWidget
from frontend.themes import CYAN, MUTED, tint


def timestamp(seconds):
    minutes, secs = divmod(max(0, int(seconds)), 60)
    hours, minutes = divmod(minutes, 60)
    return f"{hours}:{minutes:02}:{secs:02}" if hours else f"{minutes}:{secs:02}"


class WaveProgress(QWidget):
    seek = Signal(float)
    elapsed = Signal(str)

    def __init__(self):
        super().__init__()
        self.setFixedHeight(28)
        self.setAccessibleName("Playback position")
        self.timer = QTimer(self, interval=40)
        self.timer.timeout.connect(self.tick)
        self.dragging = self.playing = False
        self.duration = self.position = self.anchor = self.rate = 0
        self.last_second = -1
        self.track = None
        self.seek_stamp = 0.
        self.last_stamp = 0.
        self.lock_until = 0.

    def sync(self, state):
        track = (state.get("app_id"), state.get("title"))
        stamp = state.get("updated_at") or 0
        rejected = state.get("action") == "seek" and state.get("control_path") == "rejected"
        if self.track != track or rejected:
            self.lock_until = self.seek_stamp = 0.
        elif self.dragging:
            return
        elif time.monotonic() < self.lock_until or (self.seek_stamp and stamp <= self.seek_stamp):
            # A paused player may keep publishing the old GSMTC timestamp indefinitely.
            if self.playing != bool(state.get("playing")):
                self.playing = bool(state.get("playing"))
                self.rate = (state.get("rate") or 1) if self.playing else 0
                self.reset(self.position)
            return
        self.last_stamp = stamp
        self.seek_stamp = 0.
        self.track = track
        self.dragging = False
        self.duration = state.get("duration") or 0
        self.playing = bool(state.get("playing") and self.duration)
        self.rate = (state.get("rate") or 1) if self.playing else 0
        age = max(0, time.time() - (state.get("updated_at") or time.time()))
        self.setEnabled(bool(state.get("can_seek") and self.duration))
        self.setCursor(Qt.PointingHandCursor if self.isEnabled() else Qt.ArrowCursor)
        self.reset((state.get("position") or 0) + age*self.rate)

    def reset(self, seconds):
        self.anchor = time.monotonic()
        self.base = min(self.duration, max(0, seconds))
        self.tick()
        if self.playing and self.isVisible() and self.position < self.duration and not self.dragging:
            if not self.timer.isActive():
                self.timer.start()
        else:
            self.timer.stop()

    def tick(self):
        value = self.base + (time.monotonic()-self.anchor)*self.rate
        self.position = max(0, min(self.duration, value))
        if self.position >= self.duration:
            self.timer.stop()
        if int(self.position) != self.last_second:
            self.last_second = int(self.position)
            self.elapsed.emit(timestamp(self.position))
        self.update()

    def hideEvent(self, event):
        self.timer.stop()
        self.lock_until = self.seek_stamp = 0.
        self.dragging = False

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.dragging = True
            self.mouseMoveEvent(event)

    def mouseMoveEvent(self, event):
        if self.dragging:
            self.reset(self.duration*(event.position().x()-6)/max(1, self.width()-12))

    def mouseReleaseEvent(self, event):
        if self.dragging and event.button() == Qt.LeftButton:
            self.mouseMoveEvent(event)
            self.dragging = False
            self.reset(self.base)
            self.seek_stamp = self.last_stamp
            self.lock_until = time.monotonic()+1.2
            self.seek.emit(self.base)

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        y = self.height()/2
        width = max(1, self.width()-12)
        stop = width*self.position/self.duration if self.duration else 0
        p.setPen(QPen(tint(MUTED, 95), 3, Qt.SolidLine, Qt.RoundCap))
        p.drawLine(QPointF(6+stop, y), QPointF(6+width, y))
        if stop > 0:
            path = QPainterPath(QPointF(6, y))
            phase = time.monotonic()*3
            for x in range(2, math.ceil(stop), 2):
                amp = min(3.5, x/2, (stop-x)/2) if self.playing and not getattr(self, 'reduced', False) else 0
                path.lineTo(6+x, y+amp*math.sin(x*.28-phase))
            path.lineTo(6+stop, y)
            p.setPen(QPen(CYAN, 2.2, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
            p.drawPath(path)
        if self.isEnabled():
            p.setPen(Qt.NoPen)
            for radius, alpha in ((6, 55), (4, 255)):
                p.setBrush(tint(CYAN, alpha))
                p.drawEllipse(QPointF(6+stop, y), radius, radius)
        p.end()
