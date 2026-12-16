"""On-demand clipboard view. Render one page of history at a time."""
from PySide6.QtCore import Qt
from PySide6.QtWidgets import QWidget, QVBoxLayout, QHBoxLayout
from frontend.shelf_widgets import _btn, _lab
from frontend.themes import TEXT
from frontend.icons import icon


class ClipboardView(QWidget):
    def __init__(self, window):
        super().__init__(window)
        self.window = window
        self.offset = 0
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        header = QHBoxLayout()
        back = _btn("Back", symbol="chevron_left")
        back.clicked.connect(window.close_history)
        self.title = _lab("Clipboard", 13, True, TEXT)
        clear = _btn("Clear All", symbol="close", compact=True)
        clear.clicked.connect(self.clear_history)
        header.addWidget(back)
        header.addWidget(self.title, 1)
        header.addWidget(clear)
        window.tools.badge(header)
        for name, step in (("Previous", -4), ("Next", 4)):
            button = _btn(name, symbol="chevron_left" if step < 0 else "chevron_right", compact=True)
            button.clicked.connect(lambda _, n=step: self.refresh(n))
            header.addWidget(button)
        root.addLayout(header)
        root.setSpacing(8)
        header.setSpacing(8)
        self.empty = _lab("Copied text, links and files will appear here.", 12)
        self.empty.setAlignment(Qt.AlignCenter)
        root.addWidget(self.empty)
        self.rows = []
        self.badges = []
        for i in range(4):
            row = QHBoxLayout()
            row.setSpacing(8)
            badge = _lab("", 11, True)
            badge.setAlignment(Qt.AlignCenter)
            badge.setFixedSize(52, 24)
            badge.setStyleSheet("color:#8DDCFF;background:#142D40;border-radius:8px")
            self.badges.append(badge)
            row.addWidget(badge)
            text = _lab("", 12, False, TEXT)
            text.setTextFormat(Qt.PlainText)
            text.setFixedWidth(310)
            copy = _btn("Copy", symbol="copy", compact=True)
            pin = _btn("Pin", symbol="pin", compact=True)
            pin.setCheckable(True)
            copy.clicked.connect(lambda _, n=i: self.act(n, "copy"))
            pin.clicked.connect(lambda _, n=i: self.act(n, "pin"))
            for widget in (text, copy, pin):
                row.addWidget(widget)
            self.rows.append((text, copy, pin))
            root.addLayout(row)

    def act(self, index, action):
        self.window.bus.publish("history."+action, self.items[self.offset+index])
        if action == "pin":
            self.refresh()
        else:
            ok = self.window.bus.get_latest("history.copied")
            button = self.rows[index][1]
            button.setIcon(icon("check", "#34D399") if ok else icon("copy", "#FB7185"))
            button.setToolTip("Copied" if ok else "Retry")

    def clear_history(self):
        if hasattr(self.window, "clear_history"):
            self.window.clear_history()
        self.refresh()

    def refresh(self, step=0):
        self.items = self.window.history_items()
        self.empty.setVisible(not self.items)
        self.offset = min(max(0, self.offset+step), max(0, (len(self.items)-1)//4*4))
        self.title.setText(f"Clipboard · {len(self.items)}")
        for i, (label, copy, pin) in enumerate(self.rows):
            visible = self.offset+i < len(self.items)
            for widget in (self.badges[i], label, copy, pin):
                widget.setVisible(visible)
            if visible:
                item = self.items[self.offset+i]
                label.setText(label.fontMetrics().elidedText(" ".join(item.text.split()), Qt.ElideRight, 270))
                self.badges[i].setText({"url":"LINK", "file":"FILE"}.get(item.kind, "TEXT"))
                copy.setIcon(icon("copy"))
                copy.setToolTip("Copy")
                pin.setChecked(bool(item.pinned))
                pin.setIcon(icon("pin", "#38BDF8" if item.pinned else "#E2E8F0"))
                pin.setAccessibleName("Unpin" if item.pinned else "Pin")
                pin.setToolTip(pin.accessibleName())
