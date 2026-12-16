"""A single live player and two independent hardware controls."""
import base64
from PySide6.QtCore import Qt, QTimer, Signal, QBuffer, QIODevice, QSize
from PySide6.QtGui import QImageReader
from PySide6.QtWidgets import QWidget, QVBoxLayout, QHBoxLayout, QSlider
from frontend.icons import icon, pixmap
from frontend.shelf_widgets import _btn, _lab, _rounded_pixmap
from frontend.themes import MUTED, SLIDER


from frontend.widgets.wave_progress import WaveProgress, timestamp


def source_name(raw):
    name = raw or "System"
    for token, label in (("msedge", "Microsoft Edge"), ("chrome", "Google Chrome"),
                         ("spotify", "Spotify"), ("vlc", "VLC")):
        if token in name.casefold():
            suffix = name.rpartition(" (")[2]
            if suffix.endswith(")") and suffix[:-1].isdigit():
                return label+" ("+suffix
            return label
    return name.split("!")[-1].removesuffix(".exe")


def cover_image(encoded):
    if encoded and len(encoded) < 700000:
        try:
            buf = QBuffer()
            buf.setData(base64.b64decode(encoded, validate=True))
            buf.open(QIODevice.ReadOnly)
            reader = QImageReader(buf)
            size = reader.size()
            if (reader.format().data() in (b"png", b"jpeg") and size.isValid()
                    and size.width()*size.height() <= 4_000_000):
                reader.setScaledSize(size.scaled(QSize(128, 128), Qt.KeepAspectRatioByExpanding))
                image = reader.read()
                if not image.isNull():
                    return _rounded_pixmap(image, 64, 64)
        except (ValueError, TypeError):
            pass
    return pixmap("media", 32, "#7DD3FC")


