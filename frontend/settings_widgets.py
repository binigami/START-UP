"""Settings controls built from descriptors, without feature-specific pages."""
from pathlib import Path
from PySide6.QtCore import Qt, QRectF, QSignalBlocker
from PySide6.QtGui import QPainter, QColor, QPen
from PySide6.QtWidgets import (QWidget, QHBoxLayout, QVBoxLayout, QComboBox, QPushButton,
                               QButtonGroup, QFileDialog, QSlider, QFrame, QCheckBox)
from frontend.shelf_widgets import _lab, _btn
from frontend.theme_tokens import ThemeTokens as T
from frontend.themes import font

# Slider & toggle QSS built from tokens
SLIDER = f"""
QSlider::groove:horizontal {{height:6px;border-radius:3px;background:{T.SURFACE_BASE.name()}}}
QSlider::sub-page:horizontal {{background:{T.ACCENT_CYAN.name()};border-radius:3px}}
QSlider::handle:horizontal {{background:{T.TEXT_PRIMARY.name()};border:2px solid {T.ACCENT_CYAN.name()};
width:12px;margin:-5px 0;border-radius:8px}}
QSlider::handle:horizontal:hover {{background:{T.ACCENT_CYAN.name()}}}
"""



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
        p.setPen(QPen(T.ACCENT_CYAN, 1) if self.hasFocus() else Qt.NoPen)
        p.setBrush(T.ACCENT_CYAN if self.isChecked() else T.SURFACE_HOVER)
        p.drawRoundedRect(QRectF(1, 2, 44, 24), 12, 12)
        p.setPen(Qt.NoPen)
        p.setBrush(T.SURFACE_ACTIVE if self.isChecked() else T.TEXT_PRIMARY)
        p.drawEllipse(QRectF(25 if self.isChecked() else 4, 5, 18, 18))
        p.end()


class Segments(QWidget):
    def __init__(self, options, commit):
        super().__init__()
        line = row(self)
        self.group = QButtonGroup(self)
        self.buttons = {}
        for option in options:
            b = _btn({"Island":"Floating Island", "Notch":"Top Notch"}.get(option,str(option)))
            b.setFocusPolicy(Qt.StrongFocus)
            b.setCheckable(True)
            self.group.addButton(b)
            b.clicked.connect(lambda _, v=option: commit(v))
            self.buttons[option] = b
            line.addWidget(b)


class ToolCheck(QCheckBox):
    def paintEvent(self, event):
        super().paintEvent(event)
        if self.isChecked():
            from PySide6.QtCore import QRect
            from PySide6.QtGui import QPainter
            from frontend.icons import paint
            painter = QPainter(self)
            painter.setRenderHint(QPainter.Antialiasing)
            paint(painter,"check",QRect(1,(self.height()-14)//2,14,14),T.TEXT_PRIMARY.name())
            painter.end()


class Checklist(QWidget):
    """Multi-select grid; reports the full list of checked option names."""
    def __init__(self, options, value, commit):
        super().__init__()
        self.options = list(options)
        self.commit = commit
        self.buttons = {}
        from PySide6.QtWidgets import QGridLayout
        grid = QGridLayout(self)
        grid.setContentsMargins(0, 0, 0, 0)
        grid.setSpacing(8)
        for option in self.options:
            box = ToolCheck(str(option))
            box.setStyleSheet(f"QCheckBox::indicator{{width:14px;height:14px;border:1px solid {T.BORDER_SUBTLE.name()};border-radius:4px;}}"
                          f"QCheckBox::indicator:checked{{background:{T.ACCENT_INDIGO.name()};border-color:{T.ACCENT_CYAN.name()};}}")
            box.setFont(font(12))
            box.setChecked(option in list(value or []))
            box.toggled.connect(self._commit)
            self.buttons[option] = box
            grid.addWidget(box, *divmod(len(self.buttons)-1, 3))

    def _commit(self, _=False):
        self.commit(self.checked())

    def checked(self):
        return [o for o, b in self.buttons.items() if b.isChecked()]

    def setChecked(self, value):
        value = list(value or [])
        for option, box in self.buttons.items():
            with QSignalBlocker(box):
                box.setChecked(option in value)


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
        hint = _lab(item["description"], 11, False, T.TEXT_MUTED)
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
            widget.setFixedSize(166, 30)
            for opt in item["options"]:
                widget.addItem(str(opt), opt)
            widget.activated.connect(lambda i: self.commit(widget.itemData(i)))
        elif kind == "slider":
            widget = QSlider(Qt.Horizontal)
            widget.setRange(item["min"], item["max"])
            widget.setStyleSheet(SLIDER)
            widget.setFixedWidth(136)
            self.readout = _lab("", 12, True, T.TEXT_PRIMARY)
            self.readout.setFixedWidth(50)
            layout.addWidget(self.readout)
            widget.valueChanged.connect(self.commit)
        elif kind == "checklist":
            widget = Checklist(item["options"], owner.store.get(item["key"]), self.commit)
            widget.setLayoutDirection(Qt.LeftToRight)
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
            widget = _lab("", 12, True, T.TEXT_PRIMARY)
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
            elif kind == "checklist":
                widget.setChecked(value)
            elif kind == "file_picker":
                value = "" if value == "builtin" else value
                widget.setToolTip(value or "Choose a WAV file")
                widget.setText(widget.fontMetrics().elidedText(
                    Path(value).name if value else "Built-in Bell", Qt.ElideMiddle, 87))
            else:
                if self.item["category"] == "Keys":
                    state = self.owner.keys.get(value)
                    label = "Registered" if state else "Conflict" if state is False else "Inactive"
                    widget.setText(f"{value}   ·   {label}")
                    if state is False:
                        widget.setStyleSheet(f"color:{T.TEXT_MUTED.name()}")
                else:
                    if self.item["key"] == "about.path":
                        from backend.core.paths import ROOT_DIR, ensure_safe_write_path
                        import os
                        path = ensure_safe_write_path(ROOT_DIR)
                        ok = self.owner.store.path.is_file() and os.access(path, os.W_OK)
                        value = f"{path} · " + ("Ready" if ok else "Check storage")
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
