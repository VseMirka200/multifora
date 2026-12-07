import json
import os
import tempfile
import unittest
from unittest.mock import patch

from PySide6.QtCore import Qt
from PySide6.QtWidgets import QApplication

from app.config.settings_values import normalize_settings
from app.ui.settings import bindings as settings
from app.ui.widgets.output_folder import OutputFolderField


class _DummyWindow:
    def apply_theme_mode(self, mode="system"):
        self.applied_theme_mode = mode


class _DummyCheckbox:
    def __init__(self, checked=False):
        self.checked = bool(checked)

    def blockSignals(self, _blocked):
        return False

    def setChecked(self, checked):
        self.checked = bool(checked)

    def isChecked(self):
        return self.checked


class SettingsResilienceTests(unittest.TestCase):
    def test_skip_copy_confirmations_round_trips_independently_of_warnings(self):
        window = _DummyWindow()
        window.skip_copy_confirmations_checkbox = _DummyCheckbox(True)
        settings._initialize_settings_defaults(window)
        self.assertFalse(window.skip_copy_confirmations_checkbox.isChecked())
        self.assertFalse(normalize_settings({"skip_copy_confirmations": "false"}).skip_copy_confirmations)

        for enabled in (True, False):
            with self.subTest(enabled=enabled):
                settings._apply_settings_data(
                    window, {"skip_copy_confirmations": enabled, "disable_warning_dialogs": not enabled}
                )
                self.assertEqual(window.skip_copy_confirmations_checkbox.isChecked(), enabled)
                saved = settings._collect_settings_data(window)
                self.assertEqual(saved["skip_copy_confirmations"], enabled)
                self.assertEqual(saved["disable_warning_dialogs"], not enabled)

    def test_engine_auto_update_setting_round_trips(self):
        window = _DummyWindow()
        window.auto_update_engines_checkbox = _DummyCheckbox(True)
        settings._initialize_settings_defaults(window)
        self.assertFalse(window.auto_update_engines_checkbox.isChecked())
        self.assertFalse(normalize_settings({"auto_update_engines": "false"}).auto_update_engines)

        for enabled in (True, False):
            with self.subTest(enabled=enabled):
                settings._apply_settings_data(window, {"auto_update_engines": enabled})
                self.assertEqual(window.auto_update_engines_checkbox.isChecked(), enabled)
                self.assertEqual(settings._collect_settings_data(window)["auto_update_engines"], enabled)

    def test_normalization_preserves_legacy_settings(self):
        values = normalize_settings(
            {
                "auto_clear": True,
                "auto_clear_enabled": False,
                "operations_tab_index": "2",
                "window_pos": ["-200", 90],
                "window_size": [1200, "700"],
                "main_splitter_sizes": [0, "600"],
                "theme_mode": " DARK ",
            }
        )

        self.assertFalse(values.auto_clear_enabled)
        self.assertTrue(all(values.auto_clear_by_operation.values()))
        self.assertEqual(values.operations_tab_label, "Объединение")
        self.assertEqual(values.window_pos, (-200, 90))
        self.assertEqual(values.window_size, (1200, 700))
        self.assertEqual(values.main_splitter_sizes, (1, 600))
        self.assertEqual(values.theme_mode, "dark")

    def test_operation_id_takes_precedence_over_old_tab_label(self):
        values = normalize_settings({"operations_tab_id": "merge", "operations_tab_label": "Сжатие"})
        self.assertEqual(values.operations_tab_label, "merge")

    def test_invalid_fields_do_not_prevent_other_settings_from_loading(self):
        window = _DummyWindow()
        settings._initialize_settings_defaults(window)
        settings._apply_settings_data(
            window,
            {
                "custom_templates": ["invalid"],
                "main_splitter_sizes": ["broken", 2**50],
                "operations_tab_index": "broken",
                "file_list_view_state": {"sort_column": float("inf")},
                "window_pos": [100, "broken"],
                "window_size": [0, 900],
                "conversion_output_mode": "invalid",
                "image_compression_output_mode": "custom",
                "image_compression_output_path": r"C:\output",
                "theme_mode": "light",
            },
        )

        self.assertEqual(window.custom_templates, {})
        self.assertIsNone(window._pending_window_pos)
        self.assertIsNone(window._pending_window_size)
        self.assertEqual(window.conversion_output_mode, "ask")
        self.assertEqual(window.image_compression_output_mode, "custom")
        self.assertEqual(window.image_compression_output_path, r"C:\output")
        self.assertEqual(window.theme_mode, "light")

    def test_settings_are_stored_in_the_current_user_profile(self):
        profile_dir = r"C:\\Users\\Test\\AppData\\Roaming\\Multifora"
        with (
            patch("app.infrastructure.settings_storage._get_app_data_dir", return_value=profile_dir),
            patch("app.infrastructure.settings_storage._migrate_legacy_settings") as migrate,
        ):
            settings_path = settings.get_settings_file_path()

        self.assertEqual(
            settings_path,
            os.path.join(profile_dir, "multifora_settings.json"),
        )
        migrate.assert_called_once_with(settings_path)

    def test_load_settings_handles_corrupted_json(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            settings_path = os.path.join(tmpdir, "settings.json")
            with open(settings_path, "w", encoding="utf-8") as f:
                f.write("{not-json")

            window = _DummyWindow()
            with patch(
                "app.ui.settings.bindings.get_settings_file_path",
                return_value=settings_path,
            ):
                settings.load_settings(window)

        self.assertEqual(window.theme_mode, "system")
        self.assertFalse(window.windows_context_menu_enabled)
        self.assertFalse(hasattr(window, "auto_update_check_enabled"))

    def test_load_settings_ignores_persisted_rename_history(self):
        with tempfile.TemporaryDirectory() as tmpdir:
            settings_path = os.path.join(tmpdir, "settings.json")
            with open(settings_path, "w", encoding="utf-8") as f:
                json.dump(
                    {
                        "rename_history": {
                            "history": [{"pairs": [["new.txt", "old.txt"]]}],
                            "redo_history": [{"pairs": [["old.txt", "new.txt"]]}],
                        }
                    },
                    f,
                )

            window = _DummyWindow()
            with patch(
                "app.ui.settings.bindings.get_settings_file_path",
                return_value=settings_path,
            ):
                settings.load_settings(window)

        self.assertFalse(hasattr(window, "_rename_history"))
        self.assertNotIn("rename_history", settings._collect_settings_data(window))

    def test_saved_destinations_restore_both_output_controls_and_keep_json_keys(self):
        app = QApplication.instance() or QApplication([])
        window = _DummyWindow()
        conversion = window.conversion_output_path_section = OutputFolderField(
            ("ask", "alongside", "source_subfolder", "custom"), default_mode="ask"
        )
        compression = window.image_output_path_section = OutputFolderField(
            ("replace", "alongside", "custom"), default_mode="alongside"
        )
        stored = {
            "conversion_output_mode": "source_subfolder",
            "conversion_output_path": r"C:\converted",
            "image_compression_output_mode": "custom",
            "image_compression_output_path": r"C:\compressed",
        }
        try:
            with tempfile.TemporaryDirectory() as directory:
                path = os.path.join(directory, "settings.json")
                with open(path, "w", encoding="utf-8") as stream:
                    json.dump(stored, stream)
                with patch.object(settings, "get_settings_file_path", return_value=path):
                    settings.load_settings(window)
            self.assertEqual((conversion.mode, conversion.path), ("source_subfolder", r"C:\converted"))
            self.assertTrue(conversion.isHidden())
            self.assertEqual((compression.mode, compression.path), ("custom", r"C:\compressed"))
            self.assertFalse(compression.isHidden())
            collected = settings._collect_settings_data(window)
            self.assertEqual({key: collected[key] for key in stored}, stored)
        finally:
            conversion.deleteLater()
            compression.deleteLater()
        self.assertIsNotNone(app)

    def test_auto_clear_has_master_switch_and_operation_choices(self):
        window = _DummyWindow()
        for attribute_name in (
            "disable_warning_dialogs_checkbox",
            "auto_update_check_checkbox",
            "auto_clear_enabled_checkbox",
            "auto_clear_rename_checkbox",
            "auto_clear_convert_checkbox",
            "auto_clear_merge_checkbox",
            "auto_clear_compress_checkbox",
        ):
            setattr(window, attribute_name, _DummyCheckbox())
        settings._initialize_settings_defaults(window)

        self.assertFalse(window.auto_clear_enabled_checkbox.isChecked())
        self.assertFalse(window.auto_clear_convert_checkbox.isChecked())
        self.assertTrue(
            all(
                not getattr(window, attribute_name).isChecked()
                for attribute_name in (
                    "disable_warning_dialogs_checkbox",
                    "auto_update_check_checkbox",
                    "auto_clear_enabled_checkbox",
                    "auto_clear_rename_checkbox",
                    "auto_clear_convert_checkbox",
                    "auto_clear_merge_checkbox",
                    "auto_clear_compress_checkbox",
                )
            )
        )

        settings._apply_settings_data(
            window,
            {
                "auto_clear_enabled": True,
                "auto_clear_by_operation": {
                    "rename": True,
                    "convert": False,
                    "merge": False,
                    "compress": True,
                },
            },
        )

        data = settings._collect_settings_data(window)

        self.assertTrue(data["auto_clear_enabled"])
        self.assertEqual(
            data["auto_clear_by_operation"],
            {
                "rename": True,
                "convert": False,
                "merge": False,
                "compress": True,
            },
        )

    def test_auto_update_check_uses_checkbox_as_single_source_of_truth(self):
        window = _DummyWindow()
        settings._initialize_settings_defaults(window)
        window.auto_update_check_checkbox = _DummyCheckbox(True)

        settings._apply_settings_data(
            window,
            {
                "auto_check_updates": False,
                "current_tab_index": 4,
            },
        )

        self.assertFalse(window.auto_update_check_checkbox.isChecked())
        self.assertFalse(hasattr(window, "auto_update_check_enabled"))

        data = settings._collect_settings_data(window)

        self.assertFalse(data["auto_check_updates"])
        self.assertNotIn("current_tab_index", data)

    def test_removed_rename_options_are_ignored(self):
        window = _DummyWindow()
        settings._initialize_settings_defaults(window)
        settings._apply_settings_data(
            window,
            {
                "rename_folder_mode": "parallel_by_folder",
                "rename_numbering_scope": "per_folder",
            },
        )

        self.assertFalse(hasattr(window, "rename_folder_mode"))
        self.assertFalse(hasattr(window, "rename_numbering_scope"))

        data = settings._collect_settings_data(window)
        self.assertNotIn("rename_folder_mode", data)
        self.assertNotIn("rename_numbering_scope", data)

    def test_column_sort_state_is_persisted(self):
        window = _DummyWindow()
        settings._initialize_settings_defaults(window)
        settings._apply_settings_data(
            window,
            {
                "file_list_view_state": {
                    "sort_column": 3,
                    "sort_order": "descending",
                }
            },
        )
        self.assertEqual(window._column_sort_section, 3)
        self.assertEqual(window._column_sort_order, Qt.SortOrder.DescendingOrder)

        data = settings._collect_settings_data(window)
        self.assertEqual(
            data["file_list_view_state"],
            {"sort_column": 3, "sort_order": "descending"},
        )
