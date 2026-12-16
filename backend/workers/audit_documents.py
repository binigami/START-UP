"""Real audit documents and independent decoders, always outside the GUI process."""
import sys
from pathlib import Path
from io import BytesIO
from random import Random

import fitz
from PIL import Image
from docx import Document
from backend.core.paths import STAGING_DIR, ensure_safe_write_path as safe


def generate():
    def path(name):
        return safe(STAGING_DIR / name)

    rng = Random(234)
    photo = Image.frombytes("RGB", (1600, 1200), rng.randbytes(5760000))
    photo.save(path("photo.webp"), quality=78)
    photo.crop((0, 0, 100, 100)).save(path("small.png"))
    for i in range(7):
        Image.new("RGBA", (450+i, 260), (200, 30*i, 80, 120)).save(path(f"alpha{i}.png"))
    with fitz.open() as pdf:
        for i in range(3):
            page = pdf.new_page()
            stream = BytesIO()
            photo.save(stream, "JPEG", quality=96-i)
            page.insert_image((30, 40, 560, 440), stream=stream.getvalue())
            for col in range(2):
                for row in range(3):
                    x, y = 60+col*170, 500+row*40
                    page.draw_rect((x, y, x+170, y+40))
                    page.insert_text((x+8, y+25), f"Graph {i} row {row} col {col}")
        target = path("Report (Final) – ٹیسٹ.pdf")
        pdf.save(target)
        assert target.stat().st_size > 5_000_000
        target.chmod(0o444)
    doc = Document()
    doc.add_paragraph("Graph sample")
    doc.save(path("sample.docx"))
    path("empty.pdf").touch()
    path("bad.jpg").write_bytes(b"invalid jpeg")
    path("dummy.mp4").write_bytes(b"dummy video")


def verify(p, pages):
    assert safe(p).drive.lower() == "d:" and p.stat().st_size
    if p.suffix == ".docx":
        doc = Document(p)
        assert "Graph" in " ".join(t.text for t in doc.paragraphs) and doc.inline_shapes
    elif p.suffix == ".pdf":
        with fitz.open(p) as pdf:
            assert pdf.is_pdf and len(pdf) == pages, len(pdf)
            for page in pdf:
                assert page.get_images()
                if "merged" not in p.name:
                    assert "Graph" in page.get_text()
    else:
        with Image.open(p) as image:
            image.load()


def main():
    if len(sys.argv) == 1:
        generate()
    else:
        verify(Path(sys.argv[1]), int(sys.argv[2]))


def audit_structure(folder: Path) -> None:
    """Exercise the real slide fallback and independently inspect PDF contents."""
    from pptx import Presentation
    from pptx.util import Inches
    from backend.workers.office_export import export
    from backend.workers.doc_optimizer import compress_pdf, estimate_safe_compression_range
    deck = Presentation()
    data = BytesIO()
    Image.frombytes("RGB",(2100,1200),Random(54).randbytes(7560000)).save(data,"JPEG",quality=92)
    for _ in range(3):
        slide = deck.slides.add_slide(deck.slide_layouts[6])
        slide.shapes.add_textbox(0,0,Inches(8),Inches(1)).text = "Selectable sample"
        slide.shapes.add_picture(BytesIO(data.getvalue()),0,Inches(1),width=Inches(8))
    source = safe(folder/"slides.pptx")
    dest = safe(folder/"slides.pdf")
    deck.save(str(source))
    export(source,dest)
    assert 0 < dest.stat().st_size < 3*source.stat().st_size
    limits = estimate_safe_compression_range(str(dest))
    assert 0 < limits["safe_min_mb"] <= limits["recommended_mb"] <= limits["original_mb"]
    with fitz.open(stream=compress_pdf(dest,1000),filetype="pdf") as pdf:
        assert len(pdf)==3
        assert all("Selectable sample" in p.get_text() and p.get_images() for p in pdf)
    print(source.stat().st_size,dest.stat().st_size,limits)


def progress_fixture(path: Path) -> None:
    """Six separate raster objects plus selectable page identifiers."""
    rng = Random(192)
    with fitz.open() as pdf:
        for number in range(6):
            page = pdf.new_page()
            page.insert_text((32,50),f"Notch sample {number}")
            pix = fitz.Pixmap(fitz.csRGB,700,400,rng.randbytes(840000),False)
            page.insert_image(fitz.Rect(30,80,340,260),pixmap=pix)
        pdf.save(safe(path))
