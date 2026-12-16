"""Line icons in a 20-unit coordinate system, rasterized at high DPI."""
from PySide6.QtCore import Qt, QRectF, QPointF
from PySide6.QtGui import QColor, QIcon, QPainter, QPen, QPixmap

LINES = {
    "gear": "8 2 12 2 13 5 16 5 18 8 16 10 18 12 16 15 13 15 12 18 8 18 7 15 4 15 2 12 4 10 2 8 4 5 7 5 8 2",
    "plus": "10 2 10 18|2 10 18 10",
    "timer": "8 2 12 2|10 2 10 5|15 6 17 4|10 8 10 12 13 13",
    "reset": "3 3 3 8 8 8|3 8 6 4 12 3 17 7 17 13 13 17 7 17 4 14",
    "note": "4 2 16 2 16 13 11 18 4 18 4 2|11 18 11 13 16 13|7 6 13 6|7 9 11 9",
    "battery": "2 6 16 6 16 14 2 14 2 6|18 9 18 11|5 9 5 11 10 11 10 9 5 9",
    "wifi": "2 7 6 5 10 4 14 5 18 7|5 10 10 8 15 10|8 13 10 12 12 13|10 16 10 17",
    "add": "3 10 17 10|10 3 10 17",
    "hub": "10 1 19 10 10 19 1 10 10 1|10 6 14 10 10 14 6 10 10 6",
    "repeat": "3 10 3 6 15 6|12 3 15 6 12 9|17 10 17 14 5 14|8 11 5 14 8 17",
    "one": "3 11 3 5 15 5|13 3 15 5 13 7|17 9 17 15 5 15|7 13 5 15 7 17|9 9 10 8 10 12",

    "media": "7 14 7 5 16 3 16 12|7 8 16 6",
    "previous": "5 4 5 16|15 4 7 10 15 16 15 4",
    "next": "15 4 15 16|5 4 13 10 5 16 5 4",
    "play": "6 3 16 10 6 17 6 3",
    "pause": "7 4 7 16|13 4 13 16",
    "speaker": "2 8 6 8 10 4 10 16 6 12 2 12 2 8|13 7 14 10 13 13|16 5 18 10 16 15",
    "muted": "2 8 6 8 10 4 10 16 6 12 2 12 2 8|13 8 17 12|13 12 17 8",
    "sun": "10 1 10 3|10 17 10 19|1 10 3 10|17 10 19 10|4 4 5 5|15 15 16 16|4 16 5 15|15 5 16 4",
    "download": "10 3 10 12|6 9 10 13 14 9|3 13 3 17 17 17 17 13",
    "close": "5 5 15 15|15 5 5 15",
    "copy": "6 13 3 13 3 3 13 3 13 6",
    "folder": "2 16 2 4 8 4 10 6 18 6 18 16 2 16|3 9 17 9",
    "ocr": "2 7 2 3 6 3|14 3 18 3 18 7|2 13 2 17 6 17|14 17 18 17 18 13|7 7 13 7|10 7 10 14",
    "pin": "7 3 16 12 12 12 9 15 5 11 8 8 7 3|7 13 3 17",
    "clipboard": "7 5 4 5 4 17 16 17 16 5 13 5|7 10 13 10|7 13 11 13",
    "chevron_up": "5 12 10 7 15 12",
    "chevron_left": "12 5 7 10 12 15",
    "chevron_right": "8 5 13 10 8 15",
    "check": "4 10 8 14 16 6",
    "trash": "3 5 17 5|8 3 12 3|5 6 6 17 14 17 15 6|8 8 8 14|12 8 12 14",
    "phone": "9 15 11 15",
    "file": "4 2 12 2 16 6 16 18 4 18 4 2|11 2 11 7 16 7|7 11 13 11|7 14 11 14",
    "compress": "3 3 8 8 3 8|8 8 8 3|17 17 12 12 17 12|12 12 12 17",
    "convert": "3 7 16 7 13 4|17 13 4 13 7 16",
    "merge": "3 4 9 4 9 10 3 10 3 4|11 10 17 10 17 16 11 16 11 10|3 13 3 16 7 16|13 4 17 4 17 7",
    "eyedropper": "12 3 17 8|10 5 15 10|10 6 13 9 6 16 3 17 4 14 11 7",
    "ruler": "2 13 13 2 18 7 7 18 2 13|6 10 8 12|9 7 11 9|12 4 14 6",
    "crop": "6 2 6 14 18 14|2 6 14 6 14 18",
    "arrow": "4 16 16 4|8 4 16 4 16 12",
    "rect": "3 5 17 5 17 15 3 15 3 5",
    "highlight": "3 14 17 14|5 14 5 8 15 8 15 14|8 8 8 5 12 5 12 8",
    "pixelate": "3 3 8 3 8 8 3 8 3 3|12 3 17 3 17 8 12 8 12 3|3 12 8 12 8 17 3 17 3 12|12 12 17 12 17 17 12 17 12 12",
    "text": "4 4 16 4|10 4 10 17|7 17 13 17",
    "undo": "4 8 9 4|4 8 9 12|4 8 13 8 17 11 17 15",
    "capture": "2 7 2 3 6 3|14 3 18 3 18 7|2 13 2 17 6 17|14 17 18 17 18 13|8 8 12 8 12 12 8 12 8 8",
    "mixer": "4 17 4 10|10 17 10 6|16 17 16 13|2 12 6 12|8 8 12 8|14 15 18 15",
    "output": "5 5 15 5 15 15 5 15 5 5|10 9 10 15|7 12 10 15 13 12",
}
BOX = {"copy": (7,7,10,10), "clipboard": (7,2,6,4), "phone": (5,2,10,16)}


def paint(p, name, rect, color="#E2E8F0"):
    p.save()
    p.setRenderHint(QPainter.Antialiasing)
    p.translate(rect.x(), rect.y())
    p.scale(rect.width()/20, rect.height()/20)
    p.setPen(QPen(QColor(color), 30/rect.width(), Qt.SolidLine, Qt.RoundCap, Qt.RoundJoin))
    p.setBrush(Qt.NoBrush)
    if name == "media":
        p.drawEllipse(QRectF(2, 13, 5, 4))
        p.drawEllipse(QRectF(11, 11, 5, 4))
    elif name == "timer":
        p.drawEllipse(QRectF(3, 5, 14, 14))
    elif name in ("sun", "gear"):
        p.drawEllipse(QRectF(6, 6, 8, 8))
    if name in BOX:
        p.drawRoundedRect(QRectF(*BOX[name]), 1.5, 1.5)
    for line in LINES[name].split("|"):
        coords = iter(map(int, line.split()))
        points = [QPointF(x, y) for x, y in zip(coords, coords)]
        for a, b in zip(points, points[1:]):
            p.drawLine(a, b)
    p.restore()


def pixmap(name, size=16, color="#E2E8F0"):
    canvas = QPixmap(size*2, size*2)
    canvas.setDevicePixelRatio(2)
    canvas.fill(Qt.transparent)
    p = QPainter(canvas)
    paint(p, name, QRectF(0, 0, size, size), color)
    p.end()
    return canvas


def icon(name, color="#E2E8F0"):
    return QIcon(pixmap(name, 16, color))
