"""One JSON job per process. All codec state dies with the worker."""
from io import BytesIO
import json
from pathlib import Path
import sys

if __package__ in ("", None):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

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


def search(encode, target):
    # Prefer native resolution, then the highest fitting quality at that size.
    high = encode(88, 100)
    if len(high) <= target:
        return high
    scale = 100
    best = encode(25, scale)
    if len(best) > target:
        scale = 35
        best = encode(25, scale)
        if len(best) > target:
            raise ValueError("Target cannot be reached at minimum scale and quality")
        lo, hi = 36, 99
        n = 0
        while lo <= hi:
            n += 1
            progress(10 + 50 * n / 8, "Compressing")
            mid = (lo + hi) // 2
            candidate = encode(25, mid)
            if len(candidate) <= target:
                scale, best, lo = mid, candidate, mid + 1
            else:
                hi = mid - 1
    lo, hi = 26, 88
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


def compress_pdf(path, target):
    with fitz.open(path) as src:
        clean = src.tobytes(garbage=4, deflate=True)
        if len(clean) <= target:
            return clean
        # Replace each shared image once, keeping text, annotations and page boxes.
        images = {}
        for page in src:
            for xref, mask, *_ in page.get_images(full=True):
                if xref in images or src.xref_get_key(xref, "ImageMask")[1] == "true":
                    continue
                images[xref] = (page.number, mask)

    def encode(quality, scale):
        with fitz.open(stream=clean, filetype="pdf") as doc:
            for xref, (number, mask) in images.items():
                data = doc.extract_image(xref)
                with Image.open(BytesIO(data["image"])) as image:
                    encoded = jpeg(opaque(image), quality, scale)
                doc[number].replace_image(xref, stream=encoded)
                if mask:
                    doc.xref_set_key(xref, "SMask", f"{mask} 0 R")
            return doc.tobytes(garbage=4, deflate=True)

    return search(encode, target)


def merge(paths, output):
    with fitz.open() as merged:
        for idx, path in enumerate(paths):
            if path.suffix.lower() == ".pdf":
                with fitz.open(path) as src:
                    merged.insert_pdf(src)
            else:
                img = image_from(path)
                encoded = BytesIO()
                img.save(encoded, "PNG")
                page = merged.new_page(width=img.width, height=img.height)
                page.insert_image(page.rect, stream=encoded.getvalue())
            progress(10 + 80 * (idx + 1) / max(1, len(paths)), "Merging")
        merged.save(output, garbage=4, deflate=True)


def export_pdf(source, fmt, output):
    with fitz.open(source) as doc:
        if fmt in ("jpg", "png"):
            # Preserve every page in reading order as one continuous image.
            sizes = [page.rect for page in doc]
            scale = min(2, 64000 / sum(r.height for r in sizes),
                        (32000000 / (max(r.width for r in sizes) * sum(r.height for r in sizes))) ** .5)
            matrix = fitz.Matrix(scale, scale)
            boxes = [(r * matrix).irect for r in sizes]
            canvas = Image.new("RGB", (max(b.width for b in boxes), sum(b.height for b in boxes)), "white")
            top = 0
            for page in doc:
                pix = page.get_pixmap(matrix=matrix)
                canvas.paste(Image.frombytes("RGB", (pix.width, pix.height), pix.samples), (0, top))
                top += pix.height
            canvas.save(output, FORMATS[fmt], quality=94)
        elif fmt == "txt":
            output.write_text("\n\f\n".join(page.get_text(sort=True) for page in doc), encoding="utf-8")
        elif fmt == "docx":
            from docx import Document
            from docx.shared import Inches
            result = Document()
            for page in doc:
                if page.number:
                    result.add_page_break()
                result.add_heading(f"Page {page.number+1}", level=1)
                for block in page.get_text("dict", sort=True)["blocks"]:
                    if block["type"] == 0:
                        lines = ["".join(span["text"] for span in line["spans"]) for line in block["lines"]]
                        result.add_paragraph("\n".join(lines))
                    elif block["type"] == 1:
                        image = Image.open(BytesIO(block["image"]))
                        if image.format in ("JPEG", "PNG"):
                            stream = BytesIO(block["image"])
                        else:
                            stream = BytesIO()
                            image.convert("RGB").save(stream, "PNG")
                        result.add_picture(stream, width=Inches(min(6, 8*image.width/image.height)))
            result.save(output)
        elif fmt == "pptx":
            from pptx import Presentation
            result = Presentation()
            result.slide_width = 9144000
            result.slide_height = int(result.slide_width * doc[0].rect.height / doc[0].rect.width)
            for page in doc:
                slide = result.slides.add_slide(result.slide_layouts[6])
                pix = page.get_pixmap(dpi=180)
                ratio = min(result.slide_width / pix.width, result.slide_height / pix.height)
                w, h = int(pix.width*ratio), int(pix.height*ratio)
                slide.shapes.add_picture(BytesIO(pix.tobytes("png")), (result.slide_width-w)//2,
                                         (result.slide_height-h)//2, w, h)
            result.save(output)
        elif fmt == "xlsx":
            from openpyxl import Workbook
            result = Workbook()
            result.remove(result.active)
            for page in doc:
                sheet = result.create_sheet(f"Page {page.number+1}")
                tables = page.find_tables().tables
                rows = [row for table in tables for row in table.extract()]
                if not rows:
                    rows = [[line] for line in page.get_text(sort=True).splitlines()]
                for row in rows:
                    sheet.append(row)
                    for cell in sheet[sheet.max_row]:
                        if cell.data_type == "f":
                            cell.data_type = "s"
            result.save(output)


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
        if target <= 0 or suffix not in IMAGES | {".pdf"}:
            raise ValueError("Invalid target or unsupported input")
        copy_original = source.stat().st_size <= target
        ext = suffix if copy_original or suffix == ".pdf" else ".jpg"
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
                export_pdf(source, fmt, temp)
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
        elif copy_original:
            if suffix == ".pdf":
                with fitz.open(source) as doc:
                    if not doc.is_pdf or not doc.page_count or doc.needs_pass:
                        raise ValueError("Cannot read PDF")
                    for page in doc:
                        page.get_displaylist()
            else:
                with Image.open(source) as image:
                    image.load()
            from shutil import copyfile
            copyfile(source, temp)
        elif suffix == ".pdf":
            compressed = compress_pdf(source, target)
            if len(compressed) > original:
                raise ValueError("Cannot meet target size")
            else:
                temp.write_bytes(compressed)
        else:
            image = opaque(image_from(source))
            temp.write_bytes(search(lambda q, s: jpeg(image, q, s), target))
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
