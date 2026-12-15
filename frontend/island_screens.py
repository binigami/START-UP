"""Display discovery and event-driven secondary pill surfaces."""
from PySide6.QtCore import Qt, QTimer, QEvent, QObject
from PySide6.QtWidgets import QApplication, QLabel


def displays():
    return {f"Display {i} · {screen.name()}": screen
            for i, screen in enumerate(QApplication.screens(), 1)}


class Mirror(QLabel):
    def __init__(self, owner, screen):
        super().__init__(None, Qt.FramelessWindowHint | Qt.Tool | Qt.WindowStaysOnTopHint |
                         Qt.WindowDoesNotAcceptFocus)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setScaledContents(True)
        self.owner, self.target_screen = owner, screen

    def enterEvent(self, event):
        self.owner.choose(self.target_screen)


class Screens(QObject):
    def __init__(self, host):
        super().__init__(host)
        self.host = host
        self.mirrors = {}
        self.sync = QTimer(self, singleShot=True, interval=30)
        self.sync.timeout.connect(self.paint)
        app = QApplication.instance()
        self.signals = (app.screenAdded, app.screenRemoved, app.primaryScreenChanged)
        for signal in self.signals:
            signal.connect(self.refresh)
        host.installEventFilter(self)
        self.refresh()

    def refresh(self, *_):
        screens = displays()
        store = self.host.settings
        store.schema["island.monitor"]["options"] = ("Main display", "Every screen", *screens)
        name = store.get("island.monitor")
        self.choose(screens.get(name, QApplication.primaryScreen()))

    def choose(self, primary):
        if primary is None:
            return
        host = self.host
        host.screen_changed(primary)
        targets = set(QApplication.screens()) - {primary} if host.settings.get("island.monitor") == "Every screen" else set()
        for screen in set(self.mirrors) - targets:
            mirror = self.mirrors.pop(screen)
            mirror.hide()
            mirror.deleteLater()
        for screen in targets - set(self.mirrors):
            self.mirrors[screen] = Mirror(self, screen)
        if targets:
            self.sync.start()

    def eventFilter(self, obj, event):
        if self.mirrors and event.type() in (QEvent.UpdateRequest, QEvent.Move, QEvent.Show, QEvent.Hide):
            if not self.sync.isActive():
                self.sync.start()
        return False

    def paint(self):
        if not self.mirrors:
            return
        host = self.host
        image = host.grab() if host.isVisible() else None
        for screen, mirror in self.mirrors.items():
            if image:
                mirror.setGeometry(host.target(host.machine.active[0], screen))
                mirror.setPixmap(image)
            mirror.setVisible(bool(image))

    def close(self):
        self.sync.stop()
        self.host.removeEventFilter(self)
        for signal in self.signals:
            signal.disconnect(self.refresh)
        for mirror in self.mirrors.values():
            mirror.close()
            mirror.deleteLater()
        self.mirrors.clear()
