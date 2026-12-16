"""Resize from the original press, preserving the opposite edges."""
from PySide6.QtCore import QPoint, QRect, Qt


def anchored(start: QRect, edges: Qt.Edge, delta: QPoint, ratio: float | None) -> QRect:
    left, top = edges & Qt.LeftEdge, edges & Qt.TopEdge
    dx = -delta.x() if left else delta.x() if edges & Qt.RightEdge else 0
    dy = -delta.y() if top else delta.y() if edges & Qt.BottomEdge else 0
    w, h = max(120, start.width() + dx), max(80, start.height() + dy)
    if ratio:
        width = w if abs(dx) >= abs(dy * ratio) else h * ratio
        width = max(120, 80 * ratio, width)
        w, h = round(width), round(width / ratio)
    return QRect(start.right() + 1 - w if left else start.x(),
                 start.bottom() + 1 - h if top else start.y(), w, h)
