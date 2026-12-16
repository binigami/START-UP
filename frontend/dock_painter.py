"""The same logical 260-unit polar grid drives painting and hit testing."""
from math import cos, sin, radians
from PySide6.QtCore import Qt, QRect, QRectF, QPoint, QPointF
from PySide6.QtGui import QPainter, QColor, QPen, QPainterPath
from frontend.dock_radial_views import LISTS, TOOL_SYMBOLS
from frontend.icons import paint
from frontend.themes import font

SKY = "#38BDF8"


def text(p,label,y,size=11,width=68,color="#F8FAFC"):
    p.setFont(font(size,True))
    p.setPen(QColor(color))
    value = p.fontMetrics().elidedText(str(label),Qt.ElideRight,width)
    p.drawText(QRect(-width//2,y-9,width,18),Qt.AlignCenter,value)


def polar(angle,n=1):
    """Unified polar angle: 0.0 at 12 o'clock, clockwise to 1.0 around 360 degrees."""
    return ((angle+90.0)%360.0)/360.0*n


def wave(p,w,fraction):
    """Wavy sine progress arc inside the hub, ending in a crisp white leading dot."""
    steps = max(2,round(fraction*160))
    pts = []
    for i in range(steps+1):
        f = fraction*i/steps
        r = 37.0+2.4*sin(f*360.0*9.0)
        a = radians(f*360.0-90.0)
        pts.append(QPointF(r*cos(a),r*sin(a)))
    path = QPainterPath()
    path.moveTo(pts[0])
    for q in pts[1:]:
        path.lineTo(q)
    p.setPen(QPen(QColor(SKY),2.4,Qt.SolidLine,Qt.RoundCap))
    p.drawPath(path)
    p.setBrush(QColor(255,255,255,235))
    p.setPen(Qt.NoPen)
    p.drawEllipse(pts[-1],2.7,2.7)


def sector(p,w,i,label):
    step = 360/len(w.labels)
    active = w.hot==i
    inner = w.inner()
    p.save()
    p.rotate(i*step)
    p.translate(0,-(getattr(w,"hotOffset",0.0) or 0.0) if active else 0)
    path = QPainterPath()
    angle = 90+step/2-1
    path.arcMoveTo(QRectF(-121,-121,242,242),angle)
    path.arcTo(QRectF(-121,-121,242,242),angle,2-step)
    path.arcTo(QRectF(-inner,-inner,inner*2,inner*2),180-angle,step-2)
    path.closeSubpath()
    p.setPen(QPen(QColor(SKY) if active else QColor(255,255,255,48),1))
    p.setBrush(QColor("#4F46E5") if active else QColor(15,18,26,248))
    p.drawPath(path)
    p.translate(0,-85)
    p.rotate(-i*step)
    if w.view in ("Main","More"):
        paint(p,TOOL_SYMBOLS.get(label,"hub" if label=="More" else "note"),QRect(-9,-18,18,18),"#F8FAFC")
        text(p,label,11)
    elif w.view in LISTS:
        image = w.thumbs[i]
        if image is not None and not image.isNull():
            scaled = image.scaled(80,54,Qt.KeepAspectRatio,Qt.SmoothTransformation)
            x,y = scaled.width()/4,scaled.height()/4
            p.drawImage(QRectF(-x,-y-6,2*x,2*y),scaled)
            text(p,label,16,9,54)
        else:
            snippet = " ".join(label.split())
            split = snippet.rfind(" ",0,11)
            split = split if split>0 else 10
            text(p,snippet[:split],-7,10,58)
            row = w.rows[i]
            kind = row.get("kind", "text") if isinstance(row, dict) else row.kind
            text(p,snippet[split:].strip() or kind.title(),7,10,58,"#C2D9F1")
    elif w.view=="Media":
        symbol = ("previous","pause" if label=="Pause" else "play","next","repeat","speaker","speaker","mixer","output")[i]
        color = SKY if i==3 and w.media.get("loop_enabled") else "#F8FAFC"
        paint(p,symbol,QRect(-9,-18,18,18),color)
        text(p,label,11,color=color)
    elif w.view=="Audio":
        symbol = "output" if getattr(w,"audio_page",0)==1 else ("speaker" if i>=len(w.rows) else "mixer")
        paint(p,symbol,QRect(-9,-18,18,18),SKY if getattr(w,"audio_page",0)==1 else "#F8FAFC")
        text(p,label,11)
    else:
        text(p,label,0,10 if len(label)>8 else 11,76)
    p.restore()


def hub(p,w):
    p.setBrush(QColor("#121926"))
    p.setPen(QPen(QColor("#50627A"),1))
    p.drawEllipse(QPoint(),41,41)
    if w.view=="Main":
        paint(p,"close",QRect(-12,-12,24,24))
        return
    if w.view=="Files":
        paint(p,"file",QRect(-10,-24,20,20),SKY)
        text(p,str(len(w.paths))+" file"+("s" if len(w.paths)!=1 else ""),7)
        if not w.from_shelf:
            return
    elif w.view=="Notes":
        paint(p,"note",QRect(-10,-24,20,20),SKY)
        text(p,f"Page {w.page+1} / {w.pages}",7)
        paint(p,"plus",QRect(-26,16,12,12),"#34D399")
        paint(p,"chevron_left",QRect(14,16,12,12),SKY)
        p.translate(-20,0)
        text(p,"Add",30,9,36,"#34D399")
        p.translate(40,0)
        text(p,"Back",30,9,36,SKY)
        return
    elif w.view=="Audio":
        if getattr(w,"audio_page",0)==1:
            text(p,"Outputs",-6,11,72)
        else:
            master = w.audio.get("master")
            text(p,"Mixer",-8,11,72,SKY)
            text(p,("Master %d%%" % master) if master is not None else "Master n/a",10,10,72)
    elif w.view in ("Media","Focus"):
        if w.view=="Focus":
            p.setPen(QPen(QColor(SKY),3,Qt.SolidLine,Qt.RoundCap))
            p.drawArc(QRectF(-41,-41,82,82),90*16,-round(5760*w.progress()))
        else:
            wave(p,w,w.progress())
        if w.view=="Focus":
            m,s = divmod(w.focus.get("remaining",0),60)
            text(p,w.focus.get("label","Focus"),-16,10,62,SKY)
            text(p,f"{m:02}:{s:02}",2,16,72)
        else:
            if w.art:
                p.drawPixmap(QRect(-12,-32,24,24),w.art)
            text(p,w.media.get("title") or "No player",-3,10,70)
            duration = w.media.get("duration", 0)
            if duration:
                def fmt(s):
                    m, s = divmod(int(s), 60)
                    h, m = divmod(m, 60)
                    return f"{h}:{m:02}:{s:02}" if h else f"{m:02}:{s:02}"
                elapsed = w.progress() * duration
                text(p, f"{fmt(elapsed)} / {fmt(duration)}", 13, 9, 72, "#94A3B8")
    paint(p,"chevron_left",QRect(-20,16,12,12),SKY)
    p.translate(5,0)
    text(p,"Back",22,10,38,SKY)


def render(w):
    p = QPainter(w)
    p.setRenderHint(QPainter.Antialiasing)
    p.setRenderHint(QPainter.SmoothPixmapTransform)
    scale = w.width()/260*(getattr(w,"revealScale",1.0) or 1.0)
    p.translate(w.width()/2,w.height()/2)
    p.scale(scale,scale)
    p.save()
    if w.turn.state()==w.turn.State.Running:
        p.rotate(w.turn.currentValue() or 0.)
    for i,label in enumerate(w.labels):
        sector(p,w,i,label)
    p.restore()
    hub(p,w)
    p.end()
