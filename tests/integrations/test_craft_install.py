import hashlib
import io
import json
import ssl
import subprocess
import sys
from email.message import Message
from pathlib import Path
from unittest.mock import Mock
from urllib.error import HTTPError, URLError
from zipfile import ZipFile

import pytest

from app.domain.file_models import FileItem, OperationFile
from app.domain.operation_requests import ConversionRequest
from app.integrations.craft.bridge import CraftBridge, CraftError
from app.integrations.craft.install import BUNDLE_KEY_LENGTH, ENGINES, EngineRelease
from app.integrations.craft.releases import ReleaseRateLimitError, fetch_latest_release
from app.ui.operations.lifecycle import OperationLifecycleMixin
from app.workers.craft_worker import Cancelled, CraftWorker
from scripts.engines.bundle import bundle_engines


def test_manifest_only_lists_supported_engines():
    manifest = CraftBridge().root / "releases.json"
    assert set(json.loads(manifest.read_text(encoding="utf-8"))) == set(ENGINES)
    assert "vectorcraft" in ENGINES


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
    monkeypatch.setattr("app.integrations.craft.install.urlopen", download)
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
    monkeypatch.setattr("app.integrations.craft.install.urlopen", download)

    assert bridge.ensure("gridcraft", checkpoint=Mock(), status=Mock()) == cli
    assert not cache.exists()
    download.assert_not_called()


def test_installer_bundle_prepares_all_pinned_engines_and_works_offline(tmp_path, monkeypatch):
    root = tmp_path / "engines"
    root.mkdir()
    manifest = root / "releases.json"
    archives = {}
    releases = {}
    for engine in ENGINES:
        buffer = io.BytesIO()
        with ZipFile(buffer, "w") as archive:
            for name in (f"{engine}-cli.exe", "LICENSE-MIT", "LICENSE-APACHE", "NOTICE", "ATTRIBUTION.md"):
                archive.writestr(name, engine)
        payload = buffer.getvalue()
        url = (
            f"https://github.com/storytold/{engine}/releases/download/v0.20.0/{engine}-0.20.0-windows-x64-portable.zip"
        )
        archives[url] = payload
        releases[engine] = {"url": url, "size": len(payload), "sha256": hashlib.sha256(payload).hexdigest()}
    manifest.write_text(json.dumps(releases), encoding="utf-8")
    download = Mock(side_effect=lambda url, **_kwargs: io.BytesIO(archives[url]))
    monkeypatch.setattr("app.integrations.craft.install.urlopen", download)

    staging = tmp_path / "staging"
    manifest_hash = bundle_engines(manifest, staging)
    assert download.call_count == len(ENGINES)
    (staging / manifest_hash).rename(root / "bundled")
    download.reset_mock()
    bridge = CraftBridge(root, cache_root=tmp_path / "cache")
    for engine in ENGINES:
        cli = bridge.ensure(engine, checkpoint=Mock(), status=Mock())
        assert cli == root / "bundled" / engine / releases[engine]["sha256"][:BUNDLE_KEY_LENGTH] / f"{engine}-cli.exe"
        assert bridge.inspect_installation(engine) == (cli, "0.20.0")
    download.assert_not_called()

    for version in ("0.19.0", "0.20.0", "0.21.0"):
        update = bridge.cache_root / "gridcraft" / "releases" / version / "gridcraft-cli.exe"
        update.parent.mkdir(parents=True)
        update.touch()
        selected, current = bridge.inspect_installation("gridcraft")
        if version == "0.21.0":
            assert (selected, current) == (update, version)
        else:
            assert selected.is_relative_to(root / "bundled")
            assert current == "0.20.0"


