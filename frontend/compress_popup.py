"""Shared, confirmation-only compression picker for all desktop shells."""
from math import ceil
from pathlib import Path
from threading import Thread

from PySide6.QtCore import QPoint, Qt, Signal
from PySide6.QtWidgets import QApplication, QDialog, QHBoxLayout, QSlider, QVBoxLayout

from frontend.shelf_widgets import _btn, _lab
from frontend.theme_tokens import ThemeTokens as T


def size_label(value: int) -> str:
    return f"{value/1e6:.2f} MB" if value >= 10000 else f"{value/1000:.2f} KB"


class CompressPopup(QDialog):
    measured = Signal(object, str)

    def __init__(self, host, anchor, paths):
        super().__init__(anchor,Qt.Tool|Qt.FramelessWindowHint|Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setWindowTitle("Compress")
        self.setObjectName("compression")
        self.setStyleSheet(f"QDialog#compression{{background:{T.SURFACE_GLASS.name()};border:1px solid {T.BORDER_SUBTLE.name()}}}"
                           "QLabel{background:transparent;border:none}")
        self.host, self.anchor = host, anchor
        self.pending = list(map(Path,paths))
        self.file = self.pending.pop(0)
        self.bounds = None
        self.setFixedSize(408,258)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(20,16,20,16)
        layout.setSpacing(7)
        self.name = _lab("",15,True)
        self.name.setTextFormat(Qt.PlainText)
        self.name.setText(self.name.fontMetrics().elidedText(self.file.name,Qt.ElideMiddle,360))
        self.name.setToolTip(str(self.file))
        self.original = _lab("Checking file…",12,False,T.TEXT_MUTED)
        self.window_label = _lab("Estimating safe window…",13,True)
        self.hint = _lab("",12,False,T.TEXT_MUTED)
        self.target = _lab("",14,True,T.ACCENT_CYAN)
        self.slider = QSlider(Qt.Horizontal)
        self.slider.setAccessibleName("Target size")
        self.slider.setStyleSheet(f"""
QSlider::groove:horizontal {{height:6px;border-radius:3px;background:{T.SURFACE_BASE.name()}}}
QSlider::sub-page:horizontal {{background:{T.ACCENT_CYAN.name()};border-radius:3px}}
QSlider::handle:horizontal {{background:{T.TEXT_PRIMARY.name()};border:2px solid {T.ACCENT_CYAN.name()};
width:12px;margin:-5px 0;border-radius:8px}}
QSlider::handle:horizontal:hover {{background:{T.ACCENT_CYAN.name()}}}
""")
        self.slider.setEnabled(False)
        self.slider.setFixedHeight(26)
        self.slider.valueChanged.connect(self.refresh)
        for widget in (self.name,self.original,self.window_label,self.hint,self.slider,self.target):
            layout.addWidget(widget)
        buttons = QHBoxLayout()
        self.cancel = _btn("Cancel")
        self.confirm = _btn("Compress",primary=True,symbol="compress")
        self.confirm.setEnabled(False)
        self.cancel.setAutoDefault(False)
        self.cancel.clicked.connect(self.reject)
        self.confirm.clicked.connect(self.submit)
        buttons.addWidget(self.cancel)
        buttons.addWidget(self.confirm)
        layout.addLayout(buttons)
        self.measured.connect(self.ready,Qt.QueuedConnection)
        self.finished.connect(self.finish)

    def begin(self):
        from frontend.dock_orb import bounded
        anchor = self.anchor
        area = (QApplication.screenAt(anchor.geometry().center()) or anchor.screen()).availableGeometry()
        point = anchor.pos()+QPoint(0,anchor.height()+8)
        if anchor is self.host:
            point.setX(anchor.geometry().center().x()-self.width()//2)
            if point.y()+self.height()>area.bottom():
                point.setY(anchor.y()-self.height()-8)
        else:
            point = anchor.pos()+QPoint(anchor.width()+8,0)
            if point.x()+self.width()>area.right():
                point.setX(anchor.x()-self.width()-8)
        self.move(bounded(point,self.size(),area))
        self.show()
        self.raise_()
        self.activateWindow()
        Thread(target=self.inspect,args=(self.host.service,self.file),daemon=True).start()

    def inspect(self,service,path):
        try:
            result,error = service.estimate_safe_compression_range(path),""
        except Exception as exc:
            result,error = None,str(exc)
        try:
            self.measured.emit(result,error)
        except RuntimeError:
            pass  # Closed while the isolated probe was running.

    def ready(self,bounds,error):
        if not bounds:
            self.original.setText("Size check failed")
            self.window_label.setText(self.window_label.fontMetrics().elidedText(error,Qt.ElideRight,355))
            return
        self.bounds = bounds
        self.low = round(bounds["safe_min_mb"]*1e6)
        self.high = round(bounds["original_mb"]*1e6)
        recommended = round(bounds["recommended_mb"]*1e6)
        self.original.setText("Original size   "+size_label(self.high))
        self.window_label.setText(f"Safe window   {size_label(self.low)} – {size_label(self.high)}")
        self.hint.setText("Already near safe minimum size" if self.low >= self.high*.96
                          else "Preserves text & image quality")
        self.step = max(1,ceil(self.high/2_147_483_647))
        self.slider.setRange(self.low//self.step,ceil(self.high/self.step))
        self.slider.setValue(round(recommended/self.step))
        self.slider.setEnabled(self.low<self.high)
        self.refresh()
        self.confirm.setEnabled(True)
        self.confirm.setDefault(True)

    def target_bytes(self):
        return min(self.high,max(self.low,self.slider.value()*self.step))

    def refresh(self):
        value = self.target_bytes()
        pct = round(100*(self.high-value)/self.high)
        self.target.setText(f"Target size   {size_label(value)}     {(-pct):d}%")
        self.target.setToolTip(f"{value:,} bytes")

    def submit(self):
        if not self.bounds or not self.confirm.isEnabled():
            return
        self.confirm.setEnabled(False)
        try:
            self.host.service.compress_file(self.file,target_mb=self.target_bytes()/1e6)
        except (OSError,ValueError) as exc:
            self.hint.setText(str(exc))
            return
        self.accept()

    def finish(self,result):
        self.host.compress_popup = None
        if result==QDialog.Accepted and self.pending:
            open_picker(self.host,self.anchor,self.pending)
        elif result!=QDialog.Accepted and not self.host.underMouse():
            self.host.schedule_collapse()


def open_picker(host,anchor,paths):
    if host.compress_popup:
        host.compress_popup.raise_()
        host.compress_popup.activateWindow()
        return
    if not paths:
        return
    host.auto_close_timer.stop()
    host.orb.wheel.inactivity_timer.stop()
    host.compress_popup = CompressPopup(host,anchor,paths)
    host.compress_popup.begin()
