"""Native OLE/Qt drops, with registry dispatch off the GUI thread."""
from pathlib import Path
from queue import Queue
from threading import Thread

from PySide6.QtCore import Qt
from backend.core.models import DropPayload, SurfaceCard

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
        if mime.hasUrls() and hasattr(self,"orb"):
            from frontend.dock_wheel import local_files
            paths = local_files(event)
            if paths:
                self.hover_timer.stop()
                self.orb.wheel.popup(paths,self)
                self.dragMoveEvent(event)
                return
        if mime.hasText() or mime.hasUrls():
            self.machine.drag(True)
            self.dragMoveEvent(event)

    def dragMoveEvent(self, event):
        self.highlight_at(event.position().toPoint())
        event.setDropAction(Qt.CopyAction)
        event.accept()

    def dragLeaveEvent(self, event):
        self.orb.wheel.left_source()
        self.machine.drag(False)
        event.accept()

    def dropEvent(self, event):
        self.orb.wheel.hide()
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
        self.submit_drop(payload)

    def submit_drop(self,payload):
        if self.drop_thread is None:
            self.drop_thread = Thread(target=self.dispatch_pending, daemon=True, name="Desktop drops")
            self.drop_thread.start()
        self.drop_queue.put(payload)

    def show_result(self, result, name):
        self.holding = ""
        if self.orb_rest():
            from PySide6.QtWidgets import QToolTip
            msg = "Added to Shelf" if result=="held" else "Drop failed"
            QToolTip.showText(self.orb.geometry().bottomLeft(),msg,self.orb)
            return
        if result == "held":
            self.drawer()
            self.load_studio(None)
            self.batch = name
            self.select(0)
        elif result == "preview":
            self.start_preview(name)
        else:
            self.machine.offer(SurfaceCard("Drop failed", name, priority=7, status="failed"))