@pytest.mark.parametrize(
    ("engine", "version", "in_cache"),
    [("pdfcraft", "0.22.0", False), ("deckcraft", "0.19.1", False), ("pdfcraft", "0.23.1", True)],
)
def test_repairs_existing_cli_with_offline_notices(engine, version, in_cache, craft_package, monkeypatch):
    bridge, cache, _ = craft_package
    directory = cache / engine / "releases" / version if in_cache else bridge.root / engine
    directory.mkdir(parents=True)
    cli = directory / f"{engine}-cli.exe"
    cli.write_bytes(b"existing CLI")
    (directory / "LICENSE-MIT").write_bytes(b"original MIT")
    (directory / "LICENSE-APACHE").write_bytes(b"original Apache")
    foxit = "licenses/pdf-backend/hayro-interpret/assets/LICENSE_FOXIT"
    (directory / "NOTICE").write_text(foxit if engine == "pdfcraft" else "DeckCraft", encoding="utf-8")
    attribution = directory / "ATTRIBUTION.md"
    attribution.write_bytes(b"original attribution" if in_cache else b"")
    upstream = Path(__file__).resolve().parents[2] / "licenses" / "craft" / engine / version
    probe = Mock(return_value=(f"{engine}-cli {version}", ""))
    network = Mock(side_effect=OSError("offline"))
    monkeypatch.setattr(bridge, "_execute_cli", probe)
    monkeypatch.setattr("app.integrations.craft.install.urlopen", network)

    for _ in range(2):
        assert bridge.ensure(engine, checkpoint=Mock(), status=Mock()) == cli

    assert cli.read_bytes() == b"existing CLI"
    assert (directory / "LICENSE-MIT").read_bytes() == b"original MIT"
    assert (directory / "LICENSE-APACHE").read_bytes() == b"original Apache"
    expected_attribution = b"original attribution" if in_cache else (upstream / "ATTRIBUTION.md").read_bytes()
    assert attribution.read_bytes() == expected_attribution
    if engine == "pdfcraft":
        assert (directory / foxit).read_bytes() == (upstream / foxit).read_bytes()
    assert probe.call_count == (0 if in_cache else 1)
    assert not list(directory.rglob(".license-*"))
    network.assert_not_called()


def test_retries_missing_license_after_network_failure(craft_package, monkeypatch):
    bridge, cache, archive = craft_package
    directory = cache / "gridcraft" / "releases" / "0.20.0"
    directory.mkdir(parents=True)
    with ZipFile(io.BytesIO(archive)) as package:
        for file in ("gridcraft-cli.exe", "LICENSE-MIT", "LICENSE-APACHE", "NOTICE"):
            (directory / file).write_bytes(package.read(f"portable/{file}"))
    attribution = directory / "ATTRIBUTION.md"
    network = Mock(side_effect=[OSError("offline"), io.BytesIO(b"credits")])
    log = Mock()
    monkeypatch.setattr("app.integrations.craft.install.urlopen", network)
    monkeypatch.setattr("app.integrations.craft.bridge._log_ignored_error", log)

    args = {"checkpoint": Mock(), "status": Mock()}
    assert bridge.ensure("gridcraft", **args) == directory / "gridcraft-cli.exe"
    assert not attribution.exists()
    log.assert_called_once()
    assert bridge.install_release("gridcraft", official_release("0.20.0", archive), **args).is_file()
    assert attribution.read_bytes() == b"credits"
    assert network.call_count == 2


def test_failed_or_cancelled_install_does_not_publish(craft_package, monkeypatch):
    bridge, cache, archive = craft_package
    download = Mock(side_effect=[io.BytesIO(b"truncated"), io.BytesIO(archive), io.BytesIO(archive)])
    monkeypatch.setattr("app.integrations.craft.install.urlopen", download)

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
    download = Mock(
        side_effect=[
            io.BytesIO(archive),
            OSError("offline"),
            io.BytesIO(archive),
            io.BytesIO(credits),
            io.BytesIO(assets),
        ]
    )
    monkeypatch.setattr("app.integrations.craft.install.urlopen", download)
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
    monkeypatch.setattr("app.integrations.craft.releases.urlopen", request)
    if asset_error is None:
        assert fetch_latest_release("gridcraft") == release
    else:
        with pytest.raises(CraftError, match="SHA-256"):
            fetch_latest_release("gridcraft")
    assert request.call_args.args[0].full_url == "https://api.github.com/repos/storytold/gridcraft/releases/latest"


@pytest.mark.parametrize(
    ("code", "reason", "headers", "body", "wait"),
    [
        (403, "rate limit exceeded", {}, b"", 60),
        (403, "Forbidden", {"X-RateLimit-Remaining": "0", "X-RateLimit-Reset": "1120"}, b"", 120),
        (403, "Forbidden", {}, b'{"message":"You exceeded a secondary rate limit."}', 60),
        (429, "Too Many Requests", {"Retry-After": "90"}, b"", 90),
    ],
)
def test_github_rate_limit_pauses_requests_for_all_engines(code, reason, headers, body, wait, monkeypatch):
    response_headers = Message()
    for name, value in headers.items():
        response_headers[name] = value
    error = HTTPError("https://api.github.com", code, reason, response_headers, io.BytesIO(body))
    request = Mock(side_effect=[error, HTTPError("https://api.github.com", 404, "Not Found", None, None)])
    now = Mock(return_value=1000)
    monkeypatch.setattr("app.integrations.craft.releases.urlopen", request)
    monkeypatch.setattr("app.integrations.craft.releases.time", now)
    monkeypatch.setattr("app.integrations.craft.releases._retry_at", 0)

    with pytest.raises(ReleaseRateLimitError, match="временно ограничил"):
        fetch_latest_release("gridcraft")
    now.return_value += wait - 1
    with pytest.raises(ReleaseRateLimitError):
        fetch_latest_release("pdfcraft")
    request.assert_called_once()

    now.return_value += 1
    with pytest.raises(CraftError, match="404"):
        fetch_latest_release("pdfcraft")
    assert request.call_count == 2


