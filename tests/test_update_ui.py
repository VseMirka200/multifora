import concurrent.futures
import os
import unittest
from unittest.mock import Mock, patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtGui import QAction
from PySide6.QtWidgets import QApplication, QWidget

from app.ui.update_controller import UpdateController


class UpdateUiTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        self.host = QWidget()
        self.controller = UpdateController(self.host)
        self.action = QAction(self.host)
        self.controller.action_enabled.connect(self.action.setEnabled)

    def tearDown(self):
        self.controller.stop()
        self.host.deleteLater()

    def test_update_check_creates_real_executor(self):
        result = {"comparison": 0}
        with patch(
            "app.ui.update_controller.check_for_updates",
            return_value=result,
        ) as check:
            try:
                self.controller.check()
                self.assertEqual(self.controller._future.result(timeout=5), result)
                check.assert_called_once_with()
                self.assertFalse(self.action.isEnabled())
                self.assertTrue(self.controller._timer.isActive())
            finally:
                executor = self.controller._executor
                if executor is not None:
                    executor.shutdown(wait=True)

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

        with patch("app.ui.update_controller.QMessageBox.information") as information:
            self.controller._poll()

        information.assert_called_once_with(
            self.host,
            "Проверка обновлений",
            "Доступно обновление: 1.0.0 → 1.1.0.\n\nАвтоматическое обновление доступно в установленной Windows-версии.",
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

        with patch("app.ui.update_controller.QMessageBox.information") as information:
            self.controller._poll()

        information.assert_called_once_with(
            self.host,
            "Проверка обновлений",
            "Локальная версия новее GitHub: 2.0.0",
        )

    def test_manual_request_makes_running_silent_check_visible(self):
        self.controller._silent = True
        self.controller._future = concurrent.futures.Future()

        self.controller.check()

        self.assertFalse(self.controller._silent)

    def test_manual_check_reports_missing_installer_without_confirmation(self):
        check_future = concurrent.futures.Future()
        check_future.set_result(
            {"current_version": "1.0.0", "latest_version": "v1.1.0", "comparison": -1, "installer_available": False}
        )
        self.controller._future = check_future
        self.controller._timer.start()
        with (
            patch("app.ui.update_controller.QMessageBox.information") as information,
            patch("app.ui.update_controller.QMessageBox.question") as question,
        ):
            self.controller._poll()
        self.assertIn("нет установщика", information.call_args.args[2])
        question.assert_not_called()
        self.assertTrue(self.action.isEnabled())

    def test_silent_startup_check_does_not_require_help_menu_action(self):
        self.controller.action_enabled.disconnect(self.action.setEnabled)
        self.controller._executor = Mock()
        self.controller._executor.submit.return_value = concurrent.futures.Future()

        self.controller.check(silent=True)

        self.controller._executor.submit.assert_called_once()
        self.assertTrue(self.controller._timer.isActive())
        self.controller._timer.stop()

    def test_manual_check_can_retry_after_network_error(self):
        failed = concurrent.futures.Future()
        failed.set_exception(OSError("GitHub недоступен"))
        self.controller._future = failed
        self.controller._timer.start()
        self.controller._executor = Mock()
        restart = concurrent.futures.Future()
        self.controller._executor.submit.return_value = restart

        with patch("app.ui.update_controller.show_app_choice", return_value="retry") as choice:
            self.controller._poll()
            self.app.processEvents()

        self.assertIn("GitHub недоступен", choice.call_args.args[2])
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
                "app.ui.update_controller.automatic_updates_supported",
                return_value=True,
            ),
            patch(
                "app.ui.update_controller.QMessageBox.question",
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
                "app.ui.update_controller.automatic_updates_supported",
                return_value=True,
            ),
            patch(
                "app.ui.update_controller.QMessageBox.question",
                return_value=QMessageBox.StandardButton.No,
            ) as question,
        ):
            self.controller._poll()

        question.assert_called_once()
        self.controller._executor.submit.assert_not_called()
        self.assertTrue(self.action.isEnabled())


if __name__ == "__main__":
    unittest.main()
