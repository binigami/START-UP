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


if __name__ == "__main__":
    if len(sys.argv) == 1:
        generate()
    else:
        verify(Path(sys.argv[1]), int(sys.argv[2]))
