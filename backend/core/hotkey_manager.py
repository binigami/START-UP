"""Dispatch registered global shortcuts on a sleeping Win32 message loop."""
import ctypes
from ctypes import wintypes
import logging
from threading import Event, Thread

user32 = ctypes.windll.user32
WM_HOTKEY = 0x0312
WM_QUIT = 0x0012


class HotkeyManager:
    def __init__(self, bindings):
        self.bindings = tuple(bindings)
        self.ready = Event()
        self.status = {}
        self.thread = Thread(target=self._run, name="Global hotkeys", daemon=True)

    def start(self):
        self.thread.start()
        self.ready.wait()

    def _run(self):
        self.thread_id = ctypes.windll.kernel32.GetCurrentThreadId()
        msg = wintypes.MSG()
        user32.PeekMessageW(ctypes.byref(msg), None, 0, 0, 0)
        registered = {}
        try:
            for idx, (modifiers, vk, callback) in enumerate(self.bindings, 1):
                # Build the label from the modifier bits so Alt+Shift combos read correctly.
                name = "+".join([n for bit, n in ((2, "Ctrl"), (1, "Alt"), (4, "Shift")) if modifiers & bit] + [chr(vk)])
                self.status[name] = bool(user32.RegisterHotKey(None, idx, modifiers | 0x4000, vk))
                if self.status[name]:
                    registered[idx] = callback
                else:
                    logging.warning("Global shortcut unavailable (VK %d)", vk)
            self.ready.set()
            while user32.GetMessageW(ctypes.byref(msg), None, 0, 0) > 0:
                if msg.message == WM_HOTKEY and msg.wParam in registered:
                    try:
                        registered[msg.wParam]()
                    except Exception:
                        logging.exception("Global hotkey callback failed")
        finally:
            self.ready.set()
            for idx in registered:
                user32.UnregisterHotKey(None, idx)

    def close(self):
        if self.thread.is_alive():
            user32.PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0)
            self.thread.join()
