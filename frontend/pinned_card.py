"""Temporary draggable reference overlay."""
from PySide6.QtCore import Qt
from PySide6.QtWidgets import QApplication, QWidget, QLabel, QVBoxLayout, QHBoxLayout
from frontend.shelf_widgets import _btn


class PinnedCard(QWidget):
    def __init__(self, image):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_DeleteOnClose)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setObjectName("reference")
        from frontend.shelf_widgets import _lab
        self.image = image
        self.anchor = None
        layout = QVBoxLayout(self)
        header = QHBoxLayout()
        self.copy = _btn("Copy", symbol="copy")
        self.copy.clicked.connect(self.copy_image)
        self.dismiss = _btn("Close", symbol="close", compact=True)
        self.dismiss.clicked.connect(self.close)
        layout.setContentsMargins(12, 10, 12, 12)
        layout.setSpacing(8)
        header.setSpacing(8)
        header.addWidget(_lab("Pinned reference", 13, True))
        header.addStretch()
        header.addWidget(self.copy)
        header.addWidget(self.dismiss)
        layout.addLayout(header)
        preview = QLabel()
        preview.setAttribute(Qt.WA_TransparentForMouseEvents)
        preview.setAlignment(Qt.AlignCenter)
        preview.setPixmap(image.scaled(720, 520, Qt.KeepAspectRatio, Qt.SmoothTransformation)
                          if image.width() > 720 or image.height() > 520 else image)
        layout.addWidget(preview)
        self.setFixedSize(layout.sizeHint())
        self.dismiss.hide()

    def paintEvent(self, event):
        from PySide6.QtGui import QPainter
        from frontend.themes import GLASS
        from frontend.card_renderer import rounded
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        rounded(p, self.rect(), 18, GLASS)
        p.end()

    def copy_image(self):
        QApplication.clipboard().setPixmap(self.image)

    def enterEvent(self, event):
        self.dismiss.show()

    def leaveEvent(self, event):
        self.dismiss.hide()

    def mousePressEvent(self, event):
        if event.button() == Qt.LeftButton:
            self.anchor = event.globalPosition().toPoint() - self.pos()

    def mouseMoveEvent(self, event):
        if self.anchor is not None and event.buttons() & Qt.LeftButton:
            self.move(event.globalPosition().toPoint() - self.anchor)

    def wheelEvent(self, event):
        opacity = self.windowOpacity() + event.angleDelta().y()/1200
        self.setWindowOpacity(min(1, max(90/255, opacity)))
