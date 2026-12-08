import json
from pathlib import Path
from unittest.mock import Mock
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from app.integrations.craft.bridge import CraftBridge


def test_pdf_to_docx_uses_local_pdfcraft_export_and_returns_warnings(tmp_path, monkeypatch):
    source = tmp_path / "source.pdf"
    output = tmp_path / "source.docx"
    source.write_bytes(b"%PDF-1.7\n")

    bridge = CraftBridge(tmp_path / "engines", cache_root=tmp_path / "cache")
    monkeypatch.setattr(bridge, "require", Mock())

    def run(engine, *args, checkpoint=None):
        assert engine == "pdfcraft"
        assert args[0:2] == ("run", "--script")
        assert args[-1] == "--report"

        script = Path(args[2])
        steps = json.loads(script.read_text(encoding="utf-8"))
        assert steps[0] == {"tool": "doc_open", "args": {"path": str(source.resolve())}}
        assert steps[1]["tool"] == "doc_export_office"
        assert steps[1]["args"]["doc"] == 1
        assert Path(steps[1]["args"]["path"]).suffix == ".docx"
        assert steps[2] == {"tool": "text_extract", "args": {"doc": 1, "format": "html"}}

        destination = Path(steps[1]["args"]["path"])
        document = (
            '<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">'
            "<w:body><w:p><w:r><w:t>Editable</w:t></w:r></w:p></w:body></w:document>"
        )
        with ZipFile(destination, "w") as archive:
            archive.writestr("word/document.xml", document)
        report = {
            "ok": True,
            "steps": [
                {"step": 1, "tool": "doc_open", "status": "ok", "result": [{"id": 1}]},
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
                                    "html": (
                                        '<p><span style="font-family:\'Arial\';font-size:14pt;color:#FF0000">'
                                        "<strong>Editable</strong></span></p>"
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

    monkeypatch.setattr(bridge, "_run", run)

    result = bridge.call("pdfcraft", "export_docx", input=str(source), output=str(output))

    with ZipFile(output) as archive:
        root = ET.fromstring(archive.read("word/document.xml"))
    run = next(root.iter("{http://schemas.openxmlformats.org/wordprocessingml/2006/main}r"))
    props = run.find("{http://schemas.openxmlformats.org/wordprocessingml/2006/main}rPr")
    assert props.find("{http://schemas.openxmlformats.org/wordprocessingml/2006/main}rFonts").get(
        "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}ascii"
    ) == "Arial"
    assert result == {"warnings": "PdfCraft упрощает часть сложной вёрстки."}
