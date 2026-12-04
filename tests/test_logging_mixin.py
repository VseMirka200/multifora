import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from unittest.mock import Mock, mock_open, patch

from PySide6.QtWidgets import QApplication

from app.domain.operation_requests import RenameRequest
from app.domain.operation_result import OperationResult
from app.ui.mixins.lifecycle_mixin import LifecycleMixin
from app.ui.mixins.logging_mixin import LoggingMixin
from app.ui.operations.actions import WorkerOpsMixin
from app.ui.widgets.fields import MenuLikeComboBox


class _LoggingHarness(LoggingMixin, WorkerOpsMixin):
    def __init__(self):
        self._log_file_path = "/logs/multifora_logs.txt"
        self._log_lines = []
        self.max_log_lines = 1


def _operation_logging_harness():
    logger = _LoggingHarness()
    logger._last_operation_request = RenameRequest(())
    logger._pending_close = False
    logger._operation_errors = []
    logger.operation_result_panel = Mock()
    logger.progress_dialog = Mock()
    logger.status_bar = Mock()
    logger._update_compress_button = Mock()
    return logger


class LoggingMixinTests(unittest.TestCase):
    def test_log_view_reads_valid_text_around_invalid_bytes(self):
        logger = _LoggingHarness()
        with TemporaryDirectory() as directory:
            path = Path(directory) / "multifora_logs.txt"
            path.write_bytes(b"before\xffafter\n")
            logger._log_file_path = str(path)
            self.assertEqual(logger._read_operation_log(), "before\ufffdafter")

    def test_action_log_limit_does_not_rewrite_shared_log_file(self):
        logger = _LoggingHarness()
        writer = mock_open()

        with patch("builtins.open", writer):
            logger.log_event("first")
            logger.log_event("second")

        self.assertEqual(logger._log_lines[-1].endswith("second"), True)
        self.assertEqual(len(logger._log_lines), 1)
        self.assertEqual(
            [call.args[1] for call in writer.call_args_list],
            ["a", "a"],
        )

    def test_menu_action_writes_caption_and_choice_to_log(self):
        app = QApplication.instance() or QApplication([])
        logger = _LoggingHarness()
        logger.initial_load_complete = True
        menu = MenuLikeComboBox()
        menu.setAccessibleName("Способ сохранения")
        menu.addItems(["Рядом с исходными", "В другую папку"])
        logger.attach_action_logging(menu)

        with TemporaryDirectory() as directory:
            logger._log_file_path = str(Path(directory) / "multifora_logs.txt")
            menu.setCurrentIndex(1)
            self.assertEqual(logger._read_operation_log(), "")
            menu.menu().actions()[0].trigger()
            self.assertIn("[INFO] Изменен список: Способ сохранения -> Рядом с исходными", logger._read_operation_log())

        menu.deleteLater()
        self.assertIsNotNone(app)

    def test_completed_operation_logs_cancellation_and_file_problems(self):
        logger = _operation_logging_harness()

        with TemporaryDirectory() as directory:
            logger._log_file_path = str(Path(directory) / "multifora_logs.txt")
            logger.on_operation_finished(
                OperationResult(
                    errors=[{"name": "sample.txt", "message": "Нет доступа"}],
                    warnings=[{"message": "Проверьте имя файла"}],
                )
            )
            logger.on_operation_finished(OperationResult(cancelled=True))
            lines = logger._read_operation_log()

        self.assertIn("[ERROR] Операция «Переименование»: не выполнена.", lines)
        self.assertIn("[ERROR] sample.txt: Нет доступа", lines)
        self.assertIn("[WARNING] Проверьте имя файла", lines)
        self.assertIn("[INFO] Операция «Переименование»: отменена.", lines)

    def test_critical_worker_error_is_not_written_again_when_result_arrives(self):
        logger = _operation_logging_harness()
        message = "Не удалось запустить обработчик"
        with TemporaryDirectory() as directory:
            logger._log_file_path = str(Path(directory) / "multifora_logs.txt")
            logger.on_operation_error(message)
            logger.on_operation_finished(OperationResult(errors=[{"message": message}]))
            lines = logger._read_operation_log()

        self.assertEqual(lines.count(message), 1)
        self.assertIn("[ERROR] Критическая ошибка операции:", lines)
        self.assertIn("ошибок: 1", lines)

    def test_normal_close_stops_background_work_and_writes_log_entry(self):
        logger = _LoggingHarness()
        events = Mock()
        window = SimpleNamespace(
            file_worker=None,
            save_settings=events.save_settings,
            _updates=events.updates,
            craft_settings=events.craft_settings,
            log_event=events.log_event,
        )
        events.log_event.side_effect = logger.log_event
        with (
            TemporaryDirectory() as directory,
            patch("app.ui.mixins.lifecycle_mixin._delete_ipc_token"),
        ):
            logger._log_file_path = str(Path(directory) / "multifora_logs.txt")
            LifecycleMixin.closeEvent(window, events.close_event)
            lines = logger._read_operation_log()

        self.assertEqual(
            [call[0] for call in events.mock_calls],
            ["save_settings", "updates.stop", "craft_settings.stop", "log_event", "close_event.accept"],
        )
        self.assertIn("[INFO] Штатное завершение работы программы", lines)


if __name__ == "__main__":
    unittest.main()
