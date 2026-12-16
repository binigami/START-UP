"""Bar-only, transient output selector."""
from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import QFrame, QScrollArea, QVBoxLayout, QWidget
from frontend.shelf_widgets import _btn


class OutputButtons(QFrame):
    changed = Signal(object)

    def __init__(self, parent: QWidget, bus):
        super().__init__(parent)
        self.bus = bus
        self.setGeometry(parent.rect())
        self.setStyleSheet("QFrame{background:#10151e;border:none}")
        layout = QVBoxLayout(self)
        back = _btn("Back",symbol="chevron_left")
        back.clicked.connect(self.close)
        layout.addWidget(back)
        self.scroll = QScrollArea()
        self.scroll.setWidgetResizable(True)
        layout.addWidget(self.scroll)
        self.changed.connect(self.refresh,Qt.QueuedConnection)
        self.stop = bus.subscribe("audio.state",self.changed.emit)
        bus.publish("audio.open",None)

    def refresh(self, state: dict):
        page = QWidget()
        layout = QVBoxLayout(page)
        for device in state.get("devices",[]):
            button = _btn(device["name"],symbol="check" if device["active"] else "speaker")
            button.clicked.connect(lambda _,key=device["id"]:self.bus.publish("audio.set_device",key))
            layout.addWidget(button)
        if not layout.count():
            layout.addWidget(_btn("No active output"))
        self.scroll.setWidget(page)

    def hideEvent(self, event):
        self.stop()
        self.bus.publish("audio.close",None)
        self.deleteLater()
        super().hideEvent(event)
