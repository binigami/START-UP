"""Connects the screen-tool overlay and markup editor to FrontendApp without bloating it."""
from PySide6.QtCore import QTimer
from PySide6.QtGui import QGuiApplication, QPixmap

from backend.core import screen_tools as st
from backend.core.models import SurfaceCard

OVERLAY_MODES = ("eyedrop", "ruler")


class ScreenTools:
    def __init__(self, ui):
        self.ui = ui
        self.recent = st.RecentColors()
        self.editor = None

    def toast(self, title, subtitle=""):
        # Delay slightly: the shell is still hidden while an overlay closes, and the card
        # should land on a visible pill (or the dock tooltip) rather than vanish.
        QTimer.singleShot(220, lambda: self.ui.window.receive(SurfaceCard(title, subtitle)))

    # ------------------------------------------------------------ eyedropper + ruler

    def overlay(self, mode):
        from frontend.screen_tools_overlay import ScreenToolsOverlay
        view = ScreenToolsOverlay(mode, self.recent)
        view.picked.connect(lambda text, hex_value: self.toast("Copied " + text, "Colour " + hex_value))
        view.measured.connect(lambda text: self.toast("Measurement copied", text))
        view.destroyed.connect(self.ui.restore)
        view.show()
        view.raise_()
        view.activateWindow()
        return view

    # ------------------------------------------------------------ markup snip

    def markup(self, pixmap):
        from frontend.markup_editor import MarkupEditor
        if self.editor is not None:
            self.editor.close()
        editor = self.editor = MarkupEditor(pixmap)
        editor.copy_requested.connect(self.copy_image)
        editor.pin_requested.connect(self.pin_image)
        editor.save_requested.connect(self.save_image)
        editor.destroyed.connect(self.editor_closed)
        editor.show()

    def editor_closed(self):
        self.editor = None

    def copy_image(self, image):
        QGuiApplication.clipboard().setImage(image)
        self.toast("Snip copied", "%d × %d px image on the clipboard" % (image.width(), image.height()))

    def pin_image(self, image):
        # Hand off to the existing pin flow so the card lands on the pinboard as well.
        self.ui.pin_image(QPixmap.fromImage(image))
        self.toast("Pinned to screen", "Scroll the card to change opacity")

    def save_image(self, image):
        try:
            path = st.unique_png_path()
            if not image.save(str(path), "PNG"):
                raise OSError("Could not write the PNG")
        except (OSError, PermissionError) as exc:
            self.toast("Save failed", str(exc))
            return
        self.toast("Snip saved", path.name)

    def close(self):
        if self.editor is not None:
            self.editor.close()
