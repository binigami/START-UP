"""Frozen virtual desktop with pixel-accurate crops on mixed-DPI displays."""
from PySide6.QtCore import Qt, QRect, QRectF, Signal
from PySide6.QtGui import QPainter, QColor, QPen, QPixmap, QGuiApplication
from PySide6.QtWidgets import QWidget


class RegionSelector(QWidget):
    selected = Signal(object)

    def __init__(self):
        super().__init__(None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool)
        self.setCursor(Qt.CrossCursor)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setCursor(Qt.CrossCursor)
        self.frames = []
        bounds = QRect()
        for screen in QGuiApplication.screens():
            rect = screen.geometry()
            image = screen.grabWindow(0)
            if image.isNull():
                continue
            image.setDevicePixelRatio(1)
            self.frames.append((rect, image))
            bounds = bounds.united(rect)
        if not self.frames:
            raise RuntimeError("Desktop capture unavailable")
        self.setGeometry(bounds)
        self.origin = bounds.topLeft()
        self.start = None
        self.box = QRect()

    def ratio(self):
        return max((image.width()/rect.width() for rect, image in self.frames
                    if rect.intersects(self.box.translated(self.origin))), default=1)

    def paintEvent(self, event):
        p = QPainter(self)
        for rect, image in self.frames:
            p.drawPixmap(rect.translated(-self.origin), image)
        p.fillRect(self.rect(), QColor(0, 6, 16, 125))
        if self.box.isValid():
            p.setClipRect(self.box)
            for rect, image in self.frames:
                p.drawPixmap(rect.translated(-self.origin), image)
            p.setClipping(False)
            p.setPen(QPen(QColor("#38BDF8"), 2))
            p.drawRect(self.box)
            scale = self.ratio()
            text = f"{round(self.box.width()*scale)} × {round(self.box.height()*scale)} px"
            x = max(0, min(self.width()-154, self.box.left()))
            badge = QRect(x, max(0, self.box.top()-32), 154, 28)
        else:
            text = "Drag to select    ·    Esc to cancel"
            badge = QRect(self.width()//2-145, 36, 290, 36)
        from frontend.themes import GLASS, font
        from frontend.card_renderer import rounded
        p.setRenderHint(QPainter.Antialiasing)
        rounded(p, badge, badge.height()/2, GLASS, QColor(200, 230, 255, 70))
        p.setFont(font(12, True))
        p.setPen(Qt.white)
        p.drawText(badge, Qt.AlignCenter, text)
        p.end()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.start = event.position().toPoint()
        else:
            self.close()

    def mouseMoveEvent(self, event):
        if self.start is not None:
            self.box = QRect(self.start, event.position().toPoint()).normalized().intersected(self.rect())
            self.update()

    def mouseReleaseEvent(self, event):
        self.mouseMoveEvent(event)
        if self.box.width() >= 3 and self.box.height() >= 3:
            scale = self.ratio()
            result = QPixmap(round(self.box.width()*scale), round(self.box.height()*scale))
            result.fill(Qt.black)
            p = QPainter(result)
            p.scale(scale, scale)
            for rect, image in self.frames:
                target = rect.translated(-self.origin-self.box.topLeft())
                p.drawPixmap(target, image)
            p.end()
            self.selected.emit(result)
        self.close()

    def keyPressEvent(self, event):
        if event.key() == Qt.Key_Escape:
            self.close()
