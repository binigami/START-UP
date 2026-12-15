"""One local Windows OCR request. No network or resident model."""
import asyncio
import json
import re
from io import BytesIO
from PIL import Image, ImageFilter, ImageOps, ImageStat
from backend.core.paths import TEMP_DIR, ensure_safe_write_path
from winrt.windows.media.ocr import OcrEngine
from winrt.windows.graphics.imaging import BitmapDecoder, BitmapPixelFormat, BitmapAlphaMode
from winrt.windows.storage.streams import InMemoryRandomAccessStream, DataWriter


def preprocess(data):
    with Image.open(BytesIO(data)) as source:
        gray = source.convert("L")
    if ImageStat.Stat(gray).mean[0] < 128:
        gray = ImageOps.invert(gray)
    scale = 2.5 if gray.width < 1200 or gray.height < 400 else 1
    scale = min(scale, (OcrEngine.max_image_dimension - 48) / max(gray.size))
    if scale != 1:
        gray = gray.resize(tuple(max(1, round(v * scale)) for v in gray.size), Image.Resampling.LANCZOS)
    gray = ImageOps.autocontrast(gray, cutoff=1)
    sharp = gray.filter(ImageFilter.UnsharpMask(radius=1.2, percent=140, threshold=3))
    out = BytesIO()
    ImageOps.expand(sharp, border=24, fill=255).save(out, format="PNG")
    return out.getvalue()


def read_line(line, image):
    text = line.text
    offset = 0
    for word in line.words:
        if not re.fullmatch(r"(?:Alt|Ctrl|Shift|Win)\+0", word.text, re.I):
            continue
        start = text.find(word.text, offset)
        if start < 0:
            continue
        offset = start + len(word.text)
        # A letter O is rounder than a digit zero. Inspect only the last ink
        # component of a keyboard chord, never rewrite arbitrary numbers.
        r = word.bounding_rect
        ink = image.crop((int(r.x)-1, int(r.y)-1, int(r.x+r.width)+2, int(r.y+r.height)+2))
        ink = ink.point(lambda x: 255 if x < 128 else 0)
        columns = ink.getprojection()[0]
        right = len(columns)
        while right and not columns[right-1]:
            right -= 1
        left = right
        while left and columns[left-1]:
            left -= 1
        box = ink.crop((left, 0, right, ink.height)).getbbox()
        if box and left and (box[2]-box[0]) >= .82 * (box[3]-box[1]):
            text = text[:offset-1] + "O" + text[offset:]
    return text


async def recognize():
    path = ensure_safe_write_path(TEMP_DIR / "ocr_crop.png")
    try:
        data = path.read_bytes()
    finally:
        path.unlink(missing_ok=True)
    stream = InMemoryRandomAccessStream()
    writer = DataWriter(stream)
    processed = preprocess(data)
    writer.write_bytes(processed)
    await writer.store_async()
    writer.detach_stream()
    stream.seek(0)
    decoder = await BitmapDecoder.create_async(stream)
    bitmap = await decoder.get_software_bitmap_async(BitmapPixelFormat.BGRA8, BitmapAlphaMode.IGNORE)
    engine = OcrEngine.try_create_from_user_profile_languages()
    if not engine:
        raise RuntimeError("Install a Windows OCR language pack.")
    result = await engine.recognize_async(bitmap)
    with Image.open(BytesIO(processed)) as image:
        return "\n".join(read_line(line, image) for line in result.lines).strip()


if __name__ == "__main__":
    print(json.dumps(asyncio.run(recognize())))
