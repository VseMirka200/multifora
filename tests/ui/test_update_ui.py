import concurrent.futures
import os
import unittest
from threading import Event
from unittest.mock import Mock, patch

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import Qt
from PySide6.QtGui import QAction
from PySide6.QtTest import QSignalSpy, QTest
from PySide6.QtWidgets import QApplication, QWidget

from app.ui.settings.updates import UpdateController
from app.ui.window.main import MultiforaMainWindow


@pytest.mark.parametrize("network_error", [False, True], ids=["up-to-date", "network-error"])
def test_help_update_action_runs_and_keeps_feedback_on_help(network_error, monkeypatch):
    app = QApplication.instance() or QApplication([])
    monkeypatch.setattr(MultiforaMainWindow, "create_ipc_server", lambda self: None)
    monkeypatch.setattr(MultiforaMainWindow, "init_logging", lambda self: None)
    monkeypatch.setattr(MultiforaMainWindow, "load_settings", lambda self: None)
    monkeypatch.setattr(MultiforaMainWindow, "save_settings", lambda self: True)
    monkeypatch.setattr(MultiforaMainWindow, "process_startup_queue", lambda self: None)
    monkeypatch.setattr(MultiforaMainWindow, "ensure_context_menu_registration", lambda self: None)
    monkeypatch.setattr(MultiforaMainWindow, "context_menu_installed", lambda self: False)
    finish_check = Event()

    def check_release():
        if not finish_check.wait(timeout=5):
            raise TimeoutError("Тест не разрешил завершить проверку")
        if network_error:
            raise OSError("GitHub недоступен")
        return {"current_version": "1.0.0", "latest_version": "1.0.0", "comparison": 0}

    window = MultiforaMainWindow()
    try:
        with patch("app.ui.settings.updates.check_for_updates", side_effect=check_release) as check:
            window.show()
            window.operations_tab_bar.setCurrentIndex(window._help_tab_index)
            app.processEvents()
            action = window.support_page.commands["updates"]
            feedback = window.support_page.update_feedback
            assert action.isVisible() and action.isEnabled()
            assert not feedback.isVisible()
            action.setFocus()
            QTest.keyClick(action, Qt.Key.Key_Space)
            assert not action.isEnabled()
            assert feedback.isVisible()
            assert feedback.text() == "Проверяем обновления."

            window.operations_tab_bar.setCurrentIndex(window._settings_tab_index)
            assert not action.isVisible()
            completed = QSignalSpy(window._updates.action_enabled)
            future = window._updates._future
            finish_check.set()
            assert concurrent.futures.wait([future], timeout=5).done == {future}
            assert completed.wait(5000)
            check.assert_called_once_with()
            assert not window.settings_feedback.isVisible()

            window.operations_tab_bar.setCurrentIndex(window._help_tab_index)
            assert action.isVisible() and action.isEnabled()
            assert feedback.isVisible()
            expected = (
                "Не удалось проверить обновления. GitHub недоступен"
                if network_error
                else "У вас актуальная версия: 1.0.0"
            )
            assert feedback.text() == expected
    finally:
        finish_check.set()
        window._updates.stop()
        window.queue_timer.stop()
        window._settings_save_timer.stop()
        window.deleteLater()


class UpdateUiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        self.host = QWidget()
        self.controller = UpdateController(self.host)
        self.action = QAction(self.host)
        self.controller.action_enabled.connect(self.action.setEnabled)
        self.feedback = Mock()
        self.controller.check_feedback.connect(self.feedback)

    def tearDown(self):
        self.controller.stop()
        self.host.deleteLater()

    def test_manual_update_check_shows_result(self):
        check_future = concurrent.futures.Future()
        check_future.set_result(
            {
                "current_version": "1.0.0",
                "latest_version": "1.1.0",
                "comparison": -1,
                "installer_available": True,
            }
        )
        self.controller._future = check_future
        self.controller._timer.start()

        with (
            patch("app.ui.settings.updates.automatic_updates_supported", return_value=False),
            patch("app.ui.settings.updates.QMessageBox.information") as information,
        ):
            self.controller._poll()

        information.assert_not_called()
        self.feedback.assert_called_once_with(
            "Доступно обновление: 1.0.0 → 1.1.0. Автоматическое обновление доступно в установленной Windows-версии.",
        )
        self.assertTrue(self.action.isEnabled())

    def test_local_version_newer_than_github_has_specific_message(self):
        check_future = concurrent.futures.Future()
        check_future.set_result(
            {
                "current_version": "2.0.0",
                "latest_version": "1.1.0",
                "comparison": 1,
            }
        )
        self.controller._future = check_future
        self.controller._timer.start()

        with patch("app.ui.settings.updates.QMessageBox.information") as information:
            self.controller._poll()

        information.assert_not_called()
        self.feedback.assert_called_once_with("Локальная версия новее GitHub: 2.0.0")

    def test_manual_request_makes_running_silent_check_visible(self):
        future = concurrent.futures.Future()
        self.controller._executor = Mock()
        self.controller._executor.submit.return_value = future
        self.controller.check(silent=True)
        self.controller.check()
        future.set_result({"current_version": "1.1.0", "comparison": 0})
        self.controller._poll()

        self.controller._executor.submit.assert_called_once()
        self.feedback.assert_called_once_with("У вас актуальная версия: 1.1.0")
        self.assertTrue(self.action.isEnabled())

    def test_manual_check_reports_missing_installer_without_confirmation(self):
        check_future = concurrent.futures.Future()
        check_future.set_result(
            {"current_version": "1.0.0", "latest_version": "v1.1.0", "comparison": -1, "installer_available": False}
        )
        self.controller._future = check_future
        self.controller._timer.start()
        with (
            patch("app.ui.settings.updates.QMessageBox.information") as information,
            patch("app.ui.settings.updates.QMessageBox.question") as question,
        ):
            self.controller._poll()
        self.assertIn("нет установщика", self.feedback.call_args.args[0])
        information.assert_not_called()
        question.assert_not_called()
        self.assertTrue(self.action.isEnabled())

    def test_silent_startup_check_does_not_show_manual_feedback(self):
        self.controller._executor = Mock()
        self.controller._executor.submit.return_value = concurrent.futures.Future()

        self.controller.check(silent=True)

        self.controller._executor.submit.assert_called_once()
        self.assertTrue(self.controller._timer.isActive())
        self.controller._future.set_result({"comparison": -1})
        self.controller._poll()
        self.feedback.assert_not_called()

    def test_manual_check_can_retry_after_network_error(self):
        failed = concurrent.futures.Future()
        failed.set_exception(OSError("GitHub недоступен"))
        self.controller._future = failed
        self.controller._timer.start()
        self.controller._executor = Mock()
        restart = concurrent.futures.Future()
        self.controller._executor.submit.return_value = restart

        with patch("app.ui.settings.updates.QMessageBox") as dialog:
            self.controller._poll()

        self.feedback.assert_called_once_with("Не удалось проверить обновления. GitHub недоступен")
        self.assertEqual(dialog.mock_calls, [])
        self.assertTrue(self.action.isEnabled())
        self.controller.check()
        self.assertIs(self.controller._future, restart)
        self.assertFalse(self.action.isEnabled())
        self.assertTrue(self.controller._timer.isActive())

    def test_shutdown_ignores_delayed_startup_check(self):
        self.controller.stop()
        self.controller.check(silent=True)
        self.assertIsNone(self.controller._executor)
        self.assertFalse(self.controller._timer.isActive())

    def test_installed_app_requests_confirmation_before_update(self):
        from PySide6.QtWidgets import QMessageBox

        check_future = concurrent.futures.Future()
        check_future.set_result(
            {
                "current_version": "1.0.3",
                "latest_version": "v1.1.0",
                "comparison": -1,
                "installer_available": True,
            }
        )
        self.controller._future = check_future
        self.controller._timer.start()
        self.controller._executor = Mock()
        self.action.setEnabled(False)

        with (
            patch(
                "app.ui.settings.updates.automatic_updates_supported",
                return_value=True,
            ),
            patch(
                "app.ui.settings.updates.QMessageBox.question",
                return_value=QMessageBox.StandardButton.Yes,
            ) as question,
        ):
            self.controller._poll()

        question.assert_called_once()
        self.assertIn("Скачать установщик с GitHub", question.call_args.args[2])
        self.controller._executor.submit.assert_called_once()
        submission = self.controller._executor.submit.call_args
        self.assertEqual(submission.kwargs, {"expected_tag": "v1.1.0"})
        self.assertTrue(self.controller._installing)
        self.assertFalse(self.action.isEnabled())

    def test_declined_update_does_not_start_installer(self):
        from PySide6.QtWidgets import QMessageBox

        check_future = concurrent.futures.Future()
        check_future.set_result(
            {
                "current_version": "1.0.3",
                "latest_version": "v1.1.0",
                "comparison": -1,
                "installer_available": True,
            }
        )
        self.controller._future = check_future
        self.controller._timer.start()
        self.controller._executor = Mock()
        self.action.setEnabled(False)

        with (
            patch(
                "app.ui.settings.updates.automatic_updates_supported",
                return_value=True,
            ),
            patch(
                "app.ui.settings.updates.QMessageBox.question",
                return_value=QMessageBox.StandardButton.No,
            ) as question,
        ):
            self.controller._poll()

        question.assert_called_once()
        self.controller._executor.submit.assert_not_called()
        self.assertTrue(self.action.isEnabled())


if __name__ == "__main__":
    unittest.main()
