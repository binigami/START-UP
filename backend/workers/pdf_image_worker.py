"""One JSON job per process. All codec state dies with the worker."""
from io import BytesIO
import json
from pathlib import Path
import sys

if __package__ in ("", None):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from backend.workers.doc_optimizer import OFFICE, compress_pdf, native_export, office_bytes
from backend.core.artifacts import inside, new_artifact
from backend.core.paths import COMPRESSED_DIR, CONVERTED_DIR
import fitz
from PIL import Image, ImageOps

FORMATS = {"jpg": "JPEG", "png": "PNG", "webp": "WEBP", "pdf": "PDF"}
FORMATS.update(bmp="BMP", ico="ICO")
IMAGES = {".png", ".jpg", ".jpeg", ".bmp", ".webp", ".tiff", ".ico"}


def progress(percent, stage):
    print(json.dumps(dict(type="progress", percent=int(percent), stage=stage)), flush=True)


def image_from(path):
    if path.suffix.lower() not in IMAGES:
        raise ValueError(f"Unsupported image: {path.name}")
    with Image.open(path) as src:
        return ImageOps.exif_transpose(src).convert("RGBA")


def opaque(image):
    if image.mode == "RGB":
        return image
    if image.mode == "RGBA":
        result = Image.new("RGB", image.size, "white")
        result.paste(image, mask=image.getchannel("A"))
        return result
    return image.convert("RGB")


def jpeg(image, quality, scale):
    if scale < 100:
        size = tuple(max(1, round(dim * scale / 100)) for dim in image.size)
        image = image.resize(size, Image.Resampling.LANCZOS)
    out = BytesIO()
    image.save(out, "JPEG", quality=quality, optimize=True)
    return out.getvalue()


def search(encode, target, minimum=35):
    # Prefer native resolution, then the highest fitting quality at that size.
    high = encode(88, 100)
    if len(high) <= target:
        return high
    scale = 100
    best = encode(65, scale)
    if len(best) > target:
        scale = minimum
        best = encode(65, scale)
        if len(best) > target:
            raise ValueError("Target cannot be reached at minimum scale and quality")
        lo, hi = minimum+1, 99
        n = 0
        while lo <= hi:
            n += 1
            progress(10 + 50 * n / 8, "Compressing")
            mid = (lo + hi) // 2
            candidate = encode(65, mid)
            if len(candidate) <= target:
                scale, best, lo = mid, candidate, mid + 1
            else:
                hi = mid - 1
    lo, hi = 66, 88
    n = 0
    while lo <= hi:
        n += 1
        progress(60 + 35 * n / 7, "Compressing")
        mid = (lo + hi) // 2
        candidate = encode(mid, scale)
        if len(candidate) <= target:
            best, lo = candidate, mid + 1
        else:
            hi = mid - 1
    return best


def merge(paths, output):
    with fitz.open() as merged:
        for idx, path in enumerate(paths):
            if path.suffix.lower() == ".pdf":
                with fitz.open(path) as src:
                    merged.insert_pdf(src)
            else:
                img = image_from(path)
                encoded = BytesIO()
                if img.getchannel("A").getextrema() == (255,255):
                    img = img.convert("RGB")
                img.save(encoded, "PNG")
                # Bound physical page dimensions to a standard letter sheet.
                factor = min(1,720/max(img.size),540/min(img.size))
                page = merged.new_page(width=img.width*factor, height=img.height*factor)
                page.insert_image(page.rect, stream=encoded.getvalue())
            progress(10 + 80 * (idx + 1) / max(1, len(paths)), "Merging")
        merged.save(output, garbage=4, deflate=True)