def test_github_forbidden_without_rate_limit_does_not_pause_other_releases(monkeypatch):
    error = HTTPError("https://api.github.com", 403, "Forbidden", Message(), None)
    request = Mock(side_effect=[error, OSError("offline")])
    monkeypatch.setattr("app.integrations.craft.releases.urlopen", request)
    monkeypatch.setattr("app.integrations.craft.releases._retry_at", 0)

    with pytest.raises(CraftError, match="GitHub вернул ошибку 403"):
        fetch_latest_release("gridcraft")
    with pytest.raises(CraftError, match="не удалось связаться с GitHub"):
        fetch_latest_release("pdfcraft")


def test_github_ssl_disconnect_has_a_readable_message(monkeypatch):
    error = URLError(ssl.SSLEOFError(ssl.SSL_ERROR_EOF, "UNEXPECTED_EOF_WHILE_READING"))
    monkeypatch.setattr("app.integrations.craft.releases.urlopen", Mock(side_effect=error))
    monkeypatch.setattr("app.integrations.craft.releases._retry_at", 0)
    debug_log = Mock()
    monkeypatch.setattr("app.integrations.craft.releases._debug_log", debug_log)

    with pytest.raises(CraftError) as caught:
        fetch_latest_release("wordcraft")

    assert str(caught.value) == (
        "wordcraft: не удалось связаться с GitHub. Проверьте подключение к интернету и повторите проверку обновлений."
    )
    assert caught.value.__cause__ is error
    message, level = debug_log.call_args.args
    assert "UNEXPECTED_EOF_WHILE_READING" in message
    assert level == "WARNING"


def test_craft_cli_cancellation_stops_running_process(tmp_path, monkeypatch):
    marker = tmp_path / "started"
    processes = []
    popen = subprocess.Popen

    def launch(*args, **kwargs):
        process = popen(*args, **kwargs)
        processes.append(process)
        return process

    def checkpoint():
        if marker.is_file():
            raise Cancelled

    monkeypatch.setattr("app.integrations.craft.bridge.subprocess.Popen", launch)
    child_script = "import sys, time; from pathlib import Path; Path(sys.argv[1]).touch(); time.sleep(30)"
    with pytest.raises(Cancelled):
        CraftBridge._execute_cli(
            "pdfcraft", Path(sys.executable), "-c", child_script, marker, timeout=5, checkpoint=checkpoint
        )
    assert marker.is_file()
    assert len(processes) == 1 and processes[0].poll() is not None


@pytest.mark.parametrize("remove_first_page", [False, True])
@pytest.mark.parametrize(("target", "engine"), [("PNG", "pdfcraft"), ("SVG", "vectorcraft")])
def test_retry_multipage_export_only_renders_missing_pages(tmp_path, monkeypatch, remove_first_page, target, engine):
    source = tmp_path / "report.pdf"
    source.write_bytes(b"fixture")
    item = FileItem(str(source))
    request = ConversionRequest("auto_document", target, "alongside", "")
    suffix = f".{target.lower()}"
    attempts = []

    def render(selected_engine, operation, **params):
        assert selected_engine == engine
        if operation == "page_count":
            return {"pages": 2}
        page = params["page"]
        attempts.append(page)
        if attempts == [0, 1]:
            raise CraftError("render failed")
        Path(params["output"]).write_bytes(b"image")
        return {}

    monkeypatch.setattr("app.workers.craft_worker.bridge.ensure", Mock())
    monkeypatch.setattr("app.workers.craft_worker.bridge.call", render)
    worker = CraftWorker(request, [OperationFile.from_item(item)])
    worker.run()
    assert attempts == [0, 1]
    assert worker.errors[0]["retryable"]
    first_page = tmp_path / f"report_0001{suffix}"
    assert first_page.is_file()
    if remove_first_page:
        first_page.unlink()

    host = OperationLifecycleMixin()
    host._operations = Mock(last_request=request, worker=None)
    host._collect_file_items_by_paths = Mock(return_value=[item])
    host._show_operation_starting = Mock()
    host._start_operation = Mock(return_value=False)
    host.show_russian_message_box = Mock(side_effect=[False, True])
    host._retry_failed_operation(worker.errors)
    host._start_operation.assert_not_called()
    host._retry_failed_operation(worker.errors)
    retry_request = host._start_operation.call_args.args[0]
    retry = CraftWorker(retry_request, [OperationFile.from_item(item)])
    retry.run()

    assert not retry.errors
    assert attempts[2:] == ([0, 1] if remove_first_page else [1])
    assert sorted(path.name for path in tmp_path.glob(f"*{suffix}")) == [
        f"report_0001{suffix}", f"report_0002{suffix}",
    ]


