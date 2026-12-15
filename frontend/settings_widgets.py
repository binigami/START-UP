"""Settings controls built from descriptors, without feature-specific pages."""
from pathlib import Path
from PySide6.QtCore import Qt, QRectF, QSignalBlocker
from PySide6.QtGui import QPainter, QColor, QPen
from PySide6.QtWidgets import (QWidget, QHBoxLayout, QVBoxLayout, QComboBox, QPushButton,
                               QButtonGroup, QFileDialog, QSlider, QFrame)
from frontend.shelf_widgets import _lab, _btn
from frontend.themes import CYAN, MUTED, SLIDER, font
from frontend.island_preferences import outline


def row(parent=None):
    layout = QHBoxLayout(parent)
    layout.setContentsMargins(0, 0, 0, 0)
    layout.setSpacing(8)
    return layout


class Switch(QPushButton):
    def __init__(self):
        super().__init__()
        self.setCheckable(True)
        self.setFixedSize(46, 28)
        self.setCursor(Qt.PointingHandCursor)

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setPen(QPen(QColor("#BAE6FD"), 1) if self.hasFocus() else Qt.NoPen)
        p.setBrush(CYAN if self.isChecked() else QColor("#405064"))
        p.drawRoundedRect(QRectF(1, 2, 44, 24), 12, 12)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor("#082337" if self.isChecked() else "#F1F5F9"))
        p.drawEllipse(QRectF(25 if self.isChecked() else 4, 5, 18, 18))
        p.end()


class Segments(QWidget):
    def __init__(self, options, commit):
        super().__init__()
        line = row(self)
        self.group = QButtonGroup(self)
        self.buttons = {}
        for option in options:
            b = _btn(str(option))
            b.setFocusPolicy(Qt.StrongFocus)
            b.setCheckable(True)
            self.group.addButton(b)
            b.clicked.connect(lambda _, v=option: commit(v))
            self.buttons[option] = b
            line.addWidget(b)


class SettingRow(QFrame):
    def __init__(self, item, owner):
        super().__init__()
        self.item, self.owner = item, owner
        self.setObjectName("row")
        layout = row(self)
        layout.setContentsMargins(14, 10, 14, 10)
        caption = QVBoxLayout()
        caption.setSpacing(4)
        caption.addWidget(_lab(item["title"], 13, True))
        hint = _lab(item["description"], 11, False, MUTED)
        hint.setWordWrap(True)
        caption.addWidget(hint)
        layout.addLayout(caption, 1)
        kind = item["control"]
        if kind == "toggle":
            widget = Switch()
            widget.clicked.connect(self.commit)
        elif kind == "segmented":
            widget = Segments(item["options"], self.commit)
        elif kind == "select":
            widget = QComboBox()
            widget.setFont(font(12, True))
            widget.setFixedSize(132, 30)
            for opt in item["options"]:
                widget.addItem(str(opt), opt)
            widget.activated.connect(lambda i: self.commit(widget.itemData(i)))
        elif kind == "slider":
            widget = QSlider(Qt.Horizontal)
            widget.setRange(item["min"], item["max"])
            widget.setStyleSheet(SLIDER)
            widget.setFixedWidth(136)
            self.readout = _lab("", 12, True, CYAN)
            self.readout.setFixedWidth(50)
            layout.addWidget(self.readout)
            widget.valueChanged.connect(self.commit)
        elif kind == "file_picker":
            widget = _btn("Built-in Bell", symbol="folder")
            widget.setFixedWidth(132)
            widget.clicked.connect(self.browse)
            preview = _btn("Preview", symbol="play")
            preview.clicked.connect(self.preview)
            reset = _btn("Use built-in bell", symbol="reset", compact=True)
            reset.clicked.connect(lambda: self.commit(""))
            layout.addWidget(reset)
            layout.addWidget(preview)
        else:
            widget = _lab("", 12, True, CYAN)
            widget.setTextInteractionFlags(Qt.TextSelectableByMouse)
        self.widget = widget
        widget.setAccessibleName(item["title"])
        layout.addWidget(widget)
        self.update_value(owner.store.get(item["key"]))

    def commit(self, value):
        self.owner.commit(self.item["key"], value)

    def update_value(self, value):
        kind = self.item["control"]
        widget = self.widget
        with QSignalBlocker(widget):
            if kind == "toggle":
                widget.setChecked(value)
            elif kind == "segmented":
                widget.buttons[value].setChecked(True)
            elif kind == "select":
                widget.setCurrentIndex(widget.findData(value))
            elif kind == "slider":
                widget.setValue(value)
                self.readout.setText(str(value) + self.item.get("unit", ""))
            elif kind == "file_picker":
                widget.setToolTip(value or "Choose a WAV file")
                widget.setText(widget.fontMetrics().elidedText(
                    Path(value).name if value else "Built-in Bell", Qt.ElideMiddle, 87))
            else:
                if self.item["category"] == "Keys":
                    state = self.owner.keys.get(value)
                    label = "Registered" if state else "Conflict" if state is False else "Inactive"
                    widget.setText(f"{value}   ·   {label}")
                    if state is False:
                        widget.setStyleSheet("color:#FB7185")
                else:
                    widget.setText(str(value))

    def browse(self):
        from backend.core.paths import DATA_DIR
        name, _ = QFileDialog.getOpenFileName(self, "Choose a local bell", str(DATA_DIR),
                                              "Wave audio (*.wav)", options=QFileDialog.DontUseNativeDialog)
        if name:
            self.commit(name)

    def preview(self):
        from backend.core.ringtone import play
        play(self.owner.store.get(self.item["key"]))


class IslandPreview(QFrame):
    def __init__(self, store):
        super().__init__()
        self.store = store
        self.opened = False
        self.setObjectName("row")
        self.setFixedHeight(156)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(14, 10, 14, 10)
        layout.addStretch()
        bottom = row()
        bottom.addWidget(_lab("Live preview", 12, True, MUTED), 1)
        toggle = Segments(("Resting", "Open"), self.mode)
        toggle.buttons["Resting"].setChecked(True)
        bottom.addWidget(toggle)
        layout.addLayout(bottom)

    def mode(self, mode):
        self.opened = mode == "Open"
        self.update()

    def paintEvent(self, event):
        super().paintEvent(event)
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor("#223649"))
        p.drawRoundedRect(QRectF(14, 12, self.width()-28, 90), 10, 10)
        width = 212 if self.opened else 108
        x = {"Center": (self.width()-width)/2, "Left": 28, "Right": self.width()-width-28}
        p.translate(x[self.store.get("island.position")], 12+self.store.get("island.offset"))
        p.setBrush(QColor("#0E1117"))
        p.setPen(QPen(QColor(255, 255, 255, 40), 1))
        p.drawPath(outline(QRectF(0, 0, width, 60 if self.opened else 24),
                           self.store.get("island.shape") == "Notch"))
        p.setPen(Qt.NoPen)
        p.setBrush(CYAN)
        p.drawEllipse(QRectF(12, 9, 6, 6))
        p.setPen(QColor("#E2E8F0"))
        p.setFont(font(11, True))
        p.drawText(26, 16, "Shelf" if self.opened else "10:24 AM")
        if self.opened:
            p.setPen(Qt.NoPen)
            for i in range(5):
                p.setBrush(QColor("#33465A" if i else "#225B7E"))
                p.drawRoundedRect(QRectF(12+39*i, 26, 31, 23), 5, 5)
        p.end()
