"""Debug mask with 190x30 size (rest state)"""
import sys
sys.path.insert(0, r"D:\Projects\First Startup")

from PySide6.QtCore import QPoint, QRect, Qt
from PySide6.QtWidgets import QApplication, QWidget
from PySide6.QtGui import QPainterPath, QRegion

app = QApplication.instance() or QApplication([])

class TestWidget(QWidget):
    def __init__(self):
        super().__init__(None, Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.Tool | Qt.WindowDoesNotAcceptFocus)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setAttribute(Qt.WA_ShowWithoutActivating)
        self.setFixedSize(190, 30)  # rest size
        self.setWindowTitle('Test Pill')

    def resizeEvent(self, event):
        super().resizeEvent(event)
        radius = min(22, self.height() / 2)
        path = QPainterPath()
        path.addRoundedRect(self.rect().adjusted(-1, -1, 1, 1), radius, radius)
        self.setMask(QRegion(path.toFillPolygon().toPolygon()))

w = TestWidget()
w.show()

point95_0 = QPoint(95, 0)
point0_0 = QPoint(0, 0)

print(f'mask().contains(QPoint(95, 0)) = {w.mask().contains(point95_0)}')
print(f'mask().contains(QPoint(0, 0)) = {w.mask().contains(point0_0)}')
print(f'widget width: {w.width()}, height: {w.height()}')
print(f'mask rect: {w.mask().boundingRect()}')
