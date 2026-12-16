"""Unified obsidian-glass palette, specular rims, and animation tokens for studio-grade UI craft."""
from PySide6.QtGui import QColor, QLinearGradient, QColorConstants
from PySide6.QtCore import QEasingCurve

class ThemeTokens:
    # Surface & Glass Layers (Obsidian dark glass)
    SURFACE_BASE = QColor("#0B0E14")
    SURFACE_GLASS = QColor("#121722")
    SURFACE_ELEVATED = QColor("#18202F")
    SURFACE_HOVER = QColor("#222C3F")
    SURFACE_ACTIVE = QColor("#10273A")

    # Specular Rims & Borders (Top-lit 1px rim gradients)
    RIM_TOP = QColor(255, 255, 255, 36)
    RIM_BOTTOM = QColor(255, 255, 255, 10)
    BORDER_SUBTLE = QColor(255, 255, 255, 18)
    BORDER_ACTIVE = QColor("#38BDF8")

    # Accents & Glows
    ACCENT_CYAN = QColor("#38BDF8")
    ACCENT_INDIGO = QColor("#6366F1")
    ACCENT_EMERALD = QColor("#34D399")
    ACCENT_AMBER = QColor("#F59E0B")
    GLOW_DEFAULT = QColor(56, 189, 248, 60)

    # Typography
    TEXT_PRIMARY = QColor("#F8FAFC")
    TEXT_MUTED = QColor("#94A3B8")
    TEXT_DIM = QColor("#64748B")

    # Animation Curves & Durations
    EASE_SPRING = QEasingCurve.OutBack
    EASE_SMOOTH = QEasingCurve.OutCubic
    DURATION_FAST = 160
    DURATION_NORMAL = 240
    DURATION_SLOW = 350

    @staticmethod
    def specular_glass_gradient(rect, is_elevated=False):
        grad = QLinearGradient(0, rect.top(), 0, rect.bottom())
        if is_elevated:
            grad.setColorAt(0.0, QColor(30, 40, 58, 245))
            grad.setColorAt(1.0, QColor(18, 25, 38, 250))
        else:
            grad.setColorAt(0.0, QColor(22, 30, 44, 235))
            grad.setColorAt(1.0, QColor(11, 14, 20, 245))
        return grad

    @staticmethod
    def top_rim_gradient(rect):
        grad = QLinearGradient(0, rect.top(), 0, rect.top() + 2)
        grad.setColorAt(0.0, QColor(255, 255, 255, 60))
        grad.setColorAt(1.0, QColor(255, 255, 255, 10))
        return grad

    @staticmethod
    def to_hex(color):
        return color.name()
