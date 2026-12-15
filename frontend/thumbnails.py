"""Lightweight aspect-preserving shelf thumbnails and file-type badge colours."""
from pathlib import Path

from PySide6.QtCore import QSize, Qt
from PySide6.QtGui import QColor, QImage, QImageReader

from frontend.themes import CYAN, EMERALD, VIOLET, tint

IMAGES = {".jpg", ".jpeg", ".png", ".webp", ".bmp", ".tiff"}
MEDIA = {".mp4", ".mkv", ".mov", ".avi", ".webm", ".mp3", ".wav"}
OFFICE = {".docx", ".pptx", ".xlsx", ".txt"}


def thumbnail_image(path):
    suffix = Path(path).suffix.lower()
    if suffix in IMAGES:
        reader = QImageReader(str(path))
        reader.setAutoTransform(True)
        size = reader.size()
        if size.isValid():
            reader.setScaledSize(size.scaled(QSize(192, 112), Qt.KeepAspectRatio))
        img = reader.read()
        if not img.isNull():
            return img
    elif suffix in OFFICE:
        badge = QImage(QSize(72, 72), QImage.Format_RGB32)
        badge.fill(QColor(200, 200, 200))
        return badge
    elif suffix in MEDIA:
        badge = QImage(QSize(72, 72), QImage.Format_RGB32)
        badge.fill(QColor(150, 150, 200))
        return badge
    img = QImage(QSize(72, 72), QImage.Format_RGB32)
    img.fill(0)
    return img


def badge_tag(suffix):
    """Short tag + fill colour for non-image shelf cards (DOC/PDF/IMG/MOV...)."""
    if suffix == ".pdf":
        return "PDF", QColor(255, 105, 116, 90)
    if suffix in IMAGES:
        return "IMG", tint(CYAN, 90)
    if suffix in {".docx", ".pptx", ".xlsx"}:
        return "DOC", tint(CYAN, 90)
    if suffix in MEDIA:
        return "MOV", tint(VIOLET, 90)
    if suffix == ".txt":
        return "TXT", tint(EMERALD, 90)
    return suffix.lstrip(".").upper()[:3] or "FILE", tint(CYAN, 90)


def badge_color(suffix):
    if suffix == ".pdf":
        return tint(CYAN.fromRgb(255, 105, 116), 80)
    if suffix in {".docx", ".pptx"}:
        return tint(CYAN, 80)
    if suffix == ".xlsx":
        return tint(VIOLET, 80)
    if suffix == ".txt":
        return tint(EMERALD, 80)
    return tint(CYAN, 80)
