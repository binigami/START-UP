"""Read native accessibility flags and manage the per-user startup entry."""
import ctypes as c
import winreg
from backend.core.paths import ROOT_DIR, ensure_safe_write_path


def get_windows_text_scale():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Microsoft\Accessibility") as k:
            return max(100, min(225, int(winreg.QueryValueEx(k, "TextScaleFactor")[0])))
    except (OSError, TypeError, ValueError):
        return 100


def is_windows_high_contrast():
    class HighContrast(c.Structure):
        _fields_ = [("size", c.c_uint), ("flags", c.c_uint), ("scheme", c.c_void_p)]
    info = HighContrast(c.sizeof(HighContrast))
    return bool(c.windll.user32.SystemParametersInfoW(0x42, info.size, c.byref(info), 0)
                and info.flags & 1)


def is_windows_reduce_motion():
    enabled = c.c_int(1)
    return bool(c.windll.user32.SystemParametersInfoW(0x1042, 0, c.byref(enabled), 0)
                and not enabled.value)


RUN = r"Software\Microsoft\Windows\CurrentVersion\Run"


def set_windows_startup(enabled):
    launcher = ensure_safe_write_path(ROOT_DIR / "start_app.bat")
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, RUN, 0, winreg.KEY_SET_VALUE) as run:
        if enabled:
            winreg.SetValueEx(run, "First Startup", 0, winreg.REG_SZ, f'"{launcher}"')
        else:
            try:
                winreg.DeleteValue(run, "First Startup")
            except FileNotFoundError:
                pass


def preferences(store):
    def flag(key, native):
        value = store.get(key)
        return native() if value == "Same as Windows" else value == "On"

    size = store.get("a11y.text_size")
    scale = {"Default": 1., "Large": 1.15, "Extra large": 1.30}.get(size)
    return (scale or get_windows_text_scale()/100,
            flag("a11y.higher_contrast", is_windows_high_contrast),
            flag("a11y.reduce_motion", is_windows_reduce_motion))
