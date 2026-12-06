"""Create synthetic large documents locally (python-docx, ReportLab and Pillow)."""
import argparse
from io import BytesIO
from pathlib import Path
import random

from docx import Document
from docx.shared import Inches
from PIL import Image
from reportlab.pdfgen.canvas import Canvas


def generate(directory, pages):
    directory.mkdir(parents=True,exist_ok=True)
    word=Document()
    pdf=Canvas(str(directory/f"pages-{pages}.pdf"),pageCompression=1,invariant=1)
    for page in range(1,pages+1):
        title=f"Section {page:04}"
        paragraph=word.add_paragraph(title)
        if page>1: paragraph.paragraph_format.page_break_before=True
        word.add_paragraph(f"Measured document, deterministic body on page {page}.")
        pdf.drawString(65,730,title)
        pdf.drawString(65,707,"Synthetic PDF for first-page rendering and navigation.")
        pdf.showPage()
    word.save(directory/f"pages-{pages}.docx")
    pdf.save()
    media=Document()
    seed=random.Random(9473)
    for i in range(32):
        pic=Image.frombytes("RGB",(300,300),seed.randbytes(300*300*3))
        data=BytesIO();pic.save(data,"PNG");data.seek(0)
        media.add_picture(data,width=Inches(2.4))
        media.add_paragraph(f"Image {i+1}")
    nested=media.add_table(rows=2,cols=3)
    nested.cell(0,0).merge(nested.cell(0,1)).text="United cells"
    inner=nested.cell(1,1).add_table(rows=2,cols=2)
    inner.cell(0,0).add_table(rows=2,cols=2).cell(1,1).text="Nested detail"
    media.save(directory/"images-nested.docx")


if __name__ == "__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory",type=Path)
    parser.add_argument("--pages",type=int,default=1000)
    args=parser.parse_args()
    generate(args.directory,args.pages)
