"""Transient native preferences window generated from SettingsStore.schema."""
from sqlite3 import Error
from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (QWidget, QVBoxLayout, QHBoxLayout, QLineEdit,
                               QScrollArea, QPushButton, QFrame, QMessageBox)
from frontend.shelf_widgets import _lab, _btn
from frontend.settings_widgets import SettingRow
from frontend.settings_preview import IslandPreview
from frontend.theme_tokens import ThemeTokens as T

_STYLE_TMPL = """
QWidget#preferences {{background:{base.name()};}}
QFrame#rail {{background:{rail.name()};border-right:1px solid {rim.name()}}}
QFrame#row {{background:{row.name()};border:1px solid {row_rim.name()};border-radius:14px}}
QLineEdit,QComboBox {{color:{text.name()};background:{input_bg.name()};border:1px solid {border.name()};
                    border-radius:12px;padding:0 10px;selection-background-color:#176088}}
QLineEdit:focus,QComboBox:focus {{border-color:{cyan.name()}}}
QComboBox QAbstractItemView {{color:white;background:{input_bg.name()};selection-background-color:#144861}}
QPushButton#nav {{text-align:left;padding-left:14px;border:0;
                  color:{muted.name()};border-radius:12px;background:transparent}}
QPushButton#nav:hover {{background:{hover.name()};color:{text.name()}}}
QPushButton#nav:checked {{color:{cyan.name()};background:{active.name()};border-left:3px solid {cyan.name()}}}
QScrollArea {{border:none;background:transparent}}
QScrollBar:vertical {{width:7px;background:transparent}}
QScrollBar::handle:vertical {{background:{bar_handle.name()};border-radius:3px;min-height:24px}}
QScrollBar::add-line:vertical,QScrollBar::sub-line:vertical {{height:0}}
"""

def _style(contrast=False):
    base = T.SURFACE_BASE
    rail = T.SURFACE_GLASS
    rim = T.RIM_BOTTOM
    row = T.SURFACE_ELEVATED
    row_rim = T.BORDER_SUBTLE
    text = T.TEXT_PRIMARY
    input_bg = T.SURFACE_BASE
    border = T.BORDER_SUBTLE
    cyan = T.ACCENT_CYAN
    muted = T.TEXT_MUTED
    hover = T.SURFACE_HOVER
    active = T.SURFACE_ACTIVE
    bar_handle = T.BORDER_ACTIVE
    if contrast:
        rim = T.BORDER_ACTIVE
        muted = T.TEXT_PRIMARY
        hover = T.SURFACE_ACTIVE
        active = T.SURFACE_HOVER
    return _STYLE_TMPL.format(base=base, rail=rail, rim=rim, row=row,
                              row_rim=row_rim, text=text, input_bg=input_bg,
                              border=border, cyan=cyan, muted=muted,
                              hover=hover, active=active, bar_handle=bar_handle)