@pytest.mark.parametrize(
    ("extra_font", "wordcraft_fails", "expected"),
    [
        ("TimesNewRomanPS-BoldMT", False, b"formatted DOCX"),
        ("ArialMT", False, b"exported DOCX"),
        ("TimesNewRomanPS-BoldMT", True, b"exported DOCX"),
    ],
)
def test_pdf_to_docx_worker_preserves_single_font_and_reports_partial_content(
    tmp_path, monkeypatch, extra_font, wordcraft_fails, expected
):
    source = tmp_path / "Отчёт за год.PDF"
    source.write_bytes(b"source PDF")
    existing = source.with_suffix(".docx")
    existing.write_bytes(b"existing DOCX")

    def run(engine, command, *args, checkpoint):
        if engine == "wordcraft":
            assert command == "run"
            file_flag, docx, *commands, save_flag, output = args
            assert file_flag == "--file" and save_flag == "--save"
            assert Path(docx).read_bytes() == b"exported DOCX"
            assert commands == ["--cmd", "select.all", "--cmd", 'format.font={"name": "Times New Roman"}']
            if wordcraft_fails:
                raise CraftError("WordCraft failed")
            Path(output).write_bytes(b"formatted DOCX")
            return "", ""
        script_flag, script, report_flag = args
        assert (engine, command, script_flag, report_flag) == ("pdfcraft", "run", "--script", "--report")
        open_step, info_step, export_step = json.loads(script.read_text(encoding="utf-8"))
        assert open_step == {"tool": "doc_open", "args": {"path": str(source)}}
        assert info_step == {"tool": "doc_info", "args": {"doc": 1}}
        assert export_step["tool"] == "doc_export_office"
        assert export_step["args"]["doc"] == 1
        output = Path(export_step["args"]["path"])
        assert output.suffix == ".docx"
        output.write_bytes(b"exported DOCX")
        steps = [
            {"result": [{"doc": 1}]},
            {"result": [{"fonts": [{"name": "TimesNewRomanPSMT"}, {"name": extra_font}]}]},
            {"result": [{"truncated": True, "truncated_pages": [2]}]},
        ]
        return json.dumps({"steps": steps}), ""

    ensure = Mock()
    monkeypatch.setattr("app.workers.craft_worker.bridge.ensure", ensure)
    monkeypatch.setattr("app.workers.craft_worker.bridge.require", Mock())
    monkeypatch.setattr("app.workers.craft_worker.bridge._run", run)
    request = ConversionRequest("auto_document", "DOCX", "alongside", "", source_format="PDF")
    worker = CraftWorker(request, [OperationFile.from_item(FileItem(str(source)))])
    worker.run()

    assert not worker.errors
    engines = ["pdfcraft"] if extra_font == "ArialMT" else ["pdfcraft", "wordcraft"]
    assert [call.args[0] for call in ensure.call_args_list] == engines
    assert "на страницах 2" in str(worker.warnings)
    assert ("WordCraft failed" in str(worker.warnings)) == wordcraft_fails
    assert source.read_bytes() == b"source PDF"
    assert existing.read_bytes() == b"existing DOCX"
    exported, = set(tmp_path.glob("*.docx")) - {existing}
    assert exported.read_bytes() == expected
    assert set(tmp_path.iterdir()) == {source, existing, exported}


@pytest.mark.parametrize(
    ("source", "target", "engines"),
    [
        ("docx", "PDF", ["wordcraft"]),
        ("pdf", "WEBP", ["pdfcraft", "photocraft"]),
        ("pdf", "SVG", ["vectorcraft"]),
    ],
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
    statuses = []
    worker.status.connect(statuses.append)
    worker.run()

    assert not worker.errors
    assert statuses[:3] == [
        "Получено файлов: 2",
        "Проверка форматов и маршрутов конвертации",
        f"1/2: document-0.{source} → {target}",
    ]
    for engine in engines:
        assert statuses.count(f"Подготовка движка {engine}") == 1
    assert [call.args[0] for call in ensure.call_args_list] == engines
    assert sorted(path.name for path in tmp_path.glob(f"*.{target.lower()}")) == [
        f"document-{i}.{target.lower()}" for i in range(2)
    ]
