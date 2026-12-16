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
            from frontend.drop_actions import local_files
            paths = local_files(event)
            if paths:
                self.hover_timer.stop()
                self.machine.drag(True)
                self.show_destinations(paths)
                self.dragMoveEvent(event)
                return
        if mime.hasText() or mime.hasUrls():
            self.machine.drag(True)
            self.dragMoveEvent(event)

    def dragMoveEvent(self, event):
        self.highlight_at(event.position().toPoint())
        self.destination(event.position().toPoint())
        event.setDropAction(Qt.CopyAction)
        event.accept()

    def dragLeaveEvent(self, event):
        self.clear_destinations()
        self.machine.drag(False)
        event.accept()

    def dropEvent(self, event):
        label = self.destination(event.position().toPoint())
        self.clear_destinations()
        if label and label != "Shelf":
            self.machine.drag(False)
            self.orb.route(label, self.drag_paths,anchor=self)
            event.setDropAction(Qt.CopyAction)
            event.accept()
            return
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


    def show_destinations(self, paths):
        from PySide6.QtWidgets import QFrame, QGridLayout
        from backend.core.file_conversion_rules import shell_actions
        from frontend.shelf_widgets import _btn
        self.clear_destinations()
        self.drag_paths = paths
        self.tray = QFrame(self)
        self.tray.setStyleSheet("QFrame{background:#111319;border-radius:16px}")
        self.tray.setAttribute(Qt.WA_TransparentForMouseEvents)
        layout = QGridLayout(self.tray)
        self.destinations = {}
        for i, label in enumerate(shell_actions(paths)):
            button = _btn(label)
            button.setCheckable(True)
            self.destinations[label] = button
            layout.addWidget(button, i//4, i%4)
        self.tray.setGeometry(self.rect().adjusted(8,8,-8,-8))
        self.tray.show()
        self.tray.raise_()

    def destination(self, point):
        selected = None
        for label, button in getattr(self,"destinations",{}).items():
            hit = button.rect().contains(button.mapFrom(self, point))
            button.setChecked(hit)
            if hit:
                selected = label
        return selected

    def clear_destinations(self):
        if getattr(self,"tray",None):
            self.tray.hide()
            self.tray.deleteLater()
            self.tray = None
            self.destinations = {}
