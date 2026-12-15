"""Paint the pill contents and derive hit regions from the same layout."""
import re
from frontend.icons import paint

from PySide6.QtCore import QRect, QRectF, Qt
from PySide6.QtGui import QPen

from frontend.themes import AMBER, BORDER, CYAN, ELEVATED, EMERALD, MUTED, TEXT, VIOLET, font, tint

PREVIEWS = ("Preview Media/Call", "Preview Transfer", "Preview Shelf")
ACCENTS = (CYAN, VIOLET, EMERALD, AMBER)
LEFT = Qt.AlignLeft | Qt.AlignVCenter


def plain(value):
    value = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", value)
    value = re.sub(r"(\*{1,3}|__|~~)(.+?)\1", r"\2", value)
    return re.sub(r"(?m)^\s*#{1,6}\s+", "", value).replace("\x60", "").replace("\n", " ")


def label(p, box, text, size, color=TEXT, bold=False, align=LEFT):
    p.setFont(font(size, bold))
    p.setPen(color)
    text = p.fontMetrics().elidedText(plain(text), Qt.ElideRight, max(0, box.width()))
    p.drawText(box, align, text)


def rounded(p, rect, radius, fill, border=BORDER):
    p.setBrush(fill)
    p.setPen(QPen(border, 1))
    p.drawRoundedRect(QRectF(rect).adjusted(.5, .5, -.5, -.5), radius, radius)


def controls(window, logical=False):
    state, card = window.machine.active
    width = 360
    if state == "peek" and card and card.actions:
        labels = tuple(a.label for a in card.actions[:4])
        margin, top, height = 13, 47, 22
    else:
        return []
    room = width - margin * 2 + 5
    boxes = [(QRect(margin + i * room // len(labels), top,
                   (i+1) * room // len(labels) - i * room // len(labels) - 5, height), name)
            for i, name in enumerate(labels)]
    if logical:
        return boxes
    from PySide6.QtGui import QTransform
    transform = QTransform.fromScale(window.width()/360, window.height()/74)
    return [(transform.mapRect(box), name) for box, name in boxes]


def mark(p, x, y, color, kind):
    """Small line icons on tinted glass."""
    p.save()
    p.translate(x, y)
    rounded(p, QRect(0, 0, 27, 27), 9, tint(color, 24), tint(color, 65))
    p.setPen(QPen(color, 1.6, Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    if kind == "wave":
        for n, h in enumerate((4, 10, 15, 7)):
            p.drawLine(8+n*4, 14-h//2, 8+n*4, 14+h//2)
    elif kind == "shelf":
        p.drawLine(7, 10, 20, 10)
        p.drawLine(8, 14, 19, 14)
        p.drawLine(9, 18, 18, 18)
    else:
        p.drawLine(8, 17, 18, 7)
        p.drawLine(11, 7, 18, 7)
        p.drawLine(18, 7, 18, 14)
    p.restore()


def quick_actions():
    return ((QRect(127, 2, 26, 26), "ocr"), (QRect(157, 2, 26, 26), "pin"))


def draw(p, window):
    state, card = window.machine.active
    w = window.width()
    if state == "rest":
        content = window.settings.get("appearance.resting_content")
        if not window.tools.countdown and not window.hovering and content == "Nothing":
            return
        p.setPen(Qt.NoPen)
        for r, alpha in ((8, 14), (5, 42), (3, 255)):
            p.setBrush(tint(CYAN, alpha))
            radius = r + window.pulse * (1 if r == 3 else 2)
            p.drawEllipse(QRectF(21-radius, 15-radius, 2*radius, 2*radius))
        if not window.tools.countdown and not window.hovering and content == "Minimal dot":
            return
        media = content == "Media & status" and not window.tools.countdown
        message = (window.media_snapshot.get("title") or "Media idle") if media else window.clock
        label(p, QRect(35, 0, 86 if window.hovering else 110, 30), window.tools.countdown or message,
              round(13*window.text_scale), TEXT, True)
        if window.hovering:
            for rect, mode in quick_actions():
                rounded(p, rect, 13, ELEVATED)
                paint(p, mode, rect.adjusted(5, 5, -5, -5), CYAN)
        elif media:
            from frontend.accessibility import meter
            meter(p, 152, 15, window.settings.get("appearance.visualizer_style"), CYAN)
        else:
            paint(p, "timer" if window.tools.countdown else "folder", QRect(155, 6, 18, 18), MUTED)
        return

    if state == "peek":
        p.scale(w/360, window.height()/74)
        w = 360
    if card:
        title = card.title.lower()
        color, kind = CYAN, "transfer"
        if "media" in title or "call" in title:
            color, kind = VIOLET, "wave"
        elif "shelf" in title or "held" in title:
            color, kind = AMBER, "shelf"
        elif "ready" in title:
            color = EMERALD
        mark(p, 13, 10, color, kind)
        label(p, QRect(50, 5, w-66, 22), card.title, 15, TEXT, True)
        label(p, QRect(50, 25, w-66, 18), card.subtitle, 12, MUTED)
        if card.progress is not None and card.status not in ("brightness", "volume"):
            top = 43 if card.actions else 53
            track = QRect(14, top, w-28, 3 if card.actions else 5)
            rounded(p, track, 2, ELEVATED, BORDER)
            filled = QRect(track)
            filled.setWidth(round(track.width() * window.progress / 100))
            if filled.width() > 0:
                rounded(p, filled, 2, color, color)

    for i, (rect, name) in enumerate(controls(window, True)):
        color = CYAN
        hot = window.highlight == i
        rounded(p, rect, 10, tint(color, 45) if hot else ELEVATED, tint(color, 170 if hot else 65))
        label(p, rect.adjusted(3, 0, -3, 0), name, 11, TEXT, hot, Qt.AlignCenter)
