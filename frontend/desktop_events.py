"""Wake the island for foreground changes, resizing and minute boundaries."""
import ctypes as c
from ctypes import wintypes as wt
from time import time
from PySide6.QtCore import QObject, QTimer, Signal, Qt

user = c.windll.user32
HookProc = c.WINFUNCTYPE(None, wt.HANDLE, wt.DWORD, wt.HWND, c.c_long, c.c_long, wt.DWORD, wt.DWORD)
user.SetWinEventHook.restype = wt.HANDLE
user.GetForegroundWindow.restype = wt.HWND


class DesktopEvents(QObject):
    changed = Signal()

    def __init__(self, window):
        super().__init__(window)
        self.window = window
        self.flush = QTimer(self, singleShot=True, interval=60)
        self.flush.timeout.connect(window.check_visibility)
        self.changed.connect(self.flush.start, Qt.QueuedConnection)
        self.callback = HookProc(self.notify)
        self.hooks = [user.SetWinEventHook(event, event, None, self.callback, 0, 0, 2)
                      for event in (3, 0x800B, 0x17)]
        self.minute = QTimer(self, singleShot=True)
        self.minute.setTimerType(Qt.PreciseTimer)
        self.minute.timeout.connect(self.tick)
        self.tick()

    def tick(self):
        self.window.check_visibility()
        self.minute.stop()
        if self.window.orb_rest():
            return
        self.minute.start(60010-int(time()*1000)%60000)

    def notify(self, hook, event, hwnd, obj, child, thread, stamp):
        if event != 0x800B or (not obj and hwnd == user.GetForegroundWindow()):
            self.changed.emit()

    def stop(self):
        self.minute.stop()
        self.flush.stop()
        for hook in self.hooks:
            if hook:
                user.UnhookWinEvent(wt.HANDLE(hook))
        self.hooks.clear()
