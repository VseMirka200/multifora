from xml.etree import ElementTree as ET
from zipfile import ZipFile

from app.integrations.craft.pdf_docx import apply_rich_pdf_styles

W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def _make_docx(path, runs):
    document = ET.Element(W + "document")
    body = ET.SubElement(document, W + "body")
    paragraph = ET.SubElement(body, W + "p")
    for text in runs:
        run = ET.SubElement(paragraph, W + "r")
        node = ET.SubElement(run, W + "t")
        node.text = text
    with ZipFile(path, "w") as archive:
        archive.writestr(
            "word/document.xml",
            ET.tostring(document, encoding="utf-8", xml_declaration=True),
        )


def _document_runs(path):
    with ZipFile(path) as archive:
        root = ET.fromstring(archive.read("word/document.xml"))
    return list(root.iter(W + "r"))


def test_rich_pdf_styles_are_applied_to_editable_docx_runs(tmp_path):
    output = tmp_path / "styled.docx"
    _make_docx(output, ["Editable", " plain"])

    result = apply_rich_pdf_styles(
        output,
        [
            {
                "text": "Editable plain",
                "html": (
                    '<p><span style="font-family:\'Arial\';font-size:14pt;color:#FF0000">'
                    "<strong>Editable</strong></span></p>"
                    '<p><span style="font-family:\'Times New Roman\';font-size:11pt">'
                    "plain</span></p>"
                ),
                "styles_incomplete": False,
                "truncated": False,
            }
        ],
    )

    assert result == {}
    first, second = _document_runs(output)
    first_props = first.find(W + "rPr")
    second_props = second.find(W + "rPr")
    assert first_props.find(W + "rFonts").get(W + "ascii") == "Arial"
    assert first_props.find(W + "sz").get(W + "val") == "28"
    assert first_props.find(W + "b").get(W + "val") == "1"
    assert first_props.find(W + "color").get(W + "val") == "FF0000"
    assert second_props.find(W + "rFonts").get(W + "ascii") == "Times New Roman"
    assert second_props.find(W + "sz").get(W + "val") == "22"
    assert second_props.find(W + "b").get(W + "val") == "0"


def test_incomplete_source_styles_are_reported_without_rasterizing_text(tmp_path):
    output = tmp_path / "partial.docx"
    _make_docx(output, ["Editable"])

    result = apply_rich_pdf_styles(
        output,
        [{"html": "<p>Editable</p>", "styles_incomplete": True, "truncated": True}],
    )

    assert "неполном извлечении оформления" in result["warnings"]
    assert "неполном извлечении текста" in result["warnings"]
    editable_text = "".join(
        node.text or "" for node in _document_runs(output)[0].iter(W + "t")
    )
    assert "Editable" in editable_text


def test_unmatched_text_does_not_corrupt_docx(tmp_path):
    output = tmp_path / "unmatched.docx"
    _make_docx(output, ["Different"])

    result = apply_rich_pdf_styles(
        output,
        [{"html": '<p><span style="font-size:12pt">Source</span></p>'}],
    )

    assert "Не удалось сопоставить стили" in result["warnings"]
    different_text = "".join(
        node.text or "" for node in _document_runs(output)[0].iter(W + "t")
    )
    assert "Different" in different_text


def test_docx_ignorable_namespaces_survive_style_update(tmp_path):
    output = tmp_path / "namespaces.docx"
    document = (
        '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" '
        'xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" '
        'xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" mc:Ignorable="w14">'
        "<w:body><w:p><w:r><w:t>Editable</w:t></w:r></w:p></w:body></w:document>"
    )
    with ZipFile(output, "w") as archive:
        archive.writestr("word/document.xml", document)

    apply_rich_pdf_styles(
        output,
        [{"html": '<p><span style="font-size:12pt">Editable</span></p>'}],
    )

    with ZipFile(output) as archive:
        updated = archive.read("word/document.xml")
    assert b'xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml"' in updated
    assert b'mc:Ignorable="w14"' in updated


def test_mixed_docx_run_is_split_at_pdf_style_boundaries(tmp_path):
    output = tmp_path / "mixed.docx"
    _make_docx(output, ["Bold plain"])

    result = apply_rich_pdf_styles(
        output,
        [
            {
                "text": "Bold plain",
                "html": (
                    '<p><span style="font-family:\'Arial\';font-size:12pt;color:#000000">'
                    "<strong>Bold</strong> plain</span></p>"
                )
            }
        ],
    )

    assert result == {}
    runs = _document_runs(output)
    assert ["".join(node.text or "" for node in run.iter(W + "t")) for run in runs] == [
        "Bold ",
        "plain",
    ]
    assert runs[0].find(W + "rPr/" + W + "b").get(W + "val") == "1"
    assert runs[1].find(W + "rPr/" + W + "b").get(W + "val") == "0"


def test_fallback_refuses_to_apply_styles_when_docx_reading_order_differs(tmp_path):
    output = tmp_path / "wrong-order.docx"
    _make_docx(output, ["Different"])
    with ZipFile(output) as archive:
        original = archive.read("word/document.xml")

    result = apply_rich_pdf_styles(
        output,
        [
            {
                "text": "Source",
                "html": '<p><span style="font-size:12pt">Source</span></p>',
            }
        ],
    )

    assert "Порядок текста" in result["warnings"]
    with ZipFile(output) as archive:
        assert archive.read("word/document.xml") == original
