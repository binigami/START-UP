"""Pomodoro controls and visible-only system readings."""
from PySide6.QtCore import Qt, QTimer
from PySide6.QtWidgets import QWidget, QHBoxLayout, QVBoxLayout, QSpinBox, QProgressBar
from frontend.icons import icon, pixmap
from frontend.shelf_widgets import _lab, _btn
from frontend.themes import CYAN, MUTED
from frontend.tool_pages import stamp


class FocusView(QWidget):
    def __init__(self, window):
        super().__init__(window)
        self.bus = window.bus
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(8)

        def row():
            line = QHBoxLayout()
            line.setSpacing(8)
            root.addLayout(line)
            return line

        head = row()
        self.back = _btn("Back", symbol="chevron_left")
        self.back.clicked.connect(window.tools.back)
        head.addWidget(self.back)
        head.addWidget(_lab("Focus", 13, True), 1)
        self.sound = _btn("Ring: On", symbol="speaker")
        self.sound.setCheckable(True)
        self.sound.clicked.connect(lambda on: self.send("ring", on))
        head.addWidget(self.sound)

        hero = row()
        hero.addStretch()
        self.clock = _lab("25:00", 38, True)
        face = self.clock.font()
        face.setFamily("Consolas")
        self.clock.setFont(face)
        hero.addWidget(self.clock)
        self.phase = _lab("FOCUS", 11, True, CYAN)
        hero.addWidget(self.phase)
        hero.addStretch()
        self.track = QProgressBar()
        self.track.setTextVisible(False)
        self.track.setFixedHeight(6)
        self.track.setStyleSheet("QProgressBar{background:#233041;border:0;border-radius:3px}"
                                 "QProgressBar::chunk{background:#38BDF8;border-radius:3px}")
        root.addWidget(self.track)

        choices = row()
        self.presets = []
        for label, mode, minutes in (("Focus 25m", "focus", 25), ("Break 5m", "break", 5),
                                     ("Long 15m", "long", 15)):
            button = _btn(label)
            button.setCheckable(True)
            button.clicked.connect(lambda _, m=mode, n=minutes: self.send("set_preset", m, n))
            choices.addWidget(button)
            self.presets.append((button, mode, minutes))
        self.more = _btn("Custom")
        self.more.clicked.connect(self.customize)
        choices.addWidget(self.more)
        self.custom = QWidget()
        options = QHBoxLayout(self.custom)
        options.setContentsMargins(0, 0, 0, 0)
        options.setSpacing(8)
        for n in (15, 45, 60):
            b = _btn(f"{n}m")
            b.clicked.connect(lambda _, value=n: self.choose(value))
            options.addWidget(b)
        self.minutes = QSpinBox()
        self.minutes.setRange(0, 180)
        self.minutes.setSuffix(" min")
        self.minutes.setValue(25)
        self.minutes.setFixedHeight(30)
        self.minutes.setStyleSheet("background:#1C2330;color:white;border-radius:8px;padding:3px")
        options.addWidget(self.minutes)
        self.seconds = QSpinBox()
        self.seconds.setRange(0, 59)
        self.seconds.setSuffix(" sec")
        self.seconds.setFixedHeight(30)
        self.seconds.setStyleSheet(self.minutes.styleSheet())
        options.addWidget(self.seconds)
        self.apply_time = apply = _btn("Set")
        apply.clicked.connect(lambda: self.choose(self.minutes.value(), self.seconds.value()))
        options.addWidget(apply)
        self.custom.hide()
        root.addWidget(self.custom)
        actions = row()
        self.go = _btn("Start", primary=True, symbol="play")
        self.go.clicked.connect(self.toggle)
        reset = _btn("Reset", symbol="reset")
        reset.clicked.connect(lambda: self.send("reset"))
        skip = _btn("Skip", symbol="next")
        skip.clicked.connect(lambda: self.send("skip_phase"))
        actions.addWidget(self.go, 1)
        actions.addWidget(reset)
        actions.addWidget(skip)
        stats = row()
        self.values = []
        for text, symbol in (("Battery", "battery"), ("App RAM", ""), ("System RAM", ""), ("Network", "wifi")):
            if symbol:
                glyph = _lab("")
                glyph.setPixmap(pixmap(symbol, 16))
                stats.addWidget(glyph)
            value = _lab(text, 11, False, MUTED)
            value.setToolTip(text)
            stats.addWidget(value, 1)
            self.values.append(value)
        self.refresh = QTimer(self, interval=3000)
        self.refresh.timeout.connect(self.glance)
        # ToolPages.changed marshals worker notifications onto the Qt thread.
        self.render(self.bus.get_latest("focus.state"))

    def send(self, *command):
        self.bus.publish("focus.command", command)

    def toggle(self):
        self.send("pause" if self.running else "start")

    def customize(self):
        for button, _, _ in self.presets:
            button.hide()
        self.more.hide()
        self.custom.show()
        self.minutes.selectAll()

    def choose(self, value, seconds=0):
        self.custom.hide()
        for button, _, _ in self.presets:
            button.show()
        self.more.show()
        self.send("set_preset", "focus", value, seconds)

    def render(self, state):
        self.running = bool(state and state["status"] == "running")
        if not state:
            self.phase.setText("UNAVAILABLE")
            self.go.setEnabled(False)
            return
        self.clock.setText(stamp(state["remaining"]) if state["status"] != "completed" else "00:00")
        self.phase.setText(state["label"].upper()[:12])
        self.track.setRange(0, state["total"])
        self.track.setValue(state["total"] - state["remaining"])
        self.go.setText("Pause" if self.running else "Resume" if state["status"] == "paused" else "Start")
        self.go.setIcon(icon("pause" if self.running else "play", "#061421"))
        self.sound.setChecked(state["ring_enabled"])
        self.sound.setText("Ring: On" if state["ring_enabled"] else "Ring: Off")
        for button, mode, minutes in self.presets:
            button.setChecked(state["phase"] == ("focus" if mode == "focus" else "break")
                              and state["total"] == minutes * 60)

    def glance(self):
        self.send("glance")
        data = self.bus.get_latest("focus.glance")
        if data:
            battery = "No battery" if data["battery"] is None else f'{data["battery"]}%'
            if data["ac"]:
                battery += " AC"
            for widget, value in zip(self.values, (battery, f'App {data["rss"]:.1f} MB',
                                      f'RAM {data["ram"]:.0f}%', "Online" if data["online"] else "Offline")):
                widget.setText(value)

    def showEvent(self, event):
        self.glance()
        self.refresh.start()

    def hideEvent(self, event):
        self.refresh.stop()

    def detach(self):
        self.refresh.stop()
