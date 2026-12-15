"""Native OLE/Qt drops, with registry dispatch off the GUI thread."""
from pathlib import Path
from queue import Queue
from threading import Thread

from PySide6.QtCore import Qt
from backend.core.models import DropPayload

class DropTarget:
    def setup_drops(self, dispatch):
        self.dispatch = dispatch
        self.drop_queue = Queue()
        self.drop_thread = None
        self.setAcceptDrops(True)

    def dispatch_pending(self):
        while (payload := self.drop_queue.get()) is not None:
            try:
                claimed = self.dispatch(payload)
            except Exception as exc:
                self.drop_result.emit("error", str(exc))
                continue
            name = (Path(payload.paths[0]).name if payload.paths else
                    next(iter(payload.urls), payload.text))
            if not claimed:
                self.drop_result.emit("preview", name)
            elif payload.action == "hold":
                self.drop_result.emit("held", claimed if isinstance(claimed, tuple) else payload.paths)

    def close_drops(self):
        if self.drop_thread:
            self.drop_queue.put(None)
            self.drop_thread.join()
            self.drop_thread = None

    def dragEnterEvent(self, event):
        mime = event.mimeData()
        if event.source() is self or (event.source() and self.isAncestorOf(event.source())):
            event.ignore()
            return
        if mime.hasText() or mime.hasUrls():
            self.machine.drag(True)
            self.dragMoveEvent(event)

    def dragMoveEvent(self, event):
        self.highlight_at(event.position().toPoint())
        event.setDropAction(Qt.CopyAction)
        event.accept()

    def dragLeaveEvent(self, event):
        self.machine.drag(False)
        event.accept()

    def dropEvent(self, event):
        mime = event.mimeData()
        action = "hold"
        urls = mime.urls()
        payload = DropPayload(tuple(u.toLocalFile() for u in urls if u.isLocalFile()),
                              mime.text(), tuple(u.toString() for u in urls if not u.isLocalFile()), action)
        self.machine.drag(False)
        self.drawer()
        event.setDropAction(Qt.CopyAction)
        event.accept()
        if payload.paths:
            self.batch = payload.paths
            self.holding = Path(payload.paths[0]).name
            self.update()
        if self.drop_thread is None:
            self.drop_thread = Thread(target=self.dispatch_pending, daemon=True, name="Desktop drops")
            self.drop_thread.start()
        self.drop_queue.put(payload)
