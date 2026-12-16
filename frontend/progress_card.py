"""Centered transient job details and recovery instructions."""
from PySide6.QtCore import QRect, Qt
from PySide6.QtGui import QFont, QColor
from frontend.card_renderer import label, rounded
from frontend.icons import paint
from frontend.themes import CYAN, ELEVATED, MUTED, TEXT, tint


def draw_job(p, bounds, card):
    failed = card.status == "failed"
    accent = QColor("#FB7185") if failed else CYAN
    # Use one logical canvas at every configured island scale.
    p.scale(bounds.width()/560,bounds.height()/256)
    mid = 280
    rounded(p, QRect(mid-21, 33, 42, 42), 14, tint(accent, 26), tint(accent, 48))
    paint(p, "file", QRect(mid-12, 42, 24, 24), accent)
    label(p, QRect(32, 86, 496, 26), card.title, 15, TEXT, True, Qt.AlignCenter)
    if failed:
        p.setFont(QFont("Segoe UI", 9))
        p.setPen(MUTED)
        p.drawText(QRect(28, 118, 504, 64), Qt.AlignCenter | Qt.TextWrapAnywhere, card.subtitle)
        label(p, QRect(24, 192, 512, 24), "Click to return to Shelf", 12, CYAN, True, Qt.AlignCenter)
        return
    label(p, QRect(30, 117, 500, 20), card.subtitle.split("...")[0], 12, MUTED, False, Qt.AlignCenter)
    pct = max(0, min(100, round(card.progress or 0)))
    rounded(p, QRect(56, 159, 424, 8), 4, ELEVATED)
    if pct:
        width = round(424*pct/100)
        rounded(p, QRect(56, 159, width, 8), min(4, width/2), CYAN, CYAN)
    digits = QFont("Consolas")
    digits.setPixelSize(14)
    p.setFont(digits)
    p.setPen(CYAN)
    p.drawText(QRect(56, 177, 424, 25), Qt.AlignCenter, f"{pct}%")
