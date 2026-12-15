"""Deadline-driven focus sessions and on-demand machine vitals."""
import ctypes
from math import ceil
from threading import RLock, Timer, current_thread
from time import monotonic

from backend.core.models import ModuleCapabilities, SurfaceCard
from backend.modules.base import BaseModule


def power():
    status = (ctypes.c_ubyte * 12)()
    if not ctypes.windll.kernel32.GetSystemPowerStatus(ctypes.byref(status)):
        return None, None
    if status[1] & 128 or status[2] > 100:
        return None, None
    return status[2], status[0] == 1 if status[0] < 2 else None


class FocusTimer(BaseModule):
    def capabilities(self):
        return ModuleCapabilities("focus_timer", ("focus.command",))

    def on_load(self, bus, db, config):
        self.bus = bus
        self.lock = RLock()
        self.timer = None
        self.chime = False
        self.focus_minutes = 25
        self.set_preset("focus")

    def on_event(self, topic, command):
        action, *args = command
        if action in ("start", "pause", "resume", "reset", "skip_phase", "set_preset"):
            getattr(self, action)(*args)
        elif action == "chime":
            self.chime = bool(args[0])
            self._emit()
        elif action == "glance":
            self.bus.publish("focus.glance", self.get_system_glance())

    def on_drop(self, payload):
        return False

    def _stop(self):
        if self.timer:
            self.timer.cancel()
            self.timer = None

    def on_unload(self):
        with self.lock:
            self._stop()
            self.status = "idle"

    def get_state(self):
        with self.lock:
            remaining = self.left if self.status != "running" else self.deadline - monotonic()
            return dict(phase=self.phase, label=self.label, status=self.status,
                        remaining=max(0, ceil(remaining)), total=self.total, chime=self.chime)

    def _emit(self):
        self.bus.publish("focus.state", self.get_state())

    def set_preset(self, mode, minutes=None):
        with self.lock:
            default = {"break": 5, "long": 15}.get(mode, 25)
            try:
                count = max(1, min(180, int(minutes)))
            except (TypeError, ValueError, OverflowError):
                count = default
            self.phase = "break" if mode in ("break", "long") else "focus"
            if self.phase == "focus":
                self.focus_minutes = count
            self.label = "Long break" if mode == "long" else self.phase.title()
            self.total = count * 60
            self.reset()

    def reset(self):
        with self.lock:
            self._stop()
            self.left = self.total
            self.status = "idle"
            self._emit()

    def start(self, minutes=None, label=None):
        with self.lock:
            if minutes is not None:
                self.set_preset("custom", minutes)
            if label:
                self.label = str(label)[:40]
            if self.status != "running":
                self.status = "running"
                self.deadline = monotonic() + self.left
                self._schedule()
                self._emit()

    def resume(self):
        with self.lock:
            if self.status == "paused":
                self.start()

    def pause(self):
        with self.lock:
            if self.status == "running":
                self.left = self.deadline - monotonic()
                if self.left <= 0:
                    self._finish()
                    return
                self._stop()
                self.status = "paused"
                self._emit()

    def skip_phase(self):
        with self.lock:
            if self.phase == "focus":
                self.set_preset("break")
            else:
                self.set_preset("focus", self.focus_minutes)

    def _schedule(self):
        left = self.deadline - monotonic()
        self.timer = Timer(max(.001, left - ceil(left) + 1), self._tick)
        self.timer.daemon = True
        self.timer.start()

    def _tick(self):
        with self.lock:
            if current_thread() is not self.timer:
                return
            if monotonic() >= self.deadline:
                self._finish()
            else:
                self._schedule()
                self._emit()

    def _finish(self):
        done = dict(self.get_state(), status="completed", remaining=0)
        self.skip_phase()
        self.bus.publish("focus.completed", done)
        self.bus.publish("shell.card", SurfaceCard(done["label"] + " complete",
                                                  self.label + " ready · Alt+T", priority=5, status="focus"))
        if self.chime:
            ctypes.windll.user32.MessageBeep(0x40)

    @staticmethod
    def get_system_glance():
        import psutil
        battery, ac = power()
        proc = psutil.Process()
        rss = 0
        for child in [proc, *proc.children(recursive=True)]:
            try:
                rss += child.memory_info().rss
            except psutil.Error:
                pass
        return dict(battery=battery, ac=ac, rss=rss / 1e6,
                    ram=psutil.virtual_memory().percent,
                    online=bool(ctypes.windll.wininet.InternetGetConnectedState(None, 0)))
