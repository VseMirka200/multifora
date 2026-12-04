"""Фоновое переименование файлов без движков Craft."""

from __future__ import annotations

from collections.abc import Callable, Sequence

from app.domain.file_models import OperationSource
from app.services.rename_plan import resolve_rename_targets
from app.services.rename_transaction import rename_batch

from .operation_worker import OperationWorker


def _format_rename_error(error: Exception) -> str:
    """Возвращает понятное пользователю описание ошибки переименования."""
    if isinstance(error, OSError) and (getattr(error, "winerror", None) == 87 or error.errno in {22, 87}):
        return (
            "Не удалось создать новое имя: путь или имя содержит "
            "недопустимый символ. Проверьте шаблон: в имени нельзя "
            'использовать \\ / : * ? " < > |.'
        )
    return f"Ошибка переименования: {error}"


class RenameWorker(OperationWorker):
    def __init__(self) -> None:
        super().__init__()
        self.new_names: list[str] = []

    def set_rename(
        self,
        files: Sequence[OperationSource],
        new_names: list[str],
    ) -> None:
        self._prepare_operation("rename", files)
        self.new_names = new_names

    def _rename_files(self) -> None:
        """Проверяет новые имена для всего списка, затем переименовывает файлы."""
        try:
            targets = resolve_rename_targets(self.files, self.new_names)
        except ValueError as error:
            self._record_error(None, f"Ошибка плана переименования: {error}")
            self._emit_finished([], [])
            return

        total = len(self.files)

        def on_done(index: int) -> None:
            self.status.emit(f"Переименование: {self.files[index].name}")
            self.progress.emit((index + 1) * 100 // total)

        successes, errors = rename_batch(
            [file.path for file in self.files],
            targets,
            cancelled=self._should_cancel,
            on_done=on_done,
        )
        for index, error in errors:
            self._record_error(
                self.files[index] if 0 <= index < total else None,
                _format_rename_error(error),
                cause=error,
            )
        if self._should_cancel():
            self.status.emit("Операция отменена пользователем")
        self._emit_finished([], [(self.files[index], target) for index, target in successes])

    def _operation_handlers(self) -> dict[str, Callable[[], None]]:
        return {**super()._operation_handlers(), "rename": self._rename_files}
