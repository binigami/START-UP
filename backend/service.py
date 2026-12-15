"""Own the lifetime of the Windows backend and its shared event bus."""
from backend.core import paths, window_context
from backend.core.config import Config
from backend.core.settings_store import SettingsStore
from backend.core.database import Database
from backend.core.event_bus import ContextBus
from backend.core.hotkey_manager import HotkeyManager
from backend.core.module_registry import ModuleRegistry


class BackendService:
    def __init__(self):
        for path in (paths.DATA_DIR, paths.CERTS_DIR, paths.STAGING_DIR, paths.COMPRESSED_DIR,
                     paths.CONVERTED_DIR, paths.SCANS_DIR, paths.TEMP_DIR):
            paths.ensure_safe_write_path(path).mkdir(parents=True, exist_ok=True)
        self.window_context = window_context
        self.config = Config()
        self.bus = ContextBus()
        self.settings = self.config.settings = SettingsStore(self.bus)
        self.db = Database()
        self.db.settings = self.settings
        self.registry = ModuleRegistry(self.bus, self.db, self.config)
        self.hotkeys = HotkeyManager([
            (0x0007, ord("P"), self._request_toggle),
            (1, ord("T"), lambda: self.bus.publish("focus.toggle", None)),
            (1, ord("N"), lambda: self.bus.publish("scratchpad.toggle", None)),
            (1, ord("M"), lambda: self.bus.publish("media.toggle", None)),
            (1, ord("O"), lambda: self.bus.publish("capture.select", "ocr")),
            (1, ord("P"), lambda: self.bus.publish("capture.select", "pin")),
        ])
        self.closed = False

    def _request_toggle(self):
        self.bus.publish("shell.toggle", None)

    def __enter__(self):
        try:
            self.registry.start()
        except BaseException:
            self.close()
            raise
        return self

    def close(self):
        if not self.closed:
            self.hotkeys.close()
            try:
                self.registry.close()
            finally:
                self.settings.close()
                self.db.close()
                self.closed = True

    def __exit__(self, *exc):
        self.close()
