
import os

from PySide6.QtCore import QTimer

from app.domain.file_models import FileItem, OperationFile, OperationSource
from app.domain.operation_requests import ConversionRequest, MergeRequest
from app.domain.operation_result import OperationResult
from app.infrastructure.app_data import _debug_log
from app.infrastructure.filesystem import normalized_path_key
from app.ui.operations.compression.actions import OperationsCompressUiMixin
from app.ui.operations.merge.actions import MergeActionsMixin
from app.ui.queue.selection import QueueSelection, resolve_selection
from app.ui.settings.bindings import AUTO_CLEAR_CHECKBOXES

_OPERATION_NAMES = {
    "rename": "Переименование",
    "convert": "Конвертация",
    "compress": "Сжатие",
    "merge": "Объединение",
}
_RESULT_LOG = {
    "success": ("успешно завершена", "INFO"),
    "warning": ("завершена с предупреждениями", "WARNING"),
    "partial": ("часть файлов не обработана", "WARNING"),
    "failed": ("не выполнена", "ERROR"),
    "cancelled": ("отменена", "INFO"),
}


class WorkerOpsMixin(OperationsCompressUiMixin, MergeActionsMixin):
    """Выбирает файлы для обработки и применяет результат операции в окне."""
    def _get_operation_file_items(
        self, *, files_only: bool = False, apply_operation_filter: bool = True
    ) -> list[FileItem]:
        selection = self._get_queue_selection(apply_operation_filter=apply_operation_filter)
        return selection.files_only() if files_only else list(selection.items)

    def _get_queue_selection(self, *, apply_operation_filter: bool = True) -> QueueSelection:
        if not hasattr(self, "_get_filtered_files"):
            visible = self.files
        elif apply_operation_filter:
            visible = self._get_filtered_files()
        else:
            visible = self._get_filtered_files(apply_operation_filter=False)
        return resolve_selection(self.files, visible, self.list_files.model().is_checked)

    def _should_auto_clear_after_operation(self) -> bool:
        enabled_checkbox = getattr(self, "auto_clear_enabled_checkbox", None)
        if enabled_checkbox is None or not enabled_checkbox.isChecked():
            return False
        request = self._last_operation_request
        if isinstance(request, ConversionRequest) and request.sample:
            return False
        operation = request.kind if request is not None else ""
        checkbox = getattr(self, AUTO_CLEAR_CHECKBOXES.get(operation, ""), None)
        return bool(checkbox is not None and checkbox.isChecked())

    def on_operation_finished(self, result: OperationResult) -> None:
        """Передаёт итог в журнал и сводку и обновляет файлы в очереди."""
        if not result.errors and self._operation_errors:
            result.errors = self._operation_errors
        self._log_operation_result(result)
        self._operation_errors = []
        new_files, updated_files = result.new_files, result.updated_files
        request = self._last_operation_request
        self.operation_result_panel.set_result(
            result,
            can_retry=request is not None and not isinstance(request, MergeRequest),
        )

        if isinstance(request, ConversionRequest):
            status, _level = _RESULT_LOG[result.outcome]
            self.progress_dialog.finish_conversion_terminal(
                f"{status.capitalize()}. Результатов: {len(new_files)}. "
                f"Ошибок: {len(result.errors)}. Предупреждений: {len(result.warnings)}."
            )
        else:
            self.progress_dialog.reset()
        if callable(getattr(self, "_update_compress_button", None)):
            self._update_compress_button()

        if (
            result.outcome == "success"
            and not isinstance(self._last_operation_request, MergeRequest)
            and self._should_auto_clear_after_operation()
        ):
            self.files.clear()
            self.list_files.clear()
            self.update_file_info()
            self.status_bar.showMessage("Операция завершена. Список очищен, файлы на диске сохранены.")
            self._close_after_operation()
            return

        changed = False
        if updated_files:
            self._apply_operation_updates(updated_files)
            changed = True

        if new_files and not isinstance(self._last_operation_request, MergeRequest):
            _debug_log(f"Добавляю {len(new_files)} новых файлов в список")
            for file_item in new_files:
                if file_item not in self.files:
                    self.files.append(file_item)
            changed = True

        if changed:
            self.update_file_list()
            self.update_file_info()
            if callable(getattr(self, "refresh_active_file_preview", None)):
                self.refresh_active_file_preview()

        self.status_bar.clearMessage()

        self._close_after_operation()

    def _log_operation_result(self, result: OperationResult) -> None:
        request = self._last_operation_request
        operation = f" «{_OPERATION_NAMES[request.kind]}»" if request is not None else ""
        status, level = _RESULT_LOG[result.outcome]
        self.log_event(
            f"Операция{operation}: {status}. Новых файлов: {len(result.new_files)}, "
            f"обновлено: {len(result.updated_files)}, ошибок: {len(result.errors)}, "
            f"предупреждений: {len(result.warnings)}.",
            level,
        )
        # Критическая ошибка уже записана при получении отдельного сигнала. Не повторяем её в сводке.
        reported_errors = {issue["message"] for issue in self._operation_errors}
        for issues, issue_level in ((result.errors, "ERROR"), (result.warnings, "WARNING")):
            for issue in issues:
                message = issue["message"]
                name = issue.get("name") or os.path.basename(issue.get("path") or "")
                if issue_level == "ERROR" and not name and message in reported_errors:
                    continue
                self.log_event(f"{name}: {message}" if name else message, issue_level)

    def _close_after_operation(self):
        if not self._pending_close or self._operation_is_running():
            return
        self._pending_close = False
        QTimer.singleShot(0, self.close)

    def _apply_operation_updates(self, updates: list[tuple[OperationSource, str]]) -> None:
        # Пакет может обменять пути двух строк. Сопоставляем их до первого изменения.
        rows = {normalized_path_key(item.path): item for item in self.files}
        for source, new_path in updates:
            item = rows.get(normalized_path_key(source.path)) if isinstance(source, OperationFile) else source
            if item is None:
                continue
            try:
                item.path = new_path
                item.update_info()
            except Exception as exc:
                _debug_log(f"Не удалось обновить метаданные {new_path}: {exc}")

    def on_operation_error(self, error_msg):
        """Сразу пишет критическую ошибку в журнал и передаёт её в итог операции."""
        self._operation_errors.append({"message": str(error_msg)})
        self.log_event(f"Критическая ошибка операции: {error_msg}", "ERROR")
