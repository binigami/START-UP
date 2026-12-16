"""Shared progress geometry for previews and playback."""
from math import sin
from PySide6.QtCore import Qt, QRectF, QPointF
from PySide6.QtGui import QPainter, QPen, QColor, QPainterPath


def arc(p: QPainter, style: str, fraction: float) -> None:
    p.save()
    rect = QRectF(-41,-41,82,82)
    glow = style == "Thick Glow Arc"
    if glow:
        p.setPen(QPen(QColor(56,189,248,65),10))
        p.drawArc(rect,1440,-round(5760*fraction))
    p.setPen(QPen(QColor("#38bdf8"),5 if glow else 3))
    if style == "Segmented Arc":
        for i in range(round(fraction*32)):
            p.drawArc(rect,1440-i*180,-125)
    else:
        p.drawArc(rect,1440,-round(5760*fraction))
    p.restore()


def line(p: QPainter, style: str, width: float, phase: float = 0) -> None:
    p.setPen(QPen(QColor("#38bdf8"),2.5,Qt.SolidLine,Qt.RoundCap))
    if style == "Segmented":
        for x in range(0,int(width),12):
            p.drawLine(QPointF(x,0),QPointF(min(width,x+7),0))
        return
    path = QPainterPath(QPointF())
    if style == "Wave Bar":
        for x in range(2,int(width),2):
            path.lineTo(x,min(3.5,x/2,(width-x)/2)*sin(x*.28-phase))
    path.lineTo(width,0)
    p.drawPath(path)
