"""Shared shelf widgets: buttons/labels, ShelfTile card, MergeCell."""
from pathlib import Path

from PySide6.QtCore import Property, QPropertyAnimation, QEasingCurve, QEvent, QRectF, Qt, Signal
from PySide6.QtGui import QPainter, QPainterPath, QPen, QPixmap
from PySide6.QtWidgets import QLabel, QPushButton, QVBoxLayout, QWidget, QScrollArea

from frontend.card_renderer import label
from frontend.theme_tokens import ThemeTokens as T
from frontend.themes import font
from frontend.thumbnails import IMAGES, badge_tag

from frontend.icons import icon, pixmap
from frontend.themes import BUTTON, PRIMARY

TILE_W, TILE_H = 76, 92


def _btn(text, min_w=0, primary=False, symbol=None, compact=False):
    b = QPushButton("" if compact else text)
    b.setAccessibleName(text)
    b.setFont(font(12, True))
    b.setMinimumWidth(min_w)
    b.setFixedHeight(30)
    b.setCursor(Qt.PointingHandCursor)
    b.setFocusPolicy(Qt.NoFocus)
    style = BUTTON + (PRIMARY if primary else "")
    if symbol:
        color = "#061421" if primary else "#FB7185" if symbol == "trash" else "#D7E7FA"  # TODO: migrate to ThemeTokens
        b.setIcon(icon(symbol, color))
    if compact:
        b.setToolTip(text)
        b.setFixedSize(28, 28)
        style += "QPushButton{border-radius:14px;padding:0;background:rgba(255,255,255,10)}"
        style += f"QPushButton:hover{{background:{T.SURFACE_HOVER.name()}}}"
    b.setStyleSheet(style)
    return b


def _lab(text, size=12, bold=False, color=None):
    l = QLabel(text)
    l.setTextFormat(Qt.PlainText)
    l.setFont(font(size, bold))
    color = color or T.TEXT_PRIMARY
    if color is not None:
        l.setStyleSheet(f"color:{color.name()};")
    return l


