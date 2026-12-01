"""Рабочий поток Qt для запуска Craft CLI."""

from __future__ import annotations

import os
import tempfile
from pathlib import Path

from PySide6.QtGui import QImageReader

from app.domain.conversion_formats import matches_format, suffix_for_format
from app.domain.craft_routes import COMPRESSION_EXTENSIONS, IMAGE_QUALITY_EXTENSIONS, PDF_PHOTO_OUTPUTS, route_for_path
from app.domain.file_models import FileItem
from app.domain.operation_requests import ConversionRequest, FileStamp, PageExportProgress
from app.domain.operation_result import CompressionSize
from app.infrastructure.filesystem import (
    atomic_output_path,
    compressed_name,
    conversion_directory,
    converted_name,
    get_unique_path,
    normalized_path_key,
)
from app.integrations.craft_bridge import CraftError, bridge

from .operation_worker import OperationWorker


class Cancelled(Exception):
    pass


def _file_stamp(path: str) -> FileStamp:
    info = os.stat(path)
    return info.st_dev, info.st_ino, info.st_size, info.st_mtime_ns


class CraftWorker(OperationWorker):
    def __init__(self, request, sources):
        super().__init__()
        self.request = request
        self._prepared_engines: dict[str, str | None] = {}
        exports = request.page_exports if isinstance(request, ConversionRequest) else ()
        self._page_exports = {export.source: export for export in exports}
        self._prepare_operation(request.kind, sources)

    def _operation_handlers(self):
        return {"convert": self._batch, "compress": self._batch, "merge": self._merge}

    def _check_cancel(self):
        if self._should_cancel():
            raise Cancelled()

    def _call(self, engine, op, **kwargs):
        self._check_cancel()
        self._prepare_engine(engine)
        self._check_cancel()
        result = bridge.call(engine, op, checkpoint=self._check_cancel, **kwargs)
        self._check_cancel()
        return result

    def _prepare_engine(self, engine: str) -> None:
        if engine not in self._prepared_engines:
            self._check_cancel()
            try:
                bridge.ensure(engine, checkpoint=self._check_cancel, status=self.status.emit)
            except CraftError as error:
                self._prepared_engines[engine] = str(error)
            else:
                self._prepared_engines[engine] = None
        error_message = self._prepared_engines[engine]
        if error_message is not None:
            raise CraftError(error_message)

    def _produce(self, dest, engine, op, *, item=None, **kwargs):
        os.makedirs(os.path.dirname(os.path.abspath(dest)), exist_ok=True)
        allow_empty = op in {"convert", "text"} and Path(dest).suffix.lower() in {".txt", ".md"}
        with atomic_output_path(dest, allow_empty=allow_empty) as tmp:
            # Некоторые движки отклоняют существующие выходные файлы. Этот пустой файл зарезервирован операцией.
            result = self._call(engine, op, output=tmp, **kwargs)
            if isinstance(result, dict):
                warnings = result.get("warnings") or result.get("importWarnings") or result.get("diagnostics")
                if warnings:
                    self._record_warning(item, str(warnings))
        return FileItem(dest)

    def _render_pages(self, item, req, new_files, *, engine, folder, extension):
        source = item.path
        stem = Path(item.name).stem
        previous = self._page_exports.pop(source, None)
        stamp = _file_stamp(source)
        completed: dict[int, tuple[str, FileStamp]] = {}
        if previous is not None and previous.source_stamp == stamp:
            for index, path, output_stamp in previous.pages:
                try:
                    if _file_stamp(path) == output_stamp:
                        completed[index] = (path, output_stamp)
                except OSError:
                    continue

        try:
            count = self._call(engine, "page_count", input=source)["pages"]
            if not isinstance(count, int) or count <= 0:
                raise CraftError("Нет страниц для экспорта")
            convert_rendered_pdf = engine == "pdfcraft" and extension in PDF_PHOTO_OUTPUTS
            for index in range(1 if req.sample else count):
                self._check_cancel()
                if index in completed:
                    continue
                if _file_stamp(source) != stamp:
                    raise CraftError("Исходник изменился во время экспорта страниц")
                name = f"{stem}_{index + 1:04d}{extension}" if count > 1 else stem + extension
                dest = get_unique_path(os.path.join(folder, name))
                self.status.emit(f"{item.name}: {index + 1}/{count}")
                if convert_rendered_pdf:
                    self._prepare_engine("photocraft")
                    with tempfile.TemporaryDirectory(prefix="multifora-page-") as temp:
                        png = os.path.join(temp, "page.png")
                        self._call("pdfcraft", "render", input=source, output=png, page=index)
                        result = self._produce(dest, "photocraft", "convert", item=item, input=png)
                else:
                    result = self._produce(dest, engine, "render", item=item, input=source, page=index)
                new_files.append(result)
                if _file_stamp(source) != stamp:
                    raise CraftError("Исходник изменился во время экспорта страниц")
                completed[index] = (result.path, _file_stamp(result.path))
        finally:
            if completed:
                pages = tuple((index, path, output_stamp) for index, (path, output_stamp) in completed.items())
                self._page_exports[source] = PageExportProgress(source, stamp, pages)

    def _convert_one(self, item, req, new_files):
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
        new_files.append(self._produce(dest, selected.engine, selected.operation, item=item, input=item.path))

    def _compress_one(self, item, req, new_files, updated_files):
        compression_type = req.compression_type
        extension = Path(item.path).suffix.lower()
        if extension not in COMPRESSION_EXTENSIONS.get(compression_type, ()):
            raise CraftError(f"Формат {extension or 'без расширения'} не подходит для выбранного типа сжатия")
        folder = item.folder
        if compression_type == "pdf":
            engine, options, replace = "pdfcraft", {"method": req.pdf_method}, req.replace_pdf
        else:
            if QImageReader(item.path).imageCount() > 1:
                self._record_warning(item, "Сжатие изображения с несколькими кадрами пропущено; оригинал сохранён.")
                size = os.path.getsize(item.path)
                self.compression_sizes.append(CompressionSize(item.path, size, size))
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
            # Некоторые JPEG-алиасы распознаются при чтении, но не при записи.
            output_extension = ".jpg" if extension in IMAGE_QUALITY_EXTENSIONS - {".webp"} else extension
            candidate = os.path.join(temp, "output" + output_extension)
            result = self._call(engine, "compress", input=item.path, output=candidate, **options)
            after = os.path.getsize(candidate)
            if after <= 0:
                raise CraftError("Движок вернул пустой файл")
            if after >= source_stat.st_size:
                self._record_warning(item, "Файл не стал меньше; оригинал сохранён.")
                self.compression_sizes.append(CompressionSize(item.path, source_stat.st_size, source_stat.st_size))
                return
            self._check_cancel()
            if replace:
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
                from app.infrastructure.filesystem import publish_new_file

                publish_new_file(candidate, dest)
                new_files.append(FileItem(dest))
            if isinstance(result, dict) and (result.get("warnings") or result.get("diagnostics")):
                self._record_warning(item, str(result.get("warnings") or result.get("diagnostics")))
            self.compression_sizes.append(CompressionSize(dest, source_stat.st_size, after))

    def _batch(self):
        new_files, updated_files = [], []
        for i, item in enumerate(self.files):
            if self._should_cancel():
                break
            self.status.emit(f"{i + 1}/{len(self.files)}: {item.name}")
            try:
                if isinstance(self.request, ConversionRequest):
                    self._convert_one(item, self.request, new_files)
                else:
                    self._compress_one(item, self.request, new_files, updated_files)
            except Cancelled:
                break
            except Exception as exc:
                self._record_error(item, str(exc), cause=exc)
                if (export := self._page_exports.get(item.path)) is not None:
                    self.errors[-1].update(retryable=True, page_export=export)
            self.progress.emit(int((i + 1) * 100 / max(1, len(self.files))))
            if getattr(self.request, "sample", False):
                break
        self._emit_finished(new_files, updated_files)

    def _merge(self):
        req = self.request
        try:
            if any(normalized_path_key(f.path) == normalized_path_key(req.output_path) for f in self.files):
                raise CraftError("Результат не может заменить исходный файл")
            if req.output_format.lower() == "docx":
                if req.page_order or any(Path(f.path).suffix.lower() != ".docx" for f in self.files):
                    raise CraftError("Объединение в DOCX принимает только целые документы")
                result = self._produce(req.output_path, "wordcraft", "merge", inputs=[f.path for f in self.files])
                self.progress.emit(100)
                self._emit_finished([result], [])
                return
            if req.output_format.lower() != "pdf":
                raise CraftError("Неизвестный формат объединения")
            with tempfile.TemporaryDirectory(prefix="multifora-merge-") as temp:
                paths = []
                for i, item in enumerate(self.files):
                    self.status.emit(f"Подготовка {item.name}")
                    if Path(item.path).suffix.lower() == ".pdf":
                        paths.append(item.path)
                    elif Path(item.path).suffix.lower() == ".docx":
                        p = os.path.join(temp, f"document-{i + 1}.pdf")
                        self._call("wordcraft", "convert", input=item.path, output=p)
                        paths.append(p)
                    else:
                        raise CraftError("Объединение поддерживает PDF и DOCX → PDF")
                    self.progress.emit(int((i + 1) * 70 / max(1, len(self.files))))
                self.status.emit("Объединение страниц…")
                result = self._produce(req.output_path, "pdfcraft", "merge", inputs=paths, page_order=req.page_order)
            self.progress.emit(100)
            self._emit_finished([result], [])
        except Cancelled:
            self._emit_finished([], [])
