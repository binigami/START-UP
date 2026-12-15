"""Per-app volume mixer and output switcher. Opens on the Media page's speaker."""

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import QHBoxLayout, QPushButton, QSlider, QVBoxLayout, QWidget

from frontend.shelf_widgets import _btn, _lab
from frontend.themes import MUTED, SLIDER


class AudioMixerPopover(QWidget):
    """Dark-glass panel: master row, one slider row per app, output device pills.

    Sliders only send on release (tracking off), so a drag never floods the bus.
    Publishing happens here; the backend AudioMixer module owns the worker.
    """

    changed = Signal(object)

    def __init__(self, bus, parent=None):
        super().__init__(parent, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.bus = bus
        self.unsubscribe = None
        self.changed.connect(self.render_state, Qt.QueuedConnection)
        self.sliders, self.mutes, self.pills = {}, {}, {}

        root = QVBoxLayout(self)
        root.setContentsMargins(14, 12, 14, 12)
        root.setSpacing(8)
        head = QHBoxLayout()
        head.addWidget(_lab("Volume Mixer", 13, True))
        head.addStretch(1)
        close = _btn("Close", symbol="close", compact=True)
        close.clicked.connect(self.close)
        head.addWidget(close)
        root.addLayout(head)

        master_row = QHBoxLayout()
        self.master_mute = _btn("Mute master", symbol="speaker", compact=True)
        self.master_mute.clicked.connect(lambda: bus.publish("audio.toggle_master_mute", None))
        master_row.addWidget(self.master_mute)
        master_row.addWidget(_lab("Master", 12, True))
        self.master = self._slider("Master volume")
        self.master.sliderReleased.connect(lambda: bus.publish("audio.set_master", self.master.value()))
        master_row.addWidget(self.master, 1)
        self.master_value = _lab("", 11, True, MUTED)
        self.master_value.setFixedWidth(44)
        master_row.addWidget(self.master_value)
        root.addLayout(master_row)

        root.addWidget(_lab("Apps", 11, True, MUTED))
        self.app_rows = QVBoxLayout()
        self.app_rows.setSpacing(6)
        root.addLayout(self.app_rows)
        self.empty_label = _lab("No active audio apps", 12, False, MUTED)
        self.app_rows.addWidget(self.empty_label)

        root.addWidget(_lab("Output", 11, True, MUTED))
        self.device_row = QHBoxLayout()
        self.device_row.setSpacing(6)
        root.addLayout(self.device_row)
        self.status = _lab("", 11, False, MUTED)
        root.addWidget(self.status)

    def _slider(self, name):
        slider = QSlider(Qt.Horizontal)
        slider.setAccessibleName(name)
        slider.setRange(0, 100)
        slider.setFixedHeight(28)
        slider.setTracking(False)
        slider.setStyleSheet(SLIDER)
        return slider

    def showEvent(self, event):
        if not self.unsubscribe:
            self.unsubscribe = self.bus.subscribe("audio.state", self.changed.emit)
            self.bus.publish("audio.open", None)
        super().showEvent(event)

    def hideEvent(self, event):
        self.detach()
        super().hideEvent(event)

    def detach(self):
        if self.unsubscribe:
            self.unsubscribe()
            self.unsubscribe = None
            self.bus.publish("audio.close", None)

    def render_state(self, state):
        if self.isHidden():
            return
        master = state.get("master")
        self.master.setEnabled(master is not None)
        self.master_value.setText("%d%%" % master if master is not None else "—")
        if master is not None and not self.master.isSliderDown():
            self.master.blockSignals(True)
            self.master.setValue(master)
            self.master.blockSignals(False)
        self.master_mute.setEnabled(master is not None)
        self.master_mute.setToolTip("Unmute master" if state.get("master_muted") else "Mute master")

        sessions = state.get("sessions") or []
        self.empty_label.setVisible(not sessions)
        wanted = set()
        for row in sessions:
            pid = row.get("pid")
            wanted.add(pid)
            if pid not in self.sliders:
                self._add_app_row(pid, row.get("name") or "App")
            slider, mute, value = self.sliders[pid]
            if not slider.isSliderDown():
                slider.blockSignals(True)
                slider.setValue(int(row.get("volume") or 0))
                slider.blockSignals(False)
            value.setText("%d%%" % slider.value())
            mute.setToolTip("Unmute" if row.get("muted") else "Mute")
            mute.setAccessibleName(mute.toolTip())
        for pid in list(self.sliders):
            if pid not in wanted:
                slider, mute, value = self.sliders.pop(pid)
                self.mutes.pop(pid, None)
                for widget in (slider, mute, value):
                    widget.setParent(None)
                    widget.deleteLater()
                for widget in self.app_rows.children():
                    pass  # name labels are removed with their row below

        devices = state.get("devices") or []
        for pill in self.pills.values():
            pill.setParent(None)
            pill.deleteLater()
        self.pills.clear()
        for device in devices:
            pill = _btn(device.get("name") or "Output", symbol="speaker")
            pill.setCheckable(True)
            pill.setChecked(bool(device.get("active")))
            pill.clicked.connect(lambda _=False, did=device.get("id"): self.bus.publish("audio.set_device", did))
            self.device_row.addWidget(pill, 1)
            self.pills[device.get("id")] = pill
        self.status.setText(str(state.get("error") or ""))
        self.adjustSize()

    def _add_app_row(self, pid, name):
        row = QHBoxLayout()
        label = _lab(name, 12, True)
        label.setFixedWidth(120)
        row.addWidget(label)
        slider = self._slider(name + " volume")
        slider.sliderReleased.connect(
            lambda pid=pid, s=slider: self.bus.publish("audio.set_volume", [pid, s.value()]))
        row.addWidget(slider, 1)
        value = _lab("0%", 11, True, MUTED)
        value.setFixedWidth(40)
        row.addWidget(value)
        mute = _btn("Mute", symbol="speaker", compact=True)
        mute.clicked.connect(lambda _=False, pid=pid, m=mute: self._toggle_mute(pid))
        row.addWidget(mute)
        self.app_rows.addLayout(row)
        self.sliders[pid] = (slider, mute, value)
        self.mutes[pid] = mute
        self._row_labels = getattr(self, "_row_labels", {})
        self._row_labels[pid] = label

    def _toggle_mute(self, pid):
        state = self.bus.get_latest("audio.state") or {}
        for row in state.get("sessions") or []:
            if row.get("pid") == pid:
                self.bus.publish("audio.set_mute", [pid, not bool(row.get("muted"))])
                return
