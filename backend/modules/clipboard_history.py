"""Record eligible clipboard events once and serve pin/copy commands."""
from pathlib import Path
from backend.core import clipboard
from backend.core.models import ModuleCapabilities
from backend.modules.base import BaseModule


class ClipboardHistory(BaseModule):
    def capabilities(self):
        return ModuleCapabilities("clipboard_history", ("clipboard.changed", "history.pin", "history.copy", "pinboard.add"))

    def on_load(self, bus, db, config):
        self.bus, self.db = bus, db

    def on_event(self, topic, item):
        if topic == "history.copy":
            if item.kind == "file":
                success = Path(item.text).is_file() and clipboard.copy_file(item.text)
            else:
                success = clipboard.copy_text(item.text)
            self.bus.publish("history.copied", success)
        elif topic == "history.pin":
            self.db.update_history(item, pin=True)
        elif topic == "clipboard.changed":
            # Text, links and copied values stay in the Clipboard history only.
            # They must never be mirrored into the Shelf.
            self.db.update_history(item)
        elif topic == "pinboard.add":
            # Explicit screenshot / pin captures are the sole Shelf-side feed.
            if not self.bus.get_latest("pinboard.active"):
                return
            evicted = self.db.pinboard_add(item)
            self.bus.publish("pinboard.changed", evicted)

    def on_drop(self, payload):
        return False

    def on_unload(self):
        pass
