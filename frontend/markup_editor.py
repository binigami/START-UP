"""Floating markup editor that opens straight after a region is captured."""
from PySide6.QtCore import Qt, QPoint, QRectF, Signal
from PySide6.QtGui import QPainter
from PySide6.QtWidgets import QApplication, QButtonGroup, QHBoxLayout, QPushButton, QVBoxLayout, QWidget

from frontend.card_renderer import rounded
from frontend.markup_canvas import MarkupCanvas
from frontend.shelf_widgets import _btn, _lab
from frontend.themes import BORDER, GLASS, MUTED

# (tooltip, tool id, icon name). Five tools, one row, never crowded.
TOOLS = (("Arrow", "arrow", "arrow"), ("Rectangle", "rect", "rect"), ("Highlight", "highlight", "highlight"),
         ("Blur", "pixelate", "pixelate"), ("Text", "text", "text"))
COLORS = ("#FB7185", "#FACC15", "#38BDF8", "#34D399")


class MarkupEditor(QWidget):
    copy_requested = Signal(object)    # flattened QImage
    pin_requested = Signal(object)
    save_requested = Signal(object)

    def __init__(self, source):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setFocusPolicy(Qt.StrongFocus)
        self.setWindowTitle("Markup Snip")
        image = source.toImage() if hasattr(source, "toImage") else source
        self.drag_offset = None

        root = QVBoxLayout(self)
        root.setContentsMargins(14, 12, 14, 12)
        root.setSpacing(8)

        # Row 1: title, size, the five tools and close.
        top = QHBoxLayout()
        top.setSpacing(4)
        top.addWidget(_lab("Markup Snip", 13, True))
        top.addWidget(_lab("%d × %d px" % (image.width(), image.height()), 11, False, MUTED))
        top.addStretch(1)
        self.canvas = MarkupCanvas(image)
        self.group = QButtonGroup(self)
        self.tools = {}
        for label, tool, symbol in TOOLS:
            button = _btn(label, symbol=symbol, compact=True)
            button.setCheckable(True)
            button.setStyleSheet(button.styleSheet() + "QPushButton:checked{background:#1F5F86;}")
            button.clicked.connect(lambda _=False, t=tool: self.set_tool(t))
            self.group.addButton(button)
            self.tools[tool] = button
            top.addWidget(button)
        close = _btn("Close", symbol="close", compact=True)
        close.clicked.connect(self.close)
        top.addWidget(close)
        root.addLayout(top)
        root.addWidget(self.canvas, 0, Qt.AlignCenter)

        # Row 2: colour swatches on the left, undo on the right.
        mid = QHBoxLayout()
        mid.setSpacing(8)
        self.swatches = {}
        for color in COLORS:
            swatch = QPushButton()
            swatch.setFixedSize(22, 22)
            swatch.setCheckable(True)
            swatch.setCursor(Qt.PointingHandCursor)
            swatch.setFocusPolicy(Qt.NoFocus)
            swatch.setAccessibleName("Colour " + color)
            swatch.setStyleSheet("QPushButton{background:%s;border-radius:11px;border:2px solid transparent}"
                                 "QPushButton:checked{border:2px solid #F8FAFC}" % color)
            swatch.clicked.connect(lambda _=False, c=color: self.set_color(c))
            self.swatches[color] = swatch
            mid.addWidget(swatch)
        mid.addStretch(1)
        undo = _btn("Undo", symbol="undo", compact=True)
        undo.clicked.connect(self.canvas.undo)
        mid.addWidget(undo)
        root.addLayout(mid)

        # Row 3: the three ways out.
        bottom = QHBoxLayout()
        bottom.setSpacing(8)
        for text, symbol, handler, primary in (("Copy", "copy", self.copy, True),
                                               ("Pin to Screen", "pin", self.pin, False),
                                               ("Save PNG", "download", self.save, False)):
            button = _btn(text, symbol=symbol, primary=primary)
            button.clicked.connect(handler)
            bottom.addWidget(button, 1)
        root.addLayout(bottom)

        self.set_tool("arrow")
        self.set_color(COLORS[0])
        self.adjustSize()
        area = (QApplication.primaryScreen()).availableGeometry()
        self.move(area.center() - self.rect().center())

    # ------------------------------------------------------------ state

    def set_tool(self, tool):
        self.canvas.tool = tool
        self.tools[tool].setChecked(True)

    def set_color(self, color):
        self.canvas.color = color
        self.swatches[color].setChecked(True)
        for other, swatch in self.swatches.items():
            swatch.setChecked(other == color)

    def export_image(self):
        return self.canvas.render()

    def copy(self):
        self.copy_requested.emit(self.export_image())

    def pin(self):
        image = self.export_image()
        self.pin_requested.emit(image)
        self.hide()
        self.deleteLater()

    def save(self):
        self.save_requested.emit(self.export_image())

    # ------------------------------------------------------------ window

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        rounded(p, self.rect(), 16, GLASS, BORDER)
        p.end()

    def mousePressEvent(self, event):
        # Drag the window by its title row.
        if event.button() == Qt.LeftButton and event.position().y() < 46:
            self.drag_offset = event.globalPosition().toPoint() - self.pos()

    def mouseMoveEvent(self, event):
        if self.drag_offset is not None:
            self.move(event.globalPosition().toPoint() - self.drag_offset)

    def mouseReleaseEvent(self, event):
        self.drag_offset = None

    def keyPressEvent(self, event):
        ctrl = event.modifiers() & Qt.ControlModifier
        if event.key() == Qt.Key_Escape:
            self.close()
        elif ctrl and event.key() == Qt.Key_Z:
            self.canvas.undo()
        elif ctrl and event.key() == Qt.Key_C:
            self.copy()
        elif ctrl and event.key() == Qt.Key_S:
            self.save()

    def showEvent(self, event):
        self.activateWindow()
        self.setFocus()
