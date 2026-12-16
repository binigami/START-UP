"""Top-center desktop pill with per-pixel transparency."""
from time import strftime

from PySide6.QtCore import Property, QEasingCurve, QPropertyAnimation, Qt, QTimer, Signal
from PySide6.QtGui import QGuiApplication, QPainter, QPainterPath, QPen
from PySide6.QtWidgets import QWidget

from backend.core.models import SurfaceCard
from frontend.previews import Previews
from frontend import card_renderer
from frontend.shelf_tile import Studio
from frontend.merge_picker import MergePicker
from frontend.drop_target import DropTarget
from frontend.state_machine import SIZES, StateMachine
from frontend.themes import BORDER, GLASS
from frontend.island_preferences import IslandPreferences


from frontend.island_runtime import IslandInput, IslandRuntime
from frontend.island_screens import Screens


class EdgeWindow(IslandInput, IslandPreferences, Previews, Studio, MergePicker, DropTarget, QWidget):
    preferences = Signal(object)
    card_received = Signal(object)
    toggle_requested = Signal()
    drop_result = Signal(str, object)

    def __init__(self, bus, is_fullscreen, dispatch, offset, recent_shelf, settings=None):
        QWidget.__init__(self, None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint |
                         Qt.Tool | Qt.WindowDoesNotAcceptFocus)
        self.setWindowTitle("First Startup Pill")
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setMouseTracking(True)
        self.setup_drops(dispatch)
        self.bus, self.is_fullscreen = bus, is_fullscreen
        self.settings = settings
        self.notch = self.reduced = self.slim = False
        self.sensor = self.hovering = self.high_contrast = False
        self.text_scale = 1.
        self.on_ac = None
        self.media_snapshot = {}
        self.hover_timer = QTimer(self, singleShot=True)
        self.hover_timer.timeout.connect(self.hover_open)
        self.auto_close_timer = QTimer(self, singleShot=True)
        self.auto_close_timer.timeout.connect(self.check_auto_close)
        self.last_tab = "Shelf"
        self.offset = offset if offset in (0, 2, 4) else 2
        self.machine = StateMachine(self)
        self.recent_shelf = recent_shelf
        self.highlight = -1
        self.clock = strftime("%I:%M %p").lstrip("0")
        self._ink = 1.0
        self._progress = 0.0
        self.demo = None
        self.path = QPainterPath()
        self.hidden_by_user = False
        self.suppressed = None
        self.motion = self.animation(b"geometry")
        self.motion.finished.connect(self.release_panel)
        self.motion.finished.connect(self.raise_)
        self.ink = self.animation(b"contentOpacity")
        self.fill = self.animation(b"progress")
        self._pulse = 0.
        self.breath = self.animation(b"pulse")
        self.breath.setDuration(950)
        self.breath.setKeyValueAt(.5, 1.0)
        self.fade = self.animation(b"windowOpacity")
        self.animations = (self.motion, self.ink, self.fill, self.fade)
        self.fill.finished.connect(self.finish_preview)
        self.fade.finished.connect(self.finish_fade)
        self.screen_ref = None
        self.screen_changed(QGuiApplication.primaryScreen())
        self.init_studio()
        self.init_merge()
        from frontend.file_job_ui import FileJobUI
        self.file_ui = FileJobUI(self)
        self.setFixedSize(*SIZES["rest"])
        self.reposition()
        self._hide_studio(None)
        self.machine.changed.connect(self.transition)
        self.card_received.connect(self.tools.offer, Qt.QueuedConnection)
        self.unsubscribe = bus.subscribe("shell.card", self.receive)
        self.toggle_requested.connect(self.toggle, Qt.QueuedConnection)
        self.capture_active = False
        self.drop_result.connect(self.show_result, Qt.QueuedConnection)
        if settings:
            self.screens = Screens(self)
            self.runtime = IslandRuntime(self)
            self.preferences.connect(self.apply_preferences)
            self.tools.stops.append(bus.subscribe("settings.changed", self.preferences.emit))
            self.apply_preferences()
        from frontend.desktop_events import DesktopEvents
        self.poll = DesktopEvents(self)
        QTimer.singleShot(900, self.release_panel)

    def animation(self, prop):
        animation = QPropertyAnimation(self, prop, self)
        animation.setDuration(210)
        animation.setEasingCurve(QEasingCurve.OutCubic)
        return animation

    def tween(self, animation, start, end):
        animation.stop()
        if self.reduced and animation is not self.fill:
            self.setProperty(bytes(animation.propertyName()).decode(), end)
            if animation is self.motion:
                self.release_panel()
            return
        if start != end:
            animation.setStartValue(start)
            animation.setEndValue(end)
            animation.start()

    def set_ink(self, value):
        self._ink = value
        self.update()

    contentOpacity = Property(float, lambda self: self._ink, set_ink)

    def set_pulse(self, value):
        self._pulse = value
        self.update()

    pulse = Property(float, lambda self: self._pulse, set_pulse)

    def set_progress(self, value):
        self._progress = value
        self.update()

    progress = Property(float, lambda self: self._progress, set_progress)

    def receive(self, payload):
        if isinstance(payload, SurfaceCard):
            self.card_received.emit(payload)

    def screen_changed(self, screen):
        if self.screen_ref:
            try:
                self.screen_ref.geometryChanged.disconnect(self.reposition)
            except RuntimeError:
                pass  # Removed monitor already released by Qt.
        self.screen_ref = screen
        if screen:
            screen.geometryChanged.connect(self.reposition)
            self.reposition()

    def transition(self, state, card):
        if card and card.status=="processing" and self.file_ui.cancel.isVisible():
            self.set_progress(float(card.progress or 0))
            return
        self.hover_timer.stop()
        self.auto_close_timer.stop()
        self.tools.hide()
        if self.media_panel:
            self.media_panel.hide()
        if self.history_panel:
            self.history_panel.hide()
        self.merge_mode = False
        self.shelf_view = "shelf"
        self.breath.stop()
        self._pulse = 0.
        self.raise_()
        self.update_strip()
        self.setFixedSize(self.target(state).size())
        if state in ("expanded", "drop_action"):
            if not card or card.status not in ("processing","failed"):
                self.load_studio(card)
            self._sync_mode(card)
        else:
            if self._overflow_open:
                self.toggle_overflow()
            self._hide_studio(card)
        self.file_ui.sync(card)
        self.runtime.sync_slider(card)
        self.highlight = -1
        self.demo = None
        self.fill.stop()
        self.fill.setLoopCount(1)
        self.fill.setDuration(210)
        self.tween(self.motion, self.geometry(), self.target(state))
        if card and card.status == "processing":
            self.ink.stop()
            self.contentOpacity = 1.0
        else:
            self.tween(self.ink, 0.0, 1.0)
        previous = self.progress
        self.progress = previous if card and card.progress is not None else 0.0
        if card and card.status == "processing":
            self.fill.setLoopCount(1)
            self.fill.setDuration(210)
            self.progress = float(max(0, min(100, card.progress or 0)))
        elif card and card.progress is not None:
            self.tween(self.fill, self.progress, float(max(0, min(100, card.progress))))
        self.update()

    def _sync_mode(self, card):
        expanded = self.machine.active[0] in ("expanded", "drop_action")
        processing = bool(card and card.status in ("processing", "failed"))
        for wd in (self.header, self.ready_label,
                   self.strip_scroll, self.status_label):
            wd.setVisible(expanded and not processing)
        self.ready_label.hide()
        if not expanded or processing:
            self.action_bar.setVisible(False)
            self.compress_panel.setVisible(False)
            self.convert_panel.setVisible(False)
            mp = getattr(self, "merge_panel", None)
            if mp is not None:
                mp.setVisible(False)
            self.hint_label.setVisible(expanded and not processing and not self.items)
            return
        self._apply_view()

    def _hide_studio(self, card):
        for wd in (self.header, self.ready_label,
                   self.strip_scroll, self.status_label, self.action_bar,
                   self.compress_panel, self.convert_panel, self.hint_label):
            wd.setVisible(False)
        mp = getattr(self, "merge_panel", None)
        if mp is not None:
            mp.setVisible(False)

    def release_panel(self):
        if self.machine.active[0] != "rest":
            return
        self.items = []
        self.thumbnails = {}
        self._rebuild_strip()
        self.merge_images = []
        self._rebuild_merge_grid()
        from PySide6.QtGui import QPixmapCache
        QPixmapCache.clear()
        import ctypes
        flags = (ctypes.c_ulong * 2)(1, 0)
        ctypes.windll.kernel32.HeapSetInformation(None, 3, ctypes.byref(flags), ctypes.sizeof(flags))
        # Give Windows the option to reclaim cold Qt and codec pages once on collapse.
        ctypes.windll.psapi.EmptyWorkingSet(ctypes.c_void_p(-1))

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setBrush(GLASS)
        p.setPen(QPen(Qt.white if self.high_contrast else BORDER, 1))
        p.drawPath(self.path)
        p.setClipPath(self.path)
        p.setOpacity(self._ink)
        if self.sensor:
            from PySide6.QtGui import QColor
            p.fillRect(self.rect(), QColor("#38bdf8"))
            p.end()
            return
        if self.machine.active[0] in ("expanded", "drop_action"):
            state, card = self.machine.active
            if card and card.status in ("processing", "failed"):
                from frontend.progress_card import draw_job
                draw_job(p, self.rect(), card)
        else:
            if self.machine.active[0] == "rest":
                p.scale(self.width()/196, self.height()/30)
            card_renderer.draw(p, self)
        p.end()

    def controls(self):
        if self.machine.active[0] == "peek":
            return card_renderer.controls(self)
        return []

    def index_at(self, pos):
        return next((i for i, (box, _) in enumerate(self.controls()) if box.contains(pos)), -1)

    def highlight_at(self, pos):
        index = self.index_at(pos)
        if index != self.highlight:
            self.highlight = index
            self.update()

    def mouseMoveEvent(self, event):
        if self.move_island(event):
            return
        self.highlight_at(event.position().toPoint())

    def enterEvent(self, event):
        self.hovering = True
        self.auto_close_timer.stop()
        if self.machine.active[0] == "rest":
            self.set_delay()
            self.hover_timer.start()
        self.update_strip()
        if self.machine.active[0] == "rest" and not self.reduced:
            self.breath.stop()
            self.breath.setStartValue(0.)
            self.breath.setEndValue(0.)
            self.breath.start()
            self.update()
        super().enterEvent(event)

    def leaveEvent(self, event):
        self.hover_timer.stop()
        self.hovering = False
        self.update_strip()
        self.highlight = -1
        self.update()
        self.schedule_collapse()
        super().leaveEvent(event)

    def schedule_collapse(self):
        if self.machine.job and self.machine.job.status in ("processing","failed"):
            return
        if self.machine.active[0]=="expanded" and self.settings.get("island.auto_close_enabled"):
            self.auto_close_timer.start(round(self.settings.get("island.auto_close_sec")*1000))

    def check_auto_close(self):
        from PySide6.QtWidgets import QLineEdit, QTextEdit, QPlainTextEdit
        if self.machine.dragging or isinstance(self.focusWidget(), (QLineEdit, QTextEdit, QPlainTextEdit)) and self.isActiveWindow():
            return
        if self.machine.active[0] in ("expanded", "drop_action"):
            self.rest()

    def mouseReleaseEvent(self, event):
        if self.end_drag():
            return
        if event.button() != Qt.LeftButton or not self.path.contains(event.position()):
            return
        state, card = self.machine.active
        if state == "rest":
            for rect, mode in card_renderer.quick_actions():
                if rect.contains(round(event.position().x()*196/self.width()), round(event.position().y()*30/self.height())):
                    self.bus.publish("capture.select", mode)
                    return
            self.open_default()
        elif state in ("expanded", "drop_action"):
            if event.position().y() < 36 or (card and card.status == "failed") or (state == "drop_action" and not self.machine.dragging):
                self.drawer() if card and card.status == "failed" else self.rest()
        elif state == "peek" and card:
            index = self.index_at(event.position().toPoint())
            if index >= 0:
                action = card.actions[index]
                if action.topic in ("focus.dismiss", "focus.next"):
                    self.machine.dismiss_focus()
                    if action.topic == "focus.next":
                        self.bus.publish("focus.command", ("start",))
                elif action.topic == "ui.preview.call":
                    self.preview("call")
                else:
                    self.bus.publish(action.topic, action.payload or card)
        else:
            self.rest()
