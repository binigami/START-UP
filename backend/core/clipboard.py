"""Read and write native Windows clipboard formats without a message pump."""
import ctypes as c
from ctypes import wintypes as w
import struct

user = c.windll.user32
kernel = c.windll.kernel32
shell = c.windll.shell32


def bind(dll, name, result, *args):
    fn = getattr(dll, name)
    fn.restype = result
    fn.argtypes = args
    return fn


sequence = bind(user, "GetClipboardSequenceNumber", w.DWORD)
_open = bind(user, "OpenClipboard", w.BOOL, w.HWND)
_get = bind(user, "GetClipboardData", w.HANDLE, w.UINT)
_put = bind(user, "SetClipboardData", w.HANDLE, w.UINT, w.HANDLE)
_alloc = bind(kernel, "GlobalAlloc", w.HANDLE, w.UINT, c.c_size_t)
_free = bind(kernel, "GlobalFree", w.HANDLE, w.HANDLE)
_lock = bind(kernel, "GlobalLock", c.c_void_p, w.HANDLE)
_unlock = bind(kernel, "GlobalUnlock", w.BOOL, w.HANDLE)
_size = bind(kernel, "GlobalSize", c.c_size_t, w.HANDLE)
_query = bind(shell, "DragQueryFileW", w.UINT, w.HANDLE, w.UINT, w.LPWSTR, w.UINT)
_window = bind(user, "CreateWindowExW", w.HWND, w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD,
               c.c_int, c.c_int, c.c_int, c.c_int, w.HWND, w.HMENU, w.HINSTANCE, c.c_void_p)
_destroy = bind(user, "DestroyWindow", w.BOOL, w.HWND)


def eligible(text, protect=True):
    import re
    value = text.strip()
    if not value or len(value) > 8192:
        return False
    return not protect or not re.search(
        r"(?i)\b(password|passcode|otp|secret|bearer|api[_ -]?key|access_token|verification code)\b"
        r"|-----BEGIN .*PRIVATE KEY|^(\d[ -]?){4,19}$|^(sk-|ghp_|github_pat_|AKIA)"
        r"|://[^/ ]+:[^/ ]+@|^[a-z0-9_+/=-]{32,}$", value)


def _acquire(owner):
    """Allow a competing clipboard viewer to finish after a change notification."""
    if _open(owner):
        return True
    from time import sleep
    for delay in (.004, .008, .016, .032):
        sleep(delay)
        if _open(owner):
            return True
    return False


def read():
    if not _acquire(None):
        return None
    try:
        for marker in ("ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "Clipboard Viewer Ignore"):
            fmt = user.RegisterClipboardFormatW(marker)
            if user.IsClipboardFormatAvailable(fmt):
                return "", ()
        if handle := _get(15):
            paths = []
            for index in range(_query(handle, 0xffffffff, None, 0)):
                buf = c.create_unicode_buffer(_query(handle, index, None, 0) + 1)
                _query(handle, index, buf, len(buf))
                paths.append(buf.value)
            return "file", tuple(paths)
        if handle := _get(13):
            if address := _lock(handle):
                try:
                    text = c.wstring_at(address, _size(handle) // 2).split("\0", 1)[0]
                    return ("url" if text.startswith(("http://", "https://")) else "text",
                            (text,) if text else ())
                finally:
                    _unlock(handle)
        return "", ()
    finally:
        user.CloseClipboard()


def copy_file(path):
    data = struct.pack("<IiiII", 20, 0, 0, 0, 1) + (str(path) + "\0\0").encode("utf-16le")
    return _write(15, data)


def copy_text(text):
    return _write(13, (text + "\0").encode("utf-16le"))


def _write(fmt, data):
    owner = _window(0, "STATIC", "", 0, 0, 0, 0, 0, -3, None, None, None)
    if not owner:
        return False
    try:
        if not _acquire(owner):
            return False
        try:
            handle = _alloc(2, len(data))
            if not handle:
                return False
            try:
                ptr = _lock(handle)
                if not ptr:
                    return False
                c.memmove(ptr, data, len(data))
                _unlock(handle)
                if user.EmptyClipboard() and _put(fmt, handle):
                    handle = None  # Ownership passes to Windows.
                    return True
                return False
            finally:
                if handle:
                    _free(handle)
        finally:
            user.CloseClipboard()
    finally:
        _destroy(owner)
