"""Temporary draggable reference overlay."""
from PySide6.QtCore import Qt
from PySide6.QtWidgets import QApplication, QWidget, QLabel, QVBoxLayout, QHBoxLayout
from frontend.shelf_widgets import _btn


class PinnedCard(QWidget):
    def __init__(self, image):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setMouseTracking(True)
        self.setObjectName("reference")
        from frontend.shelf_widgets import _lab
        self.image = image
        self.anchor = None
        self.resizing_edge = 0
        self.resize_start_geo = None
        self.resize_start_mouse = None
        layout = QVBoxLayout(self)
        header = QHBoxLayout()
        self.copy = _btn("Copy", symbol="copy")
        self.copy.clicked.connect(self.copy_image)
        self.dismiss = _btn("Close", symbol="close", compact=True)
        self.dismiss.clicked.connect(self.close)
        layout.setContentsMargins(12, 10, 12, 12)
        layout.setSpacing(8)
        header.setSpacing(8)
        header.addWidget(_lab("Pinned reference", 13, True))
        header.addStretch()
        header.addWidget(self.copy)
        header.addWidget(self.dismiss)
        layout.addLayout(header)
        self.preview = QLabel()
        self.preview.setAttribute(Qt.WA_TransparentForMouseEvents)
        self.preview.setAlignment(Qt.AlignCenter)
        self._update_preview()
        layout.addWidget(self.preview)
        self.resize(max(300, min(800, image.width() + 24)), max(200, min(600, image.height() + 60)))
        self.dismiss.hide()

    def _update_preview(self):
        sz = self.preview.size()
        w = max(100, sz.width() if sz.width() > 0 else self.image.width())
        h = max(100, sz.height() if sz.height() > 0 else self.image.height())
        self.preview.setPixmap(self.image.scaled(w, h, Qt.KeepAspectRatio, Qt.SmoothTransformation))

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self._update_preview()

    def paintEvent(self, event):
        from PySide6.QtGui import QPainter
        from frontend.themes import GLASS
        from frontend.card_renderer import rounded
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        rounded(p, self.rect(), 18, GLASS)
        p.end()

    def copy_image(self):
        QApplication.clipboard().setPixmap(self.image)

    def enterEvent(self, event):
        self.dismiss.show()

    def leaveEvent(self, event):
        self.dismiss.hide()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.resizing_edge = self._get_edge(event.pos())
            if self.resizing_edge:
                self.resize_start_geo = self.geometry()
                self.resize_start_mouse = event.globalPosition().toPoint()
            else:
                self.anchor = event.globalPosition().toPoint() - self.pos()

    def mouseMoveEvent(self, event):
        if self.resizing_edge:
            self._do_resize(event)
        elif self.anchor is not None and event.buttons() & Qt.LeftButton:
            self.move(event.globalPosition().toPoint() - self.anchor)
        else:
            self._update_cursor(event.pos())

    def mouseReleaseEvent(self, event):
        self.resizing_edge = 0
        self.anchor = None

    def _get_edge(self, pos):
        edge = 0
        if pos.x() < 14: edge |= Qt.LeftEdge
        elif pos.x() > self.width() - 14: edge |= Qt.RightEdge
        if pos.y() < 14: edge |= Qt.TopEdge
        elif pos.y() > self.height() - 14: edge |= Qt.BottomEdge
        return edge

    def _update_cursor(self, pos):
        edge = self._get_edge(pos)
        if edge == (Qt.LeftEdge | Qt.TopEdge) or edge == (Qt.RightEdge | Qt.BottomEdge): cursor = Qt.SizeFDiagCursor
        elif edge == (Qt.RightEdge | Qt.TopEdge) or edge == (Qt.LeftEdge | Qt.BottomEdge): cursor = Qt.SizeBDiagCursor
        elif edge & (Qt.LeftEdge | Qt.RightEdge): cursor = Qt.SizeHorCursor
        elif edge & (Qt.TopEdge | Qt.BottomEdge): cursor = Qt.SizeVerCursor
        else: cursor = Qt.OpenHandCursor
        self.setCursor(cursor)

    def _do_resize(self, event):
        geo = self.resize_start_geo
        delta = event.globalPosition().toPoint() - self.resize_start_mouse
        x, y, w, h = geo.x(), geo.y(), geo.width(), geo.height()
        if self.resizing_edge & Qt.LeftEdge: x += delta.x(); w -= delta.x()
        if self.resizing_edge & Qt.RightEdge: w += delta.x()
        if self.resizing_edge & Qt.TopEdge: y += delta.y(); h -= delta.y()
        if self.resizing_edge & Qt.BottomEdge: h += delta.y()
        w, h = max(120, w), max(80, h)
        if event.modifiers() & Qt.ShiftModifier:
            ratio = self.image.width() / self.image.height()
            if self.resizing_edge & (Qt.LeftEdge | Qt.RightEdge): h = w / ratio
            else: w = h * ratio
        self.setGeometry(x, y, int(w), int(h))

    def wheelEvent(self, event):
        opacity = self.windowOpacity() + event.angleDelta().y()/1200
        self.setWindowOpacity(min(1, max(90/255, opacity)))
