"""Offline flowing DOCX export for text, inline pictures and table rows."""
from textwrap import wrap
import fitz
from docx import Document
from docx.oxml.ns import qn
from docx.table import Table


def render(source, output):
    doc = Document(source)
    with fitz.open() as pdf:
        page = pdf.new_page()
        y = 50

        def room(height):
            nonlocal page, y
            if y + height > 800:
                page = pdf.new_page()
                y = 50

        def write(text):
            nonlocal y
            for line in text.splitlines():
                for part in wrap(line, 68):
                    room(17)
                    page.insert_text((42, y), part, fontsize=11, fontname="cour")
                    y += 17

        for block in doc.iter_inner_content():
            if isinstance(block, Table):
                for row in block.rows:
                    write(" | ".join(c.text for c in row.cells))
                continue
            if block._p.xpath('.//w:br[@w:type="page"]'):
                page = pdf.new_page()
                y = 50
            write(block.text)
            for node in block._p.xpath(".//a:blip"):
                part = doc.part.related_parts[node.get(qn("r:embed"))]
                data = part.blob
                image = {"width": part.image.px_width, "height": part.image.px_height}
                scale = min(500 / image["width"], 570 / image["height"])
                h = scale * image["height"]
                room(h)
                page.insert_image((42, y, 542, y+h), stream=data)
                y += h+18
        pdf.save(output, garbage=4, deflate=True)
