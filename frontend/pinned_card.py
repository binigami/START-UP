"""Temporary draggable reference overlay."""
from PySide6.QtCore import Qt, QEvent
from PySide6.QtWidgets import QApplication, QWidget, QLabel, QVBoxLayout, QHBoxLayout
from frontend.shelf_widgets import _btn

EDGE_PX = 10
CORNER_PX = 16
LEFT, RIGHT, TOP, BOTTOM = Qt.LeftEdge, Qt.RightEdge, Qt.TopEdge, Qt.BottomEdge


class PinnedCard(QWidget):
    def __init__(self, image, extract_text=None):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_Hover,True)
        self.setMouseTracking(True)
        self.setObjectName("reference")
        from frontend.shelf_widgets import _lab
        self.image = image
        self.extract_text = extract_text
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
        self.title = _lab("Pinned reference", 13, True)
        header.addWidget(self.title)
        header.addStretch()
        header.addWidget(self.copy)
        header.addWidget(self.dismiss)
        layout.addLayout(header)
        from PySide6.QtWidgets import QSizePolicy, QLayout
        layout.setSizeConstraint(QLayout.SetNoConstraint)
        self.setMinimumSize(120, 80)
        self.preview = QLabel()
        self.preview.setSizePolicy(QSizePolicy.Ignored, QSizePolicy.Ignored)
        self.preview.setAttribute(Qt.WA_TransparentForMouseEvents)
        self.preview.setAlignment(Qt.AlignCenter)
        self._update_preview()
        layout.addWidget(self.preview)
        self.resize(max(300, min(800, image.width() + 24)), max(200, min(600, image.height() + 60)))
        self.dismiss.hide()
        for child in self.findChildren(QWidget):
            child.setAttribute(Qt.WA_Hover,True)
            child.setMouseTracking(True)
            child.installEventFilter(self)

    def _update_preview(self):
        sz = self.preview.size()
        w = max(1, sz.width() if sz.width() > 0 else self.image.width())
        h = max(1, sz.height() if sz.height() > 0 else self.image.height())
        self.preview.setPixmap(self.image if getattr(self, "actual", False) else self.image.scaled(w, h, Qt.KeepAspectRatio, Qt.SmoothTransformation))

    def resizeEvent(self, event):
        self.title.setVisible(self.width() >= 275)
        self.copy.setVisible(self.width() >= 155)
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
            self.resizing_edge = self._get_edge(event.position().toPoint())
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
            self._update_cursor(event.position().toPoint())

    def mouseReleaseEvent(self, event):
        if self.mouseGrabber() is self:
            self.releaseMouse()
        self.resizing_edge = 0
        self.anchor = None

    def _get_edge(self, pos):
        x, y = pos.x(), pos.y()
        margin = CORNER_PX if (min(x, self.width()-1-x) < CORNER_PX and
                                min(y, self.height()-1-y) < CORNER_PX) else EDGE_PX
        left, right = x < margin, x >= self.width()-margin
        top, bottom = y < margin, y >= self.height()-margin
        edge = Qt.Edge(0)
        if left: edge |= LEFT
        if right: edge |= RIGHT
        if top: edge |= TOP
        if bottom: edge |= BOTTOM
        return edge

    def _update_cursor(self, pos):
        edge = self._get_edge(pos)
        if edge == (LEFT | TOP) or edge == (RIGHT | BOTTOM): cursor = Qt.SizeFDiagCursor
        elif edge == (RIGHT | TOP) or edge == (LEFT | BOTTOM): cursor = Qt.SizeBDiagCursor
        elif edge & (LEFT | RIGHT): cursor = Qt.SizeHorCursor
        elif edge & (TOP | BOTTOM): cursor = Qt.SizeVerCursor
        else: cursor = Qt.OpenHandCursor
        self.setCursor(cursor)

    def _do_resize(self, event):
        geo = self.resize_start_geo
        delta = event.globalPosition().toPoint() - self.resize_start_mouse
        from frontend.pin_resize import anchored
        ratio = self.image.width()/self.image.height() if event.modifiers() & Qt.ShiftModifier else None
        self.setGeometry(anchored(geo, self.resizing_edge, delta, ratio))

    def eventFilter(self, obj, event):
        from PySide6.QtWidgets import QAbstractButton
        kind = event.type()
        if kind in (QEvent.MouseMove, QEvent.HoverMove, QEvent.MouseButtonPress,
                    QEvent.MouseButtonRelease, QEvent.Enter):
            point = obj.mapTo(self, event.position().toPoint())
            edge = self._get_edge(point)
            if kind == QEvent.MouseButtonPress and event.button() == Qt.LeftButton and edge:
                self.resizing_edge = edge
                self.resize_start_geo = self.geometry()
                self.resize_start_mouse = event.globalPosition().toPoint()
                self.grabMouse()
                return True
            if not self.resizing_edge:
                self._update_cursor(point)
                if edge or not isinstance(obj, QAbstractButton):
                    obj.setCursor(self.cursor())
                else:
                    obj.setCursor(Qt.PointingHandCursor)
        return super().eventFilter(obj, event)

    def contextMenuEvent(self, event):
        from PySide6.QtWidgets import QMenu
        menu = QMenu(self)
        menu.addAction("Copy image", self.copy_image)
        if self.extract_text:
            menu.addAction("Grab text", lambda: self.extract_text("ocr",self.image))
        menu.addAction("Cycle opacity", lambda: self.setWindowOpacity(
            .5 if self.windowOpacity() > .95 else 1 if self.windowOpacity() > .7 else .75))
        menu.addAction("Actual size / Fit", self.toggle_fit)
        top = menu.addAction("Always on top")
        top.setCheckable(True)
        top.setChecked(bool(self.windowFlags() & Qt.WindowStaysOnTopHint))
        menu.addAction("Close", self.close)
        if menu.exec(event.globalPos()) is top:
            self.setWindowFlag(Qt.WindowStaysOnTopHint, top.isChecked())
            self.show()

    def toggle_fit(self):
        self.actual = not getattr(self, "actual", False)
        self._update_preview()

    def wheelEvent(self, event):
        opacity = self.windowOpacity() + event.angleDelta().y()/1200
        self.setWindowOpacity(min(1, max(90/255, opacity)))
