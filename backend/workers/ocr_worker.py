"""One local Windows OCR request. No network or resident model."""
import asyncio
import json
from backend.core.paths import TEMP_DIR, ensure_safe_write_path
from winrt.windows.media.ocr import OcrEngine
from winrt.windows.graphics.imaging import BitmapDecoder, BitmapPixelFormat, BitmapAlphaMode
from winrt.windows.storage.streams import InMemoryRandomAccessStream, DataWriter


async def recognize():
    path = ensure_safe_write_path(TEMP_DIR / "ocr_crop.png")
    try:
        data = path.read_bytes()
    finally:
        path.unlink(missing_ok=True)
    stream = InMemoryRandomAccessStream()
    writer = DataWriter(stream)
    writer.write_bytes(data)
    await writer.store_async()
    writer.detach_stream()
    stream.seek(0)
    decoder = await BitmapDecoder.create_async(stream)
    bitmap = await decoder.get_software_bitmap_converted_async(BitmapPixelFormat.BGRA8, BitmapAlphaMode.IGNORE)
    engine = OcrEngine.try_create_from_user_profile_languages()
    if not engine:
        raise RuntimeError("Install a Windows OCR language pack.")
    result = await engine.recognize_async(bitmap)
    return "\n".join(line.text for line in result.lines).strip()


if __name__ == "__main__":
    print(json.dumps(asyncio.run(recognize())))
