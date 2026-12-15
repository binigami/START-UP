"""Persist clipboard changes and explicitly held files."""
import logging
from pathlib import Path
from threading import Event, Lock, Thread

from backend.core import clipboard
from backend.core.artifacts import inside, new_artifact
from backend.core.models import ContextItem, DropPayload, ModuleCapabilities
from backend.core.paths import STAGING_DIR
from backend.modules.base import BaseModule


class ShelfMemory(BaseModule):
    def capabilities(self):
        return ModuleCapabilities("shelf_memory", ("shelf.remove", "shelf.clear", "shelf.copy", "shelf.hold", "shelf.pin", "shelf.clear_unpinned",
                                  "clipboard.poll", "pinboard.active"), True, frozenset({"*"}))

    def on_load(self, bus, db, config):
        self.bus, self.db = bus, db
        self.settings = getattr(config, "settings", None)
        self.sequence = clipboard.sequence()
        self.last = None
        self.lock = Lock()
        self.stop = Event()
        self.thread = Thread(target=self._watch, name="Shelf clipboard", daemon=True)
        self.thread.start()

    def _watch(self):
        while not self.stop.wait(1.2):
            try:
                self.poll()
            except Exception:
                logging.exception("Clipboard poll failed")

    def poll(self):
        with self.lock:
            sequence = clipboard.sequence()
            if sequence == self.sequence:
                return
            data = clipboard.read()
            if data is None:
                return
            self.sequence = sequence
            if self.last == data:
                return
            protect = not self.settings or self.settings.get("tools.clipboard_filter_sensitive")
            if not data[1] or any(not clipboard.eligible(text, protect) for text in data[1]):
                self.last = None
                return
            self.last = data
            items = [ContextItem(data[0], text, source="pc_clipboard") for text in data[1]]
        for item in items:
            self.bus.publish("clipboard.changed", item)

    def hold(self, paths):
        from shutil import copyfile
        shelf = inside(STAGING_DIR, STAGING_DIR / "shelf")
        held = []
        for value in paths:
            src = Path(value)
            with new_artifact(STAGING_DIR, shelf, src.name) as (temp, published):
                copyfile(src, temp)
            item = ContextItem("file", str(published[0]), source="pc_drop", pinned=True)
            try:
                self.db.record_context_item(item)
            except Exception:
                published[0].unlink()
                raise
            self.bus.publish("shelf.held", item)
            held.append(item.text)
        return tuple(held)

    def on_drop(self, payload):
        if payload.action in ("hold", "shelf.hold") and payload.paths:
            return self.hold(payload.paths)
        return False

    def on_event(self, topic, payload):
        if topic == "pinboard.active":
            if payload:
                self.stop.set()
            return
        if topic in ("shelf.clear", "shelf.remove"):
            if topic == "shelf.clear" or isinstance(payload, ContextItem):
                with self.lock:
                    self.last = None
                self.db.remove_shelf(payload if topic == "shelf.remove" else None)
        elif topic == "shelf.copy":
            if payload.kind == "file":
                copied = Path(payload.text).is_file() and clipboard.copy_file(payload.text)
            else:
                copied = clipboard.copy_text(payload.text)
            self.bus.publish("shelf.copied", copied)
        elif topic == "clipboard.poll":
            self.poll()
        elif topic == "shelf.hold":
            self.hold(payload.paths if isinstance(payload, DropPayload) else payload["paths"])
        elif topic == "shelf.pin":
            self.db.pin_shelf_item(payload.text if isinstance(payload, ContextItem) else str(payload))
        elif topic == "shelf.clear_unpinned":
            for path in self.db.clear_shelf():
                safe = inside(STAGING_DIR / "shelf", path)
                safe.unlink(missing_ok=True)

    def on_unload(self):
        self.stop.set()
        self.thread.join()
