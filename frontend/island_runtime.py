"""Transient device cards, keyboard-free navigation and native power signals."""
import ctypes as c
from ctypes import wintypes
from PySide6.QtCore import QObject, QEvent, Qt, QTimer, Signal
from PySide6.QtGui import QWheelEvent
from PySide6.QtWidgets import QApplication, QWidget, QSlider
from backend.core.models import SurfaceCard
from backend.core.system_hud_monitor import SystemHudMonitor
from frontend.theme_tokens import ThemeTokens as T


class IslandRuntime(QObject):
    reading = Signal(str, object)
    power = Signal(object)
    media = Signal(object)

    def __init__(self, window):
        super().__init__(window)
        self.w = window
        self.reversing = False
        self.monitor = SystemHudMonitor(window.bus, window.settings)
        self.slider = QSlider(Qt.Horizontal, window)
        self.slider.setStyleSheet(f"""
QSlider::groove:horizontal {{height:6px;border-radius:3px;background:{T.SURFACE_BASE.name()}}}
QSlider::sub-page:horizontal {{background:{T.ACCENT_CYAN.name()};border-radius:3px}}
QSlider::handle:horizontal {{background:{T.TEXT_PRIMARY.name()};border:2px solid {T.ACCENT_CYAN.name()};
width:12px;margin:-5px 0;border-radius:8px}}
QSlider::handle:horizontal:hover {{background:{T.ACCENT_CYAN.name()}}}
""")
        self.slider.setRange(0, 100)
        self.slider.setAccessibleName("Device level")
        self.slider.hide()
        self.slider.setTracking(False)
        self.slider.valueChanged.connect(self.adjust)
        self.reading.connect(self.show_reading)
        self.power.connect(window.power_changed)
        self.media.connect(self.media_changed)
        self.stops = [window.bus.subscribe("hud."+k, lambda data, key=k: self.reading.emit(key, data))
                      for k in ("volume", "brightness", "battery")]
        self.stops += [window.bus.subscribe("power.source", self.power.emit),
                       window.bus.subscribe("media.state", self.media.emit)]
        self.monitor.attach(int(window.winId()))
        QApplication.instance().installEventFilter(self)

    def close(self):
        QApplication.instance().removeEventFilter(self)
        for stop in self.stops:
            stop()
        if self.w.ambient:
            self.w.bus.publish("media.ambient", False)
        self.monitor.close()

    def media_changed(self, state):
        self.w.media_snapshot = state
        self.w.update_strip()
        self.w.update()

    def adjust(self, value):
        card = self.w.machine.active[1]
        if card and card.status in ("volume", "brightness"):
            self.monitor.adjust(card.status, value)

    def show_reading(self, kind, data):
        w = self.w
        if not w.settings.get("island.hud_"+kind):
            return
        level = data["value"]
        title = kind.title()
        if kind == "volume" and data.get("muted"):
            title = "Muted"
        if kind == "battery":
            title = "Charging" if data.get("ac") else "Low battery" if level <= 20 else "Unplugged"
        if w.orb_rest():
            from PySide6.QtWidgets import QToolTip
            QToolTip.showText(w.orb.mapToGlobal(w.orb.rect().bottomLeft()),f"{title}  {level}%",w.orb)
            return
        if w.machine.active[0] == "expanded":
            # Do not close an editor or media worker while its slider is in use.
            if w.media_panel and w.media_panel.isVisible():
                if kind in ("volume", "brightness"):
                    w.media_panel.issue("refresh")
                    return
            from PySide6.QtWidgets import QToolTip
            QToolTip.showText(w.mapToGlobal(w.rect().bottomLeft()), f"{title}  {level}%",
                              w, w.rect(), 1800*w.machine.notice_factor)
            return
        w.machine.offer(SurfaceCard(f"{title}   {level}%", progress=level,
                                    ttl_ms=2000, priority=10, status=kind))

    def sync_slider(self, card):
        visible = bool(card and card.status in ("volume", "brightness"))
        self.slider.setVisible(visible)
        if visible:
            self.slider.setGeometry(14, round(self.w.height()*.6), self.w.width()-28, round(self.w.height()*.30))
            self.slider.blockSignals(True)
            self.slider.setValue(card.progress)
            self.slider.blockSignals(False)
            self.slider.raise_()

    def eventFilter(self, obj, event):
        if obj is self.w and event.type() == QEvent.WinIdChange and self.w.effectiveWinId():
            self.monitor.attach(int(self.w.effectiveWinId()))
        if event.type() != QEvent.Wheel or not isinstance(obj, QWidget) or QWidget.window(obj) != self.w:
            return False
        if self.reversing or obj is self.w or not self.w.settings.get("island.reverse_scroll"):
            return False
        self.reversing = True
        try:
            reverse = QWheelEvent(event.position(), event.globalPosition(), -event.pixelDelta(),
                                  -event.angleDelta(), event.buttons(), event.modifiers(),
                                  event.phase(), event.inverted())
            QApplication.sendEvent(obj, reverse)
            return True
        finally:
            self.reversing = False


class IslandInput:
    def nativeEvent(self, kind, message):
        if hasattr(self, "runtime"):
            msg = wintypes.MSG.from_address(int(message))
            if msg.message == 0x218:
                self.runtime.monitor.power_event(msg.wParam, msg.lParam)
            elif msg.message == 0x219:
                self.runtime.monitor.commands.put(("refresh", None))
            elif msg.message == 0x1A:
                QTimer.singleShot(0, self.apply_preferences)
        return super().nativeEvent(kind, message)

    def scroll_delta(self, delta):
        return -delta if self.settings.get("island.reverse_scroll") else delta

    def wheelEvent(self, event):
        delta = event.angleDelta().y() or event.pixelDelta().y()
        if not delta:
            return
        if not self.runtime.reversing:
            delta = self.scroll_delta(delta)
        if self.machine.active[0] == "expanded":
            tabs = ["Shelf", "Media", "Focus", "Notes", "Clipboard"]
            self.switch_tab(tabs[(tabs.index(self.last_tab) + (1 if delta < 0 else -1)) % len(tabs)])
        else:
            self.runtime.monitor.commands.put(("delta", 2 if delta > 0 else -2))
        event.accept()

    def power_changed(self, ac):
        self.on_ac = ac
        self.frame_rate()

    def frame_rate(self):
        mode = self.settings.get("appearance.motion_mode")
        self.frame_ms = 33 if mode == "Battery saver" or (mode == "Balanced" and self.on_ac is False) else 16
        if self.media_panel:
            self.media_panel.wave.timer.setInterval(1000 if self.reduced else self.frame_ms)
            self.media_panel.wave.reduced = self.reduced

    def hover_open(self):
        if self.hovering and self.machine.active[0] == "rest" and not self.suppressed:
            self.auto_close_timer.stop()
            self.open_default()
