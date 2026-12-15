"""Windows endpoint and primary display controls. Called on one COM thread."""
import ctypes as c
from contextlib import ExitStack
from uuid import UUID

P, I, F, ref = c.c_void_p, c.c_long, c.c_float, c.byref
ole = c.windll.ole32
automation = c.windll.oleaut32
automation.SysAllocString.restype = P
automation.SysAllocString.argtypes = [c.c_wchar_p]


def guid(value):
    return c.create_string_buffer(UUID(value).bytes_le)


def check(hr):
    if hr < 0:
        raise OSError(hex(hr & 0xffffffff))


def call(obj, index, *args):
    table = c.cast(obj, c.POINTER(c.POINTER(P))).contents
    signature = c.WINFUNCTYPE(I, P, *(type(a) if isinstance(a, c._SimpleCData) else P for a in args))
    result = signature(table[index])(obj, *args)
    if index != 2:
        check(result)


def pointer(stack):
    obj = P()
    stack.callback(lambda: call(obj, 2) if obj else None)
    return obj


def create(stack, cls, iid):
    obj = pointer(stack)
    check(ole.CoCreateInstance(guid(cls), None, 1, guid(iid), ref(obj)))
    return obj


def audio(action, value):
    with ExitStack() as stack:
        return endpoint_value(open_endpoint(stack), action, value)


def open_endpoint(stack):
    enum = create(stack, "BCDE0395-E52F-467C-8E3D-C4579291692E",
                  "A95664D2-9614-4F35-A746-DE8DB63617E6")
    device, volume = pointer(stack), pointer(stack)
    call(enum, 4, I(0), I(1), ref(device))
    call(device, 3, guid("5CDF2C82-841E-4546-9722-0CF74078229A"), I(23), None, ref(volume))
    return volume


def endpoint_value(volume, action, value):
    scalar, muted = F(), I()
    if action == "volume":
        call(volume, 7, F(value/100), None)
    elif action == "mute":
        call(volume, 15, ref(muted))
        call(volume, 14, I(not muted.value), None)
    call(volume, 9, ref(scalar))
    call(volume, 15, ref(muted))
    return round(100*scalar.value), bool(muted.value)


class Variant(c.Structure):
    _fields_ = [("vt", c.c_ushort), ("reserved", c.c_ushort*3), ("data", P), ("extra", P)]


class Display(c.Structure):
    _fields_ = [("size", I), ("name", c.c_wchar*32), ("description", c.c_wchar*128),
                ("flags", I), ("identity", c.c_wchar*128), ("key", c.c_wchar*128)]


def primary_display():
    enum = c.windll.user32.EnumDisplayDevicesW
    adapter, monitor = Display(c.sizeof(Display)), Display(c.sizeof(Display))
    index = 0
    while enum(None, index, ref(adapter), 0):
        if adapter.flags & 4 and enum(adapter.name, 0, ref(monitor), 1):
            parts = monitor.identity.split("#")
            if len(parts) >= 3:
                return ("DISPLAY\\" + parts[1] + "\\" + parts[2]).casefold()
        index += 1
    raise OSError("Primary display identity unavailable")


def wmi(value):
    with ExitStack() as stack:
        def string(text):
            ptr = P(automation.SysAllocString(text))
            stack.callback(automation.SysFreeString, ptr)
            return ptr

        locator = create(stack, "4590F811-1D3A-11D0-891F-00AA004B2E24",
                         "DC12A687-737F-11CF-884D-00AA004B2E24")
        svc = pointer(stack)
        call(locator, 3, string(r"ROOT\WMI"), None, None, None, I(0), None, None, ref(svc))
        check(ole.CoSetProxyBlanket(svc, 10, 0, None, 3, 3, None, 0))

        def first(name):
            rows, item = pointer(stack), pointer(stack)
            query = string("SELECT * FROM "+name+" WHERE Active=TRUE")
            call(svc, 20, string("WQL"), query, I(48), None, ref(rows))
            count = I()
            call(rows, 4, I(1500), I(1), ref(item), ref(count))
            if not count.value:
                raise OSError("No internal brightness provider")
            return item

        def read(item, prop):
            out = Variant()
            call(item, 4, c.c_wchar_p(prop), I(0), ref(out), None, None)
            try:
                if out.vt == 8:
                    return c.wstring_at(out.data)
                if out.vt == 17:
                    return (out.data or 0) & 255
                raise OSError("Unexpected WMI property")
            finally:
                automation.VariantClear(ref(out))

        # A laptop panel must not be changed for an external primary display.
        monitor = first("WmiMonitorBrightness")
        identity = read(monitor, "InstanceName").casefold()
        if not identity.startswith(primary_display()+"_"):
            raise OSError("No WMI controls for this primary display")
        if value is not None:
            name = string("WmiMonitorBrightnessMethods")
            methods = first("WmiMonitorBrightnessMethods")
            if read(methods, "InstanceName").casefold() != identity:
                raise OSError("WMI panel changed")
            path = read(methods, "__RELPATH")
            cls, spec, params, result = (pointer(stack) for _ in range(4))
            method = string("WmiSetBrightness")
            call(svc, 6, name, I(0), None, ref(cls), None)
            call(cls, 19, method, I(0), ref(spec), None)
            call(spec, 15, I(0), ref(params))
            for field, vt, n in (("Timeout", 3, 0), ("Brightness", 17, value)):
                arg = Variant(vt=vt, data=n)
                call(params, 5, c.c_wchar_p(field), I(0), ref(arg), I(0))
            call(svc, 24, string(path), method, I(0), None, params, ref(result), None)
            monitor = first("WmiMonitorBrightness")
        return read(monitor, "CurrentBrightness")


class Monitor(c.Structure):
    _fields_ = [("handle", P), ("name", c.c_wchar*128)]


def ddc(value):
    api = c.windll.dxva2
    primary = c.windll.user32.MonitorFromWindow
    primary.restype = P
    handle = P(primary(None, 1))
    count = I()
    if not api.GetNumberOfPhysicalMonitorsFromHMONITOR(handle, ref(count)) or count.value != 1:
        raise OSError("No unique primary monitor")
    monitor = Monitor()
    if not api.GetPhysicalMonitorsFromHMONITOR(handle, 1, ref(monitor)):
        raise OSError("Monitor unavailable")
    panel = P(monitor.handle)
    try:
        low, current, high = I(), I(), I()
        if not api.GetMonitorBrightness(panel, ref(low), ref(current), ref(high)):
            raise OSError("DDC unavailable")
        span = high.value-low.value
        if span <= 0:
            raise OSError("Invalid brightness limits")
        if value is not None:
            if not api.SetMonitorBrightness(panel, low.value+round(span*value/100)):
                raise OSError("DDC write failed")
            return value
        return round(100*(current.value-low.value)/span)
    finally:
        api.DestroyPhysicalMonitor(panel)


def brightness(value):
    try:
        return wmi(value)
    except OSError:
        if value is not None:
            try:
                wmi(None)
            except OSError:
                return ddc(value)
            raise
        return ddc(None)


def devices(action, value, endpoint=audio, display=brightness):
    try:
        level, muted = endpoint(action, value)
    except Exception:
        level, muted = None, False
    try:
        light = display(value if action == "brightness" else None)
    except Exception:
        light = None
    return dict(volume=level, muted=muted, brightness=light,
                volume_supported=level is not None, brightness_supported=light is not None)
