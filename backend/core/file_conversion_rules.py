"""Ordered actions for desktop file selections, shared by both shells."""
from pathlib import Path

IMAGES = {"png", "jpg", "jpeg", "webp", "bmp", "ico"}
MEDIA = {"mp4", "mkv", "webm", "mov", "mp3", "wav"}


def get_valid_wheel_actions(paths: list[str]) -> list[str]:
    if not paths:
        return []
    kinds = {Path(p).suffix.lower().removeprefix(".") for p in paths}
    single = len(paths) == 1
    if kinds == {"pdf"}:
        if single:
            return ["Compress", "DOCX", "PPTX", "XLSX", "PNG", "JPG", "TXT"]
        return ["Merge PDF", "Compress", "DOCX", "PNG", "JPG", "TXT"]
    if kinds <= IMAGES:
        if not single:
            return ["Merge PDF", "Compress", "PDF", "JPG", "PNG", "WEBP"]
        source = next(iter(kinds)).upper()
        if source == "JPEG":
            source = "JPG"
        return ["Compress"] + [f for f in ("PNG","JPG","WEBP","PDF","BMP","ICO") if f != source]
    if kinds == {"docx"}:
        return ["PDF", "TXT"]
    if kinds in ({"pptx"}, {"xlsx"}):
        return ["PDF"]
    if len(kinds)==1 and kinds <= MEDIA:
        return [fmt for fmt in ("MP4","MP3","WEBM","GIF") if fmt.lower() not in kinds]
    return ["Add to Shelf"] + (["Merge PDF"] if kinds <= IMAGES | {"pdf"} else [])


def shell_actions(paths: list[str]) -> list[str]:
    """Keep conversion choices separate from common shell destinations."""
    formats = [item for item in get_valid_wheel_actions(paths) if item != "Add to Shelf"]
    if "Compress" not in formats:
        formats.append("Compress")
    return formats + ["Send to Phone", "Shelf"]
