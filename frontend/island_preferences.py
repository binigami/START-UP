"""Geometry and page routing for the desktop island."""
from time import strftime
from PySide6.QtCore import QRect, QRectF, QPointF
from PySide6.QtGui import QPainterPath
from frontend.state_machine import SIZES


def outline(bounds, notch):
    path = QPainterPath()
    rect = QRectF(bounds).adjusted(.5, .5, -.5, -.5)
    radius = min(22, rect.height()/2)
    if notch:
        path.moveTo(rect.topLeft())
        path.lineTo(rect.topRight())
        path.lineTo(rect.right(), rect.bottom()-radius)
        path.quadTo(rect.bottomRight(), rect.bottomRight() - QPointF(radius, 0))
        path.lineTo(rect.left()+radius, rect.bottom())
        path.quadTo(rect.bottomLeft(), rect.topLeft() + QPointF(0, rect.height()-radius))
        path.closeSubpath()
    else:
        path.addRoundedRect(rect, radius, radius)
    return path


class IslandPreferences:
    def apply_preferences(self, change=None):
        if change and change["key"] == "shelf.target":
            if self.shelf_view == "compress":
                self._set_preset(change["value"])
            return
        if change and not change["key"].startswith(("general.", "island.")):
            return
        self.offset = self.settings.get("island.offset")
        self.notch = self.settings.get("island.shape") == "Notch"
        self.reduced = self.settings.get("island.motion") == "Reduced"
        if self.reduced:
            self.breath.stop()
            self.pulse = 0.
        self.update_strip()
        self.reposition()
        self.path = outline(self.rect(), self.notch)
        self.update()

    def update_strip(self):
        slim = False
        if self.settings and self.settings.get("general.slim") and self.machine.active[0] == "rest":
            from backend.core.window_context import maximized
            slim = maximized() and not self.underMouse()
        if slim != self.slim:
            self.slim = slim
            self.reposition()

    def reposition(self, *_):
        self.motion.stop()
        rect = self.target(self.machine.active[0])
        self.setFixedSize(rect.size())
        self.setGeometry(rect)

    def target(self, state):
        screen = self.screen_ref.geometry()
        width, height = SIZES[state]
        if state == "rest" and self.slim:
            height = 8
        side = self.settings.get("island.position") if self.settings else "Center"
        if state == "peek" and self.machine.active[1].status == "focus":
            side = "Center"
        x = {"Left": 12, "Center": (screen.width()-width)//2, "Right": screen.width()-width-12}[side]
        return QRect(screen.x()+x, screen.y()+self.offset, width, height)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self.path = outline(self.rect(), self.notch)

    def open_default(self):
        view = self.settings.get("general.open") if self.settings else "Shelf"
        if view == "Last tab":
            view = self.last_tab
        if view == "Media":
            self.toggle_media()
        elif view in ("Focus", "Notes"):
            self.tools.open(view.lower())
        else:
            self.drawer()
            if view == "Clipboard":
                self.show_history()

    def check_visibility(self):
        self.update_strip()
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
