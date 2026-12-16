"""Lazy desk pages, keyboard focus and shared countdown indicators."""
from PySide6.QtCore import QObject, Qt, Signal
from frontend.shelf_widgets import _btn, _lab
from frontend.themes import CYAN


def stamp(seconds):
    return "%02d:%02d" % divmod(seconds, 60)


class ToolPages(QObject):
    toggle = Signal(str)
    changed = Signal(object)

    def __init__(self, window):
        super().__init__(window)
        self.host = window
        self.pages = {}
        self.badges = []
        self.countdown = ""
        self.toggle.connect(self.open)
        self.changed.connect(self.render)
        bus = window.bus
        self.stops = [
            bus.subscribe("focus.toggle", lambda _: self.toggle.emit("focus")),
            bus.subscribe("scratchpad.toggle", lambda _: self.toggle.emit("notes")),
            bus.subscribe("focus.state", self.changed.emit),
        ]

    def badge(self, layout):
        badge = _lab(self.countdown, 12, True, CYAN)
        badge.setVisible(bool(self.countdown))
        self.badges.append(badge)
        layout.addWidget(badge)

    def buttons(self, layout):
        self._pinned_buttons = {}
        pinned = tuple(self.host.settings.get("island.pinned_tools")) if self.host.settings else ("Focus", "Notes")
        for name, symbol in (("Focus", "timer"), ("Notes", "note")):
            button = _btn(name, symbol=symbol, compact=True)
            button.clicked.connect(lambda _, key=name.lower(): self.open(key))
            self._pinned_buttons[name] = button
            if name in pinned:
                layout.addWidget(button)

    def offer(self, card):
        if self.host.file_ui.receive(card):
            return
        if self.host.orb_rest():
            from PySide6.QtWidgets import QToolTip
            orb = self.host.orb
            QToolTip.showText(orb.mapToGlobal(orb.rect().bottomLeft()),card.title+" "+card.subtitle,orb)
            return
        self.host.machine.offer(card)

    def render(self, state):
        if state is not self.host.bus.get_latest("focus.state"):
            return
        self.countdown = stamp(state["remaining"]) if state["status"] == "running" else ""
        for badge in self.badges:
            badge.setText(self.countdown)
            badge.setVisible(bool(self.countdown))
        if "focus" in self.pages:
            self.pages["focus"].render(state)
        self.host.update_strip()
        self.host.update()

    def hide(self):
        for page in self.pages.values():
            page.hide()
        self.keyboard(False)

    def keyboard(self, enabled):
        w = self.host
        if bool(w.windowFlags() & Qt.WindowDoesNotAcceptFocus) == enabled:
            visible = w.isVisible()
            w.setWindowFlag(Qt.WindowDoesNotAcceptFocus, not enabled)
            if visible:
                w.show()
        if enabled:
            w.activateWindow()

    def back(self):
        self.host.last_tab = "Shelf"
        self.hide()
        self.host._sync_mode(None)
        self.host.hint_label.setVisible(not self.host.items)

    def open(self, name):
        if self.host.orb_rest():
            self.host.orb.wheel.open_view(name.title())
            return
        w = self.host
        if w.capture_active or (w.machine.job and w.machine.job.status == "processing"):
            return
        w.reveal()
        if name in self.pages and not self.pages[name].isHidden():
            w.rest()
            return
        w.drawer()
        w.last_tab = name.title()
        for panel in (w.media_panel, w.history_panel):
            if panel is not None:
                panel.hide()
        w.merge_mode = False
        w.shelf_view = "shelf"
        w._hide_studio(None)
        if name not in self.pages:
            if name == "focus":
                from frontend.focus_view import FocusView as Page
            else:
                from frontend.scratchpad_view import ScratchpadView as Page
            self.pages[name] = Page(w)
            w.root_layout.addWidget(self.pages[name])
        for page in self.pages.values():
            page.hide()
        self.keyboard(True)
        self.pages[name].show()
        w.scale_controls()

    def close(self):
        for stop in self.stops:
            stop()
        for page in self.pages.values():
            page.detach()
