import hashlib
import io
import json
from pathlib import Path
from unittest.mock import Mock
from zipfile import ZipFile

import pytest

from app.workers.craft_worker import Cancelled, CraftWorker
from core.craft_bridge import CraftBridge, CraftError
from core.craft_install import ENGINES
from core.file_models import FileItem, OperationFile
from core.operation_requests import ConversionRequest


@pytest.fixture
def craft_package(tmp_path):
    buffer = io.BytesIO()
    with ZipFile(buffer, "w") as package:
        package.writestr("portable/gridcraft-cli.exe", b"CLI")
        package.writestr("portable/gridcraft.exe", b"editor")
        package.writestr("portable/runtime/helper.dll", b"runtime")
        package.writestr("portable/LICENSE-MIT", b"license")
    archive = buffer.getvalue()
    manifest = {
        engine: {
            "url": f"https://example.invalid/{engine}.zip",
            "size": len(archive),
            "sha256": hashlib.sha256(archive).hexdigest(),
        }
        for engine in ENGINES
    }
    (tmp_path / "releases.json").write_text(json.dumps(manifest), encoding="utf-8")
    cache = tmp_path / "cache"
    return CraftBridge(tmp_path, cache_root=cache), cache, archive


def test_installs_and_reuses_only_selected_cli(craft_package, monkeypatch):
    bridge, cache, archive = craft_package
    monkeypatch.chdir(cache.parent)
    bridge.cache_root = Path(cache.name)
    download = Mock(return_value=io.BytesIO(archive))
    monkeypatch.setattr("core.craft_install.urlopen", download)
    assert not bridge.available("gridcraft")
    download.assert_not_called()

    callbacks = {"checkpoint": Mock(), "status": Mock()}
    cli = bridge.ensure("gridcraft", **callbacks)
    assert cli.read_bytes() == b"CLI"
    assert (cli.parent / "runtime/helper.dll").is_file()
    assert (cli.parent / "LICENSE-MIT").is_file()
    assert not (cli.parent / "gridcraft.exe").exists()
    assert list(cache.iterdir()) == [cache / "gridcraft"]
    assert bridge.exe_path("gridcraft") == cli
    assert bridge.ensure("gridcraft", **callbacks) == cli
    download.assert_called_once_with("https://example.invalid/gridcraft.zip", timeout=30)


def test_bundled_cli_skips_download(craft_package, monkeypatch, tmp_path):
    bridge, cache, _ = craft_package
    cli = tmp_path / "gridcraft/gridcraft-cli.exe"
    cli.parent.mkdir()
    cli.touch()
    download = Mock()
    monkeypatch.setattr("core.craft_install.urlopen", download)

    assert bridge.ensure("gridcraft", checkpoint=Mock(), status=Mock()) == cli
    assert not cache.exists()
    download.assert_not_called()


def test_failed_or_cancelled_install_does_not_publish(craft_package, monkeypatch):
    bridge, cache, archive = craft_package
    download = Mock(side_effect=[io.BytesIO(b"truncated"), io.BytesIO(archive), io.BytesIO(archive)])
    monkeypatch.setattr("core.craft_install.urlopen", download)

    with pytest.raises(CraftError, match="контрольная сумма"):
        bridge.ensure("gridcraft", checkpoint=Mock(), status=Mock())
    assert not bridge.available("gridcraft")
    assert not list((cache / "gridcraft").iterdir())

    with pytest.raises(Cancelled):
        bridge.ensure("gridcraft", checkpoint=Mock(side_effect=[None, Cancelled()]), status=Mock())
    assert not bridge.available("gridcraft")
    assert not list((cache / "gridcraft").iterdir())
    assert bridge.ensure("gridcraft", checkpoint=Mock(), status=Mock()).is_file()


@pytest.mark.parametrize(
    ("source", "target", "engines"),
    [("docx", "PDF", ["wordcraft"]), ("pdf", "WEBP", ["pdfcraft", "photocraft"])],
)
def test_conversion_prepares_engines_once_per_batch(source, target, engines, tmp_path, monkeypatch):
    sources = []
    for i in range(2):
        path = tmp_path / f"document-{i}.{source}"
        path.touch()
        sources.append(OperationFile.from_item(FileItem(str(path))))

    def convert(_engine, operation, **params):
        if operation == "page_count":
            return {"pages": 1}
        Path(params["output"]).write_bytes(b"converted")
        return {}

    ensure = Mock()
    monkeypatch.setattr("app.workers.craft_worker.bridge.ensure", ensure)
    monkeypatch.setattr("app.workers.craft_worker.bridge.call", convert)
    worker = CraftWorker(ConversionRequest("auto_document", target, "alongside", ""), sources)
    worker.run()

    assert not worker.errors
    assert [call.args[0] for call in ensure.call_args_list] == engines
    assert sorted(path.name for path in tmp_path.glob(f"*.{target.lower()}")) == [
        f"document-{i}.{target.lower()}" for i in range(2)
    ]