class SettingsWindow(QWidget):
    changed = Signal(object)

    def __init__(self, store, keys):
        super().__init__()
        self.store, self.keys = store, keys
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setWindowTitle("First Startup  ·  Settings")
        self.setObjectName("preferences")
        self.setStyleSheet(_style())
        self.resize(800, 560)
        self.setMinimumSize(780, 490)
        root = QHBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(0)
        rail = QFrame()
        rail.setObjectName("rail")
        rail.setFixedWidth(210)
        root.addWidget(rail)
        sidebar = QVBoxLayout(rail)
        sidebar.setContentsMargins(16, 24, 16, 20)
        sidebar.setSpacing(8)
        sidebar.addWidget(_lab("Settings", 22, True))
        sidebar.addSpacing(8)
        self.search = QLineEdit()
        self.search.setFont(font(12))
        self.search.setFixedHeight(36)
        self.search.setPlaceholderText("Search settings")
        self.search.setClearButtonEnabled(True)
        sidebar.addWidget(self.search)
        sidebar.addSpacing(12)
        self.nav = {}
        for category in dict.fromkeys(item["category"] for item in store.schema.values()):
            button = QPushButton("Island / Notch" if category=="Island" else category.replace("&", "&&"))
            button.setAccessibleName(category)
            button.setObjectName("nav")
            button.setFont(font(13, True))
            button.setFixedHeight(36)
            button.setCheckable(True)
            button.setCursor(Qt.PointingHandCursor)
            button.clicked.connect(lambda _, c=category: self.select(c))
            sidebar.addWidget(button)
            self.nav[category] = button
        sidebar.addStretch()
        sidebar.addWidget(_lab("First Startup", 12, True, T.TEXT_MUTED))
        panel = QVBoxLayout()
        panel.setContentsMargins(24, 24, 16, 16)
        panel.setSpacing(12)
        root.addLayout(panel, 1)
        self.heading = _lab("", 22, True)
        panel.addWidget(self.heading)
        self.scroll = QScrollArea()
        self.scroll.setWidgetResizable(True)
        self.scroll.setHorizontalScrollBarPolicy(Qt.ScrollBarAlwaysOff)
        panel.addWidget(self.scroll, 1)
        body = QWidget()
        body.setStyleSheet("QWidget#content {background:#0E1117}")
        body.setObjectName("content")
        self.scroll.setWidget(body)
        self.scroll.viewport().setStyleSheet("background:#0E1117")
        content = QVBoxLayout(body)
        content.setContentsMargins(0, 0, 8, 0)
        content.setSpacing(8)
        self.preview = IslandPreview(store)
        panel.insertWidget(1,self.preview)
        self.rows, self.groups = {}, {}
        groups = {}
        for key, item in store.schema.items():
            if item.get("internal"):
                continue
            groups.setdefault((item["category"], item["group"]), []).append(key)
        for group, names in groups.items():
            title = _lab(group[1], 12, True, T.ACCENT_CYAN)
            title.setFixedHeight(26)
            content.addWidget(title)
            self.groups[group] = (title, names)
            for key in names:
                control = SettingRow(store.schema[key], self)
                self.rows[key] = control
                content.addWidget(control)
        self.reset_dock = _btn("Reset Dock Position",symbol="reset")
        self.reset_dock.clicked.connect(lambda: store.bus.publish("dock.reset",None))
        content.addWidget(self.reset_dock,0,Qt.AlignLeft)
        self.reset = _btn("Reset All Settings", symbol="reset")
        self.reset.clicked.connect(self.confirm_reset)
        content.addWidget(self.reset, 0, Qt.AlignLeft)
        self.empty = _lab("No matching settings. Try a different word.", 13, False, T.TEXT_MUTED)
        content.addWidget(self.empty)
        content.addStretch()
        self.search.textChanged.connect(self.filter)
        self.changed.connect(self.update_row)
        self.stop = store.bus.subscribe("settings.changed", self.changed.emit)
        self.select("General")
        self.refresh_style()

    def select(self, category):
        self.category = category
        self.search.clear()
        self.filter("")

    def filter(self, text):
        query = text.strip().casefold()
        self.heading.setText("Search results" if query else self.category)
        self.preview.dock = self.category=="Dock"
        self.preview.setVisible(not query and self.category in ("Appearance", "Accessibility", "Island","Dock"))
        self.preview.update()
        self.reset_dock.setVisible(query in "reset dock position" if query else self.category=="Dock")
        for category, button in self.nav.items():
            button.setChecked(not query and category == self.category)
        matches = 0
        for (category, group), (title, keys) in self.groups.items():
            found = False
            for key in keys:
                item = self.store.schema[key]
                words = " ".join(str(value) for value in item.values()).casefold()
                visible = all(part in words for part in query.split()) if query else category == self.category
                if not query and self.category == "Island" and key in ("appearance.shape","island.enabled"):
                    visible = True
                self.rows[key].setVisible(visible)
                found |= visible
                matches += visible
            title.setVisible(found)
            title.setText(f"{category}  /  {group}" if query else group)
        reset = query in "reset all settings" if query else self.category == "About"
        self.reset.setVisible(reset)
        self.empty.setVisible(not (matches or reset))
        self.scroll.verticalScrollBar().setValue(0)

    def commit(self, key, value):
        try:
            self.store.set(key, value)
        except (ValueError, OSError, Error) as error:
            self.rows[key].update_value(self.store.get(key))
            QMessageBox.warning(self, "Could not save setting", str(error))

    def update_row(self, event):
        if event["key"] in self.rows:
            self.rows[event["key"]].update_value(event["value"])
        if event["key"].startswith(("island.", "a11y.", "appearance.", "dock.","shell.")):
            self.refresh_style()

    def refresh_style(self):
        from frontend.accessibility import typography
        from backend.core.win_accessibility import preferences
        scale, contrast, _ = preferences(self.store)
        self.rows["appearance.distance_from_top"].widget.setEnabled(self.store.get("appearance.shape") == "Island")
        self.setStyleSheet(STYLE.replace("#252F3B", "#BFD7EA").replace("#B7C7DB", "#FFFFFF")
                           if contrast else STYLE)
        typography(self, scale, contrast)
        self.preview.update()

    def confirm_reset(self):
        if QMessageBox.question(self, "Reset settings", "Restore all defaults? Notes and files stay intact."
                                ) == QMessageBox.Yes:
            try:
                self.store.reset_all()
            except (OSError, Error) as error:
                QMessageBox.warning(self, "Reset failed", str(error))

    def closeEvent(self, event):
        self.stop()
        super().closeEvent(event)
