"""The same logical 260-unit polar grid drives painting and hit testing."""
from math import cos, sin, radians
from PySide6.QtCore import Qt, QRect, QRectF, QPoint, QPointF
from PySide6.QtGui import QPainter, QColor, QPen, QPainterPath, QBrush, QLinearGradient
from frontend.dock_radial_views import LISTS, TOOL_SYMBOLS
from frontend.icons import paint
from frontend.themes import font
from frontend.theme_tokens import ThemeTokens as T

SKY = "#38BDF8"


def text(p,label,y,size=11,width=68,color="#F8FAFC"):
    p.setFont(font(size,True))
    p.setPen(QColor(color))
    value = p.fontMetrics().elidedText(str(label),Qt.ElideRight,width)
    p.drawText(QRect(-width//2,y-9,width,18),Qt.AlignCenter,value)


def polar(angle,n=1):
    """Unified polar angle: 0.0 at 12 o'clock, clockwise to 1.0 around 360 degrees."""
    return ((angle+90.0)%360.0)/360.0*n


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

    # Obsidian glass surface with specular rim
    grad = T.specular_glass_gradient(QRectF(-121,-121,242,242), is_elevated=active)
    p.setBrush(grad)
    p.setPen(QPen(T.BORDER_ACTIVE if active else T.BORDER_SUBTLE, 1))
    p.drawPath(path)

    # Top specular rim highlight
    rim = T.top_rim_gradient(QRectF(-121, -121, 242, 242))
    p.setPen(QPen(QBrush(rim), 1))
    p.drawPath(path)

    p.translate(0,-85)
    p.rotate(-i*step)
    if w.view in ("Main","More"):
        paint(p,TOOL_SYMBOLS.get(label,"hub" if label=="More" else "note"),QRect(-9,-18,18,18),T.ACCENT_CYAN if active else T.TEXT_PRIMARY)
        text(p,label,11,color=T.TEXT_PRIMARY)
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
        active = w.audio_page == 1 and i < len(w.rows) and w.rows[i].get("active")
        paint(p,"check" if active else symbol,QRect(-9,-18,18,18),SKY if active else "#F8FAFC")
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
        text(p,"< Back" if w.from_shelf else "Cancel",0,14,76,SKY)
        return
    elif w.view=="Notes":
        text(p,"+ Add",-15,13,68,"#34D399")
        p.setPen(QPen(QColor("#50627A"),1))
        p.drawLine(-38,0,38,0)
        text(p,"< Back",15,13,68,SKY)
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
            from frontend.media_styles import arc
            arc(p,w.orb.store.get("dock.media_progress_style"),w.progress())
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
    text(p,"Back",24,12,42,SKY)


def render(w):
    p = QPainter(w)
    p.setRenderHint(QPainter.Antialiasing)
    p.setRenderHint(QPainter.SmoothPixmapTransform)
    scale = w.width()/260*(getattr(w,"revealScale",1.0) or 1.0)
    p.translate(w.width()/2,w.height()/2)
    p.scale(scale,scale)
    if w._drag_drop_active:
        # Retain the native drop target across transparent wedge boundaries.
        p.setPen(Qt.NoPen)
        p.setBrush(QColor(0,0,0,1))
        p.drawEllipse(QPoint(),128,128)
    p.save()
    if w.turn.state()==w.turn.State.Running:
        p.rotate(w.turn.currentValue() or 0.)
    for i,label in enumerate(w.labels):
        sector(p,w,i,label)
    p.restore()
    hub(p,w)
    p.end()