def _rounded_pixmap(image, w, h):
    pix = QPixmap.fromImage(image).scaled(w*2, h*2, Qt.KeepAspectRatioByExpanding, Qt.SmoothTransformation)
    canvas = QPixmap(w*2, h*2)
    canvas.setDevicePixelRatio(2)
    canvas.fill(Qt.transparent)
    qp = QPainter(canvas)
    clip = QPainterPath()
    clip.addRoundedRect(QRectF(0, 0, w, h), 8, 8)
    qp.setRenderHint(QPainter.Antialiasing)
    qp.setClipPath(clip)
    pix.setDevicePixelRatio(2)
    qp.drawPixmap((2*w - pix.width()) // 4, (2*h - pix.height()) // 4, pix)
    qp.end()
    return canvas


def _badge_pixmap(suffix, w, h):
    tag, color = badge_tag(suffix)
    canvas = QPixmap(w*2, h*2)
    canvas.setDevicePixelRatio(2)
    canvas.fill(Qt.transparent)
    qp = QPainter(canvas)
    qp.setRenderHint(QPainter.Antialiasing)
    qp.setBrush(color)
    qp.setPen(QPen(T.BORDER_SUBTLE, 1))
    qp.drawRoundedRect(QRectF(1, 1, w - 2, h - 2), 8, 8)
    label(qp, canvas.rect().adjusted(0, 0, -w, -h), tag, 11, T.TEXT_PRIMARY, True, Qt.AlignCenter)
    qp.end()
    return canvas


def _corner(text, bg, parent):
    c = QLabel(parent._img)
    c.setPixmap(pixmap(text))
    c.setToolTip({"download":"Save As", "close":"Remove", "ocr":"OCR Text", "copy":"Copy"}[text])
    c.setAccessibleName(c.toolTip())
    c.setFixedSize(28, 28)
    c.setAlignment(Qt.AlignCenter)
    c.setFont(font(12, True))
    c.setStyleSheet(f"QLabel{{background:{bg};color:{T.TEXT_PRIMARY.name()};border:1px solid {T.BORDER_SUBTLE.name()};border-radius:14px;}}")
    c.setCursor(Qt.PointingHandCursor)
    c.installEventFilter(parent)
    return c


class ShelfTile(QWidget):
    """One 76x92 shelf card: thumb/badge, name, hover controls."""

    clicked = Signal(str)
    save_requested = Signal(str)
    remove_requested = Signal(str)
    ocr_requested = Signal(str)

    def __init__(self, path, image, selected=False, parent=None, kind="file"):
        super().__init__(parent)
        self.path = str(path)
        self.kind = kind
        p = Path(path) if kind == "file" else Path("Held text.txt")
        self.setFixedSize(TILE_W, TILE_H)
        self.setCursor(Qt.PointingHandCursor)
        self.setFocusPolicy(Qt.NoFocus)
        self._img = QLabel(self)
        self._img.setFixedSize(64, 44)
        self._img.setAlignment(Qt.AlignCenter)
        if image is not None and not image.isNull() and p.suffix.lower() in IMAGES:
            self._img.setPixmap(_rounded_pixmap(image, 64, 44))
        else:
            self._img.setPixmap(_badge_pixmap(p.suffix.lower(), 64, 44))
        self._img.move(6, 5)
        from PySide6.QtGui import QFontMetrics
        fm = QFontMetrics(font(11))
        self._name = QLabel(fm.elidedText(p.name, Qt.ElideRight, 60), self)
        self._name.setFixedSize(66, 15)
        self._name.setFont(font(11))
        self._name.setTextFormat(Qt.PlainText)
        self._name.setAlignment(Qt.AlignCenter)
        self._name.move(5, 52)
        self._name.setStyleSheet(f"color:{T.TEXT_PRIMARY.name()}")
        self.setToolTip(p.name)
        self._size = QLabel(self)
        self._size.setGeometry(5, 69, 66, 16)
        self._size.setAlignment(Qt.AlignCenter)
        self._size.setFont(font(11))
        self._size.setStyleSheet(f"color:{T.TEXT_MUTED.name()}")
        try:
            n = p.stat().st_size if kind == "file" else 0
            caption = f"{n/1e6:.2f} MB" if n >= 1000000 else f"{n/1000:.1f} KB"
        except OSError:
            caption = "Missing"
        self._size.setText(caption if kind == "file" else "Text")
        if kind != "file":
            self._name.hide()
            self._img.clear()
            self._img.setFixedSize(64,60)
            self._img.setFont(font(10))
            self._img.setTextFormat(Qt.PlainText)
            self._img.setWordWrap(True)
            self._img.setAlignment(Qt.AlignLeft | Qt.AlignTop)
            self._img.setStyleSheet(f"background:{T.SURFACE_BASE.name()};color:{T.TEXT_PRIMARY.name()};border-radius:6px;padding:5px")
            self._img.setText("\n".join(path.splitlines()[:4])[:120])
            self._size.setText("Link" if kind=="url" else "Text")
            self.setToolTip("")
        self.dot = QLabel(self._img)
        self.dot.setGeometry(28,0,8,8)
        color = "#FB7185" if kind=="file" else "#A78BFA" if kind=="url" else T.ACCENT_CYAN.name()
        self.dot.setStyleSheet(f"background:{color};border:1px solid {T.TEXT_PRIMARY.name()};border-radius:4px")
        self.dot.setAttribute(Qt.WA_TransparentForMouseEvents)
        self._ocr = _corner("ocr", "rgba(10,14,22,210)", self)
        self._ocr.move(22,22)
        self._ocr.hide()
        self.image_card = kind=="file" and p.suffix.lower() in IMAGES
        self._save = _corner("download" if kind=="file" else "copy", "rgba(10,14,22,200)", self)
        self._save.setObjectName("saveBtn")
        self._save.move(0, 0)
        self._remove = _corner("close", "rgba(120,20,20,210)", self)
        self._remove.setObjectName("removeBtn")
        self._remove.move(44, 0)
        for button in (self._save, self._ocr, self._remove):
            button.setFixedSize(20,20)
            button.setStyleSheet(button.styleSheet().replace("14px","10px"))
        for c in (self._save, self._remove):
            c.setHidden(True)
        self._press = None
        self.set_selected(selected)

    def set_selected(self, on):
        self._sel = on
        rim = T.BORDER_ACTIVE if on else T.BORDER_SUBTLE
        bg = T.SURFACE_BASE if on else T.SURFACE_GLASS
        self.setAttribute(Qt.WA_StyledBackground)
        self.setStyleSheet(f"ShelfTile{{background:{bg};border:1px solid {rim};border-radius:12px}}"
                           "ShelfTile:hover{background:#23364B}")

    def enterEvent(self, event):
        self._save.show()
        self.dot.hide()
        self._ocr.setVisible(self.image_card)
        self._remove.setVisible(True)
        super().enterEvent(event)

    def leaveEvent(self, event):
        self.dot.show()
        self._ocr.hide()
        self._save.setVisible(False)
        self._remove.setVisible(False)
        super().leaveEvent(event)

    def eventFilter(self, obj, event):
        if event.type() == QEvent.MouseButtonRelease and event.button() == Qt.LeftButton:
            if obj is self._ocr:
                self.ocr_requested.emit(self.path)
            elif obj is self._save:
                self.save_requested.emit(self.path)
            elif obj is self._remove:
                self.remove_requested.emit(self.path)
            return True
        return super().eventFilter(obj, event)

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self._press = event.position().toPoint()
            self.clicked.emit(self.path)

    def mouseReleaseEvent(self, event):
        self._press = None

    def mouseMoveEvent(self, event):
        if self._press is not None and (event.position().toPoint() - self._press).manhattanLength() >= 10:
            self._press = None
            from frontend.pinboard_drag import make_drag
            drag = make_drag(self,self.kind,self.path)
            drag.exec(Qt.CopyAction)
            drag.deleteLater()


class MergeCell(QWidget):
    """One 104x92 merge-picker cell: thumb, name, blue check when selected."""

    toggled = Signal(str)

    def __init__(self, path, image, selected, parent=None):
        super().__init__(parent)
        self.path = path
        self.selected = selected
        self.setFixedSize(104, 92)
        self.setCursor(Qt.PointingHandCursor)
        self.setFocusPolicy(Qt.NoFocus)
        lay = QVBoxLayout(self)
        lay.setContentsMargins(4, 4, 4, 2)
        lay.setSpacing(2)
        self._img = QLabel(self)
        self._img.setFixedSize(96, 56)
        self._img.setAlignment(Qt.AlignCenter)
        if image is not None and not image.isNull():
            self._img.setPixmap(_rounded_pixmap(image, 96, 56))
        lay.addWidget(self._img, 0, Qt.AlignHCenter)
        name = QLabel(self._img.fontMetrics().elidedText(Path(path).name, Qt.ElideRight, 92), self)
        name.setAlignment(Qt.AlignCenter)
        name.setStyleSheet(f"color:{T.TEXT_MUTED.name()};")
        lay.addWidget(name)
        self._check = QLabel(self._img)
        self._check.setPixmap(pixmap("check", 14, T.ACCENT_CYAN.name()))
        self._check.setFixedSize(20, 20)
        self._check.setAlignment(Qt.AlignCenter)
        self._check.setStyleSheet(f"background:{T.ACCENT_CYAN.name()};color:#0B1220;border-radius:10px;font-weight:bold;")
        self._check.move(73, 3)
        self.setAttribute(Qt.WA_StyledBackground)
        self._lift = QPropertyAnimation(self, b"lift", self)
        self._lift.setDuration(160)
        self._lift.setEasingCurve(QEasingCurve.OutCubic)
        self._refresh()

    def _set_lift(self, value):
        self.layout().setContentsMargins(4, 5-value, 4, 2+value)

    lift = Property(int, lambda self: 5-self.layout().contentsMargins().top(), _set_lift)

    def event(self, event):
        if event.type() in (QEvent.Enter, QEvent.Leave) and hasattr(self, "_lift"):
            self._lift.stop()
            self._lift.setStartValue(self.lift)
            self._lift.setEndValue(3 if event.type() == QEvent.Enter else 0)
            self._lift.start()
        return super().event(event)

    def _refresh(self):
        self._check.setVisible(self.selected)
        gfx = self._img.graphicsEffect()
        if gfx is not None:
            self._img.setGraphicsEffect(None)
        if not self.selected:
            from PySide6.QtWidgets import QGraphicsOpacityEffect
            eff = QGraphicsOpacityEffect(self._img)
            eff.setOpacity(0.45)
            self._img.setGraphicsEffect(eff)
        border = T.ACCENT_CYAN.name() if self.selected else "rgba(255,255,255,65)"
        width = 2 if self.selected else 1
        self.setStyleSheet(f"MergeCell{{background:rgba(22,30,42,245);border:{width}px solid {border};border-radius:10px;}} MergeCell:hover{{background:{T.SURFACE_HOVER.name()}}}")

    def set_selected(self, on):
        self.selected = on
        self._refresh()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.toggled.emit(self.path)

class StripScroll(QScrollArea):
    def wheelEvent(self, event):
        bar = self.horizontalScrollBar()
        delta = event.pixelDelta().y() or event.angleDelta().y() * 3 // 5
        if delta and bar.maximum():
            bar.setValue(bar.value() - delta)
            event.accept()
        else:
            super().wheelEvent(event)
