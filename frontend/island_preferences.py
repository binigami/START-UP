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
        if change and change["key"] == "tools.shelf_preset_kb":
            if self.shelf_view == "compress":
                self._set_preset(change["value"])
            return
        if change and not change["key"].startswith(("shell.", "general.", "island.", "a11y.", "appearance.")):
            return
        from backend.core.win_accessibility import preferences
        get = self.settings.get
        ambient = not self.orb_rest() and get("appearance.resting_content") == "Media & status"
        if ambient != getattr(self, "ambient", False):
            self.bus.publish("media.ambient", ambient)
        self.ambient = ambient
        self.notch = get("appearance.shape") == "Notch"
        self.draggable = not self.notch and get("island.position")=="Custom"
        self.offset = 0 if self.notch else get("appearance.distance_from_top")
        self.text_scale, self.high_contrast, self.reduced = preferences(self.settings)
        self.machine.notice_factor = 2 if get("a11y.keep_notices_longer") else 1
        duration = {"Relaxed":340, "Normal":220, "Quick":145}[get("island.animation_speed")]
        for anim in (self.motion, self.ink, self.fade):
            anim.setDuration(duration)
        if self.reduced:
            self.breath.stop()
            self.pulse = 0.
        self.frame_rate()
        self.set_delay()
        if change and change["key"] == "island.monitor":
            self.screens.refresh()
        self.update_strip()
        self.reposition()
        self.scale_controls()
        self.path = outline(self.rect(), self.notch)
        self.update()

    def set_delay(self):
        from backend.core.window_context import foreground_window, maximized
        name = foreground_window()[1].lower() if maximized() else ""
        grace = 120 if any(k in name for k in ("edge", "chrome", "firefox", "brave")) else 0
        self.hover_timer.setInterval(self.settings.get("island.open_delay_ms") + grace)

    def scale_controls(self):
        from frontend.accessibility import typography
        typography(self, self.text_scale, self.high_contrast, self.zoom("expanded"))

    def zoom(self, state):
        if not self.settings:
            return 1.
        size = self.settings.get("appearance.size_percent") / 100
        return size if state == "rest" else size * self.settings.get("appearance.open_size_percent") / 100

    def update_strip(self):
        from backend.core.window_context import maximized
        resting = self.machine.active[0] == "rest" and not self.hovering
        hidden = resting and self.settings.get("island.hidden_until_hover") and not self.tools.countdown
        slim = resting and self.settings.get("general.slim_under_maximized") and maximized()
        if (slim, hidden) != (self.slim, self.sensor):
            self.slim, self.sensor = slim, hidden
            self.reposition()

    def reposition(self, *_):
        self.motion.stop()
        rect = self.target(self.machine.active[0])
        self.setFixedSize(rect.size())
        self.setGeometry(rect)

    def target(self, state, display=None):
        try:
            screen = (display or self.screen_ref).geometry()
        except RuntimeError:
            from PySide6.QtGui import QGuiApplication
            self.screen_ref = QGuiApplication.primaryScreen()
            self.screen_ref.geometryChanged.connect(self.reposition)
            screen = self.screen_ref.geometry()
        width, height = [round(v*self.zoom(state)) for v in SIZES[state]]
        if state == "rest":
            height = 2 if self.sensor else 26 if self.slim else height
        side = self.settings.get("island.position")
        if state == "peek" and self.machine.active[1].status == "focus":
            side = "Center"
        margin = self.settings.get("island.edge_margin")
        if side=="Custom":
            if not self.notch:
                from frontend.dock_orb import bounded
                from PySide6.QtCore import QPoint, QSize
                from PySide6.QtGui import QGuiApplication
                point = QPoint(self.settings.get("island.custom_x"),self.settings.get("island.custom_y"))
                dest = display or QGuiApplication.screenAt(point) or self.screen_ref
                size = QSize(width,height)
                return QRect(bounded(point,size,dest.availableGeometry()),size)
            side = "Center"
        x = {"Left":margin, "Center":(screen.width()-width)//2, "Right":screen.width()-width-margin}[side]
        # Keep the revealed sensor under the pointer until the hover timer fires.
        edge = self.settings.get("island.hidden_until_hover") and not self.tools.countdown
        y = 0 if edge and state == "rest" else self.offset
        return QRect(screen.x()+x, screen.y()+y, width, height)

    def resizeEvent(self, event):
        super().resizeEvent(event)
        self.path = outline(self.rect(), self.notch)

    def open_default(self):
        view = self.settings.get("general.default_open_tab") if self.settings else "Shelf"
        if view == "Last tab":
            view = self.last_tab
        self.switch_tab(view)

    def switch_tab(self, view):
        if self.machine.active[0] == "expanded":
            self.tools.back()
            for panel in (self.history_panel, self.media_panel):
                if panel:
                    panel.hide()
        if view == "Media":
            self.toggle_media()
        elif view in ("Focus", "Notes"):
            self.tools.open(view.lower())
        else:
            self.drawer()
            if view == "Clipboard":
                self.show_history()

    def orb_rest(self):
        return self.settings.get("shell.mode")=="dock"

    def check_visibility(self):
        self.update_strip()
        clock = strftime("%I:%M %p").lstrip("0")
        if clock != self.clock:
            self.clock = clock
            self.update()
        suppress = self.capture_active or self.hidden_by_user or self.is_fullscreen()
        if self.orb_rest():
            self.hide()
            if hasattr(self, "orb"):
                self.orb.setVisible(not suppress)
                if suppress:
                    self.orb.wheel.hide()
            self.fade.stop()
            self.suppressed = True
            return
        if hasattr(self,"orb") and self.orb.isVisible():
            self.orb.hide()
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

    def shell_menu(self):
        from PySide6.QtWidgets import QMenu
        from frontend.dock_orb import MENU
        if not hasattr(self,"_shell_menu"):
            self._shell_menu = QMenu(self)
            self._shell_menu.setStyleSheet(MENU)
            self._shell_menu.addAction("Switch to Dock",lambda:self.settings.set("shell.mode","dock"))
        return self._shell_menu

    def persist_position(self,pos):
        self.settings.set("island.custom_x",pos.x())
        self.settings.set("island.custom_y",pos.y())

    def mousePressEvent(self,event):
        from PySide6.QtCore import Qt
        self.drag_origin = None
        self.drag_moved = False
        if event.button()==Qt.RightButton:
            self.hover_timer.stop()
            self.shell_menu().popup(event.globalPosition().toPoint())
        elif event.button()==Qt.LeftButton and self.draggable:
            self.hover_timer.stop()
            self.motion.stop()
            self.drag_origin = event.globalPosition().toPoint()
            self.drag_start = self.pos()

    def move_island(self,event):
        if not self.draggable or getattr(self,"drag_origin",None) is None:
            return False
        from PySide6.QtGui import QGuiApplication
        from frontend.dock_orb import bounded
        pos = event.globalPosition().toPoint()
        delta = pos-self.drag_origin
        if delta.manhattanLength()>=5 or self.drag_moved:
            self.drag_moved = True
            screen = QGuiApplication.screenAt(pos) or self.screen_ref
            self.move(bounded(self.drag_start+delta,self.rect().size(),screen.availableGeometry()))
        return self.drag_moved

    def end_drag(self):
        self.drag_origin = None
        if getattr(self,"drag_moved",False):
            self.drag_moved = False
            self.persist_position(self.pos())
            return True
        return False
