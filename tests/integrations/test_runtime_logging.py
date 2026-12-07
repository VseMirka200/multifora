import unittest
from unittest.mock import patch

from app.infrastructure import runtime_logging


class RuntimeLoggingTests(unittest.TestCase):
    def test_unhandled_exception_includes_traceback_and_source(self):
        try:
            raise RuntimeError("тестовая ошибка")
        except RuntimeError as error:
            with patch.object(runtime_logging, "_debug_log") as debug_log:
                runtime_logging.log_unhandled_exception(type(error), error, error.__traceback__, "тестовый поток")

        message, level = debug_log.call_args.args
        self.assertEqual(level, "ERROR")
        self.assertIn("тестовый поток", message)
        self.assertIn("RuntimeError: тестовая ошибка", message)

    def test_qt_warning_is_saved_with_warning_level(self):
        context = type("Context", (), {"file": "widget.cpp", "line": 12})()
        with patch.object(runtime_logging, "_debug_log") as debug_log:
            runtime_logging._log_qt_message(runtime_logging.QtMsgType.QtWarningMsg, context, "warning")

        self.assertEqual(
            debug_log.call_args.args,
            ("Qt: warning (widget.cpp:12)", "WARNING"),
        )

    def test_only_reported_qt_font_warning_is_ignored(self):
        message = "QFont::setPointSize: Point size <= 0 (-1), must be greater than 0"
        with patch.object(runtime_logging, "_debug_log") as debug_log:
            runtime_logging._log_qt_message(runtime_logging.QtMsgType.QtWarningMsg, None, message)
            debug_log.assert_not_called()

            other_message = message.replace("(-1)", "(0)")
            runtime_logging._log_qt_message(runtime_logging.QtMsgType.QtWarningMsg, None, other_message)
            debug_log.assert_called_once_with(f"Qt: {other_message}", "WARNING")

    def test_install_is_idempotent(self):
        original_state = runtime_logging._runtime_logging_installed
        runtime_logging._runtime_logging_installed = False
        core_logger = runtime_logging.logging.getLogger("core")
        worker_logger = runtime_logging.logging.getLogger("app.workers")
        try:
            with (
                patch.object(runtime_logging.sys, "excepthook"),
                patch.object(runtime_logging.threading, "excepthook"),
                patch.object(runtime_logging, "qInstallMessageHandler") as install_handler,
                patch.object(core_logger, "addHandler") as add_handler,
                patch.object(core_logger, "setLevel"),
                patch.object(worker_logger, "addHandler") as add_worker_handler,
                patch.object(worker_logger, "setLevel"),
            ):
                runtime_logging.install_runtime_logging()
                runtime_logging.install_runtime_logging()

            install_handler.assert_called_once_with(runtime_logging._log_qt_message)
            add_handler.assert_called_once()
            add_worker_handler.assert_called_once_with(add_handler.call_args.args[0])
            with patch.object(runtime_logging, "_debug_log") as debug_log:
                handler = add_handler.call_args.args[0]
                handler.handle(core_logger.makeRecord("core.test", 10, "", 0, "Файл %s", ("a.txt",), None))
            debug_log.assert_called_once_with("Файл a.txt", "DEBUG")
        finally:
            runtime_logging._runtime_logging_installed = original_state
