import json
from pathlib import Path
from unittest.mock import Mock
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from app.integrations.craft.bridge import CraftBridge

W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"


def test_pdf_to_docx_uses_pdf_geometry_and_preserves_editable_text(tmp_path, monkeypatch):
    source = tmp_path / "source.pdf"
    output = tmp_path / "source.docx"
    source.write_bytes(b"%PDF-1.7\n")

    bridge = CraftBridge(tmp_path / "engines", cache_root=tmp_path / "cache")
    monkeypatch.setattr(bridge, "require", Mock())
    calls = 0

    def run(engine, *args, checkpoint=None):
        nonlocal calls
        calls += 1
        assert engine == "pdfcraft"
        assert args[0:2] == ("run", "--script")
        assert args[-1] == "--report"
        script = Path(args[2])
        steps = json.loads(script.read_text(encoding="utf-8"))
        assert steps[0] == {"tool": "doc_open", "args": {"path": str(source.resolve())}}

        if calls == 1:
            assert steps[1]["tool"] == "doc_export_office"
            assert steps[1]["args"]["doc"] == 1
            assert Path(steps[1]["args"]["path"]).suffix == ".docx"
            assert steps[2] == {"tool": "text_extract", "args": {"doc": 1, "format": "html"}}
            destination = Path(steps[1]["args"]["path"])
            document = (
                '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
                ">"
                "<w:body><w:p><w:r><w:t>Old export</w:t></w:r></w:p>"
                '<w:sectPr><w:pgSz w:w="11906" w:h="16838"/>'
                '<w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>'
                "</w:sectPr></w:body></w:document>"
            )
            with ZipFile(destination, "w") as archive:
                archive.writestr("word/document.xml", document)
            report = {
                "ok": True,
                "steps": [
                    {
                        "step": 1,
                        "tool": "doc_open",
                        "status": "ok",
                        "result": [{"doc": 1, "pages": 1}],
                    },
                    {
                        "step": 2,
                        "tool": "doc_export_office",
                        "status": "ok",
                        "result": [
                            {
                                "path": str(destination),
                                "format": "docx",
                                "bytes": 8,
                                "warnings": ["PdfCraft упрощает часть сложной вёрстки."],
                            }
                        ],
                    },
                    {
                        "step": 3,
                        "tool": "text_extract",
                        "status": "ok",
                        "result": [
                            {
                                "pages": [
                                    {
                                        "page": 1,
                                        "text": "Title Editable",
                                        "html": (
                                            '<p><span style="font-family:\'Arial\';'
                                            'font-size:14pt;color:#FF0000">'
                                            "<strong>Title</strong></span></p>"
                                            '<p><span style="font-family:\'Times New Roman\';'
                                            'font-size:12pt;color:#000000">'
                                            "Editable</span></p>"
                                        ),
                                        "styles_incomplete": False,
                                        "truncated": False,
                                    }
                                ],
                                "html_truncated": False,
                            }
                        ],
                    },
                ],
            }
            return json.dumps(report, ensure_ascii=False), ""

        assert calls == 2
        assert steps == [
            {"tool": "doc_open", "args": {"path": str(source.resolve())}},
            {"tool": "text_paragraphs", "args": {"doc": 1, "page": 1}},
            {"tool": "text_lines", "args": {"doc": 1, "page": 1}},
            {"tool": "doc_close", "args": {"doc": 1}},
        ]
        report = {
            "ok": True,
            "steps": [
                {
                    "step": 1,
                    "tool": "doc_open",
                    "status": "ok",
                    "result": [{"doc": 1, "pages": 1}],
                },
                {
                    "step": 2,
                    "tool": "text_paragraphs",
                    "status": "ok",
                    "result": [
                        {
                            "page": 1,
                            "count": 2,
                            "paragraphs": [
                                {
                                    "number": 1,
                                    "text": "Title",
                                    "editor_text": "Title",
                                    "rows": [[1]],
                                    "lines": [1],
                                    "box": [150, 100, 250, 112],
                                    "font": "TimesNewRomanPS-BoldMT",
                                    "size": 12,
                                },
                                {
                                    "number": 2,
                                    "text": "Editable",
                                    "editor_text": "Editable",
                                    "rows": [[2]],
                                    "lines": [2],
                                    "box": [100, 130, 300, 142],
                                    "font": "TimesNewRomanPSMT",
                                    "size": 12,
                                },
                            ],
                        }
                    ],
                },
                {
                    "step": 3,
                    "tool": "text_lines",
                    "status": "ok",
                    "result": [
                        {
                            "page": 1,
                            "count": 2,
                            "lines": [
                                {
                                    "number": 1,
                                    "text": "Title",
                                    "box": [150, 100, 250, 112],
                                    "font": "TimesNewRomanPS-BoldMT",
                                    "size": 12,
                                },
                                {
                                    "number": 2,
                                    "text": "Editable",
                                    "box": [100, 130, 300, 142],
                                    "font": "TimesNewRomanPSMT",
                                    "size": 12,
                                },
                            ],
                        }
                    ],
                },
                {"step": 4, "tool": "doc_close", "status": "ok", "result": [{"doc": 1}]},
            ],
        }
        return json.dumps(report, ensure_ascii=False), ""

    monkeypatch.setattr(bridge, "_run", run)

    result = bridge.call("pdfcraft", "export_docx", input=str(source), output=str(output))

    with ZipFile(output) as archive:
        root = ET.fromstring(archive.read("word/document.xml"))
    paragraphs = root.findall(".//" + W + "body/" + W + "p")
    assert len(paragraphs) == 2
    title_run = next(paragraphs[0].iter(W + "r"))
    props = title_run.find(W + "rPr")
    assert props.find(W + "rFonts").get(W + "ascii") == "Arial"
    assert props.find(W + "sz").get(W + "val") == "28"
    assert props.find(W + "b").get(W + "val") == "1"
    assert props.find(W + "color").get(W + "val") == "FF0000"
    assert paragraphs[0].find(W + "pPr/" + W + "jc").get(W + "val") == "center"
    assert calls == 2
    assert result == {"warnings": "PdfCraft упрощает часть сложной вёрстки."}
