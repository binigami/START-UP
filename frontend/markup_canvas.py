"""Vector markup canvas: shapes are stored as data and only flattened on export."""
from dataclasses import replace

from PySide6.QtCore import Qt, QPointF, QRect, QRectF, Signal
from PySide6.QtGui import QColor, QFont, QImage, QPainter, QPainterPath, QPen, QPolygonF
from PySide6.QtWidgets import QInputDialog, QWidget

from backend.core import screen_tools as st

PIXEL_BLOCK = 12                       # block size for the Blur tool, in image pixels
HIGHLIGHT = QColor(250, 204, 21, 95)   # translucent marker yellow
MIN_DRAG = 3                           # ignore accidental clicks


def cell_colors(base, shape):
    """Average colour of every pixelate cell. Pixels are replaced, never overlaid, so a
    flattened export cannot be un-blurred by removing a layer."""
    rect = st.clip_rect(st.normalize_rect(shape.start, shape.end), base.width(), base.height())
    cells = []
    for x, y, w, h in st.block_cells(rect, PIXEL_BLOCK):
        tile = base.copy(x, y, w, h).scaled(1, 1, Qt.IgnoreAspectRatio, Qt.SmoothTransformation)
        cells.append((QRect(x, y, w, h), tile.pixelColor(0, 0)))
    return cells


def paint_shape(p, base, shape, cache):
    """Paint one shape in image coordinates. Shared by the live canvas and the exporter."""
    a, b = QPointF(*shape.start), QPointF(*shape.end)
    color = QColor(shape.color)
    p.save()
    p.setRenderHint(QPainter.Antialiasing, shape.kind != "pixelate")

    if shape.kind == "pixelate":
        if shape not in cache:
            cache[shape] = cell_colors(base, shape)
        for cell, tint in cache[shape]:
            p.fillRect(cell, tint)

    elif shape.kind == "highlight":
        p.fillRect(QRectF(a, b).normalized(), HIGHLIGHT)

    elif shape.kind == "rect":
        p.setPen(QPen(color, 3, Qt.SolidLine, Qt.SquareCap, Qt.MiterJoin))
        p.setBrush(Qt.NoBrush)
        p.drawRect(QRectF(a, b).normalized())

    elif shape.kind == "arrow":
        p.setPen(QPen(color, 3, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
        p.drawLine(a, b)
        left, right = st.arrow_head(shape.start, shape.end, 16)
        p.setBrush(color)
        p.drawPolygon(QPolygonF([b, QPointF(*left), QPointF(*right)]))

    elif shape.kind == "text":
        font = QFont("Segoe UI")
        font.setPixelSize(22)
        font.setBold(True)
        path = QPainterPath()
        path.addText(a, font, shape.text)
        # Dark halo first so the label stays readable on any background.
        p.setPen(QPen(QColor(0, 0, 0, 210), 4, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
        p.setBrush(Qt.NoBrush)
        p.drawPath(path)
        p.setPen(Qt.NoPen)
        p.setBrush(color)
        p.drawPath(path)
    p.restore()


class MarkupCanvas(QWidget):
    changed = Signal()

    def __init__(self, image, max_size=(860, 520)):
        super().__init__()
        self.base = image.convertToFormat(QImage.Format_ARGB32)
        self.zoom = min(1.0, max_size[0] / image.width(), max_size[1] / image.height())
        self.setFixedSize(max(1, round(image.width() * self.zoom)), max(1, round(image.height() * self.zoom)))
        self.setCursor(Qt.CrossCursor)
        self.shapes, self.draft, self.cache = [], None, {}
        self.tool, self.color = "arrow", "#FB7185"

    def to_image(self, pos):
        return round(pos.x() / self.zoom), round(pos.y() / self.zoom)

    def add(self, shape):
        self.shapes.append(shape)
        self.changed.emit()
        self.update()

    def undo(self):
        if self.shapes:
            self.cache.pop(self.shapes.pop(), None)
            self.changed.emit()
            self.update()

    def mousePressEvent(self, event):
        if event.button() != Qt.LeftButton:
            return
        point = self.to_image(event.position())
        if self.tool == "text":
            text, ok = QInputDialog.getText(self, "Add text", "Text")
            if ok and text.strip():
                self.add(st.Shape("text", point, point, text.strip()[:120], self.color))
            return
        self.draft = st.Shape(self.tool, point, point, color=self.color)
        self.update()

    def mouseMoveEvent(self, event):
        if self.draft is not None:
            self.draft = replace(self.draft, end=self.to_image(event.position()))
            self.update()

    def mouseReleaseEvent(self, event):
        draft, self.draft = self.draft, None
        if draft is not None:
            _, _, w, h = st.normalize_rect(draft.start, draft.end)
            if max(w, h) >= MIN_DRAG:
                self.add(draft)
        self.update()

    def paintEvent(self, event):
        p = QPainter(self)
        p.scale(self.zoom, self.zoom)
        p.drawImage(0, 0, self.base)
        for shape in self.shapes:
            paint_shape(p, self.base, shape, self.cache)

        draft = self.draft
        if draft is not None:
            if draft.kind == "pixelate":
                # Cheap dashed preview; the real pixelation is computed once on release.
                p.setPen(QPen(QColor("#38BDF8"), 2 / self.zoom, Qt.DashLine))
                p.drawRect(QRectF(QPointF(*draft.start), QPointF(*draft.end)).normalized())
            else:
                paint_shape(p, self.base, draft, self.cache)
        p.end()

    def render(self):
        """Flatten the image and every shape into a brand new bitmap (no layers, no metadata)."""
        out = self.base.copy()
        p = QPainter(out)
        for shape in self.shapes:
            paint_shape(p, self.base, shape, self.cache)
        p.end()
        return out
