"""Frozen-desktop overlay that hosts the eyedropper loupe and the pixel ruler."""
from PySide6.QtCore import Qt, QPoint, QPointF, QRect, Signal
from PySide6.QtGui import QCursor, QGuiApplication, QPainter
from PySide6.QtWidgets import QWidget

from backend.core import screen_tools as st
from frontend.loupe_paint import CELLS, draw_hint, draw_loupe, draw_ruler, loupe_geometry

HINTS = {
    "eyedrop": "Click copies HEX   ·   Shift+Click copies RGB   ·   R ruler   ·   Esc cancel",
    "ruler": "Drag or click twice to measure   ·   Shift locks an axis   ·   C copies   ·   E eyedropper   ·   Esc",
}


class ScreenToolsOverlay(QWidget):
    """One frozen snapshot of every screen, shared by the eyedropper and the ruler.

    Sampling always reads the grabbed physical pixels, never the (possibly scaled)
    painted widget, so the colours stay exact on 125% / 150% displays.
    """
    picked = Signal(str, str)      # text copied to the clipboard, canonical HEX
    measured = Signal(str)         # measurement text copied to the clipboard

    def __init__(self, mode, recent):
        super().__init__(None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setMouseTracking(True)
        self.setCursor(Qt.CrossCursor)
        self.mode, self.recent = mode, recent

        self.frames = []
        bounds = QRect()
        for screen in QGuiApplication.screens():
            shot = screen.grabWindow(0)
            if shot.isNull():
                continue
            rect = screen.geometry()
            # Keep a QImage (cheap per-pixel reads) and drop the pixmap straight away.
            self.frames.append((rect, shot.toImage(), shot.width() / rect.width()))
            bounds = bounds.united(rect)
        if not self.frames:
            raise RuntimeError("Desktop capture unavailable")

        self.setGeometry(bounds)
        self.origin = bounds.topLeft()
        self.cursor_pos = QCursor.pos() - self.origin
        self.a = self.b = None
        self.locked = False
        self.last = QRect()

    # ------------------------------------------------------------ sampling

    def frame_at(self, point):
        """Frame under a global logical point, as (rect, image, device ratio) or None."""
        return next((f for f in self.frames if f[0].contains(point)), None)

    def grid(self, local):
        """CELLS x CELLS block of (r, g, b) around a local point, stepping physical pixels."""
        point = local + self.origin
        hit = self.frame_at(point)
        if hit is None:
            return [[None] * CELLS for _ in range(CELLS)]
        rect, image, ratio = hit
        cx, cy = int((point.x() - rect.x()) * ratio), int((point.y() - rect.y()) * ratio)
        half, rows = CELLS // 2, []
        for dy in range(-half, half + 1):
            row = []
            for dx in range(-half, half + 1):
                x, y = cx + dx, cy + dy
                if 0 <= x < image.width() and 0 <= y < image.height():
                    c = image.pixelColor(x, y)
                    row.append((c.red(), c.green(), c.blue()))
                else:
                    row.append(None)
            rows.append(row)
        return rows

    def pixel(self, local):
        return self.grid(local)[CELLS // 2][CELLS // 2]

    def measurement(self):
        """Distance in physical pixels, using the scale of the screen holding the first point."""
        hit = self.frame_at(self.a + self.origin)
        ratio = hit[2] if hit else 1.0
        return st.measure((self.a.x() * ratio, self.a.y() * ratio), (self.b.x() * ratio, self.b.y() * ratio))

    def constrain(self, pos, modifiers):
        if modifiers & Qt.ShiftModifier and self.a is not None:
            return QPoint(*st.snap_axis((self.a.x(), self.a.y()), (pos.x(), pos.y())))
        return pos

    # ------------------------------------------------------------ painting

    def dirty_rect(self):
        """The only region that changes between frames, so a 4K snapshot isn't re-blitted."""
        if self.mode == "eyedrop":
            box, card = loupe_geometry(self.cursor_pos, self.rect())
            return box.united(card).adjusted(-4, -4, 4, 4)
        if self.a is None:
            return QRect()
        return QRect(self.a, self.b or self.a).normalized().adjusted(-110, -50, 110, 50)

    def refresh(self):
        new = self.dirty_rect()
        self.update(self.last.united(new) if self.last.isValid() else new)
        self.last = new

    def paintEvent(self, event):
        p = QPainter(self)
        for rect, image, _ in self.frames:
            p.drawImage(rect.translated(-self.origin), image)
        p.setRenderHint(QPainter.Antialiasing)

        if self.mode == "eyedrop":
            draw_loupe(p, self.cursor_pos, self.grid(self.cursor_pos), self.recent, self.rect())
        elif self.a is not None and self.b is not None:
            draw_ruler(p, QPointF(self.a), QPointF(self.b), self.measurement())
        draw_hint(p, self.rect(), HINTS[self.mode])
        p.end()

    # ------------------------------------------------------------ input

    def set_mode(self, mode):
        self.mode = mode
        self.a = self.b = None
        self.locked = False
        self.last = QRect()
        self.update()

    def mouseMoveEvent(self, event):
        self.cursor_pos = event.position().toPoint()
        if self.mode == "ruler" and self.a is not None and not self.locked:
            self.b = self.constrain(self.cursor_pos, event.modifiers())
        self.refresh()

    def mousePressEvent(self, event):
        pos = event.position().toPoint()
        if event.button() != Qt.LeftButton:
            self.close()
            return
        if self.mode == "eyedrop":
            self.pick(pos, event.modifiers())
        elif self.a is None or self.locked:
            self.a = self.b = pos
            self.locked = False
        else:
            # Second click of a click-click measurement.
            self.b = self.constrain(pos, event.modifiers())
            self.locked = True
        self.refresh()

    def mouseReleaseEvent(self, event):
        # A real drag locks on release; a plain click waits for the second point.
        if self.mode == "ruler" and self.a is not None and not self.locked:
            if (self.b - self.a).manhattanLength() >= 4:
                self.locked = True
                self.refresh()

    def pick(self, pos, modifiers):
        rgb = self.pixel(pos)
        if rgb is None:
            return
        info = st.describe(*rgb)
        text = info["rgb"] if modifiers & Qt.ShiftModifier else info["hex"]
        QGuiApplication.clipboard().setText(text)
        self.recent.add(rgb)
        self.picked.emit(text, info["hex"])
        self.close()

    def keyPressEvent(self, event):
        key = event.key()
        if key == Qt.Key_Escape:
            if self.mode == "ruler" and self.a is not None:
                self.a = self.b = None
                self.locked = False
                self.update()
            else:
                self.close()
        elif key in (Qt.Key_R, Qt.Key_Tab):
            self.set_mode("ruler" if self.mode == "eyedrop" or key == Qt.Key_R else "eyedrop")
        elif key == Qt.Key_E:
            self.set_mode("eyedrop")
        elif key == Qt.Key_C and self.mode == "ruler" and self.a is not None and self.b is not None:
            text = st.measurement_text(self.measurement())
            QGuiApplication.clipboard().setText(text)
            self.measured.emit(text)
            self.close()

    def closeEvent(self, event):
        # Release the multi-megabyte snapshots as soon as the overlay goes away.
        self.frames = []
        event.accept()
