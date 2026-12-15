"""Vector wheel, polar hit testing and file operation routing."""
from math import cos, sin, atan2, radians, degrees
from pathlib import Path
from PySide6.QtCore import Qt, QPoint, QRectF, QRect
from PySide6.QtGui import QPainter, QPainterPath, QColor, QPen
from PySide6.QtWidgets import QWidget, QApplication
from frontend.icons import paint
from frontend.themes import font
from frontend.shelf_tile import formats_for
from frontend.thumbnails import IMAGES

TOOLS = ("Shelf", "OCR", "Pin", "Clipboard", "Media", "Focus", "Notes", "Settings")
SYMBOLS = ("folder", "ocr", "pin", "clipboard", "media", "timer", "note", "gear")
FORMATS = ("Compress", "PNG", "JPG", "WEBP", "PDF", "DOCX", "Merge PDF")


def jobs(label, paths, budget):
    if label == "Merge PDF":
        yield "file.merge_pdf", dict(input_paths=paths)
    else:
        for path in paths:
            if label == "Compress":
                yield "file.compress", dict(input_path=path, target_bytes=budget)
            else:
                yield "file.convert", dict(input_path=path, target_format=label.lower())


def local_files(event):
    return tuple(str(Path(u.toLocalFile())) for u in event.mimeData().urls() if u.isLocalFile())


def clamp(point, size):
    screen = QApplication.screenAt(point) or QApplication.primaryScreen()
    r = screen.availableGeometry()
    return QPoint(max(r.x(), min(point.x(), r.right()-size+1)),
                  max(r.y(), min(point.y(), r.bottom()-size+1)))


class RadialWheel(QWidget):
    def __init__(self, orb):
        super().__init__(None, Qt.Tool | Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint)
        self.setAttribute(Qt.WA_TranslucentBackground)
        self.setFixedSize(260,260)
        self.setAcceptDrops(True)
        self.setMouseTracking(True)
        self.orb = orb
        self.paths = ()
        self.hot = -1
        self.labels = TOOLS

    def popup(self, paths=()):
        self.paths = paths
        self.labels = FORMATS if paths else TOOLS
        self.hot = -1
        center = self.orb.geometry().center()
        area = (QApplication.screenAt(center) or QApplication.primaryScreen()).availableGeometry()
        self.move(max(area.left(), min(center.x()-130, area.right()-259)),
                  max(area.top(), min(center.y()-130, area.bottom()-259)))
        self.show()
        self.raise_()
        if not paths:
            self.activateWindow()
        self.update()

    def enabled(self, label):
        if not self.paths:
            return True
        if label in ("Compress","Merge PDF"):
            return (label != "Merge PDF" or len(self.paths)>1) and all(
                Path(p).suffix.lower() in IMAGES | {".pdf"} for p in self.paths)
        return all(label in formats_for(Path(p)) for p in self.paths)

    def point(self, index, radius=84):
        a = radians(index*360/len(self.labels)-90)
        return QPoint(round(130+radius*cos(a)), round(130+radius*sin(a)))

    def hit(self, pos):
        x, y = pos.x()-130, pos.y()-130
        if not 44**2 <= x*x+y*y <= 129**2:
            return -1
        step = 360/len(self.labels)
        return int(((degrees(atan2(y,x))+90+step/2)%360)/step)

    def choose(self, pos):
        i = self.hit(pos)
        if i >= 0 and not self.enabled(self.labels[i]):
            return False
        self.hide()
        if i >= 0:
            self.orb.route(self.labels[i], self.paths)
        return True

    def mouseMoveEvent(self, event):
        i = self.hit(event.position())
        if i != self.hot:
            self.hot = i
            self.update()

    def mouseReleaseEvent(self, event):
        self.choose(event.position())

    def keyPressEvent(self, event):
        if event.key() == Qt.Key_Escape:
            self.hide()

    def focusOutEvent(self, event):
        self.hide()

    def dragEnterEvent(self, event):
        paths = local_files(event)
        if paths:
            self.paths, self.labels = paths, FORMATS
            event.acceptProposedAction()
            self.update()

    def dragMoveEvent(self, event):
        self.mouseMoveEvent(event)
        event.acceptProposedAction()

    def dropEvent(self, event):
        if self.hit(event.position()) < 0:
            event.setDropAction(Qt.CopyAction)
            event.accept()
            self.activateWindow()
        elif self.choose(event.position()):
            event.setDropAction(Qt.CopyAction)
            event.accept()

    def paintEvent(self, event):
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        step = 360/len(self.labels)
        for i, label in enumerate(self.labels):
            active = self.enabled(label)
            selected = i == self.hot and active
            p.save()
            p.translate(self.point(i, 7 if selected else 0))
            p.rotate(i*step)
            path = QPainterPath()
            angle = 90+step/2-1
            path.arcMoveTo(QRectF(-121,-121,242,242), angle)
            path.arcTo(QRectF(-121,-121,242,242), angle, 2-step)
            path.arcTo(QRectF(-45,-45,90,90), 180-angle, step-2)
            path.closeSubpath()
            p.setPen(QPen(QColor("#38BDF8") if selected else QColor(255,255,255,45),1))
            p.setBrush(QColor("#4F46E5") if selected else QColor(15,18,26,247))
            p.drawPath(path)
            p.restore()
            center = self.point(i, 91 if selected else 84)
            p.save()
            p.translate(center)
            color = "#FFFFFF" if active else "#8490A4"
            if not self.paths:
                paint(p, SYMBOLS[i], QRect(-9,-18,18,18),color)
            p.setPen(QColor(color))
            p.setFont(font(11, True))
            p.drawText(QRect(-36,-11 if self.paths else 2,72,20), Qt.AlignCenter, label)
            p.restore()
        p.setBrush(QColor("#121926"))
        p.setPen(QPen(QColor("#50627A"),1))
        p.drawEllipse(QPoint(130,130),41,41)
        if self.paths:
            paint(p,"file",QRect(119,107,22,22),"#38BDF8")
            p.setPen(Qt.white)
            p.setFont(font(12,True))
            p.drawText(QRect(92,132,76,19), Qt.AlignCenter, f"{len(self.paths)} file" + ("s" if len(self.paths)>1 else ""))
        else:
            paint(p,"close",QRect(118,118,24,24))
        p.end()
