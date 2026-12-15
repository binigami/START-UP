"""A live miniature sharing the island outline, scale and playback meter."""
from PySide6.QtCore import Qt, QRectF
from PySide6.QtGui import QPainter, QColor, QPen
from PySide6.QtWidgets import QFrame, QVBoxLayout
from backend.core.win_accessibility import preferences
from frontend.island_preferences import outline
from frontend.accessibility import meter
from frontend.settings_widgets import row, Segments
from frontend.shelf_widgets import _lab
from frontend.themes import CYAN, MUTED, font


class IslandPreview(QFrame):
    def __init__(self, store):
        super().__init__()
        self.store = store
        self.dock = self.opened = False
        self.setObjectName("row")
        self.setFixedHeight(162)
        layout = QVBoxLayout(self)
        layout.setContentsMargins(14, 12, 14, 12)
        layout.addStretch()
        bottom = row()
        bottom.addWidget(_lab("Live preview", 12, True, MUTED), 1)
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
        p.drawRoundedRect(QRectF(14, 10, self.width()-28, 98), 10, 10)
        if self.dock:
            from frontend.icons import paint
            from PySide6.QtCore import QRect
            p.translate(55 if get("dock.snap") else self.width()/2,59)
            if self.opened:
                p.scale(get("dock.wheel_size")/320,get("dock.wheel_size")/320)
                p.setPen(QPen(QColor("#0E1117"),27))
                for i in range(8):
                    p.drawArc(QRectF(-31,-31,62,62),i*720,685)
            else:
                p.setOpacity(get("dock.opacity")/100)
                p.scale(get("dock.orb_size")/52,get("dock.orb_size")/52)
            p.setPen(QPen(CYAN,1))
            p.setBrush(QColor("#121926"))
            radius = 15 if self.opened else 26
            p.drawEllipse(QRectF(-radius,-radius,2*radius,2*radius))
            paint(p,"hub",QRect(-11,-11,22,22))
            p.end()
            return
        z = get("appearance.size_percent")/100
        if self.opened:
            z *= get("appearance.open_size_percent")/100
        width, height = (196, 48) if self.opened else (138, 26)
        margin = 14 + get("island.edge_margin")*.5
        x = {"Center": (self.width()-width*z)/2, "Left": margin, "Right": self.width()-width*z-margin}
        notch = get("appearance.shape") == "Notch"
        p.translate(x.get(get("island.position"),x["Center"]), 10 if notch else 10+get("appearance.distance_from_top")*.6)
        p.scale(z, z)
        p.setBrush(QColor("#0E1117"))
        p.setPen(QPen(Qt.white if contrast else QColor("#526579"), 1))
        p.drawPath(outline(QRectF(0, 0, width, height), notch))
        p.setPen(Qt.NoPen)
        p.setBrush(CYAN)
        p.drawEllipse(QRectF(12, 10, 6, 6))
        p.setPen(QColor("#F8FAFC"))
        p.setFont(font(round(11*scale), True))
        p.drawText(26, 17, "Media" if self.opened else "10:24")
        meter(p, width-36, 13, get("appearance.visualizer_style"), CYAN)
        if self.opened:
            p.setPen(Qt.NoPen)
            p.setBrush(QColor("#405871"))
            p.drawRoundedRect(QRectF(14, 32, 168, 4), 2, 2)
            p.setBrush(CYAN)
            p.drawRoundedRect(QRectF(14, 32, 86, 4), 2, 2)
        p.end()
