from types import SimpleNamespace
from unittest.mock import Mock

import pytest

from app.domain.conversion_formats import FORMAT_EXTENSIONS, suffix_for_format
from app.domain.craft_routes import route, route_for_path
from app.domain.file_models import FileItem, OperationFile
from app.domain.file_types import KNOWN_FILE_EXTENSIONS
from app.domain.merge import plan_merge
from app.domain.operation_requests import CompressionRequest, ConversionRequest
from app.services.craft_operations import CraftOperations
from app.ui.operations.actions import WorkerOpsMixin
from app.ui.operations.conversion.formats import (
    CATEGORY_CONVERSION_TYPES,
    CONVERSION_CATEGORIES,
    compatible_targets_for_source,
    source_formats_for_category,
    target_formats_for_category,
)
from app.workers.craft_worker import CraftWorker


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
    assert route_for_path("input.csv", "XLSX", "spreadsheet").engine == "gridcraft"
    assert route_for_path("input.json", "XLSX", "spreadsheet") is None
    assert route_for_path("input.json", "XLSX", "auto_document") is None


def test_conversion_targets_distinguish_source_support_and_format_aliases():
    assert "DOCX" in compatible_targets_for_source("Документы", "PDF")
    assert route_for_path("input.PDF", "DOCX", "auto_document").engine == "pdfcraft"
    assert not compatible_targets_for_source("Документы", "XLSX")
    assert "JPEG" not in compatible_targets_for_source("Изображения", "JPG")
    assert route_for_path("input.HTM", "DOCX", "auto_document").engine == "wordcraft"


@pytest.mark.parametrize(
    ("label", "extension", "category", "target"),
    [
        ("AI", ".ai", "Изображения", "PNG"),
        ("PSD", ".psd", "Изображения", "PNG"),
        ("PPSX", ".ppsx", "Презентации", "PDF"),
        ("XLSB", ".xlsb", "Таблицы", "XLSX"),
        ("XML", ".xml", "Документы", "DOCX"),
    ],
)
def test_unsupported_conversion_pairs_remain_available_for_queue(label, extension, category, target):
    kind = CATEGORY_CONVERSION_TYPES[category]
    assert extension in KNOWN_FILE_EXTENSIONS
    assert route(label, target, kind) is None
    assert route_for_path("input" + extension, target, kind) is None


def test_svg_formats_are_available_in_the_correct_categories():
    assert set(compatible_targets_for_source("Изображения", "SVG")) == {
        "SVGZ", "AI", "EPS", "DXF", "EMF", "WMF", "PDF", "PNG", "JPG", "JPEG", "GIF", "WEBP", "BMP", "TIFF",
    }
    for extension in (".svgz", ".ai", ".eps", ".epsf", ".dxf", ".emf", ".wmf"):
        assert route_for_path("input" + extension, "SVG", "auto_image").engine == "vectorcraft"
    assert "SVG" in compatible_targets_for_source("Документы", "PDF")
    assert route("PDF", "SVG", "auto_document").operation == "render_pages"


def test_raster_files_cannot_be_converted_to_vector_formats():
    for vector_format in ("DXF", "EPS", "AI"):
        assert route("PDF", vector_format, "auto_document") is None
        assert route("PNG", vector_format, "auto_image") is None
    assert route("PNG", "SVG", "auto_image") is None


@pytest.mark.parametrize(
    ("extension", "source_format", "target"),
    [(".ODT", "DOCX", "PDF"), (".PDF", "PDF", "ODT"), (".SVG", None, "PNG"), (".unknown", None, "PDF")],
)
def test_conversion_rejects_incompatible_extension_before_preparing_cli(
    tmp_path,
    monkeypatch,
    extension,
    source_format,
    target,
):
    source = tmp_path / f"input{extension}"
    source.write_bytes(b"source")
    ensure = Mock()
    call = Mock()
    monkeypatch.setattr("app.workers.craft_worker.bridge.ensure", ensure)
    monkeypatch.setattr("app.workers.craft_worker.bridge.call", call)
    request = ConversionRequest("auto_document", target, "alongside", "", source_format=source_format)
    worker = CraftWorker(request, [OperationFile.from_item(FileItem(str(source)))])
    worker.run()

    assert len(worker.errors) == 1
    ensure.assert_not_called()
    call.assert_not_called()
    assert list(tmp_path.iterdir()) == [source]
    assert source.read_bytes() == b"source"


