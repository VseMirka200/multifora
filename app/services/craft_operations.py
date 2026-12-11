"""Конвертация, сжатие и объединение через инструменты Craft."""

from __future__ import annotations

import os
import tempfile
from collections.abc import Callable, Sequence
from functools import partial
from pathlib import Path
from typing import Protocol

from app.domain.conversion_formats import matches_format, suffix_for_format
from app.domain.craft_routes import (
    COMPRESSION_EXTENSIONS,
    IMAGE_QUALITY_EXTENSIONS,
    JPEG_EXTENSIONS,
    PDF_PHOTO_OUTPUTS,
    route_for_path,
)
from app.domain.file_models import FileItem, OperationSource
from app.domain.operation_requests import (
    CompressionRequest,
    ConversionRequest,
    FileStamp,
    MergeRequest,
    PageExportProgress,
)
from app.domain.operation_result import CompressionSize
from app.infrastructure.filesystem import (
    atomic_output_path,
    compressed_name,
    conversion_directory,
    converted_name,
    file_stamp,
    get_unique_path,
    normalized_path_key,
    publish_new_file,
)
from app.integrations.craft.install import CraftError


class CraftCall(Protocol):
    def __call__(self, engine: str, op: str, /, **kwargs) -> dict: ...


class CraftOperations:
    """Запускает движки Craft и переносит проверенные результаты на конечные пути."""

    def __init__(
        self,
        *,
        call: CraftCall,
        checkpoint: Callable[[], None],
        status: Callable[[str], None],
        progress: Callable[[int], None],
        prepare_engine: Callable[[str], None],
        warn: Callable[[OperationSource | None, str], None],
        image_count: Callable[[str], int],
        page_exports: Sequence[PageExportProgress],
    ) -> None:
        self.call = call
        self.checkpoint = checkpoint
        self.status = status
        self.progress = progress
        self.prepare_engine = prepare_engine
        self.warn = warn
        self.image_count = image_count
        self.page_exports = {export.source: export for export in page_exports}

    def _produce(
        self,
        dest: str,
        engine: str,
        op: str,
        *,
        item: OperationSource | None = None,
        validate: Callable[[], None] | None = None,
        **kwargs,
    ) -> FileItem:
        os.makedirs(os.path.dirname(os.path.abspath(dest)), exist_ok=True)
        allow_empty = op in {"convert", "text"} and Path(dest).suffix.lower() in {".txt", ".md"}
        with atomic_output_path(dest, allow_empty=allow_empty) as tmp:
            result = self.call(engine, op, output=tmp, **kwargs)
            if validate is not None:
                validate()
            self._report_warnings(item, result)
        return FileItem(dest)

    def _report_warnings(self, item: OperationSource | None, result: dict) -> None:
        if isinstance(result, dict):
            warnings = result.get("warnings") or result.get("importWarnings") or result.get("diagnostics")
            if warnings:
                self.warn(item, str(warnings))

    def _convert_pdf_to_docx(self, item: OperationSource, dest: str) -> FileItem:
        os.makedirs(os.path.dirname(os.path.abspath(dest)), exist_ok=True)
        with (
            atomic_output_path(dest) as candidate,
            tempfile.TemporaryDirectory(prefix=".multifora-docx-", dir=os.path.dirname(candidate)) as directory,
        ):
            raw_docx = os.path.join(directory, "export.docx")
            result = self.call("pdfcraft", "convert", input=item.path, output=raw_docx)
            self._report_warnings(item, result)
            font_family = result.get("font_family")
            if font_family:
                try:
                    result = self.call(
                        "wordcraft", "apply_font", input=raw_docx, output=candidate, font_family=font_family
                    )
                except (CraftError, OSError) as error:
                    self.warn(item, f"Не удалось восстановить шрифт «{font_family}» в DOCX: {error}")
                else:
                    self._report_warnings(item, result)
                    self.checkpoint()
                    return FileItem(dest)
            self.checkpoint()
            os.replace(raw_docx, candidate)
        return FileItem(dest)

    def _render_pages(
        self,
        item: OperationSource,
        req: ConversionRequest,
        new_files: list[FileItem],
        *,
        engine: str,
        folder: str,
        extension: str,
    ) -> None:
        """Экспортирует страницы и сохраняет сведения о готовых файлах для повтора после сбоя."""
        source = item.path
        stem = Path(item.name).stem
        previous = self.page_exports.pop(source, None)
        stamp = file_stamp(source)
        completed: dict[int, tuple[str, FileStamp]] = {}
        # Пропускаем только страницы, у которых сохранились и исходник, и результат прошлой попытки.
        if previous is not None and previous.source_stamp == stamp:
            for index, path, output_stamp in previous.pages:
                try:
                    if file_stamp(path) == output_stamp:
                        completed[index] = (path, output_stamp)
                except OSError:
                    continue

        try:
            count = self.call(engine, "page_count", input=source)["pages"]
            if not isinstance(count, int) or count <= 0:
                raise CraftError("Нет страниц для экспорта")
            convert_rendered_pdf = engine == "pdfcraft" and extension in PDF_PHOTO_OUTPUTS
            for index in range(1 if req.sample else count):
                self.checkpoint()
                if index in completed:
                    continue
                if file_stamp(source) != stamp:
                    raise CraftError("Исходник изменился во время экспорта страниц")
                name = f"{stem}_{index + 1:04d}{extension}" if count > 1 else stem + extension
                dest = get_unique_path(os.path.join(folder, name))
                self.status(f"{item.name}: {index + 1}/{count}")
                if convert_rendered_pdf:
                    self.prepare_engine("photocraft")
                    with tempfile.TemporaryDirectory(prefix="multifora-page-") as temp:
                        png = os.path.join(temp, "page.png")
                        self.call("pdfcraft", "render", input=source, output=png, page=index)
                        result = self._produce(dest, "photocraft", "convert", item=item, input=png)
                else:
                    result = self._produce(dest, engine, "render", item=item, input=source, page=index)
                new_files.append(result)
                if file_stamp(source) != stamp:
                    raise CraftError("Исходник изменился во время экспорта страниц")
                completed[index] = (result.path, file_stamp(result.path))
        finally:
            if completed:
                pages = tuple((index, path, output_stamp) for index, (path, output_stamp) in completed.items())
                self.page_exports[source] = PageExportProgress(source, stamp, pages)

    def convert(self, item: OperationSource, req: ConversionRequest, new_files: list[FileItem]) -> None:
        """Проверяет маршрут конвертации и добавляет готовые результаты в список задачи."""
        source = Path(item.path)
        if req.source_format is not None and not matches_format(item.path, req.source_format):
            extension = source.suffix or "отсутствует"
            raise CraftError(f"Расширение ({extension}) не соответствует исходному формату {req.source_format}")
        selected = route_for_path(item.path, req.target_format, req.conversion_type)
        if selected is None:
            source_label = source.suffix or "файла без расширения"
            raise CraftError(f"Конвертация {source_label} → {req.target_format} не поддерживается")
        folder = conversion_directory(item.folder, req.output_mode, req.output_dir)
        extension = suffix_for_format(req.target_format)
        if not extension:
            raise CraftError("Неизвестный выходной формат")
        if selected.operation == "render_pages":
            self._render_pages(item, req, new_files, engine=selected.engine, folder=folder, extension=extension)
            return
        dest = get_unique_path(os.path.join(folder, converted_name(item.name, extension)))
        if selected.engine == "pdfcraft" and extension == ".docx":
            new_files.append(self._convert_pdf_to_docx(item, dest))
            return
        new_files.append(self._produce(dest, selected.engine, selected.operation, item=item, input=item.path))

    def compress(
        self,
        item: OperationSource,
        req: CompressionRequest,
        new_files: list[FileItem],
        updated_files: list[tuple[OperationSource, str]],
        sizes: list[CompressionSize],
    ) -> None:
        """Публикует результат сжатия, только если он меньше исходника, и записывает размеры для сводки."""
        compression_type = req.compression_type
        extension = Path(item.path).suffix.lower()
        if extension not in COMPRESSION_EXTENSIONS.get(compression_type, ()):
            raise CraftError(f"Формат {extension or 'без расширения'} не подходит для выбранного типа сжатия")
        folder = item.folder
        if compression_type == "pdf":
            engine, options, replace = "pdfcraft", {"method": req.pdf_method}, req.replace_pdf
            if not replace and req.pdf_output_dir:
                folder = req.pdf_output_dir
        else:
            if self.image_count(item.path) > 1:
                self.warn(item, "Сжатие изображения с несколькими кадрами пропущено; оригинал сохранён.")
                size = os.path.getsize(item.path)
                sizes.append(CompressionSize(item.path, size, size))
                return
            engine = "photocraft"
            options = {"quality": req.level} if extension in IMAGE_QUALITY_EXTENSIONS else {}
            replace = req.image_output_mode == "replace"
            if req.image_output_mode == "custom":
                folder = req.image_output_dir
        os.makedirs(folder, exist_ok=True)
        source_stat = os.stat(item.path)
        dest = item.path if replace else get_unique_path(os.path.join(folder, compressed_name(item.name, extension)))
        with tempfile.TemporaryDirectory(prefix=".multifora-compress-", dir=folder) as temp:
            # Некоторые расширения JPEG работают при чтении, но для записи движку нужен обычный JPEG.
            output_extension = ".jpg" if extension in JPEG_EXTENSIONS else extension
            candidate = os.path.join(temp, "output" + output_extension)
            result = self.call(engine, "compress", input=item.path, output=candidate, **options)
            after = os.path.getsize(candidate)
            if after <= 0:
                raise CraftError("Движок вернул пустой файл")
            if after >= source_stat.st_size:
                self.warn(item, "Файл не стал меньше; оригинал сохранён.")
                sizes.append(CompressionSize(item.path, source_stat.st_size, source_stat.st_size))
                return
            self.checkpoint()
            if replace:
                # Результат сжатия нельзя использовать для замены файла, который изменился за время работы CLI.
                current = os.stat(item.path)
                if (current.st_size, current.st_mtime_ns, current.st_ino) != (
                    source_stat.st_size,
                    source_stat.st_mtime_ns,
                    source_stat.st_ino,
                ):
                    raise CraftError("Исходник изменился во время обработки; замена отменена")
                os.replace(candidate, item.path)
                updated_files.append((item, item.path))
            else:
                publish_new_file(candidate, dest)
                new_files.append(FileItem(dest))
            if isinstance(result, dict) and (result.get("warnings") or result.get("diagnostics")):
                self.warn(item, str(result.get("warnings") or result.get("diagnostics")))
            sizes.append(CompressionSize(dest, source_stat.st_size, after))
            reduction = (source_stat.st_size - after) / source_stat.st_size
            self.status(f"{item.name}: размер уменьшен на {reduction:.1%}")

    def _validate_merge_sources(self, files: Sequence[OperationSource], stamps: tuple[FileStamp, ...]) -> None:
        if not stamps:
            return
        for item, stamp in zip(files, stamps, strict=True):
            self.checkpoint()
            try:
                unchanged = file_stamp(item.path) == stamp
            except OSError as error:
                raise CraftError(f"Документ «{item.name}» недоступен. Проверьте исходные файлы.") from error
            if not unchanged:
                raise CraftError(f"Документ «{item.name}» изменился. Проверьте предпросмотр и повторите объединение.")

    def merge(self, req: MergeRequest, files: Sequence[OperationSource]) -> FileItem:
        """Собирает документы или выбранные страницы в один файл.

        При наличии меток исходников сверяет их до обработки и перед публикацией результата.
        """
        validate = partial(self._validate_merge_sources, files, req.source_stamps)
        validate()
        output_key = normalized_path_key(req.output_path)
        if any(normalized_path_key(item.path) == output_key for item in files):
            raise CraftError("Результат не может заменить исходный файл")
        if req.output_format.lower() == "docx":
            if req.page_order or any(Path(f.path).suffix.lower() != ".docx" for f in files):
                raise CraftError("Объединение в DOCX принимает только целые документы")
            self.status(f"Объединение документов в {Path(req.output_path).name}")
            return self._produce(
                req.output_path,
                "wordcraft",
                "merge",
                inputs=[f.path for f in files],
                validate=validate,
            )
        if req.output_format.lower() != "pdf":
            raise CraftError("Неизвестный формат объединения")
        with tempfile.TemporaryDirectory(prefix="multifora-merge-") as temp:
            paths = []
            for index, item in enumerate(files, start=1):
                self.status(f"Подготовка {item.name}")
                extension = Path(item.path).suffix.lower()
                if extension == ".pdf":
                    paths.append(item.path)
                elif extension == ".docx":
                    pdf_path = os.path.join(temp, f"document-{index}.pdf")
                    self.call("wordcraft", "convert", input=item.path, output=pdf_path)
                    paths.append(pdf_path)
                else:
                    raise CraftError("Объединение поддерживает PDF и DOCX → PDF")
                self.progress(index * 70 // len(files))
            self.status(f"Объединение страниц в {Path(req.output_path).name}")
            return self._produce(
                req.output_path,
                "pdfcraft",
                "merge",
                inputs=paths,
                page_order=req.page_order,
                validate=validate,
            )
