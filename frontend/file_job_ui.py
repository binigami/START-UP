"""Own transient file controls and their deadlines on the Qt thread."""
from PySide6.QtCore import QObject, QTimer, Qt, QEvent, QPoint
from PySide6.QtWidgets import QFrame, QHBoxLayout, QLabel, QToolTip, QProgressBar, QVBoxLayout

from frontend.shelf_widgets import _btn


class FileJobUI(QObject):
    def __init__(self, host):
        super().__init__(host)
        self.host = host
        self.cancel = self.button(host)
        self.cancel.hide()
        self.popup = None
        self.failure = QTimer(self,singleShot=True,interval=3000)
        self.failure.timeout.connect(self.clear_error)
        self.current = None
        host.installEventFilter(self)
        host.preferences.connect(self.shell_changed)

    def shell_changed(self, change):
        if change["key"] not in ("island.enabled","dock.enabled"):
            return
        if self.current and self.current.status == "processing":
            self.receive(self.current)

    def button(self, parent):
        button = _btn("Cancel",symbol="close",compact=True)
        button.setParent(parent)
        button.clicked.connect(lambda: self.host.bus.publish("file.cancel",None))
        return button

    def eventFilter(self, obj, event):
        if event.type()==QEvent.Resize and obj is self.host:
            self.cancel.move(self.host.width()-52,round(self.host.height()*.64)-14)
        if self.popup and obj is self.host.orb:
            if event.type()==QEvent.Move:
                self.place()
            elif event.type()==QEvent.Hide:
                self.popup.hide()
            elif event.type()==QEvent.Show and self.current and self.current.status=="processing":
                self.show_dock(self.current)
        return False

    def place(self):
        from frontend.dock_orb import bounded
        orb = self.host.orb
        point = orb.pos()+QPoint(orb.width()+6,0)
        area = orb.screen().availableGeometry()
        if point.x()+self.popup.width()>area.right():
            point.setX(orb.x()-self.popup.width()-6)
        self.popup.move(bounded(point,self.popup.size(),area))

    def show_dock(self, card):
        if not self.popup:
            orb = self.host.orb
            self.popup = QFrame(orb,Qt.Tool|Qt.FramelessWindowHint|Qt.WindowStaysOnTopHint)
            self.popup.setAttribute(Qt.WA_ShowWithoutActivating)
            self.popup.setStyleSheet("QFrame{background:#111722;color:#e2e8f0;border-radius:12px}")
            self.popup.setFixedSize(244,48)
            layout = QHBoxLayout(self.popup)
            self.caption = QLabel()
            column = QVBoxLayout()
            column.setSpacing(3)
            column.addWidget(self.caption)
            self.track = QProgressBar()
            self.track.setFixedHeight(4)
            self.track.setTextVisible(False)
            self.track.setStyleSheet("QProgressBar{background:#283749;border:0;border-radius:2px}"
                                     "QProgressBar::chunk{background:#38bdf8;border-radius:2px}")
            column.addWidget(self.track)
            layout.addLayout(column,1)
            layout.addWidget(self.button(self.popup))
            orb.installEventFilter(self)
        self.track.setValue(card.progress or 0)
        self.caption.setText(f"{card.progress}%  {card.subtitle.split('...')[0]}")
        self.caption.setTextFormat(Qt.PlainText)
        self.place()
        self.popup.show()

    def receive(self, card):
        if card.status not in ("processing","complete","failed"):
            return False
        self.current = card
        self.failure.stop()
        self.host.auto_close_timer.stop()
        running = card.status=="processing"
        if running and self.host.settings.get("dock.enabled") and self.host.orb.isVisible():
            self.show_dock(card)
        elif self.popup:
            self.popup.hide()
        if card.status=="failed":
            self.failure.start()
        if self.host.orb_rest():
            if not running:
                # Complete a previously visible bar job even if the user switched shells.
                if self.host.machine.job:
                    self.host.machine.offer(card)
                    self.host.rest()
                orb = self.host.orb
                QToolTip.showText(orb.mapToGlobal(orb.rect().bottomLeft()),
                                  card.title+" "+card.subtitle,orb,orb.rect(),3000)
            return True
        self.host.machine.offer(card)
        if card.status=="complete" and not self.host.underMouse():
            self.host.schedule_collapse()
        return True

    def clear_error(self):
        if self.host.machine.job is self.current and self.current.status=="failed":
            self.host.rest()
        self.current = None

    def sync(self, card):
        running = bool(card and card.status=="processing")
        self.cancel.setVisible(running)
        if running:
            self.cancel.raise_()
        elif not card or card.status!="failed":
            self.failure.stop()
