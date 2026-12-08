from xml.etree import ElementTree as ET
from zipfile import ZipFile

from app.integrations.craft.pdf_docx_layout import apply_pdf_layout

W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def _make_docx(path, *, image=False):
    document = ET.Element(W + "document")
    body = ET.SubElement(document, W + "body")
    paragraph = ET.SubElement(body, W + "p")
    run = ET.SubElement(paragraph, W + "r")
    node = ET.SubElement(run, W + "t")
    node.text = "Old export"
    section = ET.SubElement(body, W + "sectPr")
    ET.SubElement(section, W + "pgSz", {W + "w": "12000", W + "h": "16000"})
    ET.SubElement(
        section,
        W + "pgMar",
        {
            W + "top": "1440",
            W + "right": "1440",
            W + "bottom": "1440",
            W + "left": "1440",
        },
    )
    with ZipFile(path, "w") as archive:
        archive.writestr(
            "word/document.xml",
            ET.tostring(document, encoding="utf-8", xml_declaration=True),
        )
        if image:
            archive.writestr("word/media/image1.png", b"not-a-real-image")


def _fixture():
    rich_pages = [
        {
            "page": 1,
            "text": "Title Editable line next",
            "html": (
                '<p><span style="font-family:\'Times New Roman\';font-size:12pt;color:#000000">'
                "<strong>Title</strong></span></p>"
                '<p><span style="font-family:\'Times New Roman\';font-size:12pt;color:#000000">'
                "Editable line next</span></p>"
            ),
            "styles_incomplete": False,
            "truncated": False,
        }
    ]
    layout_pages = [
        {
            "page": 1,
            "paragraphs": [
                {
                    "paragraph": 1,
                    "text": "Title",
                    "editor_text": "Title",
                    "rows": [[1]],
                    "lines": [1],
                    "box": [125, 50, 225, 62],
                    "font": "TimesNewRomanPS-BoldMT",
                    "size": 12,
                },
                {
                    "paragraph": 2,
                    "text": "Editable line next",
                    "editor_text": "Editable line\nnext",
                    "rows": [[2], [3]],
                    "lines": [2, 3],
                    "box": [100, 70, 250, 96],
                    "font": "TimesNewRomanPSMT",
                    "size": 12,
                },
            ],
            "lines": [
                {
                    "number": 1,
                    "text": "Title",
                    "box": [125, 50, 225, 62],
                    "font": "TimesNewRomanPS-BoldMT",
                    "size": 12,
                },
                {
                    "number": 2,
                    "text": "Editable line",
                    "box": [100, 70, 250, 82],
                    "font": "TimesNewRomanPSMT",
                    "size": 12,
                },
                {
                    "number": 3,
                    "text": "next",
                    "box": [100, 83.8, 140, 95.8],
                    "font": "TimesNewRomanPSMT",
                    "size": 12,
                },
            ],
        }
    ]
    return rich_pages, layout_pages


def test_pdf_layout_rebuilds_editable_text_with_position_and_line_breaks(tmp_path):
    output = tmp_path / "layout.docx"
    _make_docx(output)
    rich_pages, layout_pages = _fixture()

    result = apply_pdf_layout(output, rich_pages, layout_pages)

    assert result == {"applied": True, "warnings": ""}
    with ZipFile(output) as archive:
        root = ET.fromstring(archive.read("word/document.xml"))
    paragraphs = root.findall(".//" + W + "body/" + W + "p")
    assert len(paragraphs) == 2
    assert "".join(node.text or "" for node in root.iter(W + "t")) == "TitleEditable linenext"
    assert paragraphs[0].find(W + "pPr/" + W + "jc").get(W + "val") == "center"
    assert paragraphs[1].find(W + "pPr/" + W + "jc").get(W + "val") == "both"
    assert len(paragraphs[1].findall(".//" + W + "br")) == 1

    title_run = next(paragraphs[0].iter(W + "r"))
    title_props = title_run.find(W + "rPr")
    assert title_props.find(W + "rFonts").get(W + "ascii") == "Times New Roman"
    assert title_props.find(W + "sz").get(W + "val") == "24"
    assert title_props.find(W + "b").get(W + "val") == "1"

    section = root.find(".//" + W + "sectPr")
    margins = section.find(W + "pgMar")
    assert margins.get(W + "left") == "2000"
    assert margins.get(W + "right") == "7000"
    assert margins.get(W + "top") == "960"


def test_pdf_layout_falls_back_when_export_contains_images(tmp_path):
    output = tmp_path / "image.docx"
    _make_docx(output, image=True)
    with ZipFile(output) as archive:
        original = archive.read("word/document.xml")
    rich_pages, layout_pages = _fixture()

    result = apply_pdf_layout(output, rich_pages, layout_pages)

    assert result["applied"] is False
    assert "изображения" in result["warnings"]
    with ZipFile(output) as archive:
        assert archive.read("word/document.xml") == original


def test_pdf_layout_falls_back_when_extracted_text_does_not_match(tmp_path):
    output = tmp_path / "mismatch.docx"
    _make_docx(output)
    rich_pages, layout_pages = _fixture()
    layout_pages[0]["paragraphs"][0]["editor_text"] = "Different"

    result = apply_pdf_layout(output, rich_pages, layout_pages)

    assert result["applied"] is False
    assert "не совпали" in result["warnings"]


def test_pdf_layout_keeps_blank_visual_rows_as_editable_line_breaks(tmp_path):
    output = tmp_path / "blank-row.docx"
    _make_docx(output)
    rich_pages = [
        {
            "page": 1,
            "text": "A B",
            "html": '<p><span style="font-size:12pt">A B</span></p>',
        }
    ]
    layout_pages = [
        {
            "page": 1,
            "paragraphs": [
                {
                    "number": 1,
                    "text": "A\n\nB",
                    "editor_text": "A\n\nB",
                    "rows": [[1], [], [2]],
                    "box": [100, 50, 200, 90],
                    "font": "TimesNewRomanPSMT",
                    "size": 12,
                }
            ],
            "lines": [
                {"number": 1, "text": "A", "box": [100, 50, 110, 62]},
                {"number": 2, "text": "B", "box": [100, 78, 110, 90]},
            ],
        }
    ]

    result = apply_pdf_layout(output, rich_pages, layout_pages)

    assert result == {"applied": True, "warnings": ""}
    with ZipFile(output) as archive:
        root = ET.fromstring(archive.read("word/document.xml"))
    paragraph = root.find(".//" + W + "body/" + W + "p")
    assert len(paragraph.findall(".//" + W + "br")) == 2
