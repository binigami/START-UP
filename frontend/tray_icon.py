"""Tray actions for visibility, status, restart and shutdown."""
from PySide6.QtCore import Qt
from PySide6.QtGui import QIcon, QPainter, QPixmap
from PySide6.QtWidgets import QSystemTrayIcon
from frontend.themes import CYAN, GLASS


class TrayIcon(QSystemTrayIcon):
    def __init__(self, window, app, restart):
        pixmap = QPixmap(32, 32)
        pixmap.fill(Qt.transparent)
        painter = QPainter(pixmap)
        painter.setRenderHint(QPainter.Antialiasing)
        painter.setBrush(GLASS)
        painter.setPen(CYAN)
        painter.drawRoundedRect(1, 8, 30, 16, 8, 8)
        painter.end()
        super().__init__(QIcon(pixmap), app)
        self.setToolTip("First Startup")
        self.window = window
        self.restart_app = restart
        self.menu = None
        self.activated.connect(self.open_menu)
        self.show()

    def open_menu(self, reason):
        if reason != self.ActivationReason.Context:
            return
        from PySide6.QtGui import QCursor
        if self.menu is None:
            self.build_menu()
        self.menu.popup(QCursor.pos())

    def build_menu(self):
        from PySide6.QtWidgets import QMenu
        window = self.window
        self.menu = QMenu()
        for label, callback in (("Rest", window.rest), ("Peek Card", lambda: window.preview("media")),
                                ("Expanded Drawer", window.drawer),
                                ("Drop Actions", lambda: window.machine.navigate("drop_action")),
                                ("Reset Position", window.reposition)):
            action = self.menu.addAction(label)
            action.triggered.connect(lambda checked=False, fn=callback: (window.reveal(), fn()))
        self.menu.addSeparator()
        for label, callback in (("Show/Hide Pill   Ctrl+Alt+Shift+P", window.toggle),
                                ("Memory & Status", self.status),
                                ("Restart", self.restart_app), ("Quit", self.parent().quit)):
            self.menu.addAction(label).triggered.connect(callback)

    def status(self):
        # Use the Windows counter directly so querying status leaves the shell lightweight.
        import ctypes
        from ctypes import wintypes

        class ProcessMemoryCounters(ctypes.Structure):
            _fields_ = [("size", wintypes.DWORD), ("faults", wintypes.DWORD),
                        ("peak_working_set", ctypes.c_size_t), ("working_set", ctypes.c_size_t),
                        ("quota_and_pagefile", ctypes.c_size_t * 6)]

        counters = ProcessMemoryCounters()
        counters.size = ctypes.sizeof(counters)
        ok = ctypes.windll.psapi.GetProcessMemoryInfo(
            wintypes.HANDLE(-1), ctypes.byref(counters), counters.size)
        if not ok:
            self.showMessage("First Startup", "Working set unavailable")
            return
        rss = counters.working_set / 1e6
        self.showMessage("First Startup", f"Pill running | {rss:.1f} MB RSS")
