"""Build redistributable, deterministic inputs; never run during measurement."""

from __future__ import annotations

import csv
import hashlib
import html
import io
import json
from datetime import datetime
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

from docx import Document
from docx.opc.constants import RELATIONSHIP_TYPE
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from pptx import Presentation
from pptx.util import Inches, Pt
from reportlab.pdfgen.canvas import Canvas

ROOT = Path(__file__).resolve().parent
CORPUS = ROOT / "corpus"
SIZES = {"small": 1, "medium": 25, "large": 100}
URL = "https://example.org/reference"
DATE = datetime(2026, 1, 1)


def section(number: int) -> dict:
    return {
        "heading": f"Section {number:05d}",
        "paragraph": (
            f"RECORD{number:05d}: The coastal observatory recorded stable temperatures. "
            "Researchers compared the morning readings with the previous survey."
        ),
        "bullet": f"Inspect sensor{number:05d} before sunrise.",
        "row": [f"sensor{number:05d}", "7", "12.50"],
    }


def plain(sections: list[dict]) -> str:
    return (
        "\n\n".join(
            "\n".join(
                [s["heading"], s["paragraph"], s["bullet"], "Item Units Cost", " ".join(s["row"])]
            )
            for s in sections
        )
        + "\n"
    )


def html_section(s: dict) -> str:
    return (
        f"<h1>{s['heading']}</h1><p>{s['paragraph']}</p>"
        f"<ul><li>{s['bullet']}</li></ul>"
        "<table><thead><tr><th>Item</th><th>Units</th><th>Cost</th></tr></thead>"
        "<tbody><tr>" + "".join(f"<td>{v}</td>" for v in s["row"]) + "</tr></tbody></table>"
    )


def write_zip(path: Path, entries: list[tuple[str, bytes]]) -> None:
    with ZipFile(path, "w") as archive:
        for name, data in entries:
            info = ZipInfo(name, (2026, 1, 1, 0, 0, 0))
            info.compress_type = 0 if name == "mimetype" else ZIP_DEFLATED
            info.external_attr = 0o100644 << 16
            archive.writestr(info, data)


def normalize_zip(path: Path) -> None:
    with ZipFile(path) as archive:
        entries = [(name, archive.read(name)) for name in archive.namelist()]
    write_zip(path, entries)


def write_docx(path: Path, sections: list[dict]) -> None:
    doc = Document()
    doc.core_properties.created = DATE
    doc.core_properties.modified = DATE
    doc.core_properties.author = "x2md contributors"
    for s in sections:
        doc.add_heading(s["heading"], level=1)
        doc.add_paragraph(s["paragraph"])
        doc.add_paragraph(s["bullet"], style="List Bullet")
        table = doc.add_table(rows=2, cols=3)
        for cells, values in zip(table.rows, [["Item", "Units", "Cost"], s["row"]], strict=True):
            for cell, value in zip(cells.cells, values, strict=True):
                cell.text = value
    paragraph = doc.add_paragraph()
    link = OxmlElement("w:hyperlink")
    link.set(qn("r:id"), doc.part.relate_to(URL, RELATIONSHIP_TYPE.HYPERLINK, is_external=True))
    run = OxmlElement("w:r")
    text = OxmlElement("w:t")
    text.text = "Reference guide"
    run.append(text)
    link.append(run)
    paragraph._p.append(link)
    doc.save(path)
    normalize_zip(path)


def write_pptx(path: Path, sections: list[dict]) -> None:
    presentation = Presentation()
    presentation.core_properties.created = DATE
    presentation.core_properties.modified = DATE
    presentation.core_properties.author = "x2md contributors"
    for s in sections:
        slide = presentation.slides.add_slide(presentation.slide_layouts[5])
        slide.shapes.title.text = s["heading"]
        body = slide.shapes.add_textbox(Inches(0.5), Inches(1.5), Inches(9), Inches(2))
        body.text_frame.word_wrap = True
        body.text_frame.paragraphs[0].text = s["paragraph"]
        body.text_frame.paragraphs[0].font.size = Pt(18)
        bullet = body.text_frame.add_paragraph()
        bullet.text = s["bullet"]
        bullet.font.size = Pt(18)
        table = slide.shapes.add_table(2, 3, Inches(0.5), Inches(4), Inches(8), Inches(1)).table
        for i, values in enumerate([["Item", "Units", "Cost"], s["row"]]):
            for j, value in enumerate(values):
                table.cell(i, j).text = value
    presentation.save(path)
    normalize_zip(path)


def write_pdf(path: Path, sections: list[dict]) -> None:
    # Built-in fonts and invariant mode avoid host font and timestamp differences.
    canvas = Canvas(str(path), pagesize=(612, 792), invariant=1, pageCompression=1)
    canvas.setAuthor("x2md contributors")
    canvas.setTitle("Observatory report")
    for s in sections:
        canvas.setFont("Helvetica-Bold", 20)
        canvas.drawString(40, 740, s["heading"])
        canvas.setFont("Helvetica", 11)
        text = canvas.beginText(40, 700)
        text.setLeading(18)
        # A fixed split fits the page and preserves every word.
        words = s["paragraph"].split()
        text.textLine(" ".join(words[:11]))
        text.textLine(" ".join(words[11:]))
        text.textLine(s["bullet"])
        canvas.drawText(text)
        for y, row in [(610, ["Item", "Units", "Cost"]), (585, s["row"])]:
            for x, value in zip([40, 220, 350], row, strict=True):
                canvas.drawString(x, y, value)
        canvas.showPage()
    canvas.save()


