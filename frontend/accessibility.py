"""Scale from original logical widget metrics, never from a previous zoom."""
from PySide6.QtWidgets import QWidget, QLabel, QPushButton
from PySide6.QtCore import QSize
from frontend.theme_tokens import ThemeTokens as T


def typography(root, text, contrast, zoom=1.0):
    if hasattr(root, "machine"):
        from PySide6.QtWidgets import QLayout
        for layout in root.findChildren(QLayout):
            if not hasattr(layout, "_metrics"):
                layout._metrics = (layout.getContentsMargins(), layout.spacing())
            margins, spacing = layout._metrics
            layout.setContentsMargins(*(round(n*zoom) for n in margins))
            if spacing >= 0:
                layout.setSpacing(round(spacing*zoom))
    for widget in root.findChildren(QWidget):
        if QWidget.window(widget) != root:
            continue
        f = widget.font()
        if not hasattr(widget, "_logical_size"):
            widget._logical_size = f.pixelSize()
            widget._logical_limits = (widget.minimumSize(), widget.maximumSize())
            widget._logical_style = widget.styleSheet()
        if widget._logical_size > 0:
            pixels = max(8, round(widget._logical_size * text * zoom))
            if f.pixelSize() != pixels:
                f.setPixelSize(pixels)
                widget.setFont(f)
        if isinstance(widget, (QLabel, QPushButton)):
            style = widget._logical_style
            if contrast:
                for color in (T.TEXT_MUTED.name(), "#94A3B8", "#A6B4C9", "#B7C7DB"):
                    style = style.replace(color, "#FFFFFF")
                style = style.replace("#344256", "#BFD7EA")
            if widget.styleSheet() != style:
                widget.setStyleSheet(style)
        if hasattr(root, "machine"):
            low, high = widget._logical_limits
            for axis, setter in (("width",widget.setFixedWidth), ("height",widget.setFixedHeight)):
                size = getattr(low, axis)()
                if size and size == getattr(high, axis)():
                    setter(max(1, round(size * zoom)))


def meter(p, x, y, style, color, scale=1):
    p.save()
    p.translate(x, y)
    p.scale(scale, scale)
    from PySide6.QtCore import Qt, QRectF
    p.setPen(Qt.NoPen)
    p.setBrush(color)
    for n, height in enumerate((6, 12, 18, 12, 6, 12)):
        if style == "Pixels":
            for level in range(0, height, 3):
                p.drawRect(QRectF(4*n, -height/2+level, 2.5, 2))
        else:
            p.drawRoundedRect(QRectF(4*n, -height/2, 2.5, height), 1.25, 1.25)
    p.restore()
