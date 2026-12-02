from __future__ import annotations

from typing import Protocol

from app.domain.file_models import OperationSource
from app.infrastructure.filesystem import get_unique_path as get_unique_path


class _SignalLike(Protocol):
    def emit(self, value: object) -> None: ...


class WorkerLike(Protocol):
    progress: _SignalLike

    def _record_error(
        self, file_item: OperationSource | None, message: str, *, cause: Exception | None = None
    ) -> None: ...


def emit_progress(worker: WorkerLike, index: int, total: int) -> None:
    """Публикует прогресс по индексу текущего элемента."""
    if total <= 0:
        return
    worker.progress.emit(int((index + 1) / total * 100))


def record_file_error(
    worker: WorkerLike,
    file_item: OperationSource | None,
    message: str,
    *,
    cause: Exception | None = None,
) -> None:
    """Сохраняет ошибку файла в итоге операции, не завершая её визуально."""
    worker._record_error(file_item, message, cause=cause)
    file_error_signal = getattr(worker, "file_error", None)
    if file_error_signal is not None:
        file_error_signal.emit(message)
