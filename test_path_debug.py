"""Check the actual painted path without starting a GUI during collection."""
from PySide6.QtCore import QPointF, QRectF
from frontend.island_preferences import outline


def test_island_border():
    path = outline(QRectF(0,0,196,30), False)
    assert path.contains(QPointF(95,1))
    assert not path.contains(QPointF(0,0))
