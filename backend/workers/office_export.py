"""Portable Office fallbacks. Convert slide content and paginate sheet values."""
import fitz
from backend.core.paths import ensure_safe_write_path


def export(source, output):
    output = ensure_safe_write_path(output)
    if source.suffix.lower()==".docx":
        from docx import Document
        from docx.table import Table
        with output.open("w",encoding="utf-8") as text:
            for block in Document(source).iter_inner_content():
                if isinstance(block,Table):
                    for row in block.rows:
                        print("\t".join(c.text for c in row.cells),file=text)
                else:
                    print(block.text,file=text)
        return
    with fitz.open() as pdf:
        if source.suffix.lower()==".pptx":
            slides(source,pdf)
        else:
            sheets(source,pdf)
        if not pdf.page_count:
            raise ValueError("No pages to export")
        pdf.subset_fonts()
        pdf.save(output,garbage=4,deflate=True,clean=True)


def slides(source,pdf):
    from pptx import Presentation
    from html import escape
    deck=Presentation(source)
    for slide in deck.slides:
        page=pdf.new_page(width=deck.slide_width.pt,height=deck.slide_height.pt)
        for shape in slide.shapes:
            rect=fitz.Rect(shape.left.pt,shape.top.pt,(shape.left+shape.width)/12700,
                           (shape.top+shape.height)/12700) & page.rect
            if rect.is_empty:
                continue
            if hasattr(shape,"image"):
                from backend.workers.doc_optimizer import compact
                limit = max(1,round(max(rect.width,rect.height)*144/72))
                page.insert_image(rect,stream=compact(shape.image.blob,82,limit))
            elif shape.has_text_frame or shape.has_table:
                text=shape.text if shape.has_text_frame else "\n".join(
                    " | ".join(c.text for c in r.cells) for r in shape.table.rows)
                page.insert_htmlbox(rect,escape(text).replace("\n","<br>"))


def sheets(source,pdf):
    from openpyxl import load_workbook
    from html import escape
    book=load_workbook(source,read_only=True,data_only=True)
    try:
        for sheet in book:
            for n,row in enumerate(sheet.values):
                if n%30==0:
                    page=pdf.new_page(width=842,height=595)
                    page.insert_htmlbox((22,12,820,48),escape(sheet.title))
                y=48+17*(n%30)
                text=" | ".join("" if cell is None else str(cell) for cell in row)
                page.insert_htmlbox((22,y,820,y+17),escape(text))
    finally:
        book.close()
