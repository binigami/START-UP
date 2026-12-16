"""Own the lifetime of the Windows backend and its shared event bus."""
from backend.core import paths, screen_tools, window_context
from backend.core.config import Config
from backend.core.settings_store import SettingsStore
from backend.core.database import Database
from backend.core.event_bus import ContextBus
from backend.core.hotkey_manager import HotkeyManager
from backend.core.module_registry import ModuleRegistry


class BackendService:
    def __init__(self):
        for path in (paths.DATA_DIR, paths.CERTS_DIR, paths.STAGING_DIR, paths.COMPRESSED_DIR,
                     paths.CONVERTED_DIR, paths.SCANS_DIR, paths.SHOTS_DIR, paths.TEMP_DIR):
            paths.ensure_safe_write_path(path).mkdir(parents=True, exist_ok=True)
        self.window_context = window_context
        self.config = Config()
        self.bus = ContextBus()
        self.settings = self.config.settings = SettingsStore(self.bus)
        self.db = Database()
        self.db.settings = self.settings
        self.registry = ModuleRegistry(self.bus, self.db, self.config)
        bindings = [
            (0x0007, ord("P"), self._request_toggle),
            (1, ord("T"), lambda: self.bus.publish("focus.toggle", None)),
            (1, ord("N"), lambda: self.bus.publish("scratchpad.toggle", None)),
            (1, ord("M"), lambda: self.bus.publish("media.toggle", None)),
            (1, ord("O"), lambda: self.bus.publish("capture.select", "ocr")),
            (1, ord("P"), lambda: self.bus.publish("capture.select", "pin")),
        ]
        # Screen tool shortcuts are user-configurable; a change applies on the next launch.
        for setting, mode in (("screen.eyedropper_hotkey", "eyedrop"), ("screen.snip_hotkey", "snip")):
            combo = screen_tools.parse_hotkey(self.settings.get(setting))
            if combo:
                bindings.append((combo[0], combo[1], lambda m=mode: self.bus.publish("capture.select", m)))
        self.hotkeys = HotkeyManager(bindings)
        self.closed = False
        self._compression_ranges = {}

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


    @staticmethod
    def _outputs(*args: str):
        import json
        import subprocess
        import sys
        try:
            raw = subprocess.check_output([sys.executable, "-m", "backend.workers.audio_outputs", *args],
                                          creationflags=subprocess.CREATE_NO_WINDOW, timeout=8)
            return json.loads(raw)
        except (ValueError, OSError, subprocess.SubprocessError):
            return None

    def list_audio_outputs(self) -> list[dict]:
        return self._outputs() or []

    def set_default_audio_output(self, device_id: str) -> bool:
        return self._outputs(device_id) is True


    def estimate_safe_compression_range(self, file_path) -> dict:
        """Run the codec probe outside the daemon. Call off the UI thread."""
        import json
        import subprocess
        import sys
        from pathlib import Path
        source = Path(file_path).resolve(strict=True)
        stamp = source.stat()
        if not stamp.st_size:
            raise ValueError("Empty file")
        try:
            result = subprocess.run([sys.executable,"-m","backend.workers.doc_optimizer",str(source)],
                                    cwd=paths.ROOT_DIR, capture_output=True,timeout=30,
                                    creationflags=subprocess.CREATE_NO_WINDOW,check=True)
        except subprocess.TimeoutExpired as exc:
            raise ValueError("Size check timed out") from exc
        except subprocess.CalledProcessError as exc:
            raise ValueError("Cannot estimate this file safely") from exc
        bounds = json.loads(result.stdout)
        if len(self._compression_ranges) >= 128:
            self._compression_ranges.clear()
        self._compression_ranges[source] = (stamp.st_mtime_ns,stamp.st_size,dict(bounds))
        return bounds

    def compress_file(self, file_path, target_mb: float) -> None:
        """Submit exactly the approved byte budget for the inspected file."""
        from pathlib import Path
        source = Path(file_path).resolve(strict=True)
        cached = self._compression_ranges.get(source)
        if not cached:
            raise ValueError("Check the safe window first")
        modified, size, bounds = cached
        now = source.stat()
        if (modified,size) != (now.st_mtime_ns,now.st_size):
            raise ValueError("File changed. Reopen Compress.")
        target = round(target_mb*1_000_000)
        if not round(bounds["safe_min_mb"]*1_000_000) <= target <= size:
            raise ValueError("Target outside safe window")
        self.bus.publish("file.compress",dict(input_path=str(source),target_bytes=target,
                                              approved=True,source_stamp=modified,source_size=size))
