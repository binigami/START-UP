"""Desktop palette and typography. Qt widget coordinates are logical pixels."""
from PySide6.QtGui import QColor, QFont

GLASS = QColor(14, 17, 23, 240)
ELEVATED = QColor(22, 27, 36, 245)
BORDER = QColor(255, 255, 255, 28)
CYAN = QColor("#38BDF8")
EMERALD = QColor("#34D399")
AMBER = QColor("#F59E0B")
VIOLET = QColor("#A855F7")
TEXT = QColor("#F8FAFC")
MUTED = QColor("#A6B4C9")


def tint(color, alpha):
    result = QColor(color)
    result.setAlpha(alpha)
    return result


def font(pixels, bold=False):
    result = QFont()
    result.setFamilies(["Segoe UI Variable", "Segoe UI", "Segoe UI Emoji"])
    result.setPixelSize(pixels)
    result.setWeight(QFont.DemiBold if bold else QFont.Normal)
    return result


def logical_pixels(native_pixels, screen):
    return round(native_pixels / screen.devicePixelRatio())


def native_pixels(logical, screen):
    return round(logical * screen.devicePixelRatio())


BUTTON = """
QPushButton {background:#1C2330;color:#E2E8F0;border:1px solid rgba(255,255,255,22);
border-radius:15px;padding:0 9px}
QPushButton:hover {background:#26374B;border-color:#41647E}
QPushButton:checked {color:#7DD3FC;background:#10314A;border-color:#38BDF8}
QPushButton:pressed {background:#10273A}
QPushButton:disabled {color:#8494AC;background:#151B25}
"""
PRIMARY = """
QPushButton {background:#38BDF8;color:#061421;border-color:#74D6FF}
QPushButton:hover {background:#7DD3FC}
QPushButton:pressed {background:#0EA5E9}
QPushButton:disabled {background:#202938;color:#8494AC;border-color:#303D50}
"""
SLIDER = """
QSlider::groove:horizontal {height:6px;border-radius:3px;background:#303B4D}
QSlider::sub-page:horizontal {background:#38BDF8;border-radius:3px}
QSlider::handle:horizontal {background:#E0F2FE;border:2px solid #38BDF8;
width:12px;margin:-5px 0;border-radius:8px}
QSlider::handle:horizontal:hover {background:#38BDF8}
"""
