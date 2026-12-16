"""Worker-only, structure-preserving PDF and OOXML optimization."""
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED

import fitz
from PIL import Image
from backend.core.paths import ensure_safe_write_path

OFFICE = {".pptx", ".xlsx", ".docx"}


def compact(data: bytes, quality: int, limit: int) -> bytes:
    with Image.open(BytesIO(data)) as image:
        if image.mode not in ("RGB", "L") or "transparency" in image.info:
            return data
        image.thumbnail((limit, limit), Image.Resampling.LANCZOS)
        output = BytesIO()
        image.save(output, "JPEG", quality=quality, optimize=True)
        return min((data, output.getvalue()), key=len)


def optimized_pdf(path: Path, quality: int = 65, report=None) -> bytes:
    with fitz.open(path) as doc:
        # Use the largest placement of a shared XObject to protect its detail.
        placements = {}
        total_pages = len(doc)
        for page_idx, page in enumerate(doc):
            page_num = page_idx + 1
            for info in page.get_image_info(xrefs=True):
                ref = info["xref"]
                if not ref:
                    continue
                rect = fitz.Rect(info["bbox"])
                extent = max(rect.width, rect.height)
                if ref not in placements or extent > placements[ref][0]:
                    placements[ref] = extent, page_num - 1
            if report:
                report(.45 * page_num / total_pages, f"Scanning page {page_num} of {total_pages}")
        for index, (ref, (points, number)) in enumerate(placements.items()):
            if report:
                report(.45 + .5 * index / len(placements), f"Image {index+1} of {len(placements)}")
            image = doc.extract_image(ref)
            if not image or image["smask"] or doc.xref_get_key(ref,"ImageMask")[1]=="true":
                continue
            pixels = max(image["width"], image["height"])
            limit = min(1600, max(640, round(points*150/72)))
            if pixels <= limit and image["ext"]=="jpeg":
                continue
            # Keep smaller images intact. Reduce oversized images progressively.
            if pixels > limit:
                limit = max(640, round(limit*(.68 + .32*(quality-65)/23)))
            else:
                limit = pixels
            encoded = compact(image["image"],quality,limit)
            if len(encoded) < len(doc.xref_stream_raw(ref)):
                doc[number].replace_image(ref,stream=encoded)
        doc.subset_fonts()
        return doc.tobytes(garbage=4, deflate=True, clean=True)


def compress_pdf(path: Path, target: int, progress=None) -> bytes:
    best = path.read_bytes()
    for index, quality in enumerate((88,76,65)):
        base = 10 + 28 * index
        def report(frac, stage, _base=base):
            if progress:
                progress(int(_base + 28 * frac), stage)
        best = min(best, optimized_pdf(path,quality,report), key=len)
        if len(best) <= target:
            break
    if progress:
        progress(95,"Saving PDF")
    return best


def office_bytes(path: Path, target: int = 0) -> bytes:
    if path.stat().st_size <= target:
        return path.read_bytes()
    buffer = BytesIO()
    with ZipFile(path) as source, ZipFile(buffer,"w",ZIP_DEFLATED) as dest:
        for name in source.namelist():
            data = source.read(name)
            if "/media/" in name and name.lower().endswith((".jpg",".jpeg")):
                data = compact(data,82,1600)
            dest.writestr(name,data)
    return min(buffer.getvalue(),path.read_bytes(),key=len)


def minimum_scale(image) -> int:
    return max(35,min(100,round(160000/max(image.size))))


def estimate_safe_compression_range(file_path: str) -> dict:
    path = Path(file_path)
    size = path.stat().st_size
    suffix = path.suffix.lower()
    if suffix == ".pdf":
        floor = len(optimized_pdf(path))
    elif suffix in OFFICE:
        floor = len(office_bytes(path))
    else:
        from backend.workers.pdf_image_worker import image_from, opaque, jpeg
        image = opaque(image_from(path))
        # Match the exact encoder and resampling used by the confirmation job.
        scale = minimum_scale(image)
        floor = len(jpeg(image,65,scale))
    floor = min(floor,size)
    return dict(original_mb=size/1e6, safe_min_mb=floor/1e6,
                recommended_mb=max(floor,round(.7*size))/1e6)


def native_export(source: Path, output: Path) -> bool:
    """Use a private LibreOffice profile and export directory on D."""
    import shutil
    import subprocess
    from tempfile import TemporaryDirectory
    from backend.core.paths import TEMP_DIR
    binary = shutil.which("soffice") or next((str(p) for drive in "DEC"
        if (p := Path(drive+":/Program Files/LibreOffice/program/soffice.exe")).is_file()), None)
    if not binary:
        return False
    with TemporaryDirectory(dir=ensure_safe_write_path(TEMP_DIR)) as directory:
        folder = Path(directory)
        profile = ensure_safe_write_path(folder/"profile")
        result = ensure_safe_write_path(folder/(source.stem+".pdf"))
        try:
            subprocess.run([binary,"-env:UserInstallation="+profile.as_uri(),"--headless",
                            "--convert-to","pdf","--outdir",directory,str(source)],
                           timeout=45,check=True,creationflags=subprocess.CREATE_NO_WINDOW)
            with fitz.open(result) as pdf:
                if not pdf.page_count:
                    return False
                pdf.save(ensure_safe_write_path(output),garbage=4,deflate=True)
            return True
        except (OSError,RuntimeError,subprocess.SubprocessError):
            return False


if __name__ == "__main__":
    import sys
    import json
    fitz.set_messages(stream=sys.stderr)
    print(json.dumps(estimate_safe_compression_range(sys.argv[1])))
