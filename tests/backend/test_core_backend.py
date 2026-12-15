"""Live backend contracts, process isolation and idle budget."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))

from backend.core.config import Config
from backend.core.database import Database
from backend.core.event_bus import ContextBus
from backend.core.models import ContextItem
from backend.core.module_registry import ModuleRegistry
from backend.core.paths import DATA_DIR, TEMP_DIR, WORKSPACE_DIR, ensure_safe_write_path
from tests.live_process import check_idle


class BackendChecks(unittest.TestCase):
    def test_kernel(self):
        with self.assertRaises(PermissionError):
            ensure_safe_write_path(r"C:\test.txt")
        for path in (DATA_DIR, WORKSPACE_DIR):
            self.assertEqual(ensure_safe_write_path(path), path)
        with tempfile.TemporaryDirectory(dir=TEMP_DIR) as location:
            root = Path(location)
            config = Config(root / "config.json")
            config.set("pill_mode", "island")
            self.assertEqual(Config(config.path).get("pill_mode"), "island")
            with Database(root / "state.db") as db:
                import sqlite3
                with sqlite3.connect(db.path) as reader:
                    self.assertEqual(reader.execute("PRAGMA journal_mode").fetchone()[0], "wal")
                reader.close()
                item = ContextItem("note", "live check")
                db.record_context_item(item)
                self.assertEqual(db.query_recent_context()[0], item)
                bus = ContextBus()
                received = []
                bus.subscribe("test", received.append)
                bus.publish("test", item)
                self.assertEqual(received, [bus.get_latest("test")])
                registry = ModuleRegistry(bus, db, config)
                from backend import modules
                # Load an actual plugin from an isolated directory through normal discovery.
                (root / "live_probe.py").write_text(
                    "from backend.modules.base import BaseModule\n"
                    "from backend.core.models import ModuleCapabilities\n"
                    "class Probe(BaseModule):\n"
                    "    def capabilities(self): return ModuleCapabilities('probe', ('ping',), True)\n"
                    "    def on_load(self, bus, db, config): self.bus = bus\n"
                    "    def on_event(self, topic, value): self.bus.publish('pong', value)\n"
                    "    def on_drop(self, value): self.bus.publish('dropped', value)\n"
                    "    def on_unload(self): self.bus.publish('stopped', True)\n",
                    encoding="utf-8")
                modules.__path__.append(str(root))
                try:
                    config.set("enabled_modules", ["probe"])
                    registry.start()
                    self.assertIn("backend.modules.file_transformer", sys.modules)
                    bus.publish("ping", item)
                    self.assertEqual(bus.get_latest("pong"), item)
                    from backend.core.models import DropPayload
                    drop = DropPayload(("file.txt",))
                    bus.publish("shell.drop", drop)
                    self.assertEqual(bus.get_latest("dropped"), drop)
                finally:
                    modules.__path__.remove(str(root))
                    sys.modules.pop("backend.modules.live_probe", None)
                registry.close()
                self.assertTrue(bus.get_latest("stopped"))

    def test_headless(self):
        self.assertEqual(DATA_DIR, ROOT / "data")
        # Exercise the real entry point with third-party packages unavailable.
        probe = ("import runpy, sys; sys.argv = ['main.py', '--backend-only', '--smoke-test']; "
                 "entry = runpy.run_path('main.py'); assert entry['run']() == 0; "
                 "assert not any(m.split('.')[0] in ('frontend','PySide6','fitz','PIL','pptx','openpyxl','docx') for m in sys.modules)")
        subprocess.run([sys.executable, "-S", "-c", probe], cwd=ROOT,
                       input="quit\n", text=True, check=True, timeout=10)
        check_idle(self, "--backend-only")


if __name__ == "__main__":
    unittest.main()
