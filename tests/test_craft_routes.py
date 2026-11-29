from types import SimpleNamespace
from unittest.mock import Mock

import pytest

from app.core.conversion_formats import (
    CATEGORY_CONVERSION_TYPES,
    CONVERSION_CATEGORIES,
    compatible_targets_for_source,
    source_formats_for_category,
    target_formats_for_category,
)
from app.ui.mixins.worker_ops_mixin import WorkerOpsMixin
from app.workers.craft_worker import CraftWorker
from core.conversion_formats import FORMAT_EXTENSIONS, suffix_for_format
from core.craft_routes import route_for_path
from core.file_models import FileItem, OperationFile
from core.file_types import KNOWN_FILE_EXTENSIONS
from core.operation_requests import CompressionRequest


@pytest.mark.parametrize("category", CONVERSION_CATEGORIES)
def test_every_conversion_format_is_wired_from_queue_to_route(category):
    kind = CATEGORY_CONVERSION_TYPES[category]
    offered_targets = set()
    for source in source_formats_for_category(category):
        extensions = FORMAT_EXTENSIONS[source]
        targets = compatible_targets_for_source(category, source)
        assert targets, source
        assert set(extensions) <= KNOWN_FILE_EXTENSIONS
        for target in targets:
            assert suffix_for_format(target) in KNOWN_FILE_EXTENSIONS
            assert all(route_for_path("input" + extension, target, kind) for extension in extensions)
        offered_targets.update(targets)
    assert offered_targets == set(target_formats_for_category(category))


def test_shared_formats_dispatch_to_engine_for_selected_category():
    assert route_for_path("input.html", "PDF", "spreadsheet").engine == "gridcraft"
    assert route_for_path("input.html", "PDF", "auto_document").engine == "wordcraft"
    assert route_for_path("input.json", "XLSX", "spreadsheet").engine == "gridcraft"
    assert route_for_path("input.json", "XLSX", "auto_document") is None


def test_compression_filters_by_supported_formats_and_merge_accepts_mixed_documents():
    candidates = [SimpleNamespace(path=name) for name in ("first.jpe", "second.tif", "third.svg", "fourth.pdf")]
    ui = SimpleNamespace(combo_compress_type=SimpleNamespace(currentText=lambda: "Изображения"))
    assert WorkerOpsMixin._compression_files(ui, candidates) == candidates[:2]
    files = [SimpleNamespace(path="report.docx"), SimpleNamespace(path="appendix.pdf")]
    assert WorkerOpsMixin._detect_merge_output_format(files) == "pdf"


def test_compression_preserves_multiple_frames(tmp_path, monkeypatch):
    source = tmp_path / "animated.webp"
    original = b"multi-frame image"
    source.write_bytes(original)
    monkeypatch.setattr("app.workers.craft_worker.QImageReader", Mock(return_value=Mock(imageCount=lambda: 2)))
    ensure = Mock()
    monkeypatch.setattr("app.workers.craft_worker.bridge.ensure", ensure)
    request = CompressionRequest(50, "image", "auto", False, "replace", "")
    worker = CraftWorker(request, [OperationFile.from_item(FileItem(str(source)))])
    worker.run()

    ensure.assert_not_called()
    assert not worker.errors
    assert worker.warnings
    assert len(worker.compression_sizes) == 1
    assert source.read_bytes() == original
