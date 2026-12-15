"""Desktop-only Core Audio sampler and Windows power notification bridge."""
import ctypes as c
from queue import Empty, Queue
from threading import Thread
from uuid import UUID

BRIGHTNESS = UUID("8ffee2c6-2d01-46be-adb9-398addc5b4ff").bytes_le
POWER = UUID("5d3e9a59-e9d5-4b00-a6bd-ff34ff516548").bytes_le
CHARGE = UUID("a7ad8041-b45a-4cae-87a3-eecbb468a9e1").bytes_le


def battery_status():
    raw = (c.c_ubyte * 12)()
    if not c.windll.kernel32.GetSystemPowerStatus(c.byref(raw)):
        return None, None
    return (raw[2] if raw[2] <= 100 and not raw[1] & 128 else None,
            bool(raw[0]) if raw[0] <= 1 else None)


class SystemHudMonitor:
    def __init__(self, bus, settings):
        self.bus, self.settings = bus, settings
        self.previous = {}
        self.handles = []
        self.commands = Queue()
        self.thread = None

    def attach(self, hwnd):
        self.unregister()
        register = c.windll.user32.RegisterPowerSettingNotification
        register.restype = c.c_void_p
        for key in (BRIGHTNESS, POWER, CHARGE):
            handle = register(c.c_void_p(hwnd), c.create_string_buffer(key), 0)
            if handle:
                self.handles.append(handle)
        if not self.thread:
            self.battery(*battery_status())
            self.unsubscribe = self.bus.subscribe("settings.changed", self.changed)
            self.thread = Thread(target=self.run, name="System HUD", daemon=True)
            self.thread.start()

    def changed(self, event):
        if event["key"].startswith("island.hud_"):
            self.commands.put(("refresh", None))

    def unregister(self):
        for handle in self.handles:
            c.windll.user32.UnregisterPowerSettingNotification(c.c_void_p(handle))
        self.handles.clear()

    def close(self):
        self.unregister()
        if self.thread:
            self.unsubscribe()
            self.commands.put(None)
            self.thread.join(3)
            self.thread = None

    def power_event(self, code, address):
        if code == 0x8013 and address:
            key = c.string_at(address, 16)
            if key == BRIGHTNESS:
                if c.c_uint.from_address(address+16).value == 4:
                    value = c.c_uint.from_address(address+20).value
                    if value <= 100:
                        self.sample("brightness", value)
                return
        self.battery(*battery_status())

    def battery(self, level, ac):
        old = self.previous.get("battery")
        self.previous["battery"] = (level, ac)
        self.bus.publish("power.source", ac)
        if old is None or level is None or not self.settings.get("island.hud_battery"):
            return
        if (old[1] != ac or (old[0] is not None and old[0] > 20 >= level and not ac)):
            self.bus.publish("hud.battery", dict(value=level, ac=ac))

    def sample(self, kind, value, muted=False):
        if value is None:
            return
        old = self.previous.get(kind)
        self.previous[kind] = (value, muted)
        if old is not None and old != (value, muted) and self.settings.get("island.hud_"+kind):
            self.bus.publish("hud."+kind, dict(value=value, muted=muted))

    def adjust(self, kind, value):
        self.commands.put((kind, min(100, max(0, int(value)))))

    def run(self):
        from backend.workers.media_devices import open_endpoint, endpoint_value, brightness, ole
        from contextlib import ExitStack
        from time import monotonic
        handles = ExitStack()
        endpoint = None
        initialized = ole.CoInitializeEx(None, 0) >= 0
        try:
            action, value = "refresh", None
            while True:
                enabled = self.settings.get("island.hud_volume")
                if action == "brightness":
                    try:
                        self.sample("brightness", brightness(value))
                    except OSError:
                        pass
                if enabled or action in ("volume", "delta"):
                    try:
                        # Reuse the apartment-local endpoint between idle reads.
                        # Refresh periodically for default-device changes and before writes.
                        if endpoint is None or action != "read" or monotonic() >= expires:
                            handles.close()
                            endpoint = open_endpoint(handles)
                            expires = monotonic() + 15
                        if action == "delta":
                            current, _ = endpoint_value(endpoint, "read", None)
                            action, value = "volume", min(100, max(0, current+value))
                        self.sample("volume", *endpoint_value(endpoint, action, value))
                    except OSError:
                        endpoint = None
                else:
                    handles.close()
                    endpoint = None
                    self.previous.pop("volume", None)
                try:
                    cmd = self.commands.get(timeout=.85 if enabled else None)
                    if cmd is None:
                        return
                    action, value = cmd
                except Empty:
                    action, value = "read", None
        finally:
            handles.close()
            if initialized:
                ole.CoUninitialize()
