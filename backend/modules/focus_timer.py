"""Deadline-driven focus sessions and on-demand machine vitals."""
import ctypes
from math import ceil
from threading import RLock, Timer, current_thread
from time import monotonic

from backend.core.models import ModuleCapabilities, SurfaceCard, CardAction
from backend.modules.base import BaseModule


def power():
    status = (ctypes.c_ubyte * 12)()
    if not ctypes.windll.kernel32.GetSystemPowerStatus(ctypes.byref(status)):
        return None, None
    has_battery = not status[1] & 128 and status[2] <= 100
    battery = status[2] if has_battery else None
    ac = status[0] == 1 if status[0] < 2 else None
    return battery, ac


class FocusTimer(BaseModule):
    def capabilities(self):
        return ModuleCapabilities("focus_timer", ("focus.command", "settings.changed"))

    def on_load(self, bus, db, config):
        self.bus = bus
        self.lock = RLock()
        self.timer = None
        self.settings = getattr(config, "settings", None)
        self.ring_enabled = self.settings.get("tools.timer_ring") if self.settings else True
        self.ringtone = self.settings.get("tools.timer_ringtone") if self.settings else ""
        self.focus_seconds = 0
        self.focus_minutes = 25
        self.set_preset("focus")

    def on_event(self, topic, command):
        if topic == "settings.changed":
            if isinstance(command, dict) and command.get("key") in ("tools.timer_ring", "tools.timer_ringtone"):
                setattr(self, "ringtone" if command["key"] == "tools.timer_ringtone" else "ring_enabled", command["value"])
                self._emit()
            return
        if not isinstance(command, (tuple, list)) or not command or not isinstance(command[0], str):
            return
        action, args = command[0], command[1:]
        if action == "start":
            self.start(*args[:3])
        elif action in ("pause", "resume", "reset", "skip_phase"):
            getattr(self, action)()
        elif action == "set_preset" and args:
            self.set_preset(*args[:3])
        elif action == "ring" and args and type(args[0]) is bool:
            if self.settings:
                self.settings.set("tools.timer_ring", args[0])
            else:
                self.ring_enabled = args[0]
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
                        remaining=max(0, ceil(remaining)), total=self.total, ring_enabled=self.ring_enabled)

    def _emit(self):
        self.bus.publish("focus.state", self.get_state())

    def set_preset(self, mode, minutes=None, seconds=None):
        with self.lock:
            default = {"break": 5, "long": 15}.get(mode, 25)
            try:
                count = max(1, min(180, int(minutes))) if not isinstance(minutes, bool) else default
            except (TypeError, ValueError, OverflowError):
                count = default
            total = count * 60
            if seconds is not None:
                try:
                    total = min(10800, max(5, int(minutes or 0)*60 + int(seconds)))
                except (TypeError, ValueError, OverflowError):
                    total = default * 60
            self.phase = "break" if mode in ("break", "long") else "focus"
            if self.phase == "focus":
                self.focus_minutes, self.focus_seconds = divmod(total, 60)
            self.label = "Long break" if mode == "long" else self.phase.title()
            self.total = total
            self.reset()

    def reset(self):
        with self.lock:
            self._stop()
            self.left = self.total
            self.status = "idle"
            self._emit()

    def start(self, minutes=None, label=None, seconds=None):
        with self.lock:
            if seconds is None and type(label) is int:
                seconds, label = label, None
            if minutes is not None or seconds is not None:
                self.set_preset("custom", minutes, seconds or 0)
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
                self.set_preset("focus", self.focus_minutes, self.focus_seconds)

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
        focus = done["phase"] == "focus"
        actions = (CardAction("Dismiss", "focus.dismiss"),
                   CardAction("Start Break" if focus else "Start Focus", "focus.next"))
        self.bus.publish("shell.card", SurfaceCard("Focus Complete!" if focus else "Break Over!",
                         self.label + " ready", actions=actions, priority=20, status="focus", ttl_ms=60000))
        if self.ring_enabled:
            from backend.core.ringtone import play
            play(self.ringtone)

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
        battery = battery if battery is not None and 0 <= battery <= 100 else None
        return dict(battery=battery, ac=ac, rss=rss / 1e6,
                    ram=psutil.virtual_memory().percent,
                    online=bool(ctypes.windll.wininet.InternetGetConnectedState(None, 0)))
