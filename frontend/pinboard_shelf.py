"""Event-driven clipboard bridge and bounded image previews."""
from hashlib import sha256
from pathlib import Path
from PySide6.QtCore import QObject, Signal, Qt
from PySide6.QtGui import QImage
from PySide6.QtWidgets import QApplication
from backend.core.paths import DATA_DIR, ensure_safe_write_path
from backend.core.models import ContextItem, SurfaceCard
from frontend.thumbnails import thumbnail_image


class Pinboard(QObject):
    changed = Signal(object)

    def __init__(self, bus, db, directory=DATA_DIR/"pinboard", ui=None):
        super().__init__()
        self.bus, self.db, self.ui = bus, db, ui
        self.root = ensure_safe_write_path(directory)
        self.root.mkdir(parents=True, exist_ok=True)
        self.cache = {}
        self.clip = QApplication.clipboard()
        self.changed.connect(self.refresh, Qt.QueuedConnection)
        self.stop = bus.subscribe("pinboard.changed", self.changed.emit)
        bus.publish("pinboard.active", True)
        self.clip.dataChanged.connect(self.clip_changed)
        if ui:
            ui.window.board = self

    def items(self):
        return self.db.recent_shelf()

    def clip_changed(self):
        mime = self.clip.mimeData()
        if not mime:
            return
        excluded = ("ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory",
                    "Clipboard Viewer Ignore")
        if any(key in fmt for fmt in mime.formats() for key in excluded):
            return
        if mime.hasImage() and not any(u.isLocalFile() for u in mime.urls()):
            self.capture(self.clip.image())
        else:
            self.bus.publish("clipboard.poll", None)

    def capture(self, image):
        if image.isNull():
            return
        if not isinstance(image,QImage):
            image = image.toImage()
        image = image.convertToFormat(QImage.Format_RGBA8888)
        digest = sha256(f"{image.width()}x{image.height()}".encode())
        digest.update(image.constBits())
        dest = ensure_safe_write_path(self.root/("Snap-"+digest.hexdigest()+".png"))
        try:
            if not dest.exists():
                with dest.open("xb"):
                    pass
                if not image.save(str(dest),"PNG"):
                    dest.unlink(missing_ok=True)
                    raise OSError("Image encoding failed")
            self.bus.publish("pinboard.add", ContextItem("file", str(dest), source="pinboard"))
        except OSError as exc:
            self.bus.publish("shell.card", SurfaceCard("Could not save image", str(exc)))

    def preview(self, path):
        try:
            key = (path, Path(path).stat().st_mtime_ns)
        except OSError:
            return None
        if key not in self.cache:
            if len(self.cache) >= 50:
                self.cache.pop(next(iter(self.cache)))
            self.cache[key] = thumbnail_image(path)
        return self.cache[key]

    def remove_files(self, paths):
        for text in paths:
            p = Path(text)
            if p.parent == self.root and p.match("Snap-"+"[0-9a-f]"*64+".png") and not p.is_symlink():
                try:
                    ensure_safe_write_path(p).unlink(missing_ok=True)
                except OSError:
                    pass
        self.cache.clear()

    def refresh(self, evicted):
        if evicted:
            self.remove_files(evicted)
        if not self.ui:
            return
        w = self.ui.window
        if w.header.isVisible() and w.shelf_view == "shelf" and not w.merge_mode:
            w.load_studio(None)

    def ocr(self, path):
        image = QImage(path)
        if image.isNull():
            self.bus.publish("shell.card", SurfaceCard("Image unavailable"))
        else:
            self.ui.accept_crop("ocr", image)

    def close(self):
        self.stop()
        self.bus.publish("pinboard.active", False)
        self.clip.dataChanged.disconnect(self.clip_changed)
        self.ui = None
        self.cache.clear()
