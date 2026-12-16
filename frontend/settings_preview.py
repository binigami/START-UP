"""A live miniature sharing the island outline, scale and playback meter."""
from PySide6.QtCore import Qt, QRectF
from PySide6.QtGui import QPainter, QColor, QPen
from PySide6.QtWidgets import QFrame, QVBoxLayout
from backend.core.win_accessibility import preferences
from frontend.island_preferences import outline
from frontend.accessibility import meter
from frontend.settings_widgets import row, Segments
from frontend.shelf_widgets import _lab
from frontend.themes import font
from frontend.theme_tokens import ThemeTokens as T

class IslandPreview(QFrame):
    def __init__(self, store):
        super().__init__()
        self.store = store
        self.dock = self.opened = False
        self.setObjectName("row")
        self.setFixedHeight(220)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(14, 12, 14, 12)
        layout.addStretch()
        bottom = row()
        bottom.addWidget(_lab("Live preview", 12, True, T.TEXT_MUTED), 1)
        toggle = Segments(("Resting", "Open"), self.mode)
        toggle.buttons["Resting"].setChecked(True)
        bottom.addWidget(toggle)
        layout.addLayout(bottom)

    def mode(self, mode):
        self.opened = mode == "Open"
        self.update()

    def paintEvent(self, event):
        super().paintEvent(event)
        get = self.store.get
        scale, contrast, _ = preferences(self.store)
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)
        p.setPen(Qt.NoPen)
        p.setBrush(QColor("#223649"))
        p.drawRoundedRect(QRectF(14, 10, self.width()-28, 156), 10, 10)
        if self.dock:
            from frontend.icons import paint
            from PySide6.QtCore import QRect
            p.translate(100 if get("dock.snap") else self.width()/2,88)
            if self.opened:
                from types import SimpleNamespace
                from frontend.dock_painter import sector, hub
                from frontend.media_styles import arc
                labels = list(get("dock.pinned_tools"))
                if len(labels)<10:
                    labels.append("More")
                size = get("dock.wheel_size")
                p.scale(size/580,size/580)
                wheel = SimpleNamespace(view="Main", labels=labels, hot=0,
                        inner=lambda:41+get("dock.hub_gap_px"))
                for i,label in enumerate(labels):
                    sector(p,wheel,i,label)
                hub(p,wheel)
                arc(p,get("dock.media_progress_style"),.68)
                p.end()
                return
            else:
                p.setOpacity(get("dock.opacity")/100)
                p.scale(get("dock.orb_size")/52,get("dock.orb_size")/52)
            p.setPen(QPen(T.ACCENT_CYAN,1))
            p.setBrush(QColor("#121926"))
            radius = 15 if self.opened else 26
            p.drawEllipse(QRectF(-radius,-radius,2*radius,2*radius))
            paint(p,"hub",QRect(-11,-11,22,22))
            p.end()
            return
        z = get("appearance.size_percent")/100
        if self.opened:
            z *= get("appearance.open_size_percent")/100
        width, height = (310, 70) if self.opened else (138, 26)
        z = min(z,(self.width()-60)/width)
        margin = 14 + get("island.edge_margin_px")*.5
        x = {"Center": (self.width()-width*z)/2, "Left": margin, "Right": self.width()-width*z-margin}
        notch = get("appearance.shape") == "Notch"
        side = "Center" if notch else get("island.position")
        top = get("island.edge_margin_px") + (0 if notch else get("appearance.distance_from_top"))
        p.translate(x.get(side,x["Center"]),10+top*.4)
        if not self.opened and get("island.hidden_until_hover"):
            p.fillRect(QRectF(0,0,120,4), T.ACCENT_CYAN)
            p.end()
            return
        p.scale(z, z)
        p.setBrush(QColor("#0E1117"))
        p.setPen(QPen(Qt.white if contrast else QColor("#526579"), 1))
        p.drawPath(outline(QRectF(0, 0, width, height), notch))
        if self.opened:
            from frontend.dock_radial_views import TOOL_SYMBOLS
            from frontend.icons import paint
            from frontend.media_styles import line
            from PySide6.QtCore import QRect
            labels = list(get("island.pinned_tools"))
            for i,label in enumerate(labels):
                paint(p,TOOL_SYMBOLS[label],QRect(16+i*24,14,18,18),"#e0f2fe")
            if len(labels)<10:
                p.setPen(T.ACCENT_CYAN)
                p.setFont(font(12,True))
                p.drawText(254,28,"More")
            p.translate(18,49)
            p.setPen(QPen(QColor("#38516a"),3))
            p.drawLine(0,0,274,0)
            line(p,get("island.media_progress_style"),184)
            p.end()
            return
        p.setPen(Qt.NoPen)
        p.setBrush(T.ACCENT_CYAN)
        p.drawEllipse(QRectF(12, 10, 6, 6))
        p.setPen(QColor("#F8FAFC"))
        p.setFont(font(round(11*scale), True))
        p.drawText(26, 17, "Media" if self.opened else "10:24")
        meter(p, width-36, 13, get("appearance.visualizer_style"), T.ACCENT_CYAN)
        p.end()


SettingsPreview = IslandPreview
