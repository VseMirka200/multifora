import importlib.util
import tempfile
import unittest
from importlib.machinery import SourceFileLoader
from pathlib import Path
from unittest.mock import patch

from PySide6.QtGui import QImage

from app.core import app_icons


def _load_windows_integration_module():
    module_name = "windows_integration_mixin_under_test"
    loader = SourceFileLoader(
        module_name,
        str(Path("app/ui/mixins/windows_integration_mixin.py")),
    )
    spec = importlib.util.spec_from_loader(module_name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


windows_integration = _load_windows_integration_module()
WindowsIntegrationMixin = windows_integration.WindowsIntegrationMixin


class _ShortcutDummy(WindowsIntegrationMixin):
    def log_event(self, *_args, **_kwargs):
        return None


class WindowsShortcutIconPreservationTests(unittest.TestCase):
    def test_taskbar_uses_a_new_icon_path_when_the_source_changes(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            source = Path(tmpdir) / "icon.ico"
            image = QImage(32, 32, QImage.Format.Format_ARGB32)
            image.fill(0xFF123456)
            self.assertTrue(image.save(str(source)))
            with (
                patch.object(app_icons, "_get_shortcut_icon_path", return_value=str(source)),
                patch.object(app_icons, "_get_app_data_dir", return_value=tmpdir),
            ):
                first = app_icons._get_taskbar_icon_path()
                self.assertNotEqual(first, str(source))
                self.assertEqual(first, app_icons._get_taskbar_icon_path())
                self.assertEqual(QImage(first).pixel(0, 0), 0xFF123456)

                image.fill(0xFF654321)
                self.assertTrue(image.save(str(source)))
                second = app_icons._get_taskbar_icon_path()
                self.assertNotEqual(first, second)
                self.assertEqual(QImage(second).pixel(0, 0), 0xFF654321)

    def test_creates_and_reuses_ico_when_only_png_is_available(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            png_path = Path(tmpdir) / "icon.png"
            image = QImage(512, 256, QImage.Format.Format_ARGB32)
            image.fill(0xFF123456)
            self.assertTrue(image.save(str(png_path)))

            with (
                patch.object(app_icons, "_get_app_icon_ico_path", return_value=None),
                patch.object(app_icons, "_get_app_icon_path", return_value=str(png_path)),
                patch.object(app_icons, "_get_app_data_dir", return_value=tmpdir),
            ):
                icon_path = str(Path(tmpdir) / "app_icon.ico")
                self.assertEqual(app_icons._get_shortcut_icon_path(), icon_path)
                icon = QImage(icon_path)
                self.assertEqual((icon.width(), icon.height()), (256, 128))
                self.assertEqual(icon.pixel(0, 0), 0xFF123456)
                with patch.object(app_icons, "QImage") as image_reader:
                    self.assertEqual(app_icons._get_shortcut_icon_path(), icon_path)
                image_reader.assert_not_called()

    def test_preserves_existing_shortcut_when_icon_is_unavailable(self):
        dummy = _ShortcutDummy()

        with tempfile.TemporaryDirectory() as tmpdir:
            shortcut_path = Path(tmpdir) / "Multifora.lnk"
            shortcut_path.write_text("existing shortcut", encoding="utf-8")

            with (
                patch.object(
                    windows_integration,
                    "_get_shortcut_icon_path",
                    return_value=None,
                ),
                patch.object(windows_integration.subprocess, "run") as run_mock,
            ):
                result = dummy.create_windows_shortcut(str(shortcut_path), silent=True)

        self.assertTrue(result)
        run_mock.assert_not_called()


if __name__ == "__main__":
    unittest.main()
