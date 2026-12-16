"""Attach the Windows pill and tray to a running backend."""
import sys

from PySide6.QtCore import QObject, QTimer, Signal
from PySide6.QtWidgets import QApplication

from frontend.edge_window import EdgeWindow
from frontend.tray_icon import TrayIcon


class FrontendApp(QObject):
    quit_requested = Signal()
    capture = Signal(str)
    media = Signal()
    preferences = Signal()

    def __init__(self, service):
        self.app = QApplication.instance() or QApplication(sys.argv)
        super().__init__()
        self.app.setQuitOnLastWindowClosed(False)
        self.app.setApplicationName("First Startup")
        self.restart = False
        self.service = service
        self.window = EdgeWindow(service.bus, service.window_context.is_fullscreen,
                                 service.registry.dispatch_drop, service.config.get("pill_top_offset"),
                                 service.db.recent_shelf, service.settings)
        self.window.service = service
        self.window.compress_popup = None
        from frontend.dock_orb import DockOrb
        self.orb = DockOrb(self.window)
        from frontend.pinboard_shelf import Pinboard
        self.board = Pinboard(service.bus, service.db, service.db.path.parent / "pinboard", ui=self)
        from frontend.screen_tools_host import ScreenTools
        self.screen_tools = ScreenTools(self)
        self.settings_window = None
        self.preferences.connect(self.open_settings)
        self.stop_settings = service.bus.subscribe("settings.open", lambda _: self.preferences.emit())
        self.selector = None
        self.pins = []
        self.window.history_items = service.db.clipboard_items
        self.window.clear_history = service.db.clear_clipboard_history
        self.media.connect(self.window.toggle_media)
        self.stop_media = service.bus.subscribe("media.toggle", lambda _: self.media.emit())
        self.capture.connect(self.start_capture)
        self.window.setAccessibleName("First Startup")
        self.stop_capture = service.bus.subscribe("capture.select", self.capture.emit)
        self.unsubscribe = service.bus.subscribe("shell.toggle", self._toggle)
        self.tray = TrayIcon(self.window, self.app, self.request_restart)
        self.quit_requested.connect(self.app.quit)
        service.hotkeys.start()

    def open_settings(self):
        if self.settings_window is None:
            from frontend.settings_window import SettingsWindow
            panel = SettingsWindow(self.service.settings, self.service.hotkeys.status)
            panel.destroyed.connect(self.settings_closed)
            self.settings_window = panel
        self.settings_window.show()
        self.settings_window.raise_()
        self.settings_window.activateWindow()

    def settings_closed(self):
        self.settings_window = None

    def start_capture(self, mode):
        if self.selector is not None:
            return
        if self.window.machine.job and self.window.machine.job.status == "processing":
            return
        self.selector = True
        self.window.rest()
        self.window.capture_active = True
        self.orb.hide()
        self.window.hide()
        QTimer.singleShot(140, lambda: self.select_region(mode))

    def select_region(self, mode):
        from frontend.screen_tools_host import OVERLAY_MODES
        if mode in OVERLAY_MODES:
            # Eyedropper and ruler share one frozen overlay instead of a rectangle selector.
            try:
                self.selector = self.screen_tools.overlay(mode)
            except RuntimeError:
                self.restore()
            return
        from frontend.region_selector import RegionSelector
        try:
            self.selector = RegionSelector()
        except RuntimeError:
            self.restore()
            return
        self.selector.selected.connect(lambda image: self.accept_crop(mode, image))
        self.selector.destroyed.connect(self.restore)
        self.selector.show()
        self.selector.raise_()
        self.selector.activateWindow()

    def restore(self):
        self.selector = None
        self.window.capture_active = False
        self.window.suppressed = None
        self.window.check_visibility()

    def pin_image(self, image):
        # Annotated snips arrive as QImage; the pin card wants a QPixmap.
        from PySide6.QtGui import QPixmap
        if not isinstance(image, QPixmap):
            image = QPixmap.fromImage(image)
        from frontend.pinned_card import PinnedCard
        self.board.capture(image)
        pin = PinnedCard(image, self.accept_crop)
        pin.setWindowOpacity(max(90/255, self.service.settings.get("tools.pin_default_opacity") / 100))
        self.pins.append(pin)
        pin.destroyed.connect(lambda: self.pins.remove(pin))
        pin.show()

    def accept_crop(self, mode, image):
        if mode == "pin":
            self.pin_image(image)
            return
        if mode == "snip":
            self.screen_tools.markup(image)
            return
        from backend.core.paths import TEMP_DIR, ensure_safe_write_path
        from backend.core.models import SurfaceCard
        path = ensure_safe_write_path(TEMP_DIR / "ocr_crop.png")
        try:
            with path.open("xb"):
                pass
            if not image.save(str(path)):
                path.unlink(missing_ok=True)
                raise OSError("Could not save selection")
            self.service.bus.publish("capture.ocr", str(path))
        except OSError as exc:
            self.window.receive(SurfaceCard("Grab Text", str(exc)))

    def _toggle(self, payload):
        self.window.toggle_requested.emit()

    def request_restart(self):
        self.restart = True
        self.app.quit()

    def run(self, smoke_test=False):
        if smoke_test:
            from threading import Thread

            def ready():
                if self.orb.isVisible() or (self.window.isVisible() and self.window.windowOpacity() > 0.99
                        and not self.window.path.isEmpty()):
                    print("PILL_VISIBLE", flush=True)

            def read_command():
                if sys.stdin and sys.stdin.readline().strip() == "quit":
                    self.quit_requested.emit()

            QTimer.singleShot(1500, ready)
            QTimer.singleShot(30000, self.app.quit)
            Thread(target=read_command, daemon=True).start()
        try:
            return self.app.exec()
        finally:
            self.close()

    def close(self):
        if self.window.compress_popup:
            self.window.compress_popup.reject()
        self.service.hotkeys.close()
        self.stop_capture()
        self.stop_media()
        self.stop_settings()
        if self.settings_window is not None:
            self.settings_window.close()
        self.board.close()
        self.screen_tools.close()
        self.window.machine.changed.disconnect(self.window.transition)
        self.window.machine.timer.stop()
        self.orb.shutdown()
        self.window.screens.close()
        self.window.runtime.close()
        self.window.tools.close()
        if self.window.media_panel:
            self.window.media_panel.detach()
        for pin in list(self.pins):
            pin.close()
        self.unsubscribe()
        self.window.close_drops()
        self.window.unsubscribe()
        self.window.poll.stop()
        self.window.close()
        self.window.deleteLater()
        self.tray.hide()
