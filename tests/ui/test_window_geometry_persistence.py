import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtCore import QRect
from PySide6.QtWidgets import QApplication

from app.ui.window.main import MultiforaMainWindow


class WindowGeometryPersistenceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.app = QApplication.instance() or QApplication([])

    def setUp(self):
        self.settings_path = Path(self.enterContext(tempfile.TemporaryDirectory())) / "settings.json"
        self.enterContext(
            patch("app.ui.settings.bindings.get_settings_file_path", return_value=str(self.settings_path))
        )
        self.enterContext(patch("app.ui.window.lifecycle._delete_ipc_token"))
        self.enterContext(patch.object(MultiforaMainWindow, "create_ipc_server"))
        self.enterContext(patch.object(MultiforaMainWindow, "ensure_context_menu_registration"))
        self.enterContext(patch.object(MultiforaMainWindow, "init_logging"))
        self.enterContext(patch.object(MultiforaMainWindow, "process_startup_queue"))
        self.enterContext(patch.object(MultiforaMainWindow, "check_updates_on_startup"))

    def create_window(self, *, show=True):
        window = MultiforaMainWindow()
        self.addCleanup(window.deleteLater)
        self.addCleanup(window._settings_save_timer.stop)
        self.addCleanup(window.queue_timer.stop)
        if show:
            window.show()
            QApplication.processEvents()
        return window

    def set_normal_geometry(self, window):
        screen = window.screen().availableGeometry()
        window.setGeometry(screen.x() + 50, screen.y() + 90, 970, 580)
        return window.geometry()

    def assert_restored_geometry(self, window, saved):
        screen = window.screen().availableGeometry()
        restored = window.geometry()
        if screen.contains(saved.adjusted(-10, -10, 10, 10)):
            self.assertEqual(restored, saved)
        else:
            # Qt подгоняет геометрию, если окно выходит за границы экрана offscreen.
            self.assertTrue(screen.contains(restored.topLeft()))
            self.assertEqual(restored.y(), saved.y())
            self.assertEqual(restored.height(), saved.height())
            self.assertGreaterEqual(restored.width(), window.minimumWidth())
            self.assertLessEqual(restored.width(), saved.width())

    def test_window_geometry_is_saved_and_restored(self):
        window = self.create_window()
        saved = self.set_normal_geometry(window)
        self.assertTrue(window.close())

        data = json.loads(self.settings_path.read_text(encoding="utf-8"))
        self.assertEqual(data["window_pos"], [saved.x(), saved.y()])
        self.assertEqual(data["window_size"], [saved.width(), saved.height()])
        self.assertFalse(data["window_maximized"])

        restored = self.create_window(show=False)
        self.assert_restored_geometry(restored, saved)
        restored.show()
        QApplication.processEvents()
        self.assert_restored_geometry(restored, saved)

    def test_maximized_window_restores_its_normal_geometry(self):
        window = self.create_window()
        saved = self.set_normal_geometry(window)
        window.showMaximized()
        QApplication.processEvents()
        self.assertTrue(window.close())

        restored = self.create_window()
        self.assertTrue(restored.isMaximized())
        restored.showNormal()
        QApplication.processEvents()
        self.assert_restored_geometry(restored, saved)

    def test_invalid_qt_geometry_falls_back_to_saved_position_and_size(self):
        data = {"window_geometry": "invalid", "window_pos": [50, 90], "window_size": [970, 580]}
        self.settings_path.write_text(json.dumps(data), encoding="utf-8")

        window = self.create_window()
        self.assertEqual(window.geometry(), QRect(50, 90, 970, 580))

    def test_legacy_size_is_kept_when_saved_monitor_is_missing(self):
        profile = {"window_pos": [50000, 50000], "window_size": [970, 580]}
        self.settings_path.write_text(json.dumps(profile), encoding="utf-8")

        window = self.create_window()
        self.assertEqual((window.width(), window.height()), (970, 580))
        self.assertTrue(window.screen().availableGeometry().contains(window.geometry().topLeft()))

    def test_close_before_show_saves_geometry_before_autosave_is_enabled(self):
        window = self.create_window(show=False)
        saved = self.set_normal_geometry(window)

        self.assertFalse(window.save_settings())
        self.assertFalse(self.settings_path.exists())
        self.assertTrue(window.close())

        data = json.loads(self.settings_path.read_text(encoding="utf-8"))
        self.assertEqual(data["window_pos"], [saved.x(), saved.y()])
        self.assertEqual(data["window_size"], [saved.width(), saved.height()])


if __name__ == "__main__":
    unittest.main()
