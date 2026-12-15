"""Sample the foreground window and shell notification state."""
import ctypes
from ctypes import wintypes

user32 = ctypes.windll.user32
user32.GetForegroundWindow.restype = wintypes.HWND
user32.GetWindowTextW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
query_notification_state = ctypes.windll.shell32.SHQueryUserNotificationState
query_notification_state.argtypes = [ctypes.POINTER(ctypes.c_int)]
QUNS_BUSY = 2
QUNS_RUNNING_D3D_FULL_SCREEN = 3


class MonitorInfo(ctypes.Structure):
    _fields_ = [("size", wintypes.DWORD), ("monitor", wintypes.RECT),
                ("work", wintypes.RECT), ("flags", wintypes.DWORD)]


user32.MonitorFromWindow.argtypes = [wintypes.HWND, wintypes.DWORD]
user32.MonitorFromWindow.restype = wintypes.HANDLE
user32.GetMonitorInfoW.argtypes = [wintypes.HANDLE, ctypes.POINTER(MonitorInfo)]
user32.GetWindowRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
user32.GetClassNameW.argtypes = [wintypes.HWND, wintypes.LPWSTR, ctypes.c_int]
user32.GetWindowLongW.argtypes = [wintypes.HWND, ctypes.c_int]


def foreground_window():
    hwnd = user32.GetForegroundWindow()
    title = ctypes.create_unicode_buffer(1024)
    if hwnd:
        user32.GetWindowTextW(hwnd, title, len(title))
    return hwnd, title.value


def is_fullscreen():
    state = ctypes.c_int()
    if (query_notification_state(ctypes.byref(state)) == 0
            and state.value in (QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN)):
        return True
    # Borderless players can cover a monitor while shell notifications remain enabled.
    hwnd = user32.GetForegroundWindow()
    if not hwnd or user32.GetWindowLongW(hwnd, -16) & 0x00C00000:
        return False
    name = ctypes.create_unicode_buffer(128)
    user32.GetClassNameW(hwnd, name, len(name))
    # Exclude lock screen / login screen windows that cover the entire display.
    if name.value in ("Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd",
                      "Windows.UI.Core.CoreWindow"):
        return False
    rect = wintypes.RECT()
    info = MonitorInfo(size=ctypes.sizeof(MonitorInfo))
    monitor = user32.MonitorFromWindow(hwnd, 0)
    if not (monitor and user32.GetMonitorInfoW(monitor, ctypes.byref(info))
            and user32.GetWindowRect(hwnd, ctypes.byref(rect))):
        return False
    screen = info.monitor
    return (rect.left <= screen.left and rect.top <= screen.top and
            rect.right >= screen.right and rect.bottom >= screen.bottom)


def maximized():
    hwnd = user32.GetForegroundWindow()
    return bool(hwnd and user32.IsZoomed(wintypes.HWND(hwnd)))
