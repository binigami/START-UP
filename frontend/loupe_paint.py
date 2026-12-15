"""Painting helpers for the eyedropper loupe, the pixel ruler and the overlay hint pill."""
from PySide6.QtCore import Qt, QPointF, QRect
from PySide6.QtGui import QColor, QPen

from backend.core import screen_tools as st
from frontend.card_renderer import rounded
from frontend.themes import BORDER, CYAN, GLASS, MUTED, TEXT, font

CELLS = 9          # the loupe magnifies a 9x9 block of real screen pixels
CELL = 14          # logical px per magnified pixel, so the loupe is 126 px square
CARD_W, CARD_H = 188, 100
SWATCHES = 6       # recent colours shown under the readout


def loupe_geometry(cursor, bounds):
    """Loupe square and readout card, flipped so neither runs off the virtual desktop."""
    size = CELLS * CELL
    width = max(size, CARD_W)
    height = size + 8 + CARD_H
    x, y = cursor.x() + 26, cursor.y() + 26

    if x + width > bounds.right():
        x = cursor.x() - 26 - width
    if y + height > bounds.bottom():
        y = cursor.y() - 26 - height

    x, y = max(bounds.left(), x), max(bounds.top(), y)
    return QRect(x, y, size, size), QRect(x, y + size + 8, CARD_W, CARD_H)


def draw_loupe(p, cursor, grid, recent, bounds):
    """grid is a CELLS x CELLS list of (r, g, b) tuples; None marks off-screen pixels."""
    box, card = loupe_geometry(cursor, bounds)
    p.setRenderHint(p.RenderHint.Antialiasing, False)

    for row, line in enumerate(grid):
        for col, rgb in enumerate(line):
            cell = QRect(box.x() + col * CELL, box.y() + row * CELL, CELL, CELL)
            p.fillRect(cell, QColor(*rgb) if rgb else QColor(20, 24, 33))

    # Faint pixel grid so single pixels stay readable on flat colours.
    p.setPen(QPen(QColor(0, 0, 0, 60), 1))
    for i in range(1, CELLS):
        p.drawLine(box.x() + i * CELL, box.y(), box.x() + i * CELL, box.bottom())
        p.drawLine(box.x(), box.y() + i * CELL, box.right(), box.y() + i * CELL)

    mid = CELLS // 2
    centre = QRect(box.x() + mid * CELL, box.y() + mid * CELL, CELL, CELL)
    p.setBrush(Qt.NoBrush)
    p.setPen(QPen(QColor(0, 0, 0, 220), 3))
    p.drawRect(centre)
    p.setPen(QPen(CYAN, 1))
    p.drawRect(centre)
    p.setPen(QPen(QColor(255, 255, 255, 210), 2))
    p.drawRect(box.adjusted(0, 0, -1, -1))
    p.setRenderHint(p.RenderHint.Antialiasing, True)

    # Readout card: swatch + HEX / RGB / HSL, then the recent colour strip.
    rgb = grid[mid][mid]
    rounded(p, card, 12, GLASS, BORDER)
    if rgb is None:
        return
    info = st.describe(*rgb)
    swatch = QRect(card.x() + 12, card.y() + 12, 30, 30)
    rounded(p, swatch, 8, QColor(*rgb), QColor(255, 255, 255, 80))

    p.setFont(font(13, True))
    p.setPen(TEXT)
    p.drawText(QRect(card.x() + 52, card.y() + 8, CARD_W - 60, 20), Qt.AlignLeft | Qt.AlignVCenter, info["hex"])
    p.setFont(font(11))
    p.setPen(MUTED)
    p.drawText(QRect(card.x() + 52, card.y() + 28, CARD_W - 60, 16), Qt.AlignLeft | Qt.AlignVCenter, info["rgb"])
    p.drawText(QRect(card.x() + 12, card.y() + 50, CARD_W - 20, 16), Qt.AlignLeft | Qt.AlignVCenter, info["hsl"])

    for i, color in enumerate(recent.items()[:SWATCHES]):
        spot = QRect(card.x() + 12 + i * 20, card.y() + CARD_H - 26, 14, 14)
        rounded(p, spot, 4, QColor(*color), QColor(255, 255, 255, 70))


def draw_hint(p, bounds, text):
    badge = QRect(bounds.width() // 2 - 270, 28, 540, 32)
    rounded(p, badge, 16, GLASS, QColor(200, 230, 255, 70))
    p.setFont(font(12, True))
    p.setPen(Qt.white)
    p.drawText(badge, Qt.AlignCenter, text)


def _tag(p, centre, text):
    """Small rounded label centred on a point."""
    p.setFont(font(11, True))
    width = p.fontMetrics().horizontalAdvance(text) + 18
    box = QRect(round(centre.x() - width / 2), round(centre.y() - 12), width, 24)
    rounded(p, box, 12, GLASS, QColor(56, 189, 248, 170))
    p.setPen(TEXT)
    p.drawText(box, Qt.AlignCenter, text)


def draw_ruler(p, a, b, m):
    """Crisp cyan dimension lines: the two legs, the hypotenuse and three labels."""
    corner = QPointF(b.x(), a.y())
    p.setBrush(Qt.NoBrush)

    p.setPen(QPen(QColor(0, 0, 0, 150), 3))
    for start, end in ((a, corner), (corner, b), (a, b)):
        p.drawLine(start, end)
    p.setPen(QPen(CYAN, 1.2))
    for start, end in ((a, corner), (corner, b)):
        p.drawLine(start, end)
    p.setPen(QPen(CYAN, 1.6))
    p.drawLine(a, b)

    # End caps make the exact measured pixels obvious.
    for point in (a, b):
        p.drawLine(QPointF(point.x() - 6, point.y()), QPointF(point.x() + 6, point.y()))
        p.drawLine(QPointF(point.x(), point.y() - 6), QPointF(point.x(), point.y() + 6))

    if abs(m.dx) > 40:
        _tag(p, QPointF((a.x() + b.x()) / 2, a.y() - 18 if b.y() >= a.y() else a.y() + 18), "ΔX %d px" % abs(m.dx))
    if abs(m.dy) > 40:
        _tag(p, QPointF(b.x() + (46 if b.x() >= a.x() else -46), (a.y() + b.y()) / 2), "ΔY %d px" % abs(m.dy))
    _tag(p, QPointF((a.x() + b.x()) / 2, (a.y() + b.y()) / 2 + (0 if abs(m.dx) < 40 else 24)),
         "%.1f px · %s" % (m.distance, m.ratio))
