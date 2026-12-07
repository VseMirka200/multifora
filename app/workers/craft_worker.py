"""Рабочий поток Qt для запуска Craft CLI."""

from __future__ import annotations

from collections.abc import Sequence

from PySide6.QtGui import QImageReader

from app.domain.file_models import OperationSource
from app.domain.operation_requests import CompressionRequest, ConversionRequest, MergeRequest
from app.integrations.craft.bridge import bridge
from app.integrations.craft.install import CraftError
from app.services.craft_operations import CraftOperations

from .operation_worker import OperationWorker


class Cancelled(Exception):
    pass


class CraftWorker(OperationWorker):
    """Конвертирует, сжимает и объединяет файлы через Craft в фоне."""

    def __init__(
        self,
        request: ConversionRequest | CompressionRequest | MergeRequest,
        sources: Sequence[OperationSource],
    ) -> None:
        super().__init__()
        self.request = request
        self._prepared_engines: dict[str, str | None] = {}
        self._prepare_operation(request.kind, sources)

    def _operation_handlers(self):
        return {"convert": self._batch, "compress": self._batch, "merge": self._merge}

    def _check_cancel(self) -> None:
        if self._should_cancel():
            raise Cancelled()

    def _call(self, engine: str, op: str, **kwargs) -> dict:
        self._check_cancel()
        self._prepare_engine(engine)
        self._check_cancel()
        result = bridge.call(engine, op, checkpoint=self._check_cancel, **kwargs)
        self._check_cancel()
        return result

    def _prepare_engine(self, engine: str) -> None:
        # Запоминаем и успех, и ошибку установки, чтобы не повторять загрузку для каждого файла.
        if engine not in self._prepared_engines:
            self._check_cancel()
            if isinstance(self.request, ConversionRequest):
                self.status.emit(f"Подготовка движка {engine}")
            try:
                bridge.ensure(engine, checkpoint=self._check_cancel, status=self.status.emit)
            except CraftError as error:
                self._prepared_engines[engine] = str(error)
            else:
                self._prepared_engines[engine] = None
        error_message = self._prepared_engines[engine]
        if error_message is not None:
            raise CraftError(error_message)

    def _create_operations(self) -> CraftOperations:
        return CraftOperations(
            call=self._call,
            checkpoint=self._check_cancel,
            status=self.status.emit,
            progress=self.progress.emit,
            prepare_engine=self._prepare_engine,
            warn=self._record_warning,
            image_count=lambda path: QImageReader(path).imageCount(),
            page_exports=self.request.page_exports if isinstance(self.request, ConversionRequest) else (),
        )

    def _batch(self) -> None:
        operations = self._create_operations()
        request = self.request
        if isinstance(request, ConversionRequest):
            self.status.emit(f"Получено файлов: {len(self.files)}")
            self.status.emit("Проверка форматов и маршрутов конвертации")
        new_files, updated_files = [], []
        for i, item in enumerate(self.files):
            if self._should_cancel():
                break
            file_label = f"{i + 1}/{len(self.files)}: {item.name}"
            try:
                if isinstance(request, ConversionRequest):
                    self.status.emit(f"{file_label} → {request.target_format}")
                    operations.convert(item, request, new_files)
                else:
                    self.status.emit(file_label)
                    operations.compress(item, request, new_files, updated_files, self.compression_sizes)
            except Cancelled:
                break
            except Exception as exc:
                self._record_error(item, str(exc), cause=exc)
                if isinstance(request, ConversionRequest):
                    self.status.emit(f"Ошибка: {file_label}. {exc}")
                if (export := operations.page_exports.get(item.path)) is not None:
                    self.errors[-1].update(retryable=True, page_export=export)
            self.progress.emit(int((i + 1) * 100 / max(1, len(self.files))))
            if isinstance(request, ConversionRequest) and request.sample:
                break
        self._emit_finished(new_files, updated_files)

    def _merge(self) -> None:
        try:
            result = self._create_operations().merge(self.request, self.files)
        except Cancelled:
            self._emit_finished([], [])
            return
        self.progress.emit(100)
        self._emit_finished([result], [])
