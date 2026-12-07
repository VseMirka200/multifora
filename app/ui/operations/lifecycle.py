from dataclasses import replace

from PySide6.QtCore import QEventLoop
from PySide6.QtWidgets import (
    QApplication,
    QMessageBox,
)

from app.domain.file_models import FileItem
from app.domain.operation_requests import (
    CompressionRequest,
    ConversionRequest,
    MergeRequest,
    OperationRequest,
    RenameRequest,
)
from app.infrastructure.app_data import _debug_log
from app.ui.operations.controller import connect_operation_worker
from app.ui.operations.progress import OperationProgressDialog


class OperationLifecycleMixin:
    """Управляет запуском, ходом, отменой и повтором файловых задач из окна."""

    @property
    def file_worker(self):
        return self._operations.worker

    @file_worker.setter
    def file_worker(self, worker):
        self._operations.worker = worker

    @property
    def _last_operation_request(self) -> OperationRequest | None:
        return self._operations.last_request

    def _start_operation(self, request: OperationRequest, files: list[FileItem]) -> bool:
        started = self._operations.start(
            request,
            files,
            can_start=self._ensure_operation_can_start,
            connect=lambda worker: connect_operation_worker(self, worker),
        )
        if not started:
            self._hide_progress_dialog()
        else:
            if isinstance(request, ConversionRequest):
                self.progress_dialog.start_conversion_terminal()
            self.operation_result_panel.set_pending("Выполняется операция")
            self._refresh_launch_button_states()
        return started

    def _operation_start_block_reason(self) -> str:
        metadata = getattr(self, "_file_metadata_worker", None)
        if metadata is not None and metadata.isRunning():
            return "Дождитесь завершения чтения метаданных файлов"
        if self._operation_is_running():
            return "Дождитесь завершения текущей операции"
        return ""

    def _refresh_launch_button_states(self) -> None:
        reason = self._operation_start_block_reason()
        if reason:
            for button in (self.btn_apply_rename, self.btn_convert, self.btn_compress, self.btn_merge):
                button.setEnabled(False)
                button.setToolTip(reason)
            self._sync_queue_operation_summary()
            return
        if self._active_operation_id() != "rename":
            self.refresh_rename_preview()
        self.update_convert_button_state(update_preview=False)
        self.on_file_selection_changed()

    def _on_operation_thread_finished(self) -> None:
        self._refresh_launch_button_states()
        self._close_after_operation()

    def _operation_is_running(self) -> bool:
        worker = getattr(self, "file_worker", None)
        is_running = getattr(worker, "isRunning", None)
        return bool(worker is not None and callable(is_running) and is_running())

    def _ensure_operation_can_start(self) -> bool:
        metadata_worker = getattr(self, "_file_metadata_worker", None)
        if metadata_worker is not None and metadata_worker.isRunning():
            QMessageBox.warning(
                self,
                "Добавление файлов выполняется",
                "Дождитесь завершения чтения метаданных файлов.",
            )
            return False
        if not self._operation_is_running():
            return True
        QMessageBox.warning(
            self,
            "Операция уже выполняется",
            "Дождитесь завершения текущей операции, прежде чем запускать другую.",
        )
        return False

    def cancel_operation(self):
        """Просит поток остановиться и отключает кнопку, пока он завершает работу."""
        if self.file_worker and self.file_worker.isRunning():
            self.file_worker.request_cancel()
            self.progress_dialog.cancel_button.setEnabled(False)
            self._set_progress_status_text("Отмена операции")
            self.status_bar.showMessage("Отмена операции")

    def _set_progress_status_text(self, text: str) -> None:
        self.progress_dialog.set_status(text)

    def _create_progress_dialog(self) -> None:
        self.progress_dialog = OperationProgressDialog(self, getattr(self, "_effective_theme_mode", "dark"))
        self.progress_dialog.cancel_requested.connect(self.cancel_operation)
        self.progress_bar = self.progress_dialog.progress_bar

    def _show_progress_dialog(
        self,
        status_text: str = "Выполняется операция",
        *,
        indeterminate: bool = False,
    ) -> None:
        self.progress_dialog.show_progress(status_text, indeterminate=indeterminate)

    def _show_operation_starting(self, status_text: str) -> None:
        """Сразу показывает запуск подтверждённой операции до подготовки.

        Загрузка необязательных библиотек может занять время. Предварительный
        показ индикатора сообщает пользователю, что нажатие обработано.
        """
        self._show_progress_dialog(status_text, indeterminate=True)
        self.status_bar.showMessage(status_text)
        QApplication.processEvents(QEventLoop.ProcessEventsFlag.ExcludeUserInputEvents)

    def _hide_progress_dialog(self):
        if hasattr(self, "progress_dialog") and self.progress_dialog is not None:
            self.progress_dialog.reset()

    def _collect_file_items_by_paths(self, paths: list[str]) -> list[FileItem]:
        items = []
        by_path = {getattr(f, "path", None): f for f in self.files}
        for path in paths:
            if path in by_path and by_path[path] is not None:
                items.append(by_path[path])
            else:
                try:
                    items.append(FileItem(path))
                except Exception as e:
                    _debug_log(f"Не удалось создать FileItem для {path}: {e}")
        return items

    def _retry_failed_operation(self, errors: list[dict]) -> None:
        """Повторяет обработку только для файлов, по которым произошла ошибка."""
        request = self._last_operation_request
        if request is None or isinstance(request, MergeRequest):
            return
        failed_paths = [path for error in errors if (path := error.get("path"))]
        if isinstance(request, RenameRequest):
            request = request.for_retry(failed_paths)
            failed_paths = [path for path, _ in request.pairs]
        elif isinstance(request, ConversionRequest):
            exports = tuple(error["page_export"] for error in errors if "page_export" in error)
            request = replace(request, page_exports=exports)
        if not failed_paths:
            return
        files = self._collect_file_items_by_paths(failed_paths)
        if not files:
            return
        changes_sources = isinstance(request, RenameRequest) or (
            isinstance(request, CompressionRequest) and (request.replace_pdf or request.image_output_mode == "replace")
        )
        message = f"Повторить обработку файлов ({len(files)})?"
        if changes_sources:
            message += "\nПри повторе исходники будут изменены."
        if not self.show_russian_message_box(
            "Подтверждение повтора",
            message,
            yes_text="Повторить",
            no_text="Отмена",
            destructive=changes_sources,
            can_skip=not changes_sources,
        ):
            return
        self._show_operation_starting("Подготовка повторного выполнения операции")
        if self._start_operation(request, files):
            self._show_progress_dialog("Повторное выполнение операции")
