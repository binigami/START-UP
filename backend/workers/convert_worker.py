"""PDF exports with bounded rendering and page-level progress."""
from io import BytesIO
from pathlib import Path

import fitz
from PIL import Image


def pages(doc, report):
    total = len(doc)
    if not total or doc.needs_pass:
        raise ValueError("Empty or locked PDF")
    report(10,"Reading PDF")
    for page in doc:
        yield page
        done = page.number+1
        report(10+82*done//total, f"Page {done} of {total}")
    report(95,"Saving output")


def spreadsheet_rows(page):
    """Avoid expensive table reconstruction on dense or oversized pages."""
    lines = page.get_text(sort=True).splitlines()
    if (max(page.rect.width,page.rect.height) <= 1600 and len(lines)<=300
            and len(page.get_drawings()) <= 250):
        tables = page.find_tables().tables
        if tables:
            for table in tables:
                yield from table.extract()
            return
    for line in lines:
        yield [line]


def literal(sheet, value):
    from openpyxl.cell import WriteOnlyCell
    cell = WriteOnlyCell(sheet,value=value)
    if cell.data_type=="f":
        cell.data_type="s"
    return cell


def export_pdf(source: Path, fmt: str, output: Path, progress) -> None:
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
            for page in pages(doc, progress):
                pix = page.get_pixmap(matrix=matrix)
                canvas.paste(Image.frombytes("RGB", (pix.width, pix.height), pix.samples), (0, top))
                top += pix.height
            canvas.save(output, "JPEG" if fmt=="jpg" else "PNG", quality=94)
        elif fmt == "txt":
            output.write_text("\n\f\n".join(page.get_text(sort=True) for page in pages(doc,progress)), encoding="utf-8")
        elif fmt == "docx":
            from docx import Document
            from docx.shared import Inches
            result = Document()
            for page in pages(doc, progress):
                if page.number:
                    result.add_page_break()
                result.add_heading(f"Page {page.number+1}", level=1)
                for block in page.get_text("dict", sort=True)["blocks"]:
                    if block["type"] == 0:
                        lines = ["".join(span["text"] for span in line["spans"]) for line in block["lines"]]
                        result.add_paragraph("\n".join(lines))
                    elif block["type"] == 1:
                        with Image.open(BytesIO(block["image"])) as image:
                            image.thumbnail((1600,1600),Image.Resampling.LANCZOS)
                            stream = BytesIO()
                            if "A" in image.getbands():
                                image.save(stream,"PNG")
                            else:
                                image.convert("RGB").save(stream,"JPEG",quality=82)
                            result.add_picture(stream,width=Inches(min(6,8*image.width/image.height)))
            result.save(output)
        elif fmt == "pptx":
            from pptx import Presentation
            result = Presentation()
            result.slide_width = 9144000
            result.slide_height = int(result.slide_width * doc[0].rect.height / doc[0].rect.width)
            for page in pages(doc, progress):
                slide = result.slides.add_slide(result.slide_layouts[6])
                scale = min(2,1600/max(page.rect.width,page.rect.height))
                pix = page.get_pixmap(matrix=fitz.Matrix(scale,scale))
                ratio = min(result.slide_width / pix.width, result.slide_height / pix.height)
                w, h = int(pix.width*ratio), int(pix.height*ratio)
                slide.shapes.add_picture(BytesIO(pix.tobytes("jpeg",jpg_quality=82)), (result.slide_width-w)//2,
                                         (result.slide_height-h)//2, w, h)
            result.save(output)
        elif fmt == "xlsx":
            from openpyxl import Workbook
            result = Workbook(write_only=True)
            for page in pages(doc, progress):
                sheet = result.create_sheet(f"Page {page.number+1}")
                for row in spreadsheet_rows(page):
                    sheet.append([literal(sheet, value) for value in row])
            result.save(output)