def write_epub(path: Path, sections: list[dict]) -> None:
    entries = [
        ("mimetype", b"application/epub+zip"),
        (
            "META-INF/container.xml",
            b'<?xml version="1.0"?><container version="1.0" '
            b'xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
            b'<rootfiles><rootfile full-path="OEBPS/content.opf" '
            b'media-type="application/oebps-package+xml"/></rootfiles></container>',
        ),
    ]
    items, spine, navigation = [], [], []
    for number, s in enumerate(sections, 1):
        name = f"section{number:05d}.xhtml"
        body = html_section(s)
        entries.append(
            (
                f"OEBPS/{name}",
                (
                    '<?xml version="1.0" encoding="UTF-8"?>'
                    '<html xmlns="http://www.w3.org/1999/xhtml"><head>'
                    f"<title>{s['heading']}</title></head><body>{body}</body></html>"
                ).encode(),
            )
        )
        items.append(f'<item id="s{number}" href="{name}" media-type="application/xhtml+xml"/>')
        spine.append(f'<itemref idref="s{number}"/>')
        navigation.append(f'<li><a href="{name}">{html.escape(s["heading"])}</a></li>')
    entries.append(
        (
            "OEBPS/nav.xhtml",
            (
                '<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">'
                '<head><title>Contents</title></head><body><nav epub:type="toc"><ol>'
                + "".join(navigation)
                + "</ol></nav></body></html>"
            ).encode(),
        )
    )
    entries.append(
        (
            "OEBPS/content.opf",
            (
                '<?xml version="1.0"?><package version="3.0" unique-identifier="book" '
                'xmlns="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">'
                '<dc:identifier id="book">urn:x2md:observatory</dc:identifier>'
                "<dc:title>Observatory report</dc:title><dc:language>en</dc:language>"
                '<meta property="dcterms:modified">2026-01-01T00:00:00Z</meta></metadata><manifest>'
                '<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" '
                'properties="nav"/>'
                + "".join(items)
                + "</manifest><spine>"
                + "".join(spine)
                + "</spine></package>"
            ).encode(),
        )
    )
    write_zip(path, entries)


def main() -> None:
    CORPUS.mkdir(exist_ok=True)
    cases = []
    for size, count in SIZES.items():
        sections = [section(i) for i in range(1, count + 1)]
        text = plain(sections)
        (CORPUS / f"report-{size}.txt").write_text(text, encoding="utf-8", newline="\n")
        rich_text = text + "\nReference guide\n"
        (CORPUS / f"reference-{size}.txt").write_text(rich_text, encoding="utf-8", newline="\n")
        (CORPUS / f"report-{size}.html").write_text(
            '<!doctype html><html lang="en"><head><meta charset="utf-8">'
            "<title>Observatory report</title></head><body>"
            + "".join(map(html_section, sections))
            + f'<p><a href="{URL}">Reference guide</a></p></body></html>\n',
            encoding="utf-8",
            newline="\n",
        )
        csv_buffer = io.StringIO(newline="")
        writer = csv.writer(csv_buffer, lineterminator="\n")
        writer.writerow(["Record", "Item", "Units", "Cost"])
        writer.writerows([f"RECORD{i:05d}", *s["row"]] for i, s in enumerate(sections, 1))
        csv_text = csv_buffer.getvalue()
        (CORPUS / f"report-{size}.csv").write_text(csv_text, encoding="utf-8", newline="\n")
        write_docx(CORPUS / f"report-{size}.docx", sections)
        write_pptx(CORPUS / f"report-{size}.pptx", sections)
        write_pdf(CORPUS / f"report-{size}.pdf", sections)
        write_epub(CORPUS / f"report-{size}.epub", sections)
        for extension in ("csv", "docx", "epub", "html", "pdf", "pptx", "txt"):
            path = CORPUS / f"report-{size}.{extension}"
            checks = {}
            if extension in {"docx", "epub", "html", "pptx"}:
                checks["heading"] = "Section 00001"
            if extension in {"csv", "docx", "epub", "html", "pptx"}:
                checks["table"] = (["Record"] if extension == "csv" else []) + [
                    "Item",
                    "Units",
                    "Cost",
                ]
            if extension in {"docx", "html"}:
                checks["link"] = {"text": "Reference guide", "url": URL}
            cases.append(
                {
                    "id": path.stem + "-" + extension,
                    "file": path.name,
                    "format": extension,
                    "sections": count,
                    "bytes": path.stat().st_size,
                    "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
                    "reference": (
                        path.name
                        if extension == "csv"
                        else f"reference-{size}.txt"
                        if extension in {"html", "docx"}
                        else f"report-{size}.txt"
                    ),
                    "structure_checks": checks,
                }
            )
    manifest = {"schema": 1, "description": "Synthetic observatory reports", "cases": cases}
    (CORPUS / "manifest.json").write_text(
        json.dumps(manifest, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    print(f"Wrote {len(cases)} cases to {CORPUS}")


if __name__ == "__main__":
    main()
