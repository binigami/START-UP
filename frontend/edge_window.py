"""Top-center desktop pill with per-pixel transparency."""
from time import strftime

from PySide6.QtCore import Property, QEasingCurve, QPropertyAnimation, QRect, QRectF, Qt, QTimer, Signal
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


class EdgeWindow(Previews, Studio, MergePicker, DropTarget, QWidget):
    card_received = Signal(object)
    toggle_requested = Signal()
    drop_result = Signal(str, object)

    def __init__(self, bus, is_fullscreen, dispatch, offset, recent_shelf):
        QWidget.__init__(self, None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint |
                         Qt.Tool | Qt.WindowDoesNotAcceptFocus)
        self.setWindowTitle("First Startup Pill")
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setMouseTracking(True)
        self.setup_drops(dispatch)
        self.bus, self.is_fullscreen = bus, is_fullscreen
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
        QGuiApplication.instance().primaryScreenChanged.connect(self.screen_changed)
        self.screen_changed(QGuiApplication.primaryScreen())
        self.init_studio()
        self.init_merge()
        self.setFixedSize(*SIZES["rest"])
        self.reposition()
        self._hide_studio(None)
        self.machine.changed.connect(self.transition)
        self.card_received.connect(self.machine.offer, Qt.QueuedConnection)
        self.unsubscribe = bus.subscribe("shell.card", self.receive)
        self.toggle_requested.connect(self.toggle, Qt.QueuedConnection)
        self.capture_active = False
        self.drop_result.connect(self.show_result, Qt.QueuedConnection)
        self.poll = QTimer(self, interval=1500)
        self.poll.timeout.connect(self.check_visibility)
        self.poll.start()
        self.check_visibility()
        QTimer.singleShot(900, self.release_panel)

    def animation(self, prop):
        animation = QPropertyAnimation(self, prop, self)
        animation.setDuration(210)
        animation.setEasingCurve(QEasingCurve.OutCubic)
        return animation

    def tween(self, animation, start, end):
        animation.stop()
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

    def enterEvent(self, event):
        if self.machine.active[0] == "rest":
            self.breath.stop()
            self.breath.setStartValue(0.)
            self.breath.setEndValue(0.)
            self.breath.start()
            self.update()

    def set_progress(self, value):
        self._progress = value
        self.update()

    progress = Property(float, lambda self: self._progress, set_progress)

    def receive(self, payload):
        if isinstance(payload, SurfaceCard):
            self.card_received.emit(payload)

    def screen_changed(self, screen):
        if self.screen_ref:
            self.screen_ref.geometryChanged.disconnect(self.reposition)
        self.screen_ref = screen
        if screen:
            screen.geometryChanged.connect(self.reposition)
            self.reposition()

    def reposition(self, *_):
        self.motion.stop()
        self.setGeometry(self.target(self.machine.active[0]))

    def target(self, state):
        screen = self.screen_ref.geometry()
        width, height = SIZES[state]
        return QRect(screen.x() + (screen.width() - width) // 2, screen.y() + self.offset, width, height)

    def transition(self, state, card):
        if self.media_panel:
            self.media_panel.hide()
        if self.history_panel:
            self.history_panel.hide()
        self.merge_mode = False
        self.shelf_view = "shelf"
        self.breath.stop()
        self._pulse = 0.
        self.raise_()
        self.setFixedSize(*SIZES[state])
        if state in ("expanded", "drop_action"):
            if not card or card.status != "processing":
                self.load_studio(card)
            self._sync_mode(card)
        else:
            self._hide_studio(card)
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

    def resizeEvent(self, event):
        super().resizeEvent(event)
        radius = min(22, self.height() / 2)
        self.path = QPainterPath()
        self.path.addRoundedRect(QRectF(self.rect()).adjusted(.5, .5, -.5, -.5), radius, radius)

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setBrush(GLASS)
        p.setPen(QPen(BORDER, 1))
        p.drawPath(self.path)
        p.setClipPath(self.path)
        p.setOpacity(self._ink)
        if self.machine.active[0] in ("expanded", "drop_action"):
            state, card = self.machine.active
            if card and card.status in ("processing", "failed"):
                from frontend.progress_card import draw_job
                draw_job(p, self.rect(), card)
        else:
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
        self.highlight_at(event.position().toPoint())

    def leaveEvent(self, event):
        self.highlight = -1
        self.update()

    def mouseReleaseEvent(self, event):
        if event.button() != Qt.LeftButton or not self.path.contains(event.position()):
            return
        state, card = self.machine.active
        if state == "rest":
            for rect, mode in card_renderer.quick_actions():
                if rect.contains(event.position().toPoint()):
                    self.bus.publish("capture.select", mode)
                    return
            self.drawer()
        elif state in ("expanded", "drop_action"):
            if event.position().y() < 36 or (card and card.status == "failed") or (state == "drop_action" and not self.machine.dragging):
                self.drawer() if card and card.status == "failed" else self.rest()
        elif state == "peek" and card:
            index = self.index_at(event.position().toPoint())
            if index >= 0:
                action = card.actions[index]
                if action.topic == "ui.preview.call":
                    self.preview("call")
                else:
                    self.bus.publish(action.topic, action.payload or card)
        else:
            self.rest()

    def rest(self):
        self.machine.navigate("rest")

    def drawer(self):
        self.machine.navigate("expanded")

    def show_result(self, result, name):
        self.holding = ""
        if result == "held":
            self.drawer()
            self.load_studio(None)
            self.batch = name
            self.select(0)
        elif result == "preview":
            self.start_preview(name)
        else:
            self.machine.offer(SurfaceCard("Drop failed", name, priority=7, status="failed"))

    def toggle(self):
        self.hidden_by_user = not self.hidden_by_user
        self.check_visibility()

    def reveal(self):
        self.hidden_by_user = False
        self.check_visibility()

    def check_visibility(self):
        clock = strftime("%I:%M %p").lstrip("0")
        if clock != self.clock:
            self.clock = clock
            self.update()
        suppress = self.capture_active or self.hidden_by_user or self.is_fullscreen()
        if suppress == self.suppressed:
            return
        self.suppressed = suppress
        self.fade.stop()
        if not suppress and not self.isVisible():
            self.setWindowOpacity(0)
            self.show()
        self.tween(self.fade, self.windowOpacity(), 0.0 if suppress else 1.0)
        if suppress and self.fade.state() == self.fade.State.Stopped:
            self.hide()

    def finish_fade(self):
        if self.suppressed:
            self.hide()

    def show_history(self):
        from frontend.clipboard_view import ClipboardView
        self._hide_studio(None)
        if self.history_panel is None:
            self.history_panel = ClipboardView(self)
            self.root_layout.addWidget(self.history_panel)
        self.history_panel.refresh()
        self.history_panel.show()

    def close_history(self):
        self.history_panel.hide()
        self._sync_mode(None)
        self.hint_label.setVisible(not self.items)
