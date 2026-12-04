"""Проверка установленной Мультифоры перед выпуском."""

import traceback
from collections.abc import Callable
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import Image
from PySide6.QtCore import QEventLoop, Qt
from PySide6.QtWidgets import QWidget

from app.domain.file_models import FileItem, OperationFile
from app.domain.operation_requests import MergeRequest, OperationRequest, RenameRequest
from app.domain.operation_result import OperationResult
from app.infrastructure.filesystem import file_stamp
from app.integrations.craft_bridge import bridge
from app.integrations.craft_install import ENGINES, engine_licenses_missing
from app.workers.factory import create_worker_for_request


def _run_operation(
    request: OperationRequest,
    sources: list[Path],
    log: Callable[[str], None],
) -> None:
    files = [OperationFile.from_item(FileItem(str(path))) for path in sources]
    worker = create_worker_for_request(request, files)
    loop = QEventLoop()
    results = []

    def finished(result: OperationResult) -> None:
        results.append(result)
        loop.quit()

    worker.status.connect(log, Qt.ConnectionType.QueuedConnection)
    worker.result_ready.connect(finished, Qt.ConnectionType.QueuedConnection)
    worker.start()
    loop.exec()
    worker.wait()
    result = results[0]
    for issue in (*result.warnings, *result.errors):
        log(issue["message"])
    if result.errors or result.cancelled:
        raise RuntimeError(f"Операция {request.kind} завершилась со статусом {result.outcome}")


def run_release_smoke_test(window: QWidget, directory: Path) -> int:
    """Проверяет окно, затем переименовывает тестовый файл и собирает PDF из тестовых страниц."""
    with (directory / "smoke.log").open("x", encoding="utf-8", buffering=1) as report:

        def log(message: str) -> None:
            print(message, file=report)

        try:
            if not window.isVisible() or window.windowHandle() is None:
                raise RuntimeError("Главное окно не открылось")
            log("Главное окно открылось")
            for engine in ENGINES:
                cli, version = bridge.inspect_installation(engine)
                if cli is None or not cli.is_relative_to((bridge.root / "bundled" / engine).resolve()):
                    raise RuntimeError(f"{engine}: движок отсутствует в установленном приложении")
                if engine_licenses_missing(cli, engine):
                    raise RuntimeError(f"{engine}: отсутствуют лицензионные файлы")
                if version is None or bridge._cli_version(engine, cli) != version:
                    raise RuntimeError(f"{engine}: команда --version не подтвердила версию из манифеста")
                log(f"{engine} {version}: установлен и запускается")
            with TemporaryDirectory(prefix="files-", dir=directory) as folder:
                root = Path(folder)
                source = root / "original.txt"
                renamed = root / "renamed.txt"
                content = b"Multifora release smoke test"
                source.write_bytes(content)
                _run_operation(RenameRequest(((str(source), renamed.name),)), [source], log)
                if source.exists() or renamed.read_bytes() != content:
                    raise RuntimeError("Переименование не сохранило содержимое файла")
                log("Переименование прошло")

                first, second, output = (root / name for name in ("first.pdf", "second.pdf", "merged.pdf"))
                red, green, blue = (Image.new("RGB", (72, 72), color) for color in ("red", "lime", "blue"))
                red.save(first, save_all=True, append_images=[green])
                blue.save(second)
                sources = [first, second]
                originals = [path.read_bytes() for path in sources]
                stamps = tuple(file_stamp(str(path)) for path in sources)
                _run_operation(MergeRequest("pdf", str(output), ((1, 0), (0, 0)), stamps), sources, log)
                if [path.read_bytes() for path in sources] != originals:
                    raise RuntimeError("Объединение изменило исходные документы")
                count = bridge.call("pdfcraft", "page_count", input=output)["pages"]
                if count != 2:
                    raise RuntimeError(f"Ожидались две страницы, получено {count}")
                for index, channel in enumerate((2, 0)):
                    image_path = root / f"page-{index}.png"
                    bridge.call("pdfcraft", "render", input=output, output=image_path, page=index)
                    with Image.open(image_path) as image:
                        rgb = image.convert("RGB").getpixel((image.width // 2, image.height // 2))
                    if rgb[channel] < 200 or sum(rgb) - rgb[channel] > 60:
                        raise RuntimeError(f"Цвет страницы {index + 1} не совпадает с ожидаемым: {rgb}")
                log("PdfCraft объединил выбранные страницы в заданном порядке. Исходные PDF сохранены.")
        except Exception:
            log(traceback.format_exc())
            return 1
        return 0