class MediaView(QWidget):
    changed = Signal(object)

    def __init__(self, window):
        super().__init__(window)
        self.bus = window.bus
        self.unsubscribe = None
        self.changed.connect(self.render_state, Qt.QueuedConnection)
        self.players = []
        self.current = ""
        self.loop_enabled = False
        self.confirm = QTimer(self, singleShot=True, interval=1250)
        self.confirm.timeout.connect(self.reconcile)
        self.last_art = None
        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.setSpacing(8)

        def row():
            layout = QHBoxLayout()
            layout.setSpacing(8)
            root.addLayout(layout)
            return layout

        head = row()
        self.back = _btn("Back", symbol="chevron_left")
        self.back.clicked.connect(window.close_media)
        head.addWidget(self.back)
        head.addWidget(_lab("Media", 13, True))
        if hasattr(window, "tools"):
            window.tools.badge(head)
        head.addStretch()
        self.source = _btn("System", symbol="chevron_right")
        self.source.setFixedWidth(168)
        self.source.clicked.connect(self.cycle)
        head.addWidget(self.source)

        player = row()
        self.cover = _lab("", 12)
        self.cover.setAlignment(Qt.AlignCenter)
        self.cover.setFixedSize(64, 64)
        self.cover.setStyleSheet("background:#16293B;border-radius:12px")
        player.addWidget(self.cover)
        labels = QVBoxLayout()
        labels.setSpacing(8)
        labels.addStretch()
        self.title = _lab("", 13, True)
        self.artist = _lab("", 11, False, MUTED)
        for label in (self.title, self.artist):
            label.setFixedWidth(182)
            labels.addWidget(label)
        labels.addStretch()
        player.addLayout(labels, 1)
        self.buttons = {}
        for text, symbol, command in (("Previous", "previous", "previous_track"),
                                      ("Play", "play", "play_pause"), ("Next", "next", "next_track"),
                                      ("Loop", "repeat", "loop")):
            button = _btn(text, symbol=symbol, compact=True)
            button.clicked.connect(lambda checked=False, key=command: self.issue(key))
            player.addWidget(button)
            self.buttons[command] = button
        self.buttons["play_pause"].setFixedSize(36, 36)
        self.buttons["play_pause"].setStyleSheet(
            "QPushButton{background:#38BDF8;border-radius:18px}"
            "QPushButton:hover{background:#7DD3FC} QPushButton:disabled{background:#24384A}")

        clock = row()
        self.elapsed = _lab("0:00", 11, True, MUTED)
        self.total = _lab("0:00", 11, True, MUTED)
        self.total.setAlignment(Qt.AlignVCenter | Qt.AlignRight)
        self.wave = WaveProgress()
        self.wave.settings = getattr(window,"settings",None)
        self.wave.elapsed.connect(self.elapsed.setText)
        self.wave.seek.connect(lambda value: self.issue("seek", value))
        self.elapsed.setFixedWidth(54)
        self.total.setFixedWidth(54)
        clock.addWidget(self.elapsed)
        clock.addWidget(self.wave, 1)
        clock.addWidget(self.total)
        self.readouts = {}
        for text, key, symbol in (("Volume", "volume", "speaker"), ("Brightness", "brightness", "sun")):
            band = row()
            if key == "volume":
                self.mute = _btn("Mute", symbol=symbol, compact=True)
                self.mute.clicked.connect(lambda: self.issue("mute"))
                band.addWidget(self.mute)
                self.mixer_btn = _btn("Volume mixer", symbol="mixer", compact=True)
                self.mixer_btn.setToolTip("Per-app volume mixer and output switcher")
                self.mixer_btn.clicked.connect(self.open_mixer)
                band.addWidget(self.mixer_btn)
                self.output_btn = _btn("Output",symbol="output")
                self.output_btn.clicked.connect(self.open_outputs)
                band.addWidget(self.output_btn)
            else:
                sun = _lab("", 11)
                sun.setPixmap(pixmap(symbol, 18))
                sun.setAlignment(Qt.AlignCenter)
                sun.setFixedSize(28, 28)
                band.addWidget(sun)
            name = _lab(text, 12, True)
            name.setFixedWidth(76)
            band.addWidget(name)
            slider = QSlider(Qt.Horizontal)
            slider.setAccessibleName(text)
            slider.setRange(0, 100)
            slider.setFixedHeight(30)
            slider.setStyleSheet(SLIDER+" QSlider::handle:horizontal:disabled{background:#516175;border-color:#516175}")
            slider.setTracking(False)
            slider.valueChanged.connect(lambda n, topic=key: self.issue(topic, n))
            slider.sliderMoved.connect(lambda n, topic=key: self.readouts[topic].setText(f"{n}%"))
            band.addWidget(slider, 1)
            value = _lab("", 11, True, MUTED)
            value.setAlignment(Qt.AlignRight | Qt.AlignVCenter)
            value.setFixedWidth(72)
            self.readouts[key] = value
            band.addWidget(value)
            if key == "volume":
                self.volume = slider
            else:
                self.light = slider

    def open_outputs(self):
        from frontend.output_buttons import OutputButtons
        self.output_panel = OutputButtons(self, self.bus)
        self.output_panel.show()

    def open_mixer(self):
        from frontend.audio_mixer_popover import AudioMixerPopover
        panel = AudioMixerPopover(self.bus, self.window())
        panel.setStyleSheet("background:#10151E;border:1px solid #263247;border-radius:14px")
        panel.setFixedWidth(420)
        panel.move(self.mapToGlobal(self.rect().bottomLeft()) + panel.rect().topLeft())
        panel.show()
        panel.activateWindow()

    def issue(self, action, payload=None):
        if action == "loop":
            payload = not self.loop_enabled
            self.paint_loop(payload)
        elif action == "seek":
            self.confirm.start()
        self.bus.publish("media."+action, payload)

    def reconcile(self):
        if self.unsubscribe:
            self.issue("refresh")

    def paint_loop(self, enabled):
        self.loop_enabled = enabled
        button = self.buttons["loop"]
        button.setEnabled(bool(self.current))
        hint = "Loop: Track" if enabled else "Loop: Off"
        button.setAccessibleName(hint)
        button.setToolTip(hint)
        button.setIcon(icon("one" if enabled else "repeat", "#38BDF8" if enabled else "#A6B4C9"))

    def cycle(self):
        if self.current in self.players:
            index = (self.players.index(self.current)+1) % len(self.players)
            self.issue("select", self.players[index])

    def showEvent(self, event):
        if not self.unsubscribe:
            self.render_state({})
            self.unsubscribe = self.bus.subscribe("media.state", self.changed.emit)
            self.issue("open")

    def hideEvent(self, event):
        self.detach()

    def detach(self):
        self.confirm.stop()
        if self.unsubscribe:
            self.unsubscribe()
            self.unsubscribe = None
            self.issue("close")
            self.last_art = None
            self.cover.clear()

    def render_state(self, state):
        if self.isHidden():
            return
        self.players = state.get("sessions", [])
        if self.current != state.get("app_id", ""):
            self.confirm.stop()
        self.current = state.get("app_id", "")
        source = source_name(self.current)
        self.source.setText(self.source.fontMetrics().elidedText(source, Qt.ElideMiddle, 120))
        self.source.setToolTip("Switch player · "+source)
        self.source.setEnabled(len(self.players) > 1)
        waiting = not state.get("ready")
        title = "Loading media" if waiting else "No active player"
        if state.get("unavailable") or (not waiting and not state.get("manager_available", True)):
            title = "Media unavailable"
        elif self.players:
            title = state.get("title") or "Untitled track"
        artist = state.get("artist") or (source if self.players else "Start playback in a media app")
        for label, text in ((self.title, title), (self.artist, artist)):
            label.setText(label.fontMetrics().elidedText(text, Qt.ElideRight, 242))
        art = state.get("art") or ""
        if self.last_art != art:
            self.cover.setPixmap(cover_image(art))
            self.last_art = art
        playing = state.get("playing")
        play = self.buttons["play_pause"]
        play.setIcon(icon("pause" if playing else "play", "#071521"))
        play.setToolTip("Pause" if playing else "Play")
        play.setAccessibleName(play.toolTip())
        for action in ("play_pause", "previous_track", "next_track"):
            self.buttons[action].setEnabled(bool(self.current))
        self.wave.sync(state)
        self.total.setText(timestamp(state.get("duration") or 0))
        self.paint_loop(bool(state.get("loop_enabled")))
        muted = state.get("muted")
        self.mute.setIcon(icon("muted" if muted else "speaker"))
        self.mute.setToolTip("Unmute" if muted else "Mute")
        self.mute.setAccessibleName(self.mute.toolTip())
        self.mute.setEnabled(bool(state.get("volume_supported")))
        for key, slider in (("volume", self.volume), ("brightness", self.light)):
            supported = bool(state.get(key+"_supported"))
            slider.setEnabled(supported)
            if not slider.isSliderDown():
                slider.blockSignals(True)
                slider.setValue(state.get(key) or 0)
                slider.blockSignals(False)
                self.readouts[key].setText(f"{slider.value()}%" if supported else "Unavailable")
