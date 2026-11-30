import hashlib
import io
import json
from pathlib import Path
from unittest.mock import Mock
from zipfile import ZipFile

import pytest

from app.workers.craft_worker import Cancelled, CraftWorker
from core.craft_bridge import CraftBridge, CraftError
from core.craft_install import ENGINES, EngineRelease
from core.craft_releases import fetch_latest_release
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
        package.writestr("portable/LICENSE-APACHE", b"apache")
        package.writestr("portable/NOTICE", b"notice")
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


def official_release(version: str, archive: bytes) -> EngineRelease:
    return EngineRelease(
        f"https://github.com/storytold/gridcraft/releases/download/v{version}/"
        f"gridcraft-{version}-windows-x64-portable.zip",
        len(archive),
        hashlib.sha256(archive).hexdigest(),
    )


def test_update_keeps_old_cli_and_publishes_with_original_notices(craft_package, monkeypatch):
    bridge, cache, archive = craft_package
    old_cli = bridge.root / "gridcraft/gridcraft-cli.exe"
    old_cli.parent.mkdir()
    old_cli.write_bytes(b"old CLI")
    monkeypatch.setattr(bridge, "_execute_cli", Mock(return_value=("gridcraft-cli 0.19.1 (build)", "")))
    assert bridge.inspect_installation("gridcraft") == (old_cli, "0.19.1")

    latest = official_release("0.20.0", archive)
    credits = b"# Credits\n[Asset manifest](ASSETS.md)"
    assets = b"# Asset attribution"
    download = Mock(side_effect=[
        io.BytesIO(archive), OSError("offline"), io.BytesIO(archive), io.BytesIO(credits), io.BytesIO(assets),
    ])
    monkeypatch.setattr("core.craft_install.urlopen", download)
    callbacks = {"checkpoint": Mock(), "status": Mock()}

    with pytest.raises(CraftError, match="offline"):
        bridge.install_release("gridcraft", latest, **callbacks)
    assert bridge.exe_path("gridcraft") == old_cli
    assert not (cache / "gridcraft/releases/0.20.0").exists()

    cli = bridge.install_release("gridcraft", latest, **callbacks)
    assert cli.read_bytes() == b"CLI"
    assert old_cli.read_bytes() == b"old CLI"
    assert (cli.parent / "LICENSE-APACHE").read_bytes() == b"apache"
    assert (cli.parent / "NOTICE").read_bytes() == b"notice"
    assert (cli.parent / "ATTRIBUTION.md").read_bytes() == credits
    assert (cli.parent / "ASSETS.md").read_bytes() == assets
    assert [call.args[0] for call in download.call_args_list[-2:]] == [
        "https://raw.githubusercontent.com/storytold/gridcraft/v0.20.0/ATTRIBUTION.md",
        "https://raw.githubusercontent.com/storytold/gridcraft/v0.20.0/ASSETS.md",
    ]
    restarted = CraftBridge(bridge.root, cache_root=cache)
    assert restarted.inspect_installation("gridcraft") == (cli, "0.20.0")
    assert restarted.ensure("gridcraft", **callbacks) == cli
    assert restarted.install_release("gridcraft", official_release("0.19.1", archive), **callbacks) == cli
    assert download.call_count == 5


@pytest.mark.parametrize("asset_error", [None, {"digest": None}, {"browser_download_url": "https://example.invalid/a"}])
def test_latest_release_checks_official_windows_asset_and_digest(asset_error, monkeypatch):
    release = official_release("0.20.0", b"zip")
    asset = {
        "name": "gridcraft-0.20.0-windows-x64-portable.zip",
        "browser_download_url": release.url,
        "size": release.size,
        "digest": f"sha256:{release.sha256}",
    }
    asset.update(asset_error or {})
    data = {"tag_name": "v0.20.0", "assets": [{"name": "gridcraft-0.20.0-windows-x64.msi"}, asset]}
    request = Mock(return_value=io.BytesIO(json.dumps(data).encode()))
    monkeypatch.setattr("core.craft_releases.urlopen", request)
    if asset_error is None:
        assert fetch_latest_release("gridcraft") == release
    else:
        with pytest.raises(CraftError, match="SHA-256"):
            fetch_latest_release("gridcraft")
    assert request.call_args.args[0].full_url == "https://api.github.com/repos/storytold/gridcraft/releases/latest"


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
