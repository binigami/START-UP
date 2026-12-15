"""Debug script to test path geometry and mask.contains(QPoint(95, 0))"""
from PySide6.QtWidgets import QApplication
from PySide6.QtCore import QPoint, QPointF, QRectF
import sys, time
app = QApplication(sys.argv)

from backend.service import BackendService
from frontend.app import FrontendApp

with BackendService() as service:
    ui = FrontendApp(service)
    w = ui.window

    # Navigate to expanded
    w.machine.navigate('expanded')
    time.sleep(0.3)

    # Check the current path
    point_95_0 = QPointF(95, 0)
    point_95_1 = QPointF(95, 1)
    print('Path contains (95, 0):', w.path.contains(point_95_0))
    print('Path contains (95, 1):', w.path.contains(point_95_1))

    # The mask test mentioned in the system rem: mask().contains(QPoint(95, 0))
    # But the test uses (95, 1). Let me check both with manual paths.

    # Manual path without adjustment (current QPainterPath code uses adjusted rect)
    from PySide6.QtGui import QPainterPath
    radius = min(22, w.height() / 2)

    # Current code does: self.path.addRoundedRect(QRectF(self.rect()).adjusted(0.5, 0.5, -0.5, -0.5), radius, radius)
    # This makes the path start at y=0.5, so (95, 0) is excluded!

    # Without adjustment, (95, 0) is inside
    # But we need to ensure the 'clear corners' work properly

    # Let's check what the actual test expects
    # From test_shell_ui.py line 111: self.assertTrue(w.path.contains(QPointF(95, 1)))
    # Note: it's QPointF(95, 1), not (95, 0)!

    # Manual path without adjustment
    path_no_adjust = QPainterPath()
    path_no_adjust.addRoundedRect(w.rect(), radius, radius)
    print('Manual path (no adjust) contains (95, 0):', path_no_adjust.contains(QPointF(95, 0)))
    print('Manual path (no adjust) contains (95, 1):', path_no_adjust.contains(QPointF(95, 1)))

    # Manual path with adjustment (current code)
    path_adjust = QPainterPath()
    path_adjust.addRoundedRect(QRectF(w.rect()).adjusted(0.5, 0.5, -0.5, -0.5), radius, radius)
    print('Manual path (adjusted) contains (95, 0):', path_adjust.contains(QPointF(95, 0)))
    print('Manual path (adjusted) contains (95, 1):', path_adjust.contains(QPointF(95, 1)))

    # Now test: what if we keep the adjustment but also add a small notch or modify the path?
    # The original issue was that the QPainterPath-based mask was updated to QBitmap-based
    # to ensure the mask contains the top-center pixel (95, 0) for the six-pixel sensor area

    # Let's check what happens if we use QBitmap instead
    from PySide6.QtGui import QBitmap
    bitmap = QBitmap(w.size())
    bitmap.fill(Qt.color0)  # transparent

    painter = QPainter(bitmap)
    painter.setRenderHint(QPainter.Antialiasing)
    painter.setPen(Qt.color1)  # opaque
    painter.setBrush(Qt.color1)
    painter.drawRoundedRect(QRectF(w.rect()).adjusted(0.5, 0.5, -0.5, -0.5), radius, radius)
    painter.end()

    # Check if the bitmap contains (95, 0)
    print('Bitmap contains (95, 0):', bitmap.contains(95, 0))
    print('Bitmap contains (95, 1):', bitmap.contains(95, 1))

    # Try without adjustment
    bitmap2 = QBitmap(w.size())
    bitmap2.fill(Qt.color0)

    painter2 = QPainter(bitmap2)
    painter2.setRenderHint(QPainter.Antialiasing)
    painter2.setPen(Qt.color1)
    painter2.setBrush(Qt.color1)
    painter2.drawRoundedRect(QRectF(w.rect()), radius, radius)
    painter2.end()

    print('Bitmap2 (no adj) contains (95, 0):', bitmap2.contains(95, 0))
    print('Bitmap2 (no adj) contains (95, 1):', bitmap2.contains(95, 1))

    w.close()