def test_compression_filters_by_supported_formats():
    names = ("first.jpe", "second.tif", "third.svg", "fourth.pdf", "a.PPTX")
    candidates = [SimpleNamespace(path=name) for name in names]
    ui = SimpleNamespace(combo_compress_type=SimpleNamespace(currentData=lambda: "image"))
    assert WorkerOpsMixin._compression_files(ui, candidates) == candidates[:2]
    ui.combo_compress_type.currentData = lambda: "pdf"
    assert WorkerOpsMixin._compression_files(ui, candidates) == [candidates[3]]


@pytest.mark.parametrize(
    ("paths", "order", "formats"),
    [
        (("report.docx", "appendix.PDF"), (), ("pdf",)),
        (("report.docx", "appendix.docx"), (), ("docx", "pdf")),
        (("report.docx", "appendix.docx"), ((1, 0), (0, 0)), ("pdf",)),
    ],
)
def test_merge_plan_preserves_file_order_and_limits_output_format(paths, order, formats):
    stamps = ((0, 1, 2, 3), (0, 2, 3, 4))
    plan = plan_merge(paths, page_order=order, source_stamps=stamps)

    assert plan.paths == paths
    assert plan.output_formats == formats
    for output_format in formats:
        request = plan.request(f"output.{output_format}")
        assert request.output_format == output_format
        assert request.page_order == order
        assert request.source_stamps == stamps
    with pytest.raises(ValueError):
        plan.request("output.txt")


def test_merge_plan_rejects_unsupported_input_and_single_document():
    assert plan_merge(("report.docx", "appendix.txt")) is None
    assert plan_merge(("report.docx",)) is None


def test_merge_service_prepares_docx_in_place_in_the_order_of_inputs(tmp_path):
    first = tmp_path / "first.pdf"
    second = tmp_path / "second.docx"
    output = tmp_path / "merged.pdf"
    first.write_bytes(b"first")
    second.write_bytes(b"second")
    order = ((1, 0), (0, 0))
    calls = []

    def call(engine, operation, **params):
        calls.append((engine, operation))
        if engine == "wordcraft":
            assert params["input"] == str(second)
            with open(params["output"], "wb") as converted:
                converted.write(b"converted")
        else:
            original, converted = params["inputs"]
            assert original == str(first)
            assert params["page_order"] == order
            with open(converted, "rb") as document:
                assert document.read() == b"converted"
            with open(params["output"], "wb") as merged:
                merged.write(b"merged")
        return {}

    service = CraftOperations(
        call=call,
        checkpoint=Mock(),
        status=Mock(),
        progress=Mock(),
        prepare_engine=Mock(),
        warn=Mock(),
        image_count=Mock(),
        page_exports=(),
    )
    plan = plan_merge((str(first), str(second)), page_order=order)
    result = service.merge(plan.request(str(output)), [FileItem(str(first)), FileItem(str(second))])

    assert calls == [("wordcraft", "convert"), ("pdfcraft", "merge")]
    assert result.path == str(output)
    assert service.status.call_args.args == ("Объединение страниц в merged.pdf",)
    assert output.read_bytes() == b"merged"
    assert first.read_bytes() == b"first"
    assert second.read_bytes() == b"second"


def test_compression_preserves_multiple_frames(tmp_path, monkeypatch):
    source = tmp_path / "animated.webp"
    original = b"multi-frame image"
    source.write_bytes(original)
    monkeypatch.setattr("app.workers.craft_worker.QImageReader", Mock(return_value=Mock(imageCount=lambda: 2)))
    ensure = Mock()
    monkeypatch.setattr("app.workers.craft_worker.bridge.ensure", ensure)
    request = CompressionRequest(50, "image", "auto", False, "replace", "")
    worker = CraftWorker(request, [OperationFile.from_item(FileItem(str(source)))])
    statuses = []
    worker.status.connect(statuses.append)
    worker.run()

    ensure.assert_not_called()
    assert not worker.errors
    assert worker.warnings
    assert statuses[-1].startswith("Предупреждение: animated.webp.")
    assert len(worker.compression_sizes) == 1
    assert source.read_bytes() == original


def test_compression_rejects_removed_presentation_mode(tmp_path, monkeypatch):
    source = tmp_path / "slides.potx"
    source.write_bytes(b"original slides")
    ensure = Mock()
    monkeypatch.setattr("app.workers.craft_worker.bridge.ensure", ensure)
    request = CompressionRequest(85, "presentation", "auto", False, "alongside", "")
    worker = CraftWorker(request, [OperationFile.from_item(FileItem(str(source)))])
    statuses = []
    worker.status.connect(statuses.append)
    worker.run()

    assert len(worker.errors) == 1
    assert statuses[-1].startswith("Ошибка: slides.potx.")
    ensure.assert_not_called()
    assert list(tmp_path.iterdir()) == [source]
    assert source.read_bytes() == b"original slides"
