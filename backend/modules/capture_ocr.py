"""Run offline text recognition outside the daemon."""
import json
import sys
from threading import Thread
from backend.core import clipboard
from backend.core.paths import TEMP_DIR, ROOT_DIR, ensure_safe_write_path
from backend.core.models import ModuleCapabilities, ContextItem, SurfaceCard, CardAction
from backend.modules.base import BaseModule


class CaptureOCR(BaseModule):
    def capabilities(self):
        return ModuleCapabilities("capture_ocr", ("capture.ocr", "capture.hold"))

    def on_load(self, bus, db, config):
        self.bus, self.db = bus, db
        self.settings = getattr(config, "settings", None)
        self.thread = None

    def on_event(self, topic, payload):
        if topic == "capture.hold":
            self.db.record_context_item(ContextItem("text", payload.subtitle, source="ocr_hold", pinned=True))
            self.bus.publish("shell.card", SurfaceCard("Held in Shelf", priority=9))
            return
        crop = ensure_safe_write_path(TEMP_DIR / "ocr_crop.png")
        if str(crop) != str(payload):
            raise ValueError("Unexpected crop location")
        if self.thread and self.thread.is_alive():
            crop.unlink(missing_ok=True)
            self.bus.publish("shell.card", SurfaceCard("Grab Text", "Finish the current selection first"))
            return
        self.thread = Thread(target=self.recognize, args=(crop,), daemon=True)
        self.thread.start()

    def recognize(self, crop):
        import subprocess
        proc = None
        try:
            proc = subprocess.run([sys.executable, "-m", "backend.workers.ocr_worker"],
                                  cwd=ROOT_DIR, capture_output=True, timeout=30,
                                  creationflags=subprocess.CREATE_NO_WINDOW)
            if proc.returncode:
                raise ValueError(proc.stderr.decode(errors="replace").strip().splitlines()[-1])
            text = json.loads(proc.stdout)
            if not text:
                raise ValueError("No text found. Try a larger selection.")
            auto = not self.settings or self.settings.get("tools.ocr_auto_copy")
            copied = auto and clipboard.copy_text(text)
            self.db.record_context_item(ContextItem("text", text, source="ocr"))
            count = len(text.splitlines())
            title = f"Copied {count} lines · Ready to Paste (Ctrl+V)" if copied else "Clipboard busy" if auto else f"Recognized {count} lines"
            card = SurfaceCard(title, text, actions=(CardAction("Hold in Shelf", "capture.hold"),),
                               priority=8, ttl_ms=8000)
        except Exception as error:
            card = SurfaceCard("Grab Text", str(error), priority=8)
        finally:
            if proc is None or proc.returncode:
                crop.unlink(missing_ok=True)
        self.bus.publish("shell.card", card)

    def on_drop(self, payload):
        return False

    def on_unload(self):
        if self.thread:
            self.thread.join()
