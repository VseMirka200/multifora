import json
from pathlib import Path
from unittest.mock import Mock

from app.integrations.craft.bridge import CraftBridge


def test_pdf_to_docx_uses_local_pdfcraft_export_and_returns_warnings(tmp_path, monkeypatch):
    source = tmp_path / "source.pdf"
    output = tmp_path / "source.docx"
    source.write_bytes(b"%PDF-1.7\\n")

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

        destination = Path(steps[1]["args"]["path"])
        destination.write_bytes(b"PK\\x03\\x04DOCX")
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
            ],
        }
        return json.dumps(report, ensure_ascii=False), ""

    monkeypatch.setattr(bridge, "_run", run)

    result = bridge.call("pdfcraft", "export_docx", input=str(source), output=str(output))

    assert output.read_bytes() == b"PK\\x03\\x04DOCX"
    assert result == {"warnings": "PdfCraft упрощает часть сложной вёрстки."}