def execute(job):
    op = job.get("operation", job.get("op"))
    if op == "compress":
        op = "compress_target"
    if op not in ("compress_target", "convert", "merge_pdf"):
        raise ValueError("Unknown operation")
    inputs = job["input_paths"] if op == "merge_pdf" else [job["input_path"]]
    if not isinstance(inputs, list) or not inputs:
        raise ValueError("Expected a non-empty ordered list of paths")
    paths = [Path(p).resolve(strict=True) for p in inputs]
    source = paths[0]
    original = sum(p.stat().st_size for p in paths)
    root = COMPRESSED_DIR if op == "compress_target" else CONVERTED_DIR
    directory = inside(root, job.get("output_dir", root))
    suffix = source.suffix.lower()
    if op == "compress_target":
        if "target_bytes" in job:
            target = int(job["target_bytes"])
        else:
            ratio = int(job["quality_percent"])
            if not 10 <= ratio <= 95:
                raise ValueError("Choose a target between 10% and 95%")
            target = original * ratio // 100
        if target <= 0 or suffix not in IMAGES | OFFICE | {".pdf"}:
            raise ValueError("Invalid target or unsupported input")
        if job.get("approved") and (source.stat().st_mtime_ns != job["source_stamp"]
                                    or original != job["source_size"]):
            raise ValueError("File changed. Reopen Compress.")
        copy_original = source.stat().st_size <= target
        ext = suffix if copy_original or suffix in OFFICE | {".pdf"} else ".jpg"
        name = source.stem + "-compressed" + ext
    elif op == "merge_pdf":
        name = source.stem + "-merged.pdf"
    else:
        fmt = job["target_format"].lower().lstrip(".")
        allowed = {"docx", "pptx", "xlsx", "jpg", "png", "txt"} if suffix == ".pdf" else FORMATS
        if suffix == ".docx":
            allowed = {"pdf","txt"}
        elif suffix in (".xlsx",".pptx"):
            allowed = {"pdf"}
        if fmt not in allowed:
            raise ValueError("Unsupported target format")
        name = source.stem + "." + fmt

    with new_artifact(root, directory, name) as (temp, published):
        progress(5, "Compressing" if op == "compress_target" else "Converting" if op == "convert" else "Merging")
        if op == "merge_pdf":
            merge(paths, temp)
        elif op == "convert":
            if suffix == ".pdf":
                from backend.workers.convert_worker import export_pdf
                export_pdf(source, fmt, temp, progress)
            elif suffix in OFFICE and fmt=="pdf" and native_export(source,temp):
                pass
            elif suffix in (".xlsx",".pptx") or (suffix==".docx" and fmt=="txt"):
                from backend.workers.office_export import export
                export(source, temp)
            elif suffix == ".docx":
                from backend.workers.document_pdf import render
                render(source, temp)
            else:
                image = image_from(source)
                if fmt in ("jpg", "pdf"):
                    image = opaque(image)
                if fmt == "ico":
                    image = ImageOps.pad(image, (256, 256), color=(0, 0, 0, 0))
                progress(60, "Converting")
                image.save(temp, FORMATS[fmt], quality=92)
        elif suffix in OFFICE:
            temp.write_bytes(office_bytes(source,target))
        elif copy_original:
            if suffix == ".pdf":
                with fitz.open(source) as doc:
                    if not doc.is_pdf or not doc.page_count or doc.needs_pass:
                        raise ValueError("Cannot read PDF")
                    for page in doc:
                        page.get_displaylist()
                        progress(10+85*(page.number+1)/len(doc),"Checking PDF")
            else:
                with Image.open(source) as image:
                    image.load()
            from shutil import copyfile
            copyfile(source, temp)
        elif suffix == ".pdf":
            compressed = compress_pdf(source, target, progress)
            if len(compressed) > original:
                raise ValueError("Cannot meet target size")
            else:
                temp.write_bytes(compressed)
        else:
            image = opaque(image_from(source))
            from backend.workers.doc_optimizer import minimum_scale
            minimum = minimum_scale(image) if job.get("approved") else 35
            temp.write_bytes(search(lambda q, s: jpeg(image, q, s), target, minimum))
        if op=="compress_target" and job.get("approved") and temp.stat().st_size > target:
            raise ValueError("Cannot reach selected size safely")
    progress(100, "Done")
    final = published[0].stat().st_size
    return dict(ok=True, output_path=str(published[0]), original_bytes=original,
                final_bytes=final, error=None)


if __name__ == "__main__":
    fitz.set_messages(stream=sys.stderr)
    try:
        raw = sys.argv[2] if sys.argv[1:2] == ["--job-json"] else sys.stdin.read()
        result = execute(json.loads(raw))
    except Exception as exc:
        result = dict(ok=False, output_path=None, original_bytes=0, final_bytes=0, error=str(exc))
    print(json.dumps(result))
    sys.exit(0 if result["ok"] else 1)
