"""Serialize file jobs in short-lived codec processes."""
from pathlib import Path
from queue import Queue
from threading import Thread

from backend.core import clipboard
from backend.core.models import CardAction, ContextItem, DropPayload, ModuleCapabilities, SurfaceCard
from backend.workers.worker_pool import FileJob
from backend.modules.base import BaseModule

MEDIA = {".mp4", ".mkv", ".mov", ".avi", ".webm", ".mp3", ".wav"}
EXTENSIONS = frozenset({".pdf", ".png", ".jpg", ".jpeg", ".webp", ".bmp", ".tiff"})
TOPICS = {"file.compress": "compress_target", "file.convert": "convert", "file.merge_pdf": "merge_pdf"}


class FileTransformer(BaseModule):
    def capabilities(self):
        return ModuleCapabilities("file_transformer", (*TOPICS, "file.open_folder", "file.cancel"), True, EXTENSIONS)

    def on_load(self, bus, db, config):
        self.bus, self.db = bus, db
        self.settings = getattr(config, "settings", None)
        self.jobs = Queue()
        self.active = None
        self.closing = False
        self.timeout_seconds = 120
        self.thread = Thread(target=self._work, name="File transformations", daemon=True)
        self.thread.start()

    def on_drop(self, payload):
        if not payload.paths or payload.action not in ("", "compress", "500k", "convert", "merge"):
            return False
        if not all(Path(p).suffix.lower() in EXTENSIONS for p in payload.paths):
            return False
        if payload.action == "merge" or (not payload.action and len(payload.paths) > 1):
            self.on_event("file.merge_pdf", payload)
        else:
            topic = "file.convert" if payload.action == "convert" else "file.compress"
            for path in payload.paths:
                self.on_event(topic, DropPayload((path,), action=payload.action))
        return True

    def on_event(self, topic, payload):
        if topic == "file.cancel":
            current = self.active
            if current:
                current.cancel()
            return
        if isinstance(payload, DropPayload):
            if not payload.paths:
                return
            if topic == "file.open_folder":
                import subprocess
                subprocess.Popen(["explorer.exe", f"/select,{payload.paths[0]}"])
                return
            if topic == "file.merge_pdf":
                spec = dict(input_paths=list(payload.paths))
            else:
                spec = dict(input_path=payload.paths[0],
                            target_format="pdf" if payload.action == "pdf" else "jpg",
                            target_bytes=500_000 if payload.action == "500k" else 2_000_000)
        else:
            spec = dict(payload)
        spec["operation"] = TOPICS[topic]
        self.jobs.put(spec)

    def _work(self):
        while (spec := self.jobs.get()) is not None:
            self.active = FileJob(self.timeout_seconds)
            if self.closing:
                return
            try:
                self.transform(spec)
            except Exception as exc:
                reason = " ".join(str(exc).split())[:150] or "Could not read the document"
                title = "Cancelled" if isinstance(exc,InterruptedError) else "Transformation failed"
                self.bus.publish("shell.card", SurfaceCard(title,reason,priority=7,status="failed",ttl_ms=3000))
                self.bus.publish("file.failed",reason)
            finally:
                self.active = None

    def transform(self, spec):
        paths = [Path(p) for p in spec["input_paths"]] if "input_paths" in spec else [Path(spec["input_path"])]
        size = sum(p.stat().st_size for p in paths)
        verb = {"compress_target": "Compressing", "merge_pdf": "Merging", "convert": "Converting"}[spec["operation"]]
        self.bus.publish("shell.card", SurfaceCard(paths[0].name, f"{verb} {size/1e6:.2f} MB...",
                                                   progress=0, priority=6, status="processing"))
        media = paths[0].suffix.lower() in MEDIA
        worker = "media_convert_worker" if media else "pdf_image_worker"

        last = 0
        def report(msg):
            nonlocal last
            pct = min(99,int(msg.get("percent",0)))
            if pct <= last:
                return
            last = pct
            stage = msg.get("stage") or verb
            self.bus.publish("shell.card", SurfaceCard(paths[0].name,f"{stage} {size/1e6:.2f} MB... {pct}%",
                                                       progress=pct,priority=6,status="processing"))

        result = self.active.run(worker,spec,report)
        path = result["output_path"]
        auto = not self.settings or self.settings.get("tools.shelf_auto_copy")
        copied = auto and clipboard.copy_file(path)
        item = ContextItem("file", path, source="file_transformer", pinned=True)
        self.db.record_context_item(item)
        fmt = "pdf" if Path(path).suffix.lower() in (".jpg", ".jpeg") else "jpg"
        actions = (
            CardAction("Under 500 KB", "file.compress", DropPayload((path,), action="500k")),
            CardAction("To " + fmt.upper(), "file.convert", DropPayload((path,), action=fmt)),
            CardAction("Open Folder", "file.open_folder", DropPayload((path,))),
        )
        if media or Path(path).suffix.lower() not in EXTENSIONS:
            actions = actions[-1:]
        before, after = result["original_bytes"], result["final_bytes"]
        change = round((after - before) * 100 / max(before, 1))
        sizes = f"{before:,} \u2192 {after:,} bytes ({change:+d}%)"
        if spec.get("target_bytes") and after > spec["target_bytes"]:
            sizes += " · Safe limit reached"
        title = "Ready to Paste (Ctrl+V)" if copied else "Saved - clipboard busy" if auto else "File saved"
        self.bus.publish("shell.card", SurfaceCard(title, sizes, 100, actions, priority=7, ttl_ms=9000, status="complete"))
        self.bus.publish("file.transformed", item)

    def on_unload(self):
        self.closing = True
        self.on_event("file.cancel",None)
        self.jobs.put(None)
        self.thread.join()
